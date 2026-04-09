use async_trait::async_trait;
use serde_json::{json, Value};

use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct ReadFileTool;

#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }

    fn description(&self) -> &str {
        "Read the contents of a file at the given path"
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "The file path to read"
                    }
                },
                "required": ["path"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let path = match params.get("path").and_then(|v| v.as_str()) {
            Some(p) => p,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: path".to_string(),
                }
            }
        };

        match tokio::fs::read_to_string(path).await {
            Ok(contents) => {
                let truncated = if contents.len() > 100_000 {
                    format!(
                        "{}...\n[truncated at 100000 chars]",
                        &contents[..100_000]
                    )
                } else {
                    contents
                };
                ToolResult {
                    success: true,
                    output: truncated,
                }
            }
            Err(e) => ToolResult {
                success: false,
                output: format!("Failed to read file: {e}"),
            },
        }
    }
}
