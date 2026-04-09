use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryType {
    DailyLog,
    LongTerm,
    SessionSummary,
    Compaction,
}

impl MemoryType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::DailyLog => "daily_log",
            Self::LongTerm => "long_term",
            Self::SessionSummary => "session_summary",
            Self::Compaction => "compaction",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AssociationType {
    Related,
    CausedBy,
    Contradicts,
    Supersedes,
    PartOf,
    References,
    Temporal,
    AgentSubtype,
}

impl AssociationType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Related => "related",
            Self::CausedBy => "caused_by",
            Self::Contradicts => "contradicts",
            Self::Supersedes => "supersedes",
            Self::PartOf => "part_of",
            Self::References => "references",
            Self::Temporal => "temporal",
            Self::AgentSubtype => "agent_subtype",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryMeta {
    pub id: i64,
    pub memory_type: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_importance")]
    pub importance: f64,
    #[serde(default)]
    pub entity_type: Option<String>,
    #[serde(default)]
    pub entity_name: Option<String>,
    #[serde(default)]
    pub source_type: Option<String>,
    #[serde(default)]
    pub superseded_by: Option<i64>,
    #[serde(default)]
    pub last_accessed: Option<String>,
    #[serde(default)]
    pub valid_from: Option<String>,
    #[serde(default)]
    pub valid_until: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_importance() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Memory {
    #[serde(flatten)]
    pub meta: MemoryMeta,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAssociation {
    pub id: i64,
    pub source_memory_id: i64,
    pub target_memory_id: i64,
    pub association_type: String,
    pub strength: f64,
    #[serde(default)]
    pub metadata: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AssociationsIndex {
    pub next_id: i64,
    pub associations: Vec<MemoryAssociation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryIndex {
    pub next_id: i64,
    pub entries: HashMap<i64, MemoryIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryIndexEntry {
    pub id: i64,
    pub memory_type: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub importance: f64,
    pub created_at: String,
    pub updated_at: String,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphStats {
    pub total_memories: i64,
    pub total_associations: i64,
    pub memories_with_embeddings: i64,
    pub memory_type_counts: Vec<(String, i64)>,
    pub association_type_counts: Vec<(String, i64)>,
}

pub struct MemoryStore {
    base_dir: PathBuf,
    memories_dir: PathBuf,
    embeddings_dir: PathBuf,
    #[allow(dead_code)]
    sessions_dir: PathBuf,
    index_path: PathBuf,
    associations_path: PathBuf,
}

impl MemoryStore {
    pub fn new() -> Result<Self, String> {
        let base_dir = Self::data_dir();
        let memories_dir = base_dir.join("memories");
        let embeddings_dir = base_dir.join("embeddings");
        let sessions_dir = base_dir.join("sessions");

        fs::create_dir_all(&memories_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&embeddings_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&sessions_dir).map_err(|e| e.to_string())?;

        let store = Self {
            index_path: base_dir.join("index.json"),
            associations_path: base_dir.join("associations.json"),
            base_dir,
            memories_dir,
            embeddings_dir,
            sessions_dir,
        };

        if !store.index_path.exists() {
            store.save_index(&MemoryIndex {
                next_id: 1,
                entries: HashMap::new(),
            })?;
        }
        if !store.associations_path.exists() {
            store.save_associations(&AssociationsIndex::default())?;
        }

        Ok(store)
    }

    fn data_dir() -> PathBuf {
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("stark-desktop");
        fs::create_dir_all(&data_dir).ok();
        data_dir
    }

    pub fn base_path(&self) -> &Path {
        &self.base_dir
    }

    fn load_index(&self) -> Result<MemoryIndex, String> {
        let data = fs::read_to_string(&self.index_path).map_err(|e| e.to_string())?;
        serde_json::from_str(&data).map_err(|e| e.to_string())
    }

    fn save_index(&self, index: &MemoryIndex) -> Result<(), String> {
        let data = serde_json::to_string_pretty(index).map_err(|e| e.to_string())?;
        fs::write(&self.index_path, data).map_err(|e| e.to_string())
    }

    fn load_associations(&self) -> Result<AssociationsIndex, String> {
        let data = fs::read_to_string(&self.associations_path).map_err(|e| e.to_string())?;
        serde_json::from_str(&data).map_err(|e| e.to_string())
    }

    fn save_associations(&self, assocs: &AssociationsIndex) -> Result<(), String> {
        let data = serde_json::to_string_pretty(assocs).map_err(|e| e.to_string())?;
        fs::write(&self.associations_path, data).map_err(|e| e.to_string())
    }

    fn memory_path(&self, id: i64) -> PathBuf {
        self.memories_dir.join(format!("{id}.md"))
    }

    fn embedding_path(&self, id: i64) -> PathBuf {
        self.embeddings_dir.join(format!("{id}.bin"))
    }

    fn write_memory_file(&self, memory: &Memory) -> Result<(), String> {
        let yaml = serde_yaml::to_string(&memory.meta).map_err(|e| e.to_string())?;
        let file_content = format!("---\n{}---\n\n{}", yaml, memory.content);
        fs::write(self.memory_path(memory.meta.id), file_content).map_err(|e| e.to_string())
    }

    fn read_memory_file(&self, id: i64) -> Result<Option<Memory>, String> {
        let path = self.memory_path(id);
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        parse_memory_file(&raw, id)
    }

    // --- Memory CRUD ---

    pub fn create_memory(
        &self,
        memory_type: &str,
        content: &str,
        category: Option<&str>,
        tags: Option<&str>,
        importance: f64,
        entity_type: Option<&str>,
        entity_name: Option<&str>,
        source_type: Option<&str>,
        valid_from: Option<&str>,
        valid_until: Option<&str>,
    ) -> Result<i64, String> {
        let mut index = self.load_index()?;
        let id = index.next_id;
        index.next_id += 1;

        let now = now_str();
        let tag_list: Vec<String> = tags
            .map(|t| {
                t.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let meta = MemoryMeta {
            id,
            memory_type: memory_type.to_string(),
            category: category.map(|s| s.to_string()),
            tags: tag_list.clone(),
            importance,
            entity_type: entity_type.map(|s| s.to_string()),
            entity_name: entity_name.map(|s| s.to_string()),
            source_type: source_type.map(|s| s.to_string()),
            superseded_by: None,
            last_accessed: None,
            valid_from: valid_from.map(|s| s.to_string()),
            valid_until: valid_until.map(|s| s.to_string()),
            created_at: now.clone(),
            updated_at: now.clone(),
        };

        let memory = Memory {
            meta,
            content: content.to_string(),
        };

        self.write_memory_file(&memory)?;

        let preview = if content.len() > 100 {
            format!("{}...", &content[..100])
        } else {
            content.to_string()
        };

        index.entries.insert(
            id,
            MemoryIndexEntry {
                id,
                memory_type: memory_type.to_string(),
                category: category.map(|s| s.to_string()),
                tags: tag_list,
                importance,
                created_at: now.clone(),
                updated_at: now,
                preview,
            },
        );

        self.save_index(&index)?;
        Ok(id)
    }

    pub fn get_memory(&self, id: i64) -> Result<Option<Memory>, String> {
        self.read_memory_file(id)
    }

    pub fn list_memories(
        &self,
        memory_type: Option<&str>,
        category: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Memory>, String> {
        let index = self.load_index()?;

        let mut entries: Vec<&MemoryIndexEntry> = index
            .entries
            .values()
            .filter(|e| {
                if let Some(mt) = memory_type {
                    if e.memory_type != mt {
                        return false;
                    }
                }
                if let Some(cat) = category {
                    if e.category.as_deref() != Some(cat) {
                        return false;
                    }
                }
                true
            })
            .collect();

        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));

        let mut memories = Vec::new();
        for entry in entries.into_iter().skip(offset).take(limit) {
            if let Ok(Some(mem)) = self.read_memory_file(entry.id) {
                memories.push(mem);
            }
        }
        Ok(memories)
    }

    pub fn update_memory(
        &self,
        id: i64,
        content: Option<&str>,
        category: Option<&str>,
        tags: Option<&str>,
        importance: Option<f64>,
        superseded_by: Option<i64>,
    ) -> Result<(), String> {
        let mut memory = self
            .read_memory_file(id)?
            .ok_or_else(|| format!("Memory {id} not found"))?;

        if let Some(c) = content {
            memory.content = c.to_string();
        }
        if let Some(cat) = category {
            memory.meta.category = Some(cat.to_string());
        }
        if let Some(t) = tags {
            memory.meta.tags = t
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        if let Some(imp) = importance {
            memory.meta.importance = imp;
        }
        if let Some(sb) = superseded_by {
            memory.meta.superseded_by = Some(sb);
        }
        memory.meta.updated_at = now_str();

        self.write_memory_file(&memory)?;

        let mut index = self.load_index()?;
        if let Some(entry) = index.entries.get_mut(&id) {
            if content.is_some() {
                entry.preview = if memory.content.len() > 100 {
                    format!("{}...", &memory.content[..100])
                } else {
                    memory.content.clone()
                };
            }
            if let Some(cat) = category {
                entry.category = Some(cat.to_string());
            }
            if let Some(t) = tags {
                entry.tags = t
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            if let Some(imp) = importance {
                entry.importance = imp;
            }
            entry.updated_at = memory.meta.updated_at.clone();
        }
        self.save_index(&index)?;
        Ok(())
    }

    pub fn delete_memory(&self, id: i64) -> Result<(), String> {
        let path = self.memory_path(id);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        let emb_path = self.embedding_path(id);
        if emb_path.exists() {
            fs::remove_file(&emb_path).ok();
        }
        let mut index = self.load_index()?;
        index.entries.remove(&id);
        self.save_index(&index)?;

        let mut assocs = self.load_associations()?;
        assocs
            .associations
            .retain(|a| a.source_memory_id != id && a.target_memory_id != id);
        self.save_associations(&assocs)?;
        Ok(())
    }

    // --- Association CRUD ---

    pub fn create_association(
        &self,
        source_memory_id: i64,
        target_memory_id: i64,
        association_type: &str,
        strength: f64,
        metadata: Option<&str>,
    ) -> Result<i64, String> {
        let mut assocs = self.load_associations()?;

        if assocs.associations.iter().any(|a| {
            a.source_memory_id == source_memory_id
                && a.target_memory_id == target_memory_id
                && a.association_type == association_type
        }) {
            return Ok(0);
        }

        let id = assocs.next_id;
        assocs.next_id += 1;

        assocs.associations.push(MemoryAssociation {
            id,
            source_memory_id,
            target_memory_id,
            association_type: association_type.to_string(),
            strength,
            metadata: metadata.map(|s| s.to_string()),
            created_at: now_str(),
        });

        self.save_associations(&assocs)?;
        Ok(id)
    }

    pub fn get_associations(&self, memory_id: i64) -> Result<Vec<MemoryAssociation>, String> {
        let assocs = self.load_associations()?;
        Ok(assocs
            .associations
            .into_iter()
            .filter(|a| a.source_memory_id == memory_id || a.target_memory_id == memory_id)
            .collect())
    }

    pub fn get_all_associations(&self) -> Result<Vec<MemoryAssociation>, String> {
        Ok(self.load_associations()?.associations)
    }

    pub fn delete_association(&self, id: i64) -> Result<(), String> {
        let mut assocs = self.load_associations()?;
        assocs.associations.retain(|a| a.id != id);
        self.save_associations(&assocs)
    }

    pub fn association_exists(
        &self,
        source_id: i64,
        target_id: i64,
        assoc_type: &str,
    ) -> Result<bool, String> {
        let assocs = self.load_associations()?;
        Ok(assocs.associations.iter().any(|a| {
            a.source_memory_id == source_id
                && a.target_memory_id == target_id
                && a.association_type == assoc_type
        }))
    }

    // --- Embedding I/O ---

    pub fn store_embedding(
        &self,
        memory_id: i64,
        embedding: &[f32],
        _model: &str,
    ) -> Result<(), String> {
        let blob = embedding_to_blob(embedding);
        fs::write(self.embedding_path(memory_id), blob).map_err(|e| e.to_string())
    }

    pub fn get_embedding(&self, memory_id: i64) -> Result<Option<Vec<f32>>, String> {
        let path = self.embedding_path(memory_id);
        if !path.exists() {
            return Ok(None);
        }
        let blob = fs::read(&path).map_err(|e| e.to_string())?;
        Ok(Some(blob_to_embedding(&blob)))
    }

    pub fn get_all_embeddings(&self) -> Result<Vec<(i64, Vec<f32>)>, String> {
        let index = self.load_index()?;
        let mut results = Vec::new();
        for &id in index.entries.keys() {
            if let Ok(Some(emb)) = self.get_embedding(id) {
                results.push((id, emb));
            }
        }
        Ok(results)
    }

    pub fn memories_without_embeddings(&self) -> Result<Vec<i64>, String> {
        let index = self.load_index()?;
        let mut ids = Vec::new();
        for &id in index.entries.keys() {
            if !self.embedding_path(id).exists() {
                ids.push(id);
            }
        }
        ids.sort();
        Ok(ids)
    }

    // --- Graph Operations ---

    pub fn get_memory_graph_stats(&self) -> Result<MemoryGraphStats, String> {
        let index = self.load_index()?;
        let assocs = self.load_associations()?;

        let total_memories = index.entries.len() as i64;
        let total_associations = assocs.associations.len() as i64;

        let mut emb_count = 0i64;
        for &id in index.entries.keys() {
            if self.embedding_path(id).exists() {
                emb_count += 1;
            }
        }

        let mut type_counts: HashMap<String, i64> = HashMap::new();
        for entry in index.entries.values() {
            *type_counts.entry(entry.memory_type.clone()).or_insert(0) += 1;
        }

        let mut assoc_type_counts: HashMap<String, i64> = HashMap::new();
        for a in &assocs.associations {
            *assoc_type_counts
                .entry(a.association_type.clone())
                .or_insert(0) += 1;
        }

        Ok(MemoryGraphStats {
            total_memories,
            total_associations,
            memories_with_embeddings: emb_count,
            memory_type_counts: type_counts.into_iter().collect(),
            association_type_counts: assoc_type_counts.into_iter().collect(),
        })
    }

    pub fn graph_expand_from_seeds(
        &self,
        seed_ids: &[i64],
        max_depth: usize,
        max_nodes: usize,
    ) -> Result<(Vec<Memory>, Vec<MemoryAssociation>), String> {
        use std::collections::{HashSet, VecDeque};

        let all_assocs = self.load_associations()?;
        let mut visited: HashSet<i64> = HashSet::new();
        let mut queue: VecDeque<(i64, usize)> = VecDeque::new();
        let mut result_memories: Vec<Memory> = Vec::new();
        let mut result_assocs: Vec<MemoryAssociation> = Vec::new();

        for &seed in seed_ids {
            if visited.len() >= max_nodes {
                break;
            }
            queue.push_back((seed, 0));
        }

        while let Some((mem_id, depth)) = queue.pop_front() {
            if visited.contains(&mem_id) || visited.len() >= max_nodes {
                continue;
            }
            visited.insert(mem_id);

            if let Some(mem) = self.read_memory_file(mem_id)? {
                result_memories.push(mem);
            }

            if depth < max_depth {
                for assoc in &all_assocs.associations {
                    let neighbor = if assoc.source_memory_id == mem_id {
                        Some(assoc.target_memory_id)
                    } else if assoc.target_memory_id == mem_id {
                        Some(assoc.source_memory_id)
                    } else {
                        None
                    };

                    if let Some(n) = neighbor {
                        result_assocs.push(assoc.clone());
                        if !visited.contains(&n) {
                            queue.push_back((n, depth + 1));
                        }
                    }
                }
            }
        }

        Ok((result_memories, result_assocs))
    }

    pub fn get_full_memory_graph(&self) -> Result<(Vec<Memory>, Vec<MemoryAssociation>), String> {
        let memories = self.list_memories(None, None, 10000, 0)?;
        let assocs = self.get_all_associations()?;
        Ok((memories, assocs))
    }

    pub fn get_association_counts(&self) -> Result<Vec<(i64, i64)>, String> {
        let assocs = self.load_associations()?;
        let mut counts: HashMap<i64, i64> = HashMap::new();
        for a in &assocs.associations {
            *counts.entry(a.source_memory_id).or_insert(0) += 1;
            *counts.entry(a.target_memory_id).or_insert(0) += 1;
        }
        let mut result: Vec<(i64, i64)> = counts.into_iter().collect();
        result.sort_by(|a, b| b.1.cmp(&a.1));
        Ok(result)
    }

    pub fn fts_search(&self, query: &str, limit: usize) -> Result<Vec<(i64, f64)>, String> {
        let index = self.load_index()?;
        let query_lower = query.to_lowercase();
        let query_terms: Vec<&str> = query_lower.split_whitespace().collect();

        let mut scored: Vec<(i64, f64)> = Vec::new();

        for (&id, entry) in &index.entries {
            let preview_lower = entry.preview.to_lowercase();
            let cat_lower = entry.category.as_deref().unwrap_or("").to_lowercase();
            let tags_lower = entry.tags.join(" ").to_lowercase();

            let mut match_count = 0;
            for term in &query_terms {
                if preview_lower.contains(term)
                    || cat_lower.contains(term)
                    || tags_lower.contains(term)
                {
                    match_count += 1;
                }
            }

            if match_count > 0 {
                if let Ok(Some(mem)) = self.read_memory_file(id) {
                    let content_lower = mem.content.to_lowercase();
                    let mut full_score = 0.0;

                    for term in &query_terms {
                        let count = content_lower.matches(term).count();
                        if count > 0 {
                            let tf = (count as f64).ln() + 1.0;
                            full_score += tf;
                        }
                    }

                    for term in &query_terms {
                        if cat_lower.contains(term) {
                            full_score += 2.0;
                        }
                        if tags_lower.contains(term) {
                            full_score += 1.5;
                        }
                    }

                    if full_score > 0.0 {
                        scored.push((id, full_score));
                    }
                }
            }
        }

        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);
        Ok(scored)
    }
}

fn now_str() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn parse_memory_file(raw: &str, expected_id: i64) -> Result<Option<Memory>, String> {
    let trimmed = raw.trim_start();
    if !trimmed.starts_with("---") {
        return Err(format!(
            "Memory file {expected_id}.md missing YAML frontmatter"
        ));
    }

    let after_first = &trimmed[3..];
    let end = after_first
        .find("\n---")
        .ok_or_else(|| format!("Memory file {expected_id}.md has unclosed frontmatter"))?;

    let yaml_str = &after_first[..end];
    let body_start = end + 4;
    let content = after_first[body_start..].trim().to_string();

    let meta: MemoryMeta =
        serde_yaml::from_str(yaml_str).map_err(|e| format!("YAML parse error: {e}"))?;

    Ok(Some(Memory { meta, content }))
}

pub fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &val in embedding {
        blob.extend_from_slice(&val.to_le_bytes());
    }
    blob
}

pub fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}
