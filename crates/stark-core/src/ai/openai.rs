use async_trait::async_trait;
use serde_json::{json, Value};

use super::types::*;
use crate::tools::types::ToolDefinition;

pub struct OpenAiClient {
    api_key: String,
    model: String,
    client: reqwest::Client,
}

impl OpenAiClient {
    pub fn new(api_key: String, model: String) -> Self {
        Self {
            api_key,
            model,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl AiProvider for OpenAiClient {
    fn name(&self) -> &str {
        "openai"
    }

    async fn chat(
        &self,
        messages: &[ChatMessage],
        system: &str,
        tools: &[ToolDefinition],
    ) -> Result<AiResponse, String> {
        let mut api_messages = Vec::new();

        if !system.is_empty() {
            api_messages.push(json!({"role": "system", "content": system}));
        }

        for msg in messages {
            match msg.role {
                MessageRole::User => {
                    api_messages.push(json!({"role": "user", "content": msg.content}));
                }
                MessageRole::Assistant => {
                    let mut obj = json!({"role": "assistant", "content": msg.content});
                    if let Some(tool_calls) = &msg.tool_calls {
                        let tcs: Vec<Value> = tool_calls
                            .iter()
                            .map(|tc| {
                                json!({
                                    "id": tc.id,
                                    "type": "function",
                                    "function": {
                                        "name": tc.name,
                                        "arguments": tc.arguments.to_string(),
                                    }
                                })
                            })
                            .collect();
                        obj["tool_calls"] = json!(tcs);
                    }
                    api_messages.push(obj);
                }
                MessageRole::Tool => {
                    api_messages.push(json!({
                        "role": "tool",
                        "tool_call_id": msg.tool_call_id,
                        "content": msg.content,
                    }));
                }
                MessageRole::System => {
                    api_messages.push(json!({"role": "system", "content": msg.content}));
                }
            }
        }

        let api_tools: Vec<Value> = tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.input_schema,
                    }
                })
            })
            .collect();

        let mut body = json!({
            "model": self.model,
            "messages": api_messages,
        });

        if !api_tools.is_empty() {
            body["tools"] = json!(api_tools);
        }

        let max_retries = 3u32;
        let base_delay_ms = 2000u64;
        let mut last_err = String::new();

        for attempt in 0..=max_retries {
            let resp = self
                .client
                .post("https://api.openai.com/v1/chat/completions")
                .header("Authorization", format!("Bearer {}", self.api_key))
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await;

            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("Request failed: {e}");
                    if attempt < max_retries {
                        let delay = base_delay_ms * 2u64.pow(attempt);
                        log::warn!("OpenAI API request error (attempt {}): {last_err}, retrying in {delay}ms", attempt + 1);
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
                return parse_openai_response(&resp_body);
            }

            let err_msg = resp_body["error"]["message"]
                .as_str()
                .unwrap_or("Unknown error");
            last_err = format!("API error ({status}): {err_msg}");

            let retryable = matches!(status_code, 429 | 502 | 503 | 504);
            if retryable && attempt < max_retries {
                let delay = base_delay_ms * 2u64.pow(attempt);
                log::warn!("OpenAI API error (attempt {}): {last_err}, retrying in {delay}ms", attempt + 1);
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                continue;
            }

            return Err(last_err);
        }

        Err(last_err)
    }
}

fn parse_openai_response(body: &Value) -> Result<AiResponse, String> {
    let choice = body["choices"]
        .get(0)
        .ok_or("No choices in response")?;

    let message = &choice["message"];
    let content = message["content"].as_str().unwrap_or("").to_string();
    let finish_reason = choice["finish_reason"].as_str().unwrap_or("stop");

    let stop_reason = match finish_reason {
        "tool_calls" => StopReason::ToolUse,
        "length" => StopReason::MaxTokens,
        _ => StopReason::EndTurn,
    };

    let mut tool_calls = Vec::new();
    if let Some(tcs) = message["tool_calls"].as_array() {
        for tc in tcs {
            let args_str = tc["function"]["arguments"].as_str().unwrap_or("{}");
            let arguments: Value =
                serde_json::from_str(args_str).unwrap_or(json!({}));
            tool_calls.push(ToolCall {
                id: tc["id"].as_str().unwrap_or("").to_string(),
                name: tc["function"]["name"].as_str().unwrap_or("").to_string(),
                arguments,
            });
        }
    }

    Ok(AiResponse {
        content,
        tool_calls,
        stop_reason,
    })
}
