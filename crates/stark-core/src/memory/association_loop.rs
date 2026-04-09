use crate::data::database::MemoryStore;
use crate::memory::embeddings::{cosine_similarity, EmbeddingGenerator};

const SIMILARITY_THRESHOLD: f32 = 0.75;
const TEMPORAL_WINDOW_SECS: i64 = 3600; // 1 hour

/// Discover new associations based on embedding similarity, temporal proximity, and content overlap.
/// Returns the number of new associations created.
pub async fn discover_associations(
    store: &MemoryStore,
    _embedding_gen: &dyn EmbeddingGenerator,
) -> Result<usize, String> {
    let mut created = 0;

    // 1. Embedding similarity → Related links
    created += discover_by_similarity(store)?;

    // 2. Temporal proximity → Temporal links
    created += discover_temporal(store)?;

    // 3. Content overlap → References links
    created += discover_references(store)?;

    Ok(created)
}

/// Find pairs of memories with high embedding cosine similarity
fn discover_by_similarity(store: &MemoryStore) -> Result<usize, String> {
    let embeddings = store.get_all_embeddings()?;
    let mut created = 0;

    for i in 0..embeddings.len() {
        for j in (i + 1)..embeddings.len() {
            let (id_a, emb_a) = &embeddings[i];
            let (id_b, emb_b) = &embeddings[j];

            let sim = cosine_similarity(emb_a, emb_b);
            if sim >= SIMILARITY_THRESHOLD {
                if !store.association_exists(*id_a, *id_b, "related")?
                    && !store.association_exists(*id_b, *id_a, "related")?
                {
                    store.create_association(*id_a, *id_b, "related", sim as f64, Some("auto:similarity"))?;
                    created += 1;
                }
            }
        }
    }

    Ok(created)
}

/// Find memories created close together in time
fn discover_temporal(store: &MemoryStore) -> Result<usize, String> {
    let memories = store.list_memories(None, None, 10000, 0)?;
    let mut created = 0;

    // Parse timestamps and sort
    let mut timed: Vec<(i64, i64)> = Vec::new(); // (memory_id, unix_timestamp)
    for mem in &memories {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&mem.meta.created_at, "%Y-%m-%dT%H:%M:%SZ") {
            let ts = dt.and_utc().timestamp();
            timed.push((mem.meta.id, ts));
        }
    }
    timed.sort_by_key(|t| t.1);

    for i in 0..timed.len() {
        for j in (i + 1)..timed.len() {
            let diff = timed[j].1 - timed[i].1;
            if diff > TEMPORAL_WINDOW_SECS {
                break; // Sorted, so all subsequent will be further apart
            }

            let id_a = timed[i].0;
            let id_b = timed[j].0;

            if !store.association_exists(id_a, id_b, "temporal")?
                && !store.association_exists(id_b, id_a, "temporal")?
            {
                let strength = 1.0 - (diff as f64 / TEMPORAL_WINDOW_SECS as f64);
                store.create_association(id_a, id_b, "temporal", strength, Some("auto:temporal"))?;
                created += 1;
            }
        }
    }

    Ok(created)
}

/// Find memories that reference each other by content overlap (shared significant words)
fn discover_references(store: &MemoryStore) -> Result<usize, String> {
    let memories = store.list_memories(None, None, 10000, 0)?;
    let mut created = 0;

    // Extract significant words (>5 chars) for each memory
    let word_sets: Vec<(i64, std::collections::HashSet<String>)> = memories
        .iter()
        .map(|m| {
            let words: std::collections::HashSet<String> = m
                .content
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.len() > 5)
                .map(|w| w.to_string())
                .collect();
            (m.meta.id, words)
        })
        .collect();

    for i in 0..word_sets.len() {
        for j in (i + 1)..word_sets.len() {
            let (id_a, words_a) = &word_sets[i];
            let (id_b, words_b) = &word_sets[j];

            let intersection: usize = words_a.intersection(words_b).count();
            let union = words_a.len() + words_b.len() - intersection;

            if union > 0 {
                let jaccard = intersection as f64 / union as f64;
                if jaccard >= 0.3 && intersection >= 3 {
                    if !store.association_exists(*id_a, *id_b, "references")?
                        && !store.association_exists(*id_b, *id_a, "references")?
                    {
                        store.create_association(
                            *id_a,
                            *id_b,
                            "references",
                            jaccard,
                            Some("auto:content_overlap"),
                        )?;
                        created += 1;
                    }
                }
            }
        }
    }

    Ok(created)
}

/// Background task that runs periodically
pub async fn run_discovery_loop(
    store: std::sync::Arc<MemoryStore>,
    embedding_gen: std::sync::Arc<dyn EmbeddingGenerator>,
    interval_secs: u64,
) {
    loop {
        tokio::time::sleep(tokio::time::Duration::from_secs(interval_secs)).await;

        match discover_associations(&store, embedding_gen.as_ref()).await {
            Ok(count) => {
                if count > 0 {
                    eprintln!("Association discovery: created {count} new associations");
                }
            }
            Err(e) => {
                eprintln!("Association discovery error: {e}");
            }
        }
    }
}
