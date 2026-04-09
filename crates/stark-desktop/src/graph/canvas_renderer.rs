use iced::event::Status;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Theme, Vector};

use crate::pages::memory::MemoryMessage;

use super::{ForceEdge, ForceNode, ForceSimulation};

/// Interaction state managed by the Canvas widget (Program::State).
#[derive(Debug)]
pub struct GraphInteraction {
    pub dragging: Option<usize>,
    pub hovered: Option<usize>,
    pub pan_offset: Vector,
    pub zoom: f32,
    pub last_cursor: Option<Point>,
    pub is_panning: bool,
}

impl Default for GraphInteraction {
    fn default() -> Self {
        Self {
            dragging: None,
            hovered: None,
            pan_offset: Vector::new(0.0, 0.0),
            zoom: 1.0,
            last_cursor: None,
            is_panning: false,
        }
    }
}

/// The canvas program that renders the force graph.
/// It holds a shared reference to the simulation data and selected node.
pub struct GraphProgram<'a> {
    pub simulation: &'a ForceSimulation,
    pub selected_node: Option<i64>,
}

impl<'a> canvas::Program<MemoryMessage> for GraphProgram<'a> {
    type State = GraphInteraction;

    fn update(
        &self,
        state: &mut GraphInteraction,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (Status, Option<MemoryMessage>) {
        let cursor_pos = match cursor.position_in(bounds) {
            Some(pos) => pos,
            None => {
                // Cursor left the canvas — end any drag/pan
                if state.dragging.is_some() || state.is_panning {
                    state.dragging = None;
                    state.is_panning = false;
                    return (Status::Captured, Some(MemoryMessage::GraphDragEnd));
                }
                return (Status::Ignored, None);
            }
        };

        // Convert screen coords to world coords
        let world = screen_to_world(cursor_pos, bounds, state.pan_offset, state.zoom);

        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // Check if clicking on a node
                if let Some(idx) = hit_test(&self.simulation.nodes, world) {
                    state.dragging = Some(idx);
                    state.last_cursor = Some(cursor_pos);
                    let node_id = self.simulation.nodes[idx].id;
                    return (
                        Status::Captured,
                        Some(MemoryMessage::GraphDragStart(idx, world.x, world.y)),
                    );
                } else {
                    // Start panning
                    state.is_panning = true;
                    state.last_cursor = Some(cursor_pos);
                    return (Status::Captured, None);
                }
            }

            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(idx) = state.dragging.take() {
                    state.is_panning = false;
                    // If we didn't move much, treat as click → select
                    let node_id = self.simulation.nodes[idx].id;
                    return (
                        Status::Captured,
                        Some(MemoryMessage::GraphDragEnd),
                    );
                }
                if state.is_panning {
                    state.is_panning = false;
                    return (Status::Captured, None);
                }
                (Status::Ignored, None)
            }

            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // Update hover
                state.hovered = hit_test(&self.simulation.nodes, world);

                if let Some(idx) = state.dragging {
                    // Dragging a node — update its fixed position
                    return (
                        Status::Captured,
                        Some(MemoryMessage::GraphDragMove(idx, world.x, world.y)),
                    );
                }

                if state.is_panning {
                    if let Some(last) = state.last_cursor {
                        let delta = Vector::new(
                            cursor_pos.x - last.x,
                            cursor_pos.y - last.y,
                        );
                        state.pan_offset = state.pan_offset + delta;
                    }
                    state.last_cursor = Some(cursor_pos);
                    return (Status::Captured, None);
                }

                (Status::Ignored, None)
            }

            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let scroll_y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 50.0,
                };

                let old_zoom = state.zoom;
                state.zoom = (state.zoom * (1.0 + scroll_y * 0.1)).clamp(0.1, 4.0);

                // Zoom toward cursor position
                let factor = state.zoom / old_zoom;
                let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
                let cursor_offset = Vector::new(
                    cursor_pos.x - center.x,
                    cursor_pos.y - center.y,
                );
                state.pan_offset = Vector::new(
                    cursor_offset.x - factor * (cursor_offset.x - state.pan_offset.x),
                    cursor_offset.y - factor * (cursor_offset.y - state.pan_offset.y),
                );

                (Status::Captured, None)
            }

            _ => (Status::Ignored, None),
        }
    }

    fn draw(
        &self,
        state: &GraphInteraction,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let center = frame.center();

        // Apply zoom + pan transform
        frame.translate(Vector::new(center.x + state.pan_offset.x, center.y + state.pan_offset.y));
        frame.scale(state.zoom);

        // Draw edges
        for edge in &self.simulation.edges {
            let src = &self.simulation.nodes[edge.source];
            let tgt = &self.simulation.nodes[edge.target];

            let path = canvas::Path::line(
                Point::new(src.x, src.y),
                Point::new(tgt.x, tgt.y),
            );

            let width = 1.0 + edge.strength * 2.0;
            let mut color = edge.color;
            color.a = 0.6;

            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(color)
                    .with_width(width),
            );
        }

        // Draw nodes
        for (i, node) in self.simulation.nodes.iter().enumerate() {
            let circle = canvas::Path::circle(Point::new(node.x, node.y), node.radius);
            frame.fill(&circle, node.color);

            // Selected highlight
            if Some(node.id) == self.selected_node {
                let highlight = canvas::Path::circle(
                    Point::new(node.x, node.y),
                    node.radius + 3.0,
                );
                frame.stroke(
                    &highlight,
                    canvas::Stroke::default()
                        .with_color(Color::from_rgb(1.0, 0.867, 0.341)) // #ffdd57
                        .with_width(3.0),
                );
            }

            // Hovered label
            if state.hovered == Some(i) {
                let label = if node.label.len() > 30 {
                    format!("{}...", &node.label[..30])
                } else {
                    node.label.clone()
                };
                frame.fill_text(canvas::Text {
                    content: label,
                    position: Point::new(node.x, node.y + node.radius + 8.0),
                    color: Color::from_rgb(0.93, 0.93, 0.96),
                    size: (12.0 / state.zoom).into(), // counter-scale so text stays readable
                    horizontal_alignment: iced::alignment::Horizontal::Center,
                    ..canvas::Text::default()
                });
            }
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &GraphInteraction,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if state.is_panning {
            return mouse::Interaction::Grabbing;
        }
        if let Some(pos) = cursor.position_in(bounds) {
            let world = screen_to_world(pos, bounds, state.pan_offset, state.zoom);
            if hit_test(&self.simulation.nodes, world).is_some() {
                return mouse::Interaction::Grab;
            }
        }
        mouse::Interaction::default()
    }
}

/// Convert screen coordinates to world coordinates.
fn screen_to_world(screen: Point, bounds: Rectangle, pan: Vector, zoom: f32) -> Point {
    let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
    Point::new(
        (screen.x - center.x - pan.x) / zoom,
        (screen.y - center.y - pan.y) / zoom,
    )
}

/// Find the first node under the given world-space point.
fn hit_test(nodes: &[ForceNode], world: Point) -> Option<usize> {
    // Iterate in reverse so top-drawn nodes are hit first
    for (i, node) in nodes.iter().enumerate().rev() {
        let dx = world.x - node.x;
        let dy = world.y - node.y;
        if dx * dx + dy * dy <= node.radius * node.radius {
            return Some(i);
        }
    }
    None
}
