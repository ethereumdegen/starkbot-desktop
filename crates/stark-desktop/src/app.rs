use std::collections::HashMap;
use std::sync::Arc;

use iced::widget::{button, column, container, horizontal_rule, row, text, vertical_space};
use iced::{Color, Element, Length, Subscription, Task};

use stark_core::data::config::AppConfig;
use stark_core::data::database::MemoryStore;
use stark_core::data::store::DataStore;
use stark_core::memory::embeddings::EmbeddingGenerator;
use stark_core::memory::embeddings::RemoteEmbeddingGenerator;
use stark_core::memory::hybrid_search::HybridSearchEngine;
use stark_core::skills_engine::registry::SkillRegistry;
use stark_core::tools::registry::ToolRegistry;
use stark_core::visualization::server::VisualizationServer;

use crate::app_runtime::types::AppMessage;
use crate::app_runtime::{self, AppInstance};
use crate::pages::agent_settings::{SettingsMessage, SettingsState};
use crate::pages::channels::{ChannelsMessage, ChannelsState};
use crate::pages::home::AppCard;
use crate::pages::memory::{MemoryMessage, MemoryState};
use crate::pages::skills::{SkillsMessage, SkillsState};
use crate::theme::Theme;

const VIZ_PORT: u16 = 9847;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Home,
    Tools,
    Memory,
    Channels,
    Settings,
    InsideApp(String),
    AppSkills(String),
    AppConfig(String),
}

#[derive(Debug, Clone)]
pub enum Message {
    NavigateTo(Page),
    Settings(SettingsMessage),
    Skills(SkillsMessage),
    Memory(MemoryMessage),
    Channels(ChannelsMessage),
    AppMsg(String, AppMessage),
    VizServerStarted,
}

pub struct App {
    current_page: Page,
    config: AppConfig,
    store: DataStore,
    memory_store: Arc<MemoryStore>,
    settings_state: SettingsState,
    skills_state: SkillsState,
    memory_state: MemoryState,
    channels_state: ChannelsState,
    tool_registry: Arc<ToolRegistry>,
    apps: HashMap<String, AppInstance>,
    app_order: Vec<String>,
    app_skills: HashMap<String, SkillsState>,
    app_cards: Vec<AppCard>,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let config = AppConfig::load();
        let store = DataStore::new();
        let skills_dir = std::path::PathBuf::from("skills");

        // Initialize memory system
        let memory_store = Arc::new(
            MemoryStore::new().unwrap_or_else(|e| {
                eprintln!("Warning: Failed to initialize memory store: {e}");
                MemoryStore::new().expect("Memory store init failed completely")
            }),
        );

        // Try to connect to embeddings server, fallback to null
        let embedding_gen: Arc<dyn EmbeddingGenerator> =
            Arc::new(RemoteEmbeddingGenerator::default_local());

        let search_engine = Arc::new(HybridSearchEngine::new());

        // Create tool registry with memory tools
        let tool_registry = Arc::new(ToolRegistry::with_memory(
            memory_store.clone(),
            embedding_gen.clone(),
            search_engine.clone(),
        ));

        // Start visualization server and discovery loop in background
        let viz_memory_store = memory_store.clone();
        let viz_embedding_gen = embedding_gen.clone();
        let viz_search_engine = search_engine.clone();

        let skills_state = SkillsState::new(&skills_dir);

        let mut viz_skill_registry = SkillRegistry::new();
        let _ = viz_skill_registry.load_from_directory(&skills_dir);
        let viz_skill_registry = Arc::new(viz_skill_registry);

        let discovery_store = memory_store.clone();
        let discovery_emb = embedding_gen.clone();

        let startup_task = Task::perform(
            async move {
                let server = VisualizationServer::new(VIZ_PORT);
                let srv_store = viz_memory_store;
                let srv_emb = viz_embedding_gen;
                let srv_search = viz_search_engine;
                let srv_skills = viz_skill_registry;

                tokio::spawn(async move {
                    if let Err(e) = server.start(srv_store, srv_emb, srv_search, srv_skills).await {
                        eprintln!("Visualization server error: {e}");
                    }
                });

                tokio::spawn(async move {
                    stark_core::memory::association_loop::run_discovery_loop(
                        discovery_store,
                        discovery_emb,
                        300,
                    )
                    .await;
                });

                tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
            },
            |_| Message::VizServerStarted,
        );

        // Seed and load apps
        let apps_dir = app_runtime::seed::apps_dir();
        app_runtime::seed::ensure_seed_apps(&apps_dir);
        let (apps, app_order) = app_runtime::load_apps(&apps_dir, &tool_registry);

        let app_skills: HashMap<String, SkillsState> = apps
            .iter()
            .map(|(id, inst)| (id.clone(), SkillsState::from_parsed_skills(&inst.parsed_skills)))
            .collect();

        let app_cards: Vec<AppCard> = app_order
            .iter()
            .filter_map(|id| {
                apps.get(id).map(|inst| AppCard {
                    id: id.clone(),
                    name: inst.name().to_string(),
                    description: inst.manifest.app.description.clone(),
                })
            })
            .collect();

        (
            Self {
                current_page: Page::Home,
                settings_state: SettingsState::new(store.clone()),
                skills_state,
                memory_state: MemoryState::new(&memory_store),
                channels_state: ChannelsState::new(),
                tool_registry,
                config,
                store,
                memory_store,
                apps,
                app_order,
                app_skills,
                app_cards,
            },
            startup_task,
        )
    }

    pub fn title(&self) -> String {
        String::from("Starkbot Desktop")
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NavigateTo(page) => {
                if page == Page::Memory {
                    self.memory_state.update(MemoryMessage::Refresh, &self.memory_store);
                }
                self.current_page = page;
                Task::none()
            }
            Message::Settings(msg) => {
                self.settings_state.update(msg);
                self.config = self.settings_state.config.clone();
                Task::none()
            }
            Message::Skills(msg) => {
                // Route to app-scoped skills if inside an app
                if let Some(id) = self.active_app_id().map(|s| s.to_string()) {
                    if let Some(state) = self.app_skills.get_mut(&id) {
                        state.update(msg);
                    }
                } else {
                    self.skills_state.update(msg);
                }
                Task::none()
            }
            Message::Memory(msg) => {
                self.memory_state.update(msg, &self.memory_store);
                Task::none()
            }
            Message::Channels(msg) => {
                match msg {
                    ChannelsMessage::Toggle(id) => {
                        if self.channels_state.manager.is_running(&id) {
                            self.channels_state.manager.stop_channel(&id);
                            return Task::done(Message::Channels(ChannelsMessage::ChannelStopped(id)));
                        } else {
                            let skill_registry = Arc::new({
                                let mut sr = SkillRegistry::new();
                                let _ = sr.load_from_directory(&std::path::PathBuf::from("skills"));
                                sr
                            });
                            match self.channels_state.manager.start_channel(
                                &id,
                                self.tool_registry.clone(),
                                self.config.clone(),
                                skill_registry,
                            ) {
                                Ok(_) => {
                                    return Task::done(Message::Channels(ChannelsMessage::ChannelStarted(id)));
                                }
                                Err(e) => {
                                    return Task::done(Message::Channels(ChannelsMessage::ChannelError(id, e)));
                                }
                            }
                        }
                    }
                    ChannelsMessage::CreateExternal => {
                        let mut settings = std::collections::HashMap::new();
                        settings.insert("port".to_string(), "9848".to_string());
                        let _ = self.channels_state.manager.create_channel(
                            stark_core::channels::types::ChannelType::External,
                            "External".to_string(),
                            settings,
                        );
                    }
                    ChannelsMessage::Delete(id) => {
                        let _ = self.channels_state.manager.delete_channel(&id);
                    }
                    ChannelsMessage::ChannelStarted(_)
                    | ChannelsMessage::ChannelStopped(_)
                    | ChannelsMessage::ChannelError(_, _) => {}
                }
                Task::none()
            }
            Message::AppMsg(id, msg) => {
                if let Some(instance) = self.apps.get_mut(&id) {
                    let app_id = id.clone();
                    instance
                        .update(msg, &self.config, &self.store)
                        .map(move |m| Message::AppMsg(app_id.clone(), m))
                } else {
                    Task::none()
                }
            }
            Message::VizServerStarted => {
                eprintln!("Visualization server ready at http://127.0.0.1:{VIZ_PORT}");
                Task::none()
            }
        }
    }

    fn active_app_id(&self) -> Option<&str> {
        match &self.current_page {
            Page::InsideApp(id) | Page::AppSkills(id) | Page::AppConfig(id) => Some(id.as_str()),
            _ => None,
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let sidebar = self.view_sidebar();
        let content = self.view_content();

        row![sidebar, content]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        match self.active_app_id() {
            Some(id) => self.view_sidebar_app(id.to_string()),
            None => self.view_sidebar_home(),
        }
    }

    fn view_sidebar_home(&self) -> Element<'_, Message> {
        let header = container(text("STARKBOT").size(20).color(Theme::ACCENT)).padding(20);

        let mut nav = column![].spacing(4).padding([10, 10]);
        nav = nav.push(self.nav_button("Apps", Page::Home));
        nav = nav.push(self.nav_button("Tools", Page::Tools));
        nav = nav.push(self.nav_button("Memories", Page::Memory));
        nav = nav.push(self.nav_button("Channels", Page::Channels));
        nav = nav.push(horizontal_rule(1));
        nav = nav.push(self.nav_button("Settings", Page::Settings));

        self.sidebar_container(column![header, nav].spacing(0))
    }

    fn view_sidebar_app(&self, app_id: String) -> Element<'_, Message> {
        let app_name = self
            .apps
            .get(&app_id)
            .map(|a| a.name())
            .unwrap_or("App");

        let header = container(text(app_name).size(20).color(Theme::ACCENT)).padding(20);

        let mut nav = column![].spacing(4).padding([10, 10]);
        nav = nav.push(self.nav_button("Chat", Page::InsideApp(app_id.clone())));
        nav = nav.push(self.nav_button("Skills", Page::AppSkills(app_id.clone())));
        nav = nav.push(self.nav_button("App Config", Page::AppConfig(app_id.clone())));

        let exit = container(
            column![
                horizontal_rule(1),
                self.nav_button_styled(
                    "\u{2190} Exit",
                    Page::Home,
                    Theme::TEXT_MUTED,
                    Theme::ERROR,
                ),
            ]
            .spacing(4)
            .padding([10, 10]),
        );

        self.sidebar_container(
            column![header, nav, vertical_space(), exit].spacing(0),
        )
    }

    fn sidebar_container<'a>(
        &self,
        content: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        container(content)
            .width(220)
            .height(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(iced::Background::Color(Theme::BG_SIDEBAR)),
                border: iced::Border {
                    color: Theme::BORDER,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn nav_button<'a>(&self, label: &'a str, page: Page) -> Element<'a, Message> {
        let is_active = self.current_page == page;
        let (bg, fg) = if is_active {
            (Theme::ACCENT, Color::WHITE)
        } else {
            (Color::TRANSPARENT, Theme::TEXT_SECONDARY)
        };

        button(text(label).size(14).color(fg))
            .on_press(Message::NavigateTo(page))
            .width(Length::Fill)
            .padding([8, 16])
            .style(move |_theme, status| {
                let bg_color = match status {
                    button::Status::Hovered if !is_active => Theme::BG_SURFACE,
                    _ => bg,
                };
                button::Style {
                    background: Some(iced::Background::Color(bg_color)),
                    text_color: fg,
                    border: iced::Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .into()
    }

    fn nav_button_styled<'a>(
        &self,
        label: &'a str,
        page: Page,
        fg: Color,
        hover_fg: Color,
    ) -> Element<'a, Message> {
        button(text(label).size(14).color(fg))
            .on_press(Message::NavigateTo(page))
            .width(Length::Fill)
            .padding([8, 16])
            .style(move |_theme, status| {
                let text_color = match status {
                    button::Status::Hovered => hover_fg,
                    _ => fg,
                };
                button::Style {
                    background: Some(iced::Background::Color(Color::TRANSPARENT)),
                    text_color,
                    border: iced::Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .into()
    }

    fn view_content(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match &self.current_page {
            Page::Home => {
                crate::pages::home::view(&self.app_cards, |id| {
                    Message::NavigateTo(Page::InsideApp(id))
                })
            }
            Page::Tools => crate::pages::tools::view(&self.tool_registry),
            Page::Memory => crate::pages::memory::view(&self.memory_state)
                .map(Message::Memory),
            Page::Channels => crate::pages::channels::view(&self.channels_state)
                .map(Message::Channels),
            Page::Settings => crate::pages::agent_settings::view(&self.settings_state)
                .map(Message::Settings),
            Page::InsideApp(id) => {
                if let Some(instance) = self.apps.get(id) {
                    let app_id = id.clone();
                    instance
                        .view()
                        .map(move |m| Message::AppMsg(app_id.clone(), m))
                } else {
                    text("App not found").size(16).color(Theme::ERROR).into()
                }
            }
            Page::AppSkills(id) => {
                if let Some(skills_state) = self.app_skills.get(id) {
                    crate::pages::skills::view(skills_state).map(Message::Skills)
                } else {
                    text("App not found").size(16).color(Theme::ERROR).into()
                }
            }
            Page::AppConfig(id) => {
                if let Some(instance) = self.apps.get(id) {
                    crate::pages::app_config::view(instance)
                } else {
                    text("App not found").size(16).color(Theme::ERROR).into()
                }
            }
        };

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(iced::Background::Color(Theme::BG_PRIMARY)),
                ..Default::default()
            })
            .into()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if self.current_page == Page::Memory && self.memory_state.simulation_active() {
            iced::time::every(std::time::Duration::from_millis(16))
                .map(|_| Message::Memory(MemoryMessage::GraphTick))
        } else {
            Subscription::none()
        }
    }

    pub fn theme(&self) -> iced::Theme {
        iced::Theme::Dark
    }
}
