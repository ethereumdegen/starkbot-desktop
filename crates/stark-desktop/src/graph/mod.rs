pub mod canvas_renderer;

use iced::Color;

/// A node in the force-directed graph.
#[derive(Debug, Clone)]
pub struct ForceNode {
    pub id: i64,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Fixed position for dragging — overrides physics when Some.
    pub fx: Option<f32>,
    pub fy: Option<f32>,
    pub radius: f32,
    pub color: Color,
    pub label: String,
    pub memory_type: String,
}

/// An edge between two nodes.
#[derive(Debug, Clone)]
pub struct ForceEdge {
    pub source: usize,
    pub target: usize,
    pub strength: f32,
    pub distance: f32,
    pub color: Color,
    pub association_type: String,
}

/// D3-style force simulation engine.
pub struct ForceSimulation {
    pub nodes: Vec<ForceNode>,
    pub edges: Vec<ForceEdge>,
    pub alpha: f32,
    pub alpha_target: f32,
    pub alpha_decay: f32,
    pub velocity_decay: f32,
}

impl ForceSimulation {
    pub fn new(nodes: Vec<ForceNode>, edges: Vec<ForceEdge>) -> Self {
        // alpha_decay ≈ 1 - 0.001^(1/300) ≈ 0.0228
        Self {
            nodes,
            edges,
            alpha: 1.0,
            alpha_target: 0.0,
            alpha_decay: 0.0228,
            velocity_decay: 0.6,
        }
    }

    pub fn is_active(&self) -> bool {
        self.alpha > 0.001
    }

    /// Advance one simulation step.
    pub fn tick(&mut self) {
        self.alpha += (self.alpha_target - self.alpha) * self.alpha_decay;

        self.apply_charge(-200.0);
        self.apply_links();
        self.apply_center(0.0, 0.0, 0.1);
        self.apply_collision(5.0);

        // Integrate velocities
        for node in &mut self.nodes {
            node.vx *= self.velocity_decay;
            node.vy *= self.velocity_decay;
            if let Some(fx) = node.fx {
                node.x = fx;
                node.vx = 0.0;
            } else {
                node.x += node.vx;
            }
            if let Some(fy) = node.fy {
                node.y = fy;
                node.vy = 0.0;
            } else {
                node.y += node.vy;
            }
        }
    }

    /// Repulsive charge force (direct N-body, fine for <500 nodes).
    fn apply_charge(&mut self, strength: f32) {
        let n = self.nodes.len();
        let alpha = self.alpha;
        // Collect positions first to avoid borrow issues
        let positions: Vec<(f32, f32)> = self.nodes.iter().map(|n| (n.x, n.y)).collect();

        for i in 0..n {
            for j in (i + 1)..n {
                let dx = positions[j].0 - positions[i].0;
                let dy = positions[j].1 - positions[i].1;
                let dist_sq = dx * dx + dy * dy;
                let dist_sq = dist_sq.max(1.0); // prevent division by zero

                let force = strength * alpha / dist_sq;
                let fx = dx / dist_sq.sqrt() * force;
                let fy = dy / dist_sq.sqrt() * force;

                self.nodes[i].vx -= fx;
                self.nodes[i].vy -= fy;
                self.nodes[j].vx += fx;
                self.nodes[j].vy += fy;
            }
        }
    }

    /// Spring force along edges.
    fn apply_links(&mut self) {
        let alpha = self.alpha;
        for edge_idx in 0..self.edges.len() {
            let source = self.edges[edge_idx].source;
            let target = self.edges[edge_idx].target;
            let distance = self.edges[edge_idx].distance;
            let strength = self.edges[edge_idx].strength;

            let dx = self.nodes[target].x - self.nodes[source].x;
            let dy = self.nodes[target].y - self.nodes[source].y;
            let dist = (dx * dx + dy * dy).sqrt().max(1.0);

            let force = (dist - distance) / dist * alpha * strength;
            let fx = dx * force;
            let fy = dy * force;

            self.nodes[source].vx += fx;
            self.nodes[source].vy += fy;
            self.nodes[target].vx -= fx;
            self.nodes[target].vy -= fy;
        }
    }

    /// Gentle centering force.
    fn apply_center(&mut self, cx: f32, cy: f32, strength: f32) {
        let n = self.nodes.len() as f32;
        if n == 0.0 {
            return;
        }
        let (sx, sy) = self
            .nodes
            .iter()
            .fold((0.0f32, 0.0f32), |(ax, ay), n| (ax + n.x, ay + n.y));
        let offset_x = (sx / n - cx) * strength;
        let offset_y = (sy / n - cy) * strength;
        for node in &mut self.nodes {
            node.vx -= offset_x;
            node.vy -= offset_y;
        }
    }

    /// Collision avoidance using node radii.
    fn apply_collision(&mut self, padding: f32) {
        let n = self.nodes.len();
        let positions: Vec<(f32, f32, f32)> = self
            .nodes
            .iter()
            .map(|n| (n.x, n.y, n.radius + padding))
            .collect();

        for i in 0..n {
            for j in (i + 1)..n {
                let dx = positions[j].0 - positions[i].0;
                let dy = positions[j].1 - positions[i].1;
                let dist = (dx * dx + dy * dy).sqrt().max(0.01);
                let min_dist = positions[i].2 + positions[j].2;

                if dist < min_dist {
                    let overlap = (min_dist - dist) / dist * 0.5;
                    let fx = dx * overlap;
                    let fy = dy * overlap;
                    self.nodes[i].vx -= fx;
                    self.nodes[i].vy -= fy;
                    self.nodes[j].vx += fx;
                    self.nodes[j].vy += fy;
                }
            }
        }
    }
}

// --- Color mappings matching D3 visualization ---

pub fn node_color(memory_type: &str) -> Color {
    match memory_type {
        "daily_log" => Color::from_rgb(0.361, 0.522, 0.980),         // #5c85fa
        "long_term" => Color::from_rgb(0.659, 0.333, 0.969),         // #a855f7
        "session_summary" => Color::from_rgb(0.298, 0.788, 0.541),   // #4cc98a
        "compaction" => Color::from_rgb(0.961, 0.718, 0.192),        // #f5b731
        _ => Color::from_rgb(0.393, 0.455, 0.545),                   // #64748b default
    }
}

pub fn edge_color(association_type: &str) -> Color {
    match association_type {
        "related" => Color::from_rgb(0.393, 0.455, 0.545),           // #64748b
        "caused_by" => Color::from_rgb(0.937, 0.267, 0.267),         // #ef4444
        "contradicts" => Color::from_rgb(0.976, 0.451, 0.086),       // #f97316
        "supersedes" => Color::from_rgb(0.918, 0.702, 0.031),        // #eab308
        "part_of" => Color::from_rgb(0.024, 0.714, 0.831),           // #06b6d4
        "references" => Color::from_rgb(0.545, 0.361, 0.965),        // #8b5cf6
        "temporal" => Color::from_rgb(0.078, 0.722, 0.651),          // #14b8a6
        _ => Color::from_rgb(0.393, 0.455, 0.545),                   // default gray
    }
}
