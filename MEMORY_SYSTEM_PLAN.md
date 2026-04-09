# Memory System & D3.js Graph Visualization Plan for stark-desktop

## Context

stark-desktop currently has only basic chat history storage (sessions + messages). The original stark-bot has a sophisticated memory system with embeddings, typed associations (knowledge graph), hybrid search (FTS + vector + graph RRF), and D3.js force-directed graph visualizations for both memories and skills. We need to port this architecture into stark-desktop's Rust/Iced codebase.

---

## Phase 1: Database Schema & Memory Storage

**Files to modify:**
- `src/data/database.rs` — extend SQLite schema

**Add tables:**

```sql
-- Core memory storage
memories(id, memory_type, content, category, tags, importance,
         entity_type, entity_name, source_type, superseded_by,
         last_accessed, valid_from, valid_until, created_at, updated_at)

-- Vector embeddings (f32 blob)
memory_embeddings(memory_id, embedding BLOB, model, dimensions, created_at)

-- Knowledge graph edges
memory_associations(id, source_memory_id, target_memory_id,
                    association_type, strength, metadata, created_at)
```

**Memory types:** `daily_log`, `long_term`, `session_summary`, `compaction`
**Association types:** `Related`, `CausedBy`, `Contradicts`, `Supersedes`, `PartOf`, `References`, `Temporal`, `AgentSubtype`

**Add CRUD operations** matching stark-bot's patterns:
- `create_memory`, `get_memory`, `list_memories`, `delete_memory`
- `create_association`, `get_associations`, `delete_association`, `association_exists`
- `get_memory_graph_stats`, `graph_expand_from_seeds`

---

## Phase 2: Embeddings Engine

**New file:** `src/memory/embeddings.rs`

- `EmbeddingGenerator` trait with `generate(text) -> Vec<f32>` and `generate_batch`
- `RemoteEmbeddingGenerator` — calls ONNX embeddings server (`/embed`, `/embed_batch`)
- `NullEmbeddingGenerator` — fallback when no server configured
- Store/retrieve embeddings as little-endian f32 BLOBs in SQLite

---

## Phase 3: Hybrid Search

**New file:** `src/memory/hybrid_search.rs`

- **FTS5** full-text search with BM25 ranking (add FTS5 virtual table for `memories.content`)
- **Vector similarity** — cosine distance against stored embeddings
- **Graph signal** — association count per memory
- **RRF (Reciprocal Rank Fusion)** to combine all three signals
- Caching layer: embeddings cache (60s TTL), search results cache (30s TTL)
- Graceful fallback to FTS-only when embeddings unavailable

---

## Phase 4: Memory Tools (Agent Integration)

**New files in** `src/tools/` or extend existing tool system:

| Tool | Purpose |
|------|---------|
| `memory_search` | Hybrid search with query, limit, mode params |
| `memory_read` | Retrieve by id, date, type, or list |
| `memory_graph` | Graph traversal: neighbors, stats, shortest path (BFS) |
| `memory_associate` | Create/list/delete associations |
| `memory_merge` | Consolidate memories, transfer associations |

---

## Phase 5: D3.js Visualization (Web View)

**New directory:** `src/visualization/` + embedded HTML/JS assets

Since stark-desktop uses Iced (not a web framework), we serve a **local web view**:

1. **Embedded HTTP server** (e.g., `axum` or `tiny_http`) serving visualization pages on `localhost`
2. **Open in system browser** or use Iced's `webview` widget if available

**Visualization pages (HTML + D3.js):**

### Memory Graph (`memory_graph.html`)
Port from stark-bot's `MemoryGraph.tsx` (893 lines):
- D3 force-directed graph with force simulation
- Nodes: circles sized by importance (5-19px), colored by memory_type
  - `daily_log` → blue, `long_term` → purple, `session_summary` → green, `compaction` → amber
- Edges: directed arrows, width by strength (1-3px), colored by association_type
  - `related` → slate, `caused_by` → red, `contradicts` → orange, `supersedes` → yellow, `part_of` → cyan, `references` → violet, `temporal` → teal
- Interactions: click, drag, zoom/pan, search with highlighting
- Sidebar: search box, node details, legend, stats, actions (refresh, backfill embeddings, rebuild associations)

### Skills Graph (`skills_graph.html`)
Port from stark-bot's `SkillsGraph.tsx` (928 lines):
- Same D3 force layout, nodes colored by skill category
- Edge types: `related`, `complement`, `alternative`, `prerequisite`, `supersedes`, `category`
- Category edges as dashed lines (toggleable)
- Auto-creates synthetic edges between skills sharing a category
- Node size by association count (8-20px)

### API endpoints served locally:
```
GET  /api/memory/graph          → nodes + edges JSON
GET  /api/memory/search?q=X    → hybrid search results
GET  /api/memory/stats          → embedding coverage, counts
GET  /api/skills/graph          → skill nodes + edges JSON
POST /api/memory/backfill       → generate missing embeddings
POST /api/memory/rebuild-assoc  → auto-discover associations
```

**D3 data structures:**
```typescript
interface D3Node { id: number; content: string; memory_type: string; importance: number; }
interface D3Link { source: number; target: number; association_type: string; strength: number; }
```

---

## Phase 6: Skills Graph Data Layer

**Modify:** `src/skills_engine/registry.rs`

- Add skill associations table: `skill_associations(id, source_skill, target_skill, type, strength)`
- Auto-generate `category` edges between skills with matching tags
- Expose skill graph data via the local API

---

## Phase 7: Association Discovery Loop

**New file:** `src/memory/association_loop.rs`

- Background task that periodically scans for potential associations
- Uses embedding similarity to suggest `Related` links
- Identifies temporal proximity for `Temporal` links
- Detects content overlap for `References` links

---

## Implementation Order

1. **Database schema** (Phase 1) — foundation for everything
2. **Embeddings engine** (Phase 2) — needed for search and auto-associations
3. **Hybrid search** (Phase 3) — core query capability
4. **Memory tools** (Phase 4) — agent can use the memory system
5. **Local web server + D3 visualizations** (Phase 5) — visual layer
6. **Skills graph data** (Phase 6) — extend to skills
7. **Association discovery** (Phase 7) — automated graph building

---

## Key Dependencies to Add (Cargo.toml)

- `axum` or `tiny_http` — local visualization server
- `rust-embed` — embed HTML/JS/CSS assets in binary
- `open` — open browser to visualization URL
- FTS5 already available via `rusqlite` feature flag

---

## Verification

1. Create memories via agent tools → verify in SQLite
2. Generate embeddings → verify blob storage and cosine similarity
3. Create associations → verify graph traversal returns correct neighbors
4. Run hybrid search → verify RRF combines all 3 signals
5. Open `http://localhost:PORT/memory_graph.html` → verify D3 force graph renders with nodes/edges
6. Open `http://localhost:PORT/skills_graph.html` → verify skills render with category edges
7. Drag, zoom, click nodes → verify interactions work
8. Search in sidebar → verify highlighting and result list
