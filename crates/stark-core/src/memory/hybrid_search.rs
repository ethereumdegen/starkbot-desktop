use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

use crate::data::database::{Memory, MemoryStore};
use crate::memory::embeddings::{cosine_similarity, EmbeddingGenerator};

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub memory: Memory,
    pub score: f64,
    pub fts_rank: Option<f64>,
    pub vector_score: Option<f64>,
    pub graph_score: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SearchMode {
    Hybrid,
    FtsOnly,
    VectorOnly,
    GraphOnly,
}

impl SearchMode {
    pub fn from_str(s: &str) -> Self {
        match s {
            "fts" | "fts_only" => Self::FtsOnly,
            "vector" | "vector_only" => Self::VectorOnly,
            "graph" | "graph_only" => Self::GraphOnly,
            _ => Self::Hybrid,
        }
    }
}

struct CacheEntry<T> {
    data: T,
    created_at: Instant,
    ttl: Duration,
}

impl<T: Clone> CacheEntry<T> {
    fn is_valid(&self) -> bool {
        self.created_at.elapsed() < self.ttl
    }
}

pub struct SearchCache {
    embeddings: RwLock<HashMap<String, CacheEntry<Vec<f32>>>>,
    results: RwLock<HashMap<String, CacheEntry<Vec<SearchResult>>>>,
}

impl SearchCache {
    pub fn new() -> Self {
        Self {
            embeddings: RwLock::new(HashMap::new()),
            results: RwLock::new(HashMap::new()),
        }
    }

    async fn get_embedding(&self, key: &str) -> Option<Vec<f32>> {
        let cache = self.embeddings.read().await;
        cache
            .get(key)
            .filter(|e| e.is_valid())
            .map(|e| e.data.clone())
    }

    async fn set_embedding(&self, key: String, embedding: Vec<f32>) {
        let mut cache = self.embeddings.write().await;
        cache.insert(
            key,
            CacheEntry {
                data: embedding,
                created_at: Instant::now(),
                ttl: Duration::from_secs(60),
            },
        );
    }

    async fn get_results(&self, key: &str) -> Option<Vec<SearchResult>> {
        let cache = self.results.read().await;
        cache
            .get(key)
            .filter(|e| e.is_valid())
            .map(|e| e.data.clone())
    }

    async fn set_results(&self, key: String, results: Vec<SearchResult>) {
        let mut cache = self.results.write().await;
        cache.insert(
            key,
            CacheEntry {
                data: results,
                created_at: Instant::now(),
                ttl: Duration::from_secs(30),
            },
        );
    }
}

pub struct HybridSearchEngine {
    cache: Arc<SearchCache>,
}

impl HybridSearchEngine {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(SearchCache::new()),
        }
    }

    pub async fn search(
        &self,
        store: &MemoryStore,
        embedding_gen: &dyn EmbeddingGenerator,
        query: &str,
        limit: usize,
        mode: SearchMode,
    ) -> Result<Vec<SearchResult>, String> {
        let cache_key = format!("{query}:{limit}:{mode:?}");
        if let Some(cached) = self.cache.get_results(&cache_key).await {
            return Ok(cached);
        }

        let mut fts_ranks: HashMap<i64, usize> = HashMap::new();
        let mut vector_ranks: HashMap<i64, usize> = HashMap::new();
        let mut graph_ranks: HashMap<i64, usize> = HashMap::new();

        let mut fts_scores: HashMap<i64, f64> = HashMap::new();
        let mut vector_scores: HashMap<i64, f64> = HashMap::new();
        let mut graph_scores: HashMap<i64, f64> = HashMap::new();

        if mode == SearchMode::Hybrid || mode == SearchMode::FtsOnly {
            if let Ok(fts_results) = store.fts_search(query, limit * 3) {
                for (rank, (mem_id, score)) in fts_results.iter().enumerate() {
                    fts_ranks.insert(*mem_id, rank);
                    fts_scores.insert(*mem_id, *score);
                }
            }
        }

        if mode == SearchMode::Hybrid || mode == SearchMode::VectorOnly {
            let query_embedding = self.get_query_embedding(embedding_gen, query).await;
            if let Ok(ref qe) = query_embedding {
                if let Ok(all_embeddings) = store.get_all_embeddings() {
                    let mut similarities: Vec<(i64, f32)> = all_embeddings
                        .iter()
                        .map(|(id, emb)| (*id, cosine_similarity(qe, emb)))
                        .collect();
                    similarities.sort_by(|a, b| {
                        b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    for (rank, (mem_id, sim)) in similarities.iter().enumerate().take(limit * 3) {
                        vector_ranks.insert(*mem_id, rank);
                        vector_scores.insert(*mem_id, *sim as f64);
                    }
                }
            }
        }

        if mode == SearchMode::Hybrid || mode == SearchMode::GraphOnly {
            if let Ok(counts) = store.get_association_counts() {
                for (rank, (mem_id, _count)) in counts.iter().enumerate() {
                    graph_ranks.insert(*mem_id, rank);
                    graph_scores.insert(*mem_id, 1.0 / (rank as f64 + 1.0));
                }
            }
        }

        let k = 60.0;
        let mut combined_scores: HashMap<i64, f64> = HashMap::new();

        let all_ids: std::collections::HashSet<i64> = fts_ranks
            .keys()
            .chain(vector_ranks.keys())
            .chain(graph_ranks.keys())
            .copied()
            .collect();

        for id in all_ids {
            let mut score = 0.0;
            if let Some(&rank) = fts_ranks.get(&id) {
                score += 1.0 / (k + rank as f64);
            }
            if let Some(&rank) = vector_ranks.get(&id) {
                score += 1.0 / (k + rank as f64);
            }
            if let Some(&rank) = graph_ranks.get(&id) {
                score += 0.5 / (k + rank as f64);
            }
            combined_scores.insert(id, score);
        }

        let mut scored_ids: Vec<(i64, f64)> = combined_scores.into_iter().collect();
        scored_ids.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let mut results = Vec::new();
        for (mem_id, score) in scored_ids.into_iter().take(limit) {
            if let Ok(Some(memory)) = store.get_memory(mem_id) {
                results.push(SearchResult {
                    memory,
                    score,
                    fts_rank: fts_scores.get(&mem_id).copied(),
                    vector_score: vector_scores.get(&mem_id).copied(),
                    graph_score: graph_scores.get(&mem_id).copied(),
                });
            }
        }

        self.cache.set_results(cache_key, results.clone()).await;
        Ok(results)
    }

    async fn get_query_embedding(
        &self,
        embedding_gen: &dyn EmbeddingGenerator,
        query: &str,
    ) -> Result<Vec<f32>, String> {
        if let Some(cached) = self.cache.get_embedding(query).await {
            return Ok(cached);
        }
        let embedding = embedding_gen.generate(query).await?;
        self.cache
            .set_embedding(query.to_string(), embedding.clone())
            .await;
        Ok(embedding)
    }
}
