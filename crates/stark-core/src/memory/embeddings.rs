use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[async_trait]
pub trait EmbeddingGenerator: Send + Sync {
    async fn generate(&self, text: &str) -> Result<Vec<f32>, String>;
    async fn generate_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String>;
    fn model_name(&self) -> &str;
    fn dimensions(&self) -> usize;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EmbedRequest {
    text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EmbedBatchRequest {
    texts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EmbedResponse {
    embedding: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EmbedBatchResponse {
    embeddings: Vec<Vec<f32>>,
}

pub struct RemoteEmbeddingGenerator {
    client: reqwest::Client,
    base_url: String,
    model: String,
    dims: usize,
}

impl RemoteEmbeddingGenerator {
    pub fn new(base_url: &str, model: &str, dimensions: usize) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            dims: dimensions,
        }
    }

    pub fn default_local() -> Self {
        Self::new("http://localhost:11434", "all-minilm", 384)
    }
}

#[async_trait]
impl EmbeddingGenerator for RemoteEmbeddingGenerator {
    async fn generate(&self, text: &str) -> Result<Vec<f32>, String> {
        let url = format!("{}/embed", self.base_url);
        let resp = self
            .client
            .post(&url)
            .json(&EmbedRequest {
                text: text.to_string(),
            })
            .send()
            .await
            .map_err(|e| format!("Embedding request failed: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Embedding server error {status}: {body}"));
        }

        let data: EmbedResponse = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse embedding response: {e}"))?;
        Ok(data.embedding)
    }

    async fn generate_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        let url = format!("{}/embed_batch", self.base_url);
        let resp = self
            .client
            .post(&url)
            .json(&EmbedBatchRequest {
                texts: texts.to_vec(),
            })
            .send()
            .await
            .map_err(|e| format!("Batch embedding request failed: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Embedding server error {status}: {body}"));
        }

        let data: EmbedBatchResponse = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse batch embedding response: {e}"))?;
        Ok(data.embeddings)
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn dimensions(&self) -> usize {
        self.dims
    }
}

pub struct NullEmbeddingGenerator;

#[async_trait]
impl EmbeddingGenerator for NullEmbeddingGenerator {
    async fn generate(&self, _text: &str) -> Result<Vec<f32>, String> {
        Err("No embedding server configured".to_string())
    }

    async fn generate_batch(&self, _texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        Err("No embedding server configured".to_string())
    }

    fn model_name(&self) -> &str {
        "null"
    }

    fn dimensions(&self) -> usize {
        0
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }

    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;

    for i in 0..a.len() {
        dot += a[i] * b[i];
        norm_a += a[i] * a[i];
        norm_b += b[i] * b[i];
    }

    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        0.0
    } else {
        dot / denom
    }
}
