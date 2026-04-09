use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::data::database::MemoryStore;
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct MemoryGraphTool {
    store: Arc<MemoryStore>,
}

impl MemoryGraphTool {
    pub fn new(store: Arc<MemoryStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for MemoryGraphTool {
    fn name(&self) -> &str { "memory_graph" }

    fn description(&self) -> &str {
        "Traverse the memory knowledge graph: neighbors, stats, expand, shortest_path."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["neighbors", "stats", "expand", "shortest_path"] },
                    "memory_id": { "type": "integer" },
                    "source_id": { "type": "integer" },
                    "target_id": { "type": "integer" },
                    "max_depth": { "type": "integer" },
                    "max_nodes": { "type": "integer" }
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
            "neighbors" => {
                let mem_id = match params.get("memory_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: memory_id".into() },
                };
                match self.store.get_associations(mem_id) {
                    Ok(assocs) => {
                        let out: Vec<Value> = assocs.iter().map(|a| {
                            let neighbor = if a.source_memory_id == mem_id { a.target_memory_id } else { a.source_memory_id };
                            json!({ "association_id": a.id, "neighbor_id": neighbor, "type": a.association_type, "strength": a.strength,
                                "direction": if a.source_memory_id == mem_id { "outgoing" } else { "incoming" } })
                        }).collect();
                        ToolResult { success: true, output: serde_json::to_string_pretty(&out).unwrap_or_default() }
                    }
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "stats" => {
                match self.store.get_memory_graph_stats() {
                    Ok(stats) => ToolResult { success: true, output: serde_json::to_string_pretty(&stats).unwrap_or_default() },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "expand" => {
                let mem_id = match params.get("memory_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: memory_id".into() },
                };
                let max_depth = params.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize;
                let max_nodes = params.get("max_nodes").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
                match self.store.graph_expand_from_seeds(&[mem_id], max_depth, max_nodes) {
                    Ok((memories, assocs)) => {
                        let nodes: Vec<Value> = memories.iter().map(|m| {
                            let preview = if m.content.len() > 150 { format!("{}...", &m.content[..150]) } else { m.content.clone() };
                            json!({ "id": m.meta.id, "memory_type": m.meta.memory_type, "preview": preview, "importance": m.meta.importance })
                        }).collect();
                        let edges: Vec<Value> = assocs.iter().map(|a| json!({ "source": a.source_memory_id, "target": a.target_memory_id, "type": a.association_type, "strength": a.strength })).collect();
                        ToolResult { success: true, output: json!({"nodes": nodes, "edges": edges}).to_string() }
                    }
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            "shortest_path" => {
                let source = match params.get("source_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: source_id".into() },
                };
                let target = match params.get("target_id").and_then(|v| v.as_i64()) {
                    Some(id) => id,
                    None => return ToolResult { success: false, output: "Missing: target_id".into() },
                };
                match find_shortest_path(&self.store, source, target) {
                    Ok(Some(path)) => ToolResult { success: true, output: json!({"path": path, "length": path.len() - 1}).to_string() },
                    Ok(None) => ToolResult { success: true, output: json!({"path": null, "message": "No path found"}).to_string() },
                    Err(e) => ToolResult { success: false, output: format!("Error: {e}") },
                }
            }
            _ => ToolResult { success: false, output: format!("Unknown action: {action}") },
        }
    }
}

fn find_shortest_path(store: &MemoryStore, source: i64, target: i64) -> Result<Option<Vec<i64>>, String> {
    use std::collections::{HashMap, VecDeque};

    let all_assocs = store.get_all_associations()?;
    let mut adj: HashMap<i64, Vec<i64>> = HashMap::new();
    for a in &all_assocs {
        adj.entry(a.source_memory_id).or_default().push(a.target_memory_id);
        adj.entry(a.target_memory_id).or_default().push(a.source_memory_id);
    }

    let mut visited: HashMap<i64, i64> = HashMap::new();
    let mut queue: VecDeque<i64> = VecDeque::new();
    visited.insert(source, -1);
    queue.push_back(source);

    while let Some(current) = queue.pop_front() {
        if current == target {
            let mut path = vec![current];
            let mut node = current;
            while let Some(&parent) = visited.get(&node) {
                if parent == -1 { break; }
                path.push(parent);
                node = parent;
            }
            path.reverse();
            return Ok(Some(path));
        }
        if let Some(neighbors) = adj.get(&current) {
            for &n in neighbors {
                if !visited.contains_key(&n) {
                    visited.insert(n, current);
                    queue.push_back(n);
                }
            }
        }
    }
    Ok(None)
}
