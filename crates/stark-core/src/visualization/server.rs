use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::data::database::MemoryStore;
use crate::memory::embeddings::EmbeddingGenerator;
use crate::memory::hybrid_search::HybridSearchEngine;
use crate::skills_engine::registry::SkillRegistry;
use crate::visualization::assets::VisualizationAssets;

pub struct VisualizationServer {
    port: u16,
}

#[derive(Clone)]
struct AppState {
    store: Arc<MemoryStore>,
    embedding_gen: Arc<dyn EmbeddingGenerator>,
    search_engine: Arc<HybridSearchEngine>,
    skill_registry: Arc<SkillRegistry>,
}

impl VisualizationServer {
    pub fn new(port: u16) -> Self {
        Self { port }
    }

    pub async fn start(
        &self,
        store: Arc<MemoryStore>,
        embedding_gen: Arc<dyn EmbeddingGenerator>,
        search_engine: Arc<HybridSearchEngine>,
        skill_registry: Arc<SkillRegistry>,
    ) -> Result<(), String> {
        let state = AppState {
            store,
            embedding_gen,
            search_engine,
            skill_registry,
        };

        let app = Router::new()
            // HTML pages
            .route("/memory_graph.html", get(memory_graph_page))
            .route("/skills_graph.html", get(skills_graph_page))
            .route("/", get(index_page))
            // Memory API
            .route("/api/memory/graph", get(api_memory_graph))
            .route("/api/memory/search", get(api_memory_search))
            .route("/api/memory/stats", get(api_memory_stats))
            .route("/api/memory/backfill", post(api_memory_backfill))
            .route("/api/memory/rebuild-assoc", post(api_memory_rebuild_assoc))
            // Skills API
            .route("/api/skills/graph", get(api_skills_graph))
            .with_state(state);

        let addr = format!("127.0.0.1:{}", self.port);
        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .map_err(|e| format!("Failed to bind {addr}: {e}"))?;

        eprintln!("Visualization server running at http://{addr}");

        axum::serve(listener, app)
            .await
            .map_err(|e| format!("Server error: {e}"))
    }
}

/// Open the visualization in the system browser
pub fn open_in_browser(port: u16, page: &str) {
    let url = format!("http://127.0.0.1:{port}/{page}");
    if let Err(e) = open::that(&url) {
        eprintln!("Failed to open browser: {e}");
    }
}

// ========== HTML Pages ==========

async fn index_page() -> Html<String> {
    Html(format!(
        r#"<!DOCTYPE html>
<html><head><title>Starkbot Visualization</title>
<style>
body {{ background: #1b1b22; color: #ededf4; font-family: monospace; padding: 40px; }}
a {{ color: #5c85fa; text-decoration: none; font-size: 20px; display: block; margin: 16px 0; }}
a:hover {{ text-decoration: underline; }}
h1 {{ color: #5c85fa; }}
</style></head>
<body>
<h1>Starkbot Visualizations</h1>
<a href="/memory_graph.html">Memory Graph</a>
<a href="/skills_graph.html">Skills Graph</a>
</body></html>"#
    ))
}

async fn memory_graph_page() -> impl IntoResponse {
    serve_embedded_asset("memory_graph.html")
}

async fn skills_graph_page() -> impl IntoResponse {
    serve_embedded_asset("skills_graph.html")
}

fn serve_embedded_asset(name: &str) -> impl IntoResponse {
    match VisualizationAssets::get(name) {
        Some(content) => {
            let mime = if name.ends_with(".html") {
                "text/html"
            } else if name.ends_with(".js") {
                "application/javascript"
            } else if name.ends_with(".css") {
                "text/css"
            } else {
                "application/octet-stream"
            };

            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime)],
                content.data.to_vec(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

// ========== Memory API ==========

async fn api_memory_graph(State(state): State<AppState>) -> Json<serde_json::Value> {
    match state.store.get_full_memory_graph() {
        Ok((memories, associations)) => {
            let nodes: Vec<serde_json::Value> = memories
                .iter()
                .map(|m| {
                    json!({
                        "id": m.meta.id,
                        "content": m.content,
                        "memory_type": m.meta.memory_type,
                        "category": m.meta.category,
                        "importance": m.meta.importance,
                        "tags": m.meta.tags,
                        "created_at": m.meta.created_at,
                    })
                })
                .collect();

            let edges: Vec<serde_json::Value> = associations
                .iter()
                .map(|a| {
                    json!({
                        "source": a.source_memory_id,
                        "target": a.target_memory_id,
                        "association_type": a.association_type,
                        "strength": a.strength,
                    })
                })
                .collect();

            Json(json!({ "nodes": nodes, "edges": edges }))
        }
        Err(e) => Json(json!({ "error": e })),
    }
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    mode: Option<String>,
}

fn default_limit() -> usize {
    10
}

async fn api_memory_search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> Json<serde_json::Value> {
    let mode = params
        .mode
        .as_deref()
        .map(crate::memory::hybrid_search::SearchMode::from_str)
        .unwrap_or(crate::memory::hybrid_search::SearchMode::Hybrid);

    match state
        .search_engine
        .search(
            &state.store,
            state.embedding_gen.as_ref(),
            &params.q,
            params.limit,
            mode,
        )
        .await
    {
        Ok(results) => {
            let items: Vec<serde_json::Value> = results
                .iter()
                .map(|r| {
                    json!({
                        "id": r.memory.meta.id,
                        "content": r.memory.content,
                        "memory_type": r.memory.meta.memory_type,
                        "score": r.score,
                    })
                })
                .collect();
            Json(json!({ "results": items }))
        }
        Err(e) => Json(json!({ "error": e })),
    }
}

async fn api_memory_stats(State(state): State<AppState>) -> Json<serde_json::Value> {
    match state.store.get_memory_graph_stats() {
        Ok(stats) => Json(serde_json::to_value(&stats).unwrap_or(json!({}))),
        Err(e) => Json(json!({ "error": e })),
    }
}

async fn api_memory_backfill(State(state): State<AppState>) -> Json<serde_json::Value> {
    match state.store.memories_without_embeddings() {
        Ok(ids) => {
            let mut generated = 0;
            let mut errors = 0;

            for id in &ids {
                if let Ok(Some(mem)) = state.store.get_memory(*id) {
                    match state.embedding_gen.generate(&mem.content).await {
                        Ok(embedding) => {
                            if state
                                .store
                                .store_embedding(*id, &embedding, state.embedding_gen.model_name())
                                .is_ok()
                            {
                                generated += 1;
                            } else {
                                errors += 1;
                            }
                        }
                        Err(_) => errors += 1,
                    }
                }
            }

            Json(json!({
                "total_without_embeddings": ids.len(),
                "generated": generated,
                "errors": errors,
            }))
        }
        Err(e) => Json(json!({ "error": e })),
    }
}

async fn api_memory_rebuild_assoc(State(state): State<AppState>) -> Json<serde_json::Value> {
    // Trigger association discovery
    match crate::memory::association_loop::discover_associations(&state.store, state.embedding_gen.as_ref()).await {
        Ok(count) => Json(json!({ "new_associations": count })),
        Err(e) => Json(json!({ "error": e })),
    }
}

// ========== Skills API ==========

#[derive(Serialize)]
struct SkillNode {
    id: String,
    name: String,
    description: String,
    tags: Vec<String>,
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
struct SkillEdge {
    source: String,
    target: String,
    #[serde(rename = "type")]
    edge_type: String,
    strength: f64,
}

async fn api_skills_graph(State(state): State<AppState>) -> Json<serde_json::Value> {
    let skills = &state.skill_registry.skills;

    let nodes: Vec<SkillNode> = skills
        .iter()
        .map(|s| SkillNode {
            id: s.file_path.clone(),
            name: s.metadata.name.clone(),
            description: s.metadata.description.clone(),
            tags: s.metadata.tags.clone(),
            enabled: s.metadata.enabled,
        })
        .collect();

    // Auto-generate category edges between skills sharing tags
    let mut edges: Vec<SkillEdge> = Vec::new();

    // Load explicit associations from file if available
    let assoc_path = state.store.base_path().join("skill_associations.json");
    if assoc_path.exists() {
        if let Ok(data) = std::fs::read_to_string(&assoc_path) {
            if let Ok(explicit) = serde_json::from_str::<Vec<SkillEdge>>(&data) {
                edges.extend(explicit);
            }
        }
    }

    // Generate synthetic category edges
    for (i, skill_a) in skills.iter().enumerate() {
        for skill_b in skills.iter().skip(i + 1) {
            let shared_tags: Vec<&String> = skill_a
                .metadata
                .tags
                .iter()
                .filter(|t| skill_b.metadata.tags.contains(t))
                .collect();

            if !shared_tags.is_empty() {
                edges.push(SkillEdge {
                    source: skill_a.file_path.clone(),
                    target: skill_b.file_path.clone(),
                    edge_type: "category".to_string(),
                    strength: 0.3 * shared_tags.len() as f64,
                });
            }
        }
    }

    Json(json!({ "nodes": nodes, "edges": edges }))
}
