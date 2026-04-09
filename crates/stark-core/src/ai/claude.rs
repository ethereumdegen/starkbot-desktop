use async_trait::async_trait;
use serde_json::{json, Value};

use super::types::*;
use crate::tools::types::ToolDefinition;

pub struct ClaudeClient {
    api_key: String,
    model: String,
    client: reqwest::Client,
}

impl ClaudeClient {
    pub fn new(api_key: String, model: String) -> Self {
        Self {
            api_key,
            model,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl AiProvider for ClaudeClient {
    fn name(&self) -> &str {
        "anthropic"
    }

    async fn chat(
        &self,
        messages: &[ChatMessage],
        system: &str,
        tools: &[ToolDefinition],
    ) -> Result<AiResponse, String> {
        let api_messages = build_claude_messages(messages);
        let api_tools = build_claude_tools(tools);

        let mut body = json!({
            "model": self.model,
            "max_tokens": 4096,
            "messages": api_messages,
        });

        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if api_tools.as_array().map_or(false, |a| !a.is_empty()) {
            body["tools"] = api_tools;
        }

        let max_retries = 3u32;
        let base_delay_ms = 2000u64;
        let mut last_err = String::new();

        for attempt in 0..=max_retries {
            let resp = self
                .client
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", "2023-06-01")
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await;

            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("Request failed: {e}");
                    if attempt < max_retries {
                        let delay = base_delay_ms * 2u64.pow(attempt);
                        log::warn!("Claude API request error (attempt {}): {last_err}, retrying in {delay}ms", attempt + 1);
                        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                        continue;
                    }
                    return Err(last_err);
                }
            };

            let status = resp.status();
            let status_code = status.as_u16();

            let resp_body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Failed to parse response: {e}"))?;

            if status.is_success() {
                return parse_claude_response(&resp_body);
            }

            let err_msg = resp_body["error"]["message"]
                .as_str()
                .unwrap_or("Unknown error");
            last_err = format!("API error ({status}): {err_msg}");

            let retryable = matches!(status_code, 429 | 502 | 503 | 504);
            if retryable && attempt < max_retries {
                let delay = base_delay_ms * 2u64.pow(attempt);
                log::warn!("Claude API error (attempt {}): {last_err}, retrying in {delay}ms", attempt + 1);
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                continue;
            }

            return Err(last_err);
        }

        Err(last_err)
    }
}

fn build_claude_messages(messages: &[ChatMessage]) -> Vec<Value> {
    let mut result = Vec::new();

    for msg in messages {
        match msg.role {
            MessageRole::User => {
                result.push(json!({
                    "role": "user",
                    "content": msg.content,
                }));
            }
            MessageRole::Assistant => {
                if let Some(tool_calls) = &msg.tool_calls {
                    let mut content = Vec::new();
                    if !msg.content.is_empty() {
                        content.push(json!({"type": "text", "text": msg.content}));
                    }
                    for tc in tool_calls {
                        content.push(json!({
                            "type": "tool_use",
                            "id": tc.id,
                            "name": tc.name,
                            "input": tc.arguments,
                        }));
                    }
                    result.push(json!({
                        "role": "assistant",
                        "content": content,
                    }));
                } else {
                    result.push(json!({
                        "role": "assistant",
                        "content": msg.content,
                    }));
                }
            }
            MessageRole::Tool => {
                result.push(json!({
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": msg.tool_call_id,
                        "content": msg.content,
                    }],
                }));
            }
            MessageRole::System => {} // handled separately
        }
    }

    result
}

fn build_claude_tools(tools: &[ToolDefinition]) -> Value {
    let tools_json: Vec<Value> = tools
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "input_schema": t.input_schema,
            })
        })
        .collect();
    json!(tools_json)
}

fn parse_claude_response(body: &Value) -> Result<AiResponse, String> {
    let stop_reason = match body["stop_reason"].as_str() {
        Some("tool_use") => StopReason::ToolUse,
        Some("max_tokens") => StopReason::MaxTokens,
        _ => StopReason::EndTurn,
    };

    let mut content = String::new();
    let mut tool_calls = Vec::new();

    if let Some(blocks) = body["content"].as_array() {
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => {
                    if let Some(t) = block["text"].as_str() {
                        content.push_str(t);
                    }
                }
                Some("tool_use") => {
                    let tc = ToolCall {
                        id: block["id"].as_str().unwrap_or("").to_string(),
                        name: block["name"].as_str().unwrap_or("").to_string(),
                        arguments: block["input"].clone(),
                    };
                    tool_calls.push(tc);
                }
                _ => {}
            }
        }
    }

    Ok(AiResponse {
        content,
        tool_calls,
        stop_reason,
    })
}
