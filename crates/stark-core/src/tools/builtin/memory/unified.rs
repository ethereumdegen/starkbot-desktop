use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use crate::data::database::MemoryStore;
use crate::memory::embeddings::EmbeddingGenerator;
use crate::memory::hybrid_search::{HybridSearchEngine, SearchMode};
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

/// Unified memory tool that operates like a CLI with subcommands.
///
/// Subcommands:
///   search <query> [--limit N] [--mode hybrid|fts|vector|graph]
///   get <id>
///   list [--type T] [--category C] [--limit N] [--offset N]
///   create <content> [--type T] [--category C] [--tags T] [--importance N]
///   delete <id>
///   neighbors <memory_id>
///   stats
///   expand <memory_id> [--depth N] [--max-nodes N]
///   path <source_id> <target_id>
///   link <source_id> <target_id> [--type T] [--strength N]
///   unlink <association_id>
///   links <memory_id>
///   merge <id1,id2,...> <merged_content> [--type T] [--category C]
pub struct MemoryTool {
    store: Arc<MemoryStore>,
    embedding_gen: Arc<dyn EmbeddingGenerator>,
    search_engine: Arc<HybridSearchEngine>,
}

impl MemoryTool {
    pub fn new(
        store: Arc<MemoryStore>,
        embedding_gen: Arc<dyn EmbeddingGenerator>,
        search_engine: Arc<HybridSearchEngine>,
    ) -> Self {
        Self {
            store,
            embedding_gen,
            search_engine,
        }
    }
}

#[async_trait]
impl Tool for MemoryTool {
    fn name(&self) -> &str {
        "memory"
    }

    fn description(&self) -> &str {
        "Unified memory CLI. Subcommands: search, get, list, create, delete, neighbors, stats, expand, path, link, unlink, links, merge."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "Subcommand: search, get, list, create, delete, neighbors, stats, expand, path, link, unlink, links, merge"
                    },
                    "query": { "type": "string", "description": "Search query (for search)" },
                    "id": { "type": "integer", "description": "Memory ID (for get, delete)" },
                    "memory_id": { "type": "integer", "description": "Memory ID (for neighbors, expand, links)" },
                    "content": { "type": "string", "description": "Content text (for create, merge)" },
                    "memory_type": { "type": "string", "enum": ["daily_log", "long_term", "session_summary", "compaction"] },
                    "category": { "type": "string" },
                    "tags": { "type": "string" },
                    "importance": { "type": "number" },
                    "limit": { "type": "integer" },
                    "offset": { "type": "integer" },
                    "mode": { "type": "string", "enum": ["hybrid", "fts", "vector", "graph"] },
                    "source_id": { "type": "integer", "description": "Source memory ID (for link, path)" },
                    "target_id": { "type": "integer", "description": "Target memory ID (for link, path)" },
                    "association_type": { "type": "string", "enum": ["related", "caused_by", "contradicts", "supersedes", "part_of", "references", "temporal", "agent_subtype"] },
                    "strength": { "type": "number" },
                    "association_id": { "type": "integer", "description": "Association ID (for unlink)" },
                    "source_ids": { "type": "array", "items": { "type": "integer" }, "description": "IDs to merge (for merge)" },
                    "max_depth": { "type": "integer" },
                    "max_nodes": { "type": "integer" }
                },
                "required": ["command"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let cmd = match params.get("command").and_then(|v| v.as_str()) {
            Some(c) => c,
            None => return fail("Missing: command"),
        };

        match cmd {
            "search" => self.cmd_search(&params).await,
            "get" => self.cmd_get(&params),
            "list" => self.cmd_list(&params),
            "create" => self.cmd_create(&params),
            "delete" => self.cmd_delete(&params),
            "neighbors" => self.cmd_neighbors(&params),
            "stats" => self.cmd_stats(),
            "expand" => self.cmd_expand(&params),
            "path" => self.cmd_path(&params),
            "link" => self.cmd_link(&params),
            "unlink" => self.cmd_unlink(&params),
            "links" => self.cmd_links(&params),
            "merge" => self.cmd_merge(&params),
            _ => fail(&format!(
                "Unknown command: {cmd}. Available: search, get, list, create, delete, neighbors, stats, expand, path, link, unlink, links, merge"
            )),
        }
    }
}

impl MemoryTool {
    async fn cmd_search(&self, p: &Value) -> ToolResult {
        let query = match p.get("query").and_then(|v| v.as_str()) {
            Some(q) => q,
            None => return fail("search requires: query"),
        };
        let limit = p.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let mode = p
            .get("mode")
            .and_then(|v| v.as_str())
            .map(SearchMode::from_str)
            .unwrap_or(SearchMode::Hybrid);

        match self
            .search_engine
            .search(&self.store, self.embedding_gen.as_ref(), query, limit, mode)
            .await
        {
            Ok(results) => {
                let output: Vec<Value> = results
                    .iter()
                    .map(|r| {
                        json!({
                            "id": r.memory.meta.id,
                            "content": r.memory.content,
                            "memory_type": r.memory.meta.memory_type,
                            "category": r.memory.meta.category,
                            "importance": r.memory.meta.importance,
                            "score": r.score,
                            "created_at": r.memory.meta.created_at,
                        })
                    })
                    .collect();
                ok_json(&output)
            }
            Err(e) => fail(&format!("Search failed: {e}")),
        }
    }

    fn cmd_get(&self, p: &Value) -> ToolResult {
        let id = match p.get("id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("get requires: id"),
        };
        match self.store.get_memory(id) {
            Ok(Some(mem)) => ToolResult {
                success: true,
                output: serde_json::to_string_pretty(&mem).unwrap_or_default(),
            },
            Ok(None) => fail(&format!("Memory {id} not found")),
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_list(&self, p: &Value) -> ToolResult {
        let mt = p.get("memory_type").and_then(|v| v.as_str());
        let cat = p.get("category").and_then(|v| v.as_str());
        let limit = p.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
        let offset = p.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        match self.store.list_memories(mt, cat, limit, offset) {
            Ok(mems) => {
                let out: Vec<Value> = mems
                    .iter()
                    .map(|m| {
                        let preview = if m.content.len() > 200 {
                            format!("{}...", &m.content[..200])
                        } else {
                            m.content.clone()
                        };
                        json!({
                            "id": m.meta.id,
                            "memory_type": m.meta.memory_type,
                            "content": preview,
                            "category": m.meta.category,
                            "tags": m.meta.tags,
                            "importance": m.meta.importance,
                            "created_at": m.meta.created_at,
                        })
                    })
                    .collect();
                ok_json(&out)
            }
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_create(&self, p: &Value) -> ToolResult {
        let content = match p.get("content").and_then(|v| v.as_str()) {
            Some(c) => c,
            None => return fail("create requires: content"),
        };
        let mt = p
            .get("memory_type")
            .and_then(|v| v.as_str())
            .unwrap_or("long_term");
        let cat = p.get("category").and_then(|v| v.as_str());
        let tags = p.get("tags").and_then(|v| v.as_str());
        let imp = p.get("importance").and_then(|v| v.as_f64()).unwrap_or(0.5);
        match self
            .store
            .create_memory(mt, content, cat, tags, imp, None, None, None, None, None)
        {
            Ok(id) => ToolResult {
                success: true,
                output: json!({"id": id, "message": "Memory created"}).to_string(),
            },
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_delete(&self, p: &Value) -> ToolResult {
        let id = match p.get("id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("delete requires: id"),
        };
        match self.store.delete_memory(id) {
            Ok(()) => ToolResult {
                success: true,
                output: json!({"message": format!("Memory {id} deleted")}).to_string(),
            },
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_neighbors(&self, p: &Value) -> ToolResult {
        let mem_id = match p.get("memory_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("neighbors requires: memory_id"),
        };
        match self.store.get_associations(mem_id) {
            Ok(assocs) => {
                let out: Vec<Value> = assocs
                    .iter()
                    .map(|a| {
                        let neighbor = if a.source_memory_id == mem_id {
                            a.target_memory_id
                        } else {
                            a.source_memory_id
                        };
                        json!({
                            "association_id": a.id,
                            "neighbor_id": neighbor,
                            "type": a.association_type,
                            "strength": a.strength,
                            "direction": if a.source_memory_id == mem_id { "outgoing" } else { "incoming" },
                        })
                    })
                    .collect();
                ok_json(&out)
            }
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_stats(&self) -> ToolResult {
        match self.store.get_memory_graph_stats() {
            Ok(stats) => ToolResult {
                success: true,
                output: serde_json::to_string_pretty(&stats).unwrap_or_default(),
            },
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_expand(&self, p: &Value) -> ToolResult {
        let mem_id = match p.get("memory_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("expand requires: memory_id"),
        };
        let max_depth = p.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize;
        let max_nodes = p.get("max_nodes").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        match self
            .store
            .graph_expand_from_seeds(&[mem_id], max_depth, max_nodes)
        {
            Ok((memories, assocs)) => {
                let nodes: Vec<Value> = memories
                    .iter()
                    .map(|m| {
                        let preview = if m.content.len() > 150 {
                            format!("{}...", &m.content[..150])
                        } else {
                            m.content.clone()
                        };
                        json!({
                            "id": m.meta.id,
                            "memory_type": m.meta.memory_type,
                            "preview": preview,
                            "importance": m.meta.importance,
                        })
                    })
                    .collect();
                let edges: Vec<Value> = assocs
                    .iter()
                    .map(|a| {
                        json!({
                            "source": a.source_memory_id,
                            "target": a.target_memory_id,
                            "type": a.association_type,
                            "strength": a.strength,
                        })
                    })
                    .collect();
                ToolResult {
                    success: true,
                    output: json!({"nodes": nodes, "edges": edges}).to_string(),
                }
            }
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_path(&self, p: &Value) -> ToolResult {
        let source = match p.get("source_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("path requires: source_id"),
        };
        let target = match p.get("target_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("path requires: target_id"),
        };
        match find_shortest_path(&self.store, source, target) {
            Ok(Some(path)) => ToolResult {
                success: true,
                output: json!({"path": path, "length": path.len() - 1}).to_string(),
            },
            Ok(None) => ToolResult {
                success: true,
                output: json!({"path": null, "message": "No path found"}).to_string(),
            },
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_link(&self, p: &Value) -> ToolResult {
        let source_id = match p.get("source_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("link requires: source_id"),
        };
        let target_id = match p.get("target_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("link requires: target_id"),
        };
        let at = p
            .get("association_type")
            .and_then(|v| v.as_str())
            .unwrap_or("related");
        let strength = p.get("strength").and_then(|v| v.as_f64()).unwrap_or(0.5);
        match self
            .store
            .create_association(source_id, target_id, at, strength, None)
        {
            Ok(id) => ToolResult {
                success: true,
                output: json!({"id": id, "message": "Association created"}).to_string(),
            },
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_unlink(&self, p: &Value) -> ToolResult {
        let aid = match p.get("association_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("unlink requires: association_id"),
        };
        match self.store.delete_association(aid) {
            Ok(()) => ToolResult {
                success: true,
                output: json!({"message": "Association deleted"}).to_string(),
            },
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_links(&self, p: &Value) -> ToolResult {
        let mem_id = match p.get("memory_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => return fail("links requires: memory_id"),
        };
        match self.store.get_associations(mem_id) {
            Ok(assocs) => {
                let out: Vec<Value> = assocs
                    .iter()
                    .map(|a| {
                        json!({
                            "id": a.id,
                            "source_memory_id": a.source_memory_id,
                            "target_memory_id": a.target_memory_id,
                            "association_type": a.association_type,
                            "strength": a.strength,
                            "created_at": a.created_at,
                        })
                    })
                    .collect();
                ok_json(&out)
            }
            Err(e) => fail(&format!("Error: {e}")),
        }
    }

    fn cmd_merge(&self, p: &Value) -> ToolResult {
        let source_ids: Vec<i64> = match p.get("source_ids").and_then(|v| v.as_array()) {
            Some(arr) => arr.iter().filter_map(|v| v.as_i64()).collect(),
            None => return fail("merge requires: source_ids"),
        };
        let merged_content = match p.get("content").and_then(|v| v.as_str()) {
            Some(c) => c,
            None => return fail("merge requires: content"),
        };
        if source_ids.len() < 2 {
            return fail("Need at least 2 source memories");
        }

        let mut max_importance = 0.5f64;
        let mut all_tags: Vec<String> = Vec::new();
        let mut source_category: Option<String> = None;

        for &id in &source_ids {
            match self.store.get_memory(id) {
                Ok(Some(mem)) => {
                    if mem.meta.importance > max_importance {
                        max_importance = mem.meta.importance;
                    }
                    all_tags.extend(mem.meta.tags);
                    if source_category.is_none() {
                        source_category = mem.meta.category;
                    }
                }
                Ok(None) => return fail(&format!("Memory {id} not found")),
                Err(e) => return fail(&format!("Error: {e}")),
            }
        }
        all_tags.sort();
        all_tags.dedup();

        let mt = p
            .get("memory_type")
            .and_then(|v| v.as_str())
            .unwrap_or("compaction");
        let cat = p
            .get("category")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or(source_category);
        let imp = p
            .get("importance")
            .and_then(|v| v.as_f64())
            .unwrap_or(max_importance);
        let tags_str = if all_tags.is_empty() {
            None
        } else {
            Some(all_tags.join(", "))
        };

        let new_id = match self.store.create_memory(
            mt,
            merged_content,
            cat.as_deref(),
            tags_str.as_deref(),
            imp,
            None,
            None,
            None,
            None,
            None,
        ) {
            Ok(id) => id,
            Err(e) => return fail(&format!("Error: {e}")),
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
                    if ns == nt || source_ids.contains(&nt) || source_ids.contains(&ns) {
                        continue;
                    }
                    if self
                        .store
                        .create_association(
                            ns,
                            nt,
                            &assoc.association_type,
                            assoc.strength,
                            assoc.metadata.as_deref(),
                        )
                        .is_ok()
                    {
                        transferred += 1;
                    }
                }
            }
            let _ = self
                .store
                .update_memory(src_id, None, None, None, None, Some(new_id));
        }

        ToolResult {
            success: true,
            output: json!({
                "merged_memory_id": new_id,
                "source_ids": source_ids,
                "associations_transferred": transferred,
                "message": format!("Merged {} memories into memory {}", source_ids.len(), new_id),
            })
            .to_string(),
        }
    }
}

fn fail(msg: &str) -> ToolResult {
    ToolResult {
        success: false,
        output: msg.to_string(),
    }
}

fn ok_json(val: &[Value]) -> ToolResult {
    ToolResult {
        success: true,
        output: serde_json::to_string_pretty(val).unwrap_or_default(),
    }
}

fn find_shortest_path(
    store: &MemoryStore,
    source: i64,
    target: i64,
) -> Result<Option<Vec<i64>>, String> {
    let all_assocs = store.get_all_associations()?;
    let mut adj: HashMap<i64, Vec<i64>> = HashMap::new();
    for a in &all_assocs {
        adj.entry(a.source_memory_id)
            .or_default()
            .push(a.target_memory_id);
        adj.entry(a.target_memory_id)
            .or_default()
            .push(a.source_memory_id);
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
                if parent == -1 {
                    break;
                }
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
