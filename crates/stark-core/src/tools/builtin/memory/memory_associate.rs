use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::data::database::MemoryStore;
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct MemoryAssociateTool {
    store: Arc<MemoryStore>,
}

impl MemoryAssociateTool {
    pub fn new(store: Arc<MemoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for MemoryAssociateTool {
    fn name(&self) -> &str { "memory_associate" }

    fn description(&self) -> &str {
        "Create, list, or delete associations (edges) in the memory knowledge graph."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create", "list", "delete"] },
                    "source_id": { "type": "integer" },
                    "target_id": { "type": "integer" },
                    "association_type": { "type": "string", "enum": ["related", "caused_by", "contradicts", "supersedes", "part_of", "references", "temporal", "agent_subtype"] },
                    "strength": { "type": "number" },
                    "memory_id": { "type": "integer" },
                    "association_id": { "type": "integer" }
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
            "create" => {
                let source_id = match params.get("source_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: source_id".into() },
                };
                let target_id = match params.get("target_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: target_id".into() },
                };
                let at = params.get("association_type").and_then(|v| v.as_str()).unwrap_or("related");
                let strength = params.get("strength").and_then(|v| v.as_f64()).unwrap_or(0.5);
                match self.store.create_association(source_id, target_id, at, strength, None) {
                    Ok(id) => ToolResult { success: true, output: json!({"id": id, "message": "Association created"}).to_string() },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "list" => {
                let mem_id = match params.get("memory_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: memory_id".into() },
                };
                match self.store.get_associations(mem_id) {
                    Ok(assocs) => {
                        let out: Vec<Value> = assocs.iter().map(|a| json!({
                            "id": a.id, "source_memory_id": a.source_memory_id,
                            "target_memory_id": a.target_memory_id, "association_type": a.association_type,
                            "strength": a.strength, "created_at": a.created_at
                        })).collect();
                        ToolResult { success: true, output: serde_json::to_string_pretty(&out).unwrap_or_default() }
                    }
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "delete" => {
                let aid = match params.get("association_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: association_id".into() },
                };
                match self.store.delete_association(aid) {
                    Ok(()) => ToolResult { success: true, output: json!({"message": "Association deleted"}).to_string() },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            _ => ToolResult { success: false, output: format!("Unknown action: {action}") },
        }
    }
}
