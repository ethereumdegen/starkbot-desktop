use std::collections::HashMap;
use std::sync::Arc;

use iced::widget::{
    button, canvas, column, container, horizontal_rule, row, scrollable, text, text_input,
};
use iced::{Element, Length};

use stark_core::data::database::{Memory, MemoryAssociation, MemoryGraphStats, MemoryStore};

use crate::graph::canvas_renderer::GraphProgram;
use crate::graph::{self, ForceEdge, ForceNode, ForceSimulation};
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryTab {
    List,
    Graph,
}

#[derive(Debug, Clone)]
pub enum MemoryMessage {
    Search(String),
    SelectMemory(i64),
    ChangeFilter(Option<String>),
    LoadedMemories(Vec<Memory>),
    LoadedDetail(Memory, Vec<MemoryAssociation>),
    DeleteMemory(i64),
    Refresh,
    // Tab switching
    SwitchTab(MemoryTab),
    // Graph interaction messages
    GraphTick,
    GraphNodeClicked(i64),
    GraphDragStart(usize, f32, f32),
    GraphDragMove(usize, f32, f32),
    GraphDragEnd,
}

pub struct MemoryState {
    pub memories: Vec<Memory>,
    pub selected: Option<(Memory, Vec<MemoryAssociation>)>,
    pub search_query: String,
    pub filter_type: Option<String>,
    pub stats: Option<MemoryGraphStats>,
    pub available_types: Vec<String>,
    // Graph state
    pub tab: MemoryTab,
    pub simulation: Option<ForceSimulation>,
    pub graph_selected_node: Option<i64>,
}

impl MemoryState {
    pub fn new(store: &Arc<MemoryStore>) -> Self {
        let memories = store.list_memories(None, None, 200, 0).unwrap_or_default();
        let stats = store.get_memory_graph_stats().ok();
        let available_types: Vec<String> = stats
            .as_ref()
            .map(|s| {
                s.memory_type_counts
                    .iter()
                    .map(|(t, _)| t.clone())
                    .collect()
            })
            .unwrap_or_default();

        Self {
            memories,
            selected: None,
            search_query: String::new(),
            filter_type: None,
            stats,
            available_types,
            tab: MemoryTab::List,
            simulation: None,
            graph_selected_node: None,
        }
    }

    pub fn simulation_active(&self) -> bool {
        self.tab == MemoryTab::Graph
            && self
                .simulation
                .as_ref()
                .map(|s| s.is_active())
                .unwrap_or(false)
    }

    fn build_simulation(&mut self, store: &Arc<MemoryStore>) {
        let (memories, associations) = match store.get_full_memory_graph() {
            Ok(data) => data,
            Err(_) => return,
        };

        if memories.is_empty() {
            self.simulation = None;
            return;
        }

        // Build node index: memory_id → vec index
        let mut id_to_idx: HashMap<i64, usize> = HashMap::new();

        // Initialize nodes in a circular layout
        let n = memories.len();
        let radius = (n as f32).sqrt() * 30.0;

        let nodes: Vec<ForceNode> = memories
            .iter()
            .enumerate()
            .map(|(i, mem)| {
                id_to_idx.insert(mem.meta.id, i);
                let angle = 2.0 * std::f32::consts::PI * (i as f32) / (n as f32);
                let x = angle.cos() * radius;
                let y = angle.sin() * radius;
                let node_radius = 5.0 + mem.meta.importance as f32 * 14.0;

                ForceNode {
                    id: mem.meta.id,
                    x,
                    y,
                    vx: 0.0,
                    vy: 0.0,
                    fx: None,
                    fy: None,
                    radius: node_radius,
                    color: graph::node_color(&mem.meta.memory_type),
                    label: if mem.content.len() > 50 {
                        format!("{}...", &mem.content[..50])
                    } else {
                        mem.content.clone()
                    },
                    memory_type: mem.meta.memory_type.clone(),
                }
            })
            .collect();

        let edges: Vec<ForceEdge> = associations
            .iter()
            .filter_map(|assoc| {
                let source = *id_to_idx.get(&assoc.source_memory_id)?;
                let target = *id_to_idx.get(&assoc.target_memory_id)?;
                Some(ForceEdge {
                    source,
                    target,
                    strength: assoc.strength as f32,
                    distance: 80.0,
                    color: graph::edge_color(&assoc.association_type),
                    association_type: assoc.association_type.clone(),
                })
            })
            .collect();

        self.simulation = Some(ForceSimulation::new(nodes, edges));
    }

    pub fn update(&mut self, msg: MemoryMessage, store: &Arc<MemoryStore>) {
        match msg {
            MemoryMessage::Search(query) => {
                self.search_query = query.clone();
                if query.trim().is_empty() {
                    self.memories = store
                        .list_memories(self.filter_type.as_deref(), None, 200, 0)
                        .unwrap_or_default();
                } else {
                    let hits = store.fts_search(&query, 100).unwrap_or_default();
                    let mut results = Vec::new();
                    for (id, _score) in hits {
                        if let Ok(Some(mem)) = store.get_memory(id) {
                            if let Some(ref ft) = self.filter_type {
                                if mem.meta.memory_type != *ft {
                                    continue;
                                }
                            }
                            results.push(mem);
                        }
                    }
                    self.memories = results;
                }
            }
            MemoryMessage::SelectMemory(id) => {
                if let Ok(Some(mem)) = store.get_memory(id) {
                    let assocs = store.get_associations(id).unwrap_or_default();
                    self.selected = Some((mem, assocs));
                    self.graph_selected_node = Some(id);
                }
            }
            MemoryMessage::ChangeFilter(filter) => {
                self.filter_type = filter;
                self.update(MemoryMessage::Search(self.search_query.clone()), store);
            }
            MemoryMessage::LoadedMemories(mems) => {
                self.memories = mems;
            }
            MemoryMessage::LoadedDetail(mem, assocs) => {
                self.selected = Some((mem, assocs));
            }
            MemoryMessage::DeleteMemory(id) => {
                let _ = store.delete_memory(id);
                if self
                    .selected
                    .as_ref()
                    .map(|(m, _)| m.meta.id == id)
                    .unwrap_or(false)
                {
                    self.selected = None;
                    self.graph_selected_node = None;
                }
                self.stats = store.get_memory_graph_stats().ok();
                self.update(MemoryMessage::Search(self.search_query.clone()), store);
            }
            MemoryMessage::Refresh => {
                self.stats = store.get_memory_graph_stats().ok();
                self.available_types = self
                    .stats
                    .as_ref()
                    .map(|s| {
                        s.memory_type_counts
                            .iter()
                            .map(|(t, _)| t.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                self.update(MemoryMessage::Search(self.search_query.clone()), store);
            }
            MemoryMessage::SwitchTab(tab) => {
                self.tab = tab;
                if tab == MemoryTab::Graph && self.simulation.is_none() {
                    self.build_simulation(store);
                }
            }
            MemoryMessage::GraphTick => {
                if let Some(ref mut sim) = self.simulation {
                    sim.tick();
                }
            }
            MemoryMessage::GraphNodeClicked(id) => {
                self.graph_selected_node = Some(id);
                if let Ok(Some(mem)) = store.get_memory(id) {
                    let assocs = store.get_associations(id).unwrap_or_default();
                    self.selected = Some((mem, assocs));
                }
            }
            MemoryMessage::GraphDragStart(idx, x, y) => {
                if let Some(ref mut sim) = self.simulation {
                    sim.alpha_target = 0.3;
                    sim.alpha = sim.alpha.max(0.1);
                    if let Some(node) = sim.nodes.get_mut(idx) {
                        node.fx = Some(x);
                        node.fy = Some(y);
                        // Also select this node
                        self.graph_selected_node = Some(node.id);
                        let node_id = node.id;
                        if let Ok(Some(mem)) = store.get_memory(node_id) {
                            let assocs = store.get_associations(node_id).unwrap_or_default();
                            self.selected = Some((mem, assocs));
                        }
                    }
                }
            }
            MemoryMessage::GraphDragMove(idx, x, y) => {
                if let Some(ref mut sim) = self.simulation {
                    if let Some(node) = sim.nodes.get_mut(idx) {
                        node.fx = Some(x);
                        node.fy = Some(y);
                    }
                }
            }
            MemoryMessage::GraphDragEnd => {
                if let Some(ref mut sim) = self.simulation {
                    sim.alpha_target = 0.0;
                    for node in &mut sim.nodes {
                        node.fx = None;
                        node.fy = None;
                    }
                }
            }
        }
    }
}

pub fn view(state: &MemoryState) -> Element<'_, MemoryMessage> {
    // --- Stats header ---
    let stats_row = if let Some(ref stats) = state.stats {
        row![
            text(format!("{} memories", stats.total_memories))
                .size(13)
                .color(Theme::TEXT_SECONDARY),
            text(" | ").size(13).color(Theme::TEXT_MUTED),
            text(format!("{} associations", stats.total_associations))
                .size(13)
                .color(Theme::TEXT_SECONDARY),
            text(" | ").size(13).color(Theme::TEXT_MUTED),
            text(format!("{} with embeddings", stats.memories_with_embeddings))
                .size(13)
                .color(Theme::TEXT_SECONDARY),
        ]
        .spacing(4)
    } else {
        row![text("No stats available")
            .size(13)
            .color(Theme::TEXT_MUTED)]
    };

    // --- Tab bar ---
    let tab_bar = row![
        tab_button("List", state.tab == MemoryTab::List, MemoryTab::List),
        tab_button("Graph", state.tab == MemoryTab::Graph, MemoryTab::Graph),
    ]
    .spacing(6);

    // --- Content based on active tab ---
    let content: Element<'_, MemoryMessage> = match state.tab {
        MemoryTab::List => view_list(state),
        MemoryTab::Graph => view_graph(state),
    };

    // --- Full layout ---
    container(
        column![
            row![
                text("Memories").size(24).color(Theme::TEXT_PRIMARY),
                stats_row,
            ]
            .spacing(16)
            .align_y(iced::Alignment::End),
            tab_bar,
            content,
        ]
        .spacing(12)
        .padding(30),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_list(state: &MemoryState) -> Element<'_, MemoryMessage> {
    // --- Search + filter bar ---
    let search_input = text_input("Search memories...", &state.search_query)
        .on_input(MemoryMessage::Search)
        .padding([8, 12])
        .size(14)
        .width(Length::Fill);

    let mut filter_row = row![].spacing(6);

    let all_active = state.filter_type.is_none();
    filter_row = filter_row.push(filter_button("All", all_active, None));

    for ty in &state.available_types {
        let active = state.filter_type.as_deref() == Some(ty.as_str());
        filter_row = filter_row.push(filter_button(ty, active, Some(ty.clone())));
    }

    let toolbar = column![
        row![search_input].width(Length::Fill),
        filter_row,
    ]
    .spacing(8);

    // --- Left panel: memory card list ---
    let mut card_list = column![].spacing(6);

    if state.memories.is_empty() {
        card_list = card_list.push(
            container(
                text("No memories found")
                    .size(14)
                    .color(Theme::TEXT_MUTED),
            )
            .padding(20),
        );
    }

    for mem in &state.memories {
        let is_selected = state
            .selected
            .as_ref()
            .map(|(m, _)| m.meta.id == mem.meta.id)
            .unwrap_or(false);

        let preview = if mem.content.len() > 120 {
            format!("{}...", &mem.content[..120])
        } else {
            mem.content.clone()
        };

        let tags_str = if mem.meta.tags.is_empty() {
            String::new()
        } else {
            mem.meta.tags.join(", ")
        };

        let mut info_row = row![
            text(&mem.meta.memory_type)
                .size(11)
                .color(Theme::ACCENT),
            text(format!(" | {:.1}", mem.meta.importance))
                .size(11)
                .color(Theme::TEXT_MUTED),
        ]
        .spacing(4);

        if let Some(ref cat) = mem.meta.category {
            info_row = info_row.push(
                text(format!(" | {cat}"))
                    .size(11)
                    .color(Theme::TEXT_MUTED),
            );
        }

        let mut card_col = column![
            info_row,
            text(preview).size(13).color(Theme::TEXT_SECONDARY),
        ]
        .spacing(4);

        if !tags_str.is_empty() {
            card_col = card_col.push(text(tags_str).size(11).color(Theme::TEXT_MUTED));
        }

        card_col = card_col.push(
            text(&mem.meta.created_at[..10.min(mem.meta.created_at.len())])
                .size(11)
                .color(Theme::TEXT_MUTED),
        );

        let bg = if is_selected {
            Theme::BG_INPUT
        } else {
            Theme::BG_SURFACE
        };

        let border_color = if is_selected {
            Theme::ACCENT
        } else {
            Theme::BORDER
        };

        let card = button(
            container(card_col.padding(10))
                .width(Length::Fill)
                .style(move |_theme| container::Style {
                    background: Some(iced::Background::Color(bg)),
                    border: iced::Border {
                        radius: 6.0.into(),
                        color: border_color,
                        width: 1.0,
                    },
                    ..Default::default()
                }),
        )
        .on_press(MemoryMessage::SelectMemory(mem.meta.id))
        .width(Length::Fill)
        .padding(0)
        .style(|_theme, _status| button::Style {
            background: None,
            ..Default::default()
        });

        card_list = card_list.push(card);
    }

    let left_panel = column![toolbar, scrollable(card_list).height(Length::Fill),]
        .spacing(12)
        .width(Length::FillPortion(2));

    // --- Right panel: detail view ---
    let right_panel = container(detail_view(state))
        .width(Length::FillPortion(3))
        .height(Length::Fill);

    row![left_panel, right_panel].spacing(20).into()
}

fn view_graph(state: &MemoryState) -> Element<'_, MemoryMessage> {
    let graph_area: Element<'_, MemoryMessage> = if let Some(ref sim) = state.simulation {
        if sim.nodes.is_empty() {
            container(
                text("No memories to graph")
                    .size(16)
                    .color(Theme::TEXT_MUTED),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            let program = GraphProgram {
                simulation: sim,
                selected_node: state.graph_selected_node,
            };
            canvas(program)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
    } else {
        container(
            text("Loading graph...")
                .size(16)
                .color(Theme::TEXT_MUTED),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    };

    let graph_panel = container(graph_area)
        .width(Length::FillPortion(3))
        .height(Length::Fill)
        .style(|_theme| container::Style {
            background: Some(iced::Background::Color(Theme::BG_SURFACE)),
            border: iced::Border {
                radius: 6.0.into(),
                color: Theme::BORDER,
                width: 1.0,
            },
            ..Default::default()
        });

    // Right panel: detail view (reused)
    let right_panel = container(detail_view(state))
        .width(Length::FillPortion(2))
        .height(Length::Fill);

    row![graph_panel, right_panel].spacing(20).into()
}

fn detail_view(state: &MemoryState) -> Element<'_, MemoryMessage> {
    if let Some((ref mem, ref assocs)) = state.selected {
        let mut detail_col = column![
            text("Content").size(12).color(Theme::TEXT_MUTED),
            container(
                text(&mem.content)
                    .size(14)
                    .color(Theme::TEXT_PRIMARY),
            )
            .padding(12)
            .width(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(iced::Background::Color(Theme::BG_INPUT)),
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .spacing(6);

        detail_col = detail_col.push(horizontal_rule(1));

        if let Some(ref cat) = mem.meta.category {
            detail_col = detail_col.push(
                text(format!("Category: {cat}"))
                    .size(13)
                    .color(Theme::TEXT_SECONDARY),
            );
        }

        if !mem.meta.tags.is_empty() {
            detail_col = detail_col.push(
                text(format!("Tags: {}", mem.meta.tags.join(", ")))
                    .size(13)
                    .color(Theme::TEXT_SECONDARY),
            );
        }

        detail_col = detail_col.push(
            text(format!("Importance: {:.2}", mem.meta.importance))
                .size(13)
                .color(Theme::TEXT_SECONDARY),
        );

        detail_col = detail_col.push(
            text(format!("Type: {}", mem.meta.memory_type))
                .size(13)
                .color(Theme::TEXT_SECONDARY),
        );

        detail_col = detail_col.push(
            text(format!("Created: {}", mem.meta.created_at))
                .size(13)
                .color(Theme::TEXT_SECONDARY),
        );

        if let Some(ref entity_type) = mem.meta.entity_type {
            let entity_name = mem.meta.entity_name.as_deref().unwrap_or("?");
            detail_col = detail_col.push(
                text(format!("Entity: {entity_type} / {entity_name}"))
                    .size(13)
                    .color(Theme::TEXT_SECONDARY),
            );
        }

        if !assocs.is_empty() {
            detail_col = detail_col.push(horizontal_rule(1));
            detail_col = detail_col.push(
                text("Associations")
                    .size(14)
                    .color(Theme::TEXT_PRIMARY),
            );

            for assoc in assocs {
                let target_id = if assoc.source_memory_id == mem.meta.id {
                    assoc.target_memory_id
                } else {
                    assoc.source_memory_id
                };
                let direction = if assoc.source_memory_id == mem.meta.id {
                    "\u{2192}"
                } else {
                    "\u{2190}"
                };
                detail_col = detail_col.push(
                    button(
                        text(format!(
                            "{direction} {}: Memory #{target_id} ({:.2})",
                            assoc.association_type, assoc.strength
                        ))
                        .size(13)
                        .color(Theme::ACCENT),
                    )
                    .on_press(MemoryMessage::SelectMemory(target_id))
                    .padding([2, 4])
                    .style(|_theme, _status| button::Style {
                        background: None,
                        ..Default::default()
                    }),
                );
            }
        }

        detail_col = detail_col.push(horizontal_rule(1));
        detail_col = detail_col.push(
            button(text("Delete Memory").size(13).color(Theme::ERROR))
                .on_press(MemoryMessage::DeleteMemory(mem.meta.id))
                .padding([6, 12])
                .style(|_theme, _status| button::Style {
                    background: Some(iced::Background::Color(Theme::BG_INPUT)),
                    border: iced::Border {
                        radius: 4.0.into(),
                        color: Theme::ERROR,
                        width: 1.0,
                    },
                    ..Default::default()
                }),
        );

        scrollable(
            container(detail_col.spacing(8).padding(20))
                .width(Length::Fill)
                .height(Length::Shrink),
        )
        .height(Length::Fill)
        .into()
    } else {
        container(
            text("Select a memory to view details")
                .size(14)
                .color(Theme::TEXT_MUTED),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    }
}

fn tab_button(label: &str, active: bool, tab: MemoryTab) -> Element<'_, MemoryMessage> {
    let (bg, fg) = if active {
        (Theme::ACCENT, iced::Color::WHITE)
    } else {
        (Theme::BG_INPUT, Theme::TEXT_SECONDARY)
    };

    button(text(label).size(13).color(fg))
        .on_press(MemoryMessage::SwitchTab(tab))
        .padding([6, 16])
        .style(move |_theme, _status| button::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn filter_button(
    label: &str,
    active: bool,
    filter: Option<String>,
) -> Element<'_, MemoryMessage> {
    let (bg, fg) = if active {
        (Theme::ACCENT, iced::Color::WHITE)
    } else {
        (Theme::BG_INPUT, Theme::TEXT_SECONDARY)
    };

    button(text(label).size(12).color(fg))
        .on_press(MemoryMessage::ChangeFilter(filter))
        .padding([4, 10])
        .style(move |_theme, _status| button::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}
