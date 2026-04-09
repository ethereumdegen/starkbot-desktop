use async_trait::async_trait;
use serde_json::{json, Value};

use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct WebFetchTool;

#[async_trait]
impl Tool for WebFetchTool {
    fn name(&self) -> &str {
        "web_fetch"
    }

    fn description(&self) -> &str {
        "Fetch the contents of a URL and return the response body as text"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "The URL to fetch"
                    }
                },
                "required": ["url"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let url = match params.get("url").and_then(|v| v.as_str()) {
            Some(u) => u,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: url".to_string(),
                }
            }
        };

        match reqwest::get(url).await {
            Ok(resp) => match resp.text().await {
                Ok(body) => {
                    let truncated = if body.len() > 50_000 {
                        format!("{}...\n[truncated at 50000 chars]", &body[..50_000])
                    } else {
                        body
                    };
                    ToolResult {
                        success: true,
                        output: truncated,
                    }
                }
                Err(e) => ToolResult {
                    success: false,
                    output: format!("Failed to read response body: {e}"),
                },
            },
            Err(e) => ToolResult {
                success: false,
                output: format!("Request failed: {e}"),
            },
        }
    }
}
