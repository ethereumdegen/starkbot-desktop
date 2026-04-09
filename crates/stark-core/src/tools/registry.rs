use std::collections::HashMap;
use std::sync::Arc;

use super::builtin;
use super::types::{Tool, ToolDefinition};

use crate::data::database::MemoryStore;
use crate::data::store::DataStore;
use crate::memory::embeddings::EmbeddingGenerator;
use crate::memory::hybrid_search::HybridSearchEngine;

pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let mut registry = Self {
            tools: HashMap::new(),
        };
        registry.register(Arc::new(builtin::web_fetch::WebFetchTool));
        registry.register(Arc::new(builtin::read_file::ReadFileTool));
        registry.register(Arc::new(builtin::bash::BashTool));
        registry
    }

    /// Create a registry with memory tools and data-store-backed tools pre-registered
    pub fn with_memory(
        store: Arc<MemoryStore>,
        embedding_gen: Arc<dyn EmbeddingGenerator>,
        search_engine: Arc<HybridSearchEngine>,
    ) -> Self {
        let mut registry = Self::new();

        // Register fal.ai image tools (use DataStore for API key lookup)
        let data_store = DataStore::new();
        registry.register(Arc::new(
            builtin::generate_image::GenerateImageTool::new(data_store.clone()),
        ));
        registry.register(Arc::new(
            builtin::generate_image::EvolveLogoTool::new(data_store.clone()),
        ));

        // Avatar clip tool (OpenAI TTS + fal.ai Aurora)
        registry.register(Arc::new(
            builtin::avatar_clip::AvatarClipTool::new(data_store),
        ));

        // Unified memory CLI tool (replaces individual memory_search/read/graph/associate/merge)
        registry.register(Arc::new(
            builtin::memory::MemoryTool::new(
                store,
                embedding_gen,
                search_engine,
            ),
        ));

        registry
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn definitions(&self) -> Vec<ToolDefinition> {
        self.tools.values().map(|t| t.definition()).collect()
    }

    /// Returns a new registry containing only the named tools
    pub fn filtered(&self, allowed: &[String]) -> ToolRegistry {
        let tools = self
            .tools
            .iter()
            .filter(|(name, _)| allowed.iter().any(|a| a == *name))
            .map(|(name, tool)| (name.clone(), tool.clone()))
            .collect();
        ToolRegistry { tools }
    }

    pub fn list(&self) -> Vec<(&str, &str)> {
        self.tools
            .values()
            .map(|t| (t.name(), t.description()))
            .collect()
    }
}
