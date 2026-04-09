use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::data::database::MemoryStore;
use crate::memory::embeddings::EmbeddingGenerator;
use crate::memory::hybrid_search::{HybridSearchEngine, SearchMode};
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

pub struct MemorySearchTool {
    store: Arc<MemoryStore>,
    embedding_gen: Arc<dyn EmbeddingGenerator>,
    search_engine: Arc<HybridSearchEngine>,
}

impl MemorySearchTool {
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
impl Tool for MemorySearchTool {
    fn name(&self) -> &str {
        "memory_search"
    }

    fn description(&self) -> &str {
        "Search memories using hybrid search (FTS + vector similarity + graph signal with RRF fusion)."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query text" },
                    "limit": { "type": "integer", "description": "Max results (default: 10)" },
                    "mode": {
                        "type": "string",
                        "description": "Search mode: hybrid, fts, vector, graph",
                        "enum": ["hybrid", "fts", "vector", "graph"]
                    }
                },
                "required": ["query"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let query = match params.get("query").and_then(|v| v.as_str()) {
            Some(q) => q,
            None => return ToolResult { success: false, output: "Missing: query".into() },
        };
        let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let mode = params
            .get("mode")
            .and_then(|v| v.as_str())
            .map(SearchMode::from_str)
            .unwrap_or(SearchMode::Hybrid);

        match self.search_engine.search(&self.store, self.embedding_gen.as_ref(), query, limit, mode).await {
            Ok(results) => {
                let output: Vec<Value> = results.iter().map(|r| json!({
                    "id": r.memory.meta.id,
                    "content": r.memory.content,
                    "memory_type": r.memory.meta.memory_type,
                    "category": r.memory.meta.category,
                    "importance": r.memory.meta.importance,
                    "score": r.score,
                    "created_at": r.memory.meta.created_at,
                })).collect();
                ToolResult { success: true, output: serde_json::to_string_pretty(&output).unwrap_or_default() }
            }
            Err(e) => ToolResult { success: false, output: format!("Search failed: {e}") },
        }
    }
}
