use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::data::database::MemoryStore;
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct MemoryMergeTool {
    store: Arc<MemoryStore>,
}

impl MemoryMergeTool {
    pub fn new(store: Arc<MemoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for MemoryMergeTool {
    fn name(&self) -> &str { "memory_merge" }

    fn description(&self) -> &str {
        "Merge multiple memories into one, transferring associations and marking originals as superseded."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "source_ids": { "type": "array", "items": { "type": "integer" } },
                    "merged_content": { "type": "string" },
                    "memory_type": { "type": "string", "enum": ["daily_log", "long_term", "session_summary", "compaction"] },
                    "category": { "type": "string" },
                    "importance": { "type": "number" }
                },
                "required": ["source_ids", "merged_content"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let source_ids: Vec<i64> = match params.get("source_ids").and_then(|v| v.as_array()) {
            Some(arr) => arr.iter().filter_map(|v| v.as_i64()).collect(),
            None => return ToolResult { success: false, output: "Missing: source_ids".into() },
        };
        let merged_content = match params.get("merged_content").and_then(|v| v.as_str()) {
            Some(c) => c,
            None => return ToolResult { success: false, output: "Missing: merged_content".into() },
        };
        if source_ids.len() < 2 {
            return ToolResult { success: false, output: "Need at least 2 source memories".into() };
        }

        let mut max_importance = 0.5f64;
        let mut all_tags: Vec<String> = Vec::new();
        let mut source_category: Option<String> = None;

        for &id in &source_ids {
            match self.store.get_memory(id) {
                Ok(Some(mem)) => {
                    if mem.meta.importance > max_importance { max_importance = mem.meta.importance; }
                    all_tags.extend(mem.meta.tags);
                    if source_category.is_none() { source_category = mem.meta.category; }
                }
                Ok(None) => return ToolResult { success: false, output: format!("Memory {id} not found") },
                Err(e) => return ToolResult { success: false, output: format!("Error: {e}") },
            }
        }
        all_tags.sort();
        all_tags.dedup();

        let mt = params.get("memory_type").and_then(|v| v.as_str()).unwrap_or("compaction");
        let cat = params.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()).or(source_category);
        let imp = params.get("importance").and_then(|v| v.as_f64()).unwrap_or(max_importance);
        let tags_str = if all_tags.is_empty() { None } else { Some(all_tags.join(", ")) };

        let new_id = match self.store.create_memory(mt, merged_content, cat.as_deref(), tags_str.as_deref(), imp, None, None, None, None, None) {
            Ok(id) => id,
            Err(e) => return ToolResult { success: false, output: format!("Error: {e}") },
        };

        let mut transferred = 0;
        for &src_id in &source_ids {
            if let Ok(assocs) = self.store.get_associations(src_id) {
                for assoc in assocs {
                    let (ns, nt) = if assoc.source_memory_id == src_id {
                        (new_id, assoc.target_memory_id)
                    } else {
                        (assoc.source_memory_id, new_id)
                    };
                    if ns == nt || source_ids.contains(&nt) || source_ids.contains(&ns) { continue; }
                    if self.store.create_association(ns, nt, &assoc.association_type, assoc.strength, assoc.metadata.as_deref()).is_ok() {
                        transferred += 1;
                    }
                }
            }
            let _ = self.store.update_memory(src_id, None, None, None, None, Some(new_id));
        }

        ToolResult {
            success: true,
            output: json!({
                "merged_memory_id": new_id, "source_ids": source_ids,
                "associations_transferred": transferred,
                "message": format!("Merged {} memories into memory {}", source_ids.len(), new_id)
            }).to_string(),
        }
    }
}
