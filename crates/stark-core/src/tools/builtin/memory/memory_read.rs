use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::data::database::MemoryStore;
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct MemoryReadTool {
    store: Arc<MemoryStore>,
}

impl MemoryReadTool {
    pub fn new(store: Arc<MemoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for MemoryReadTool {
    fn name(&self) -> &str { "memory_read" }

    fn description(&self) -> &str {
        "Read memories by ID, list by type/category, or create/delete memories."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["get", "list", "create", "delete"] },
                    "id": { "type": "integer" },
                    "memory_type": { "type": "string", "enum": ["daily_log", "long_term", "session_summary", "compaction"] },
                    "category": { "type": "string" },
                    "content": { "type": "string" },
                    "tags": { "type": "string" },
                    "importance": { "type": "number" },
                    "limit": { "type": "integer" },
                    "offset": { "type": "integer" }
                },
                "required": ["action"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let action = match params.get("action").and_then(|v| v.as_str()) {
            Some(a) => a,
            None => return ToolResult { success: false, output: "Missing: action".into() },
        };

        match action {
            "get" => {
                let id = match params.get("id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: id".into() },
                };
                match self.store.get_memory(id) {
                    Ok(Some(mem)) => ToolResult { success: true, output: serde_json::to_string_pretty(&mem).unwrap_or_default() },
                    Ok(None) => ToolResult { success: false, output: format!("Memory {id} not found") },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "list" => {
                let mt = params.get("memory_type").and_then(|v| v.as_str());
                let cat = params.get("category").and_then(|v| v.as_str());
                let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                let offset = params.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                match self.store.list_memories(mt, cat, limit, offset) {
                    Ok(mems) => {
                        let out: Vec<Value> = mems.iter().map(|m| {
                            let preview = if m.content.len() > 200 { format!("{}...", &m.content[..200]) } else { m.content.clone() };
                            json!({ "id": m.meta.id, "memory_type": m.meta.memory_type, "content": preview, "category": m.meta.category, "tags": m.meta.tags, "importance": m.meta.importance, "created_at": m.meta.created_at })
                        }).collect();
                        ToolResult { success: true, output: serde_json::to_string_pretty(&out).unwrap_or_default() }
                    }
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "create" => {
                let content = match params.get("content").and_then(|v| v.as_str()) {
                    Some(c) => c,
                    None => return ToolResult { success: false, output: "Missing: content".into() },
                };
                let mt = params.get("memory_type").and_then(|v| v.as_str()).unwrap_or("long_term");
                let cat = params.get("category").and_then(|v| v.as_str());
                let tags = params.get("tags").and_then(|v| v.as_str());
                let imp = params.get("importance").and_then(|v| v.as_f64()).unwrap_or(0.5);
                match self.store.create_memory(mt, content, cat, tags, imp, None, None, None, None, None) {
                    Ok(id) => ToolResult { success: true, output: json!({"id": id, "message": "Memory created"}).to_string() },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "delete" => {
                let id = match params.get("id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: id".into() },
                };
                match self.store.delete_memory(id) {
                    Ok(()) => ToolResult { success: true, output: json!({"message": format!("Memory {id} deleted")}).to_string() },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            _ => ToolResult { success: false, output: format!("Unknown action: {action}") },
        }
    }
}
