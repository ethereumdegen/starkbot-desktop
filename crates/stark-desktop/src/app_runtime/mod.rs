pub mod renderer;
pub mod seed;
pub mod state;
pub mod types;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use iced::{Element, Task};

use stark_core::agent::context::AgentContext;
use stark_core::agent::orchestrator::{Orchestrator, OrchestratorEvent};
use stark_core::ai::claude::ClaudeClient;
use stark_core::ai::openai::OpenAiClient;
use stark_core::ai::types::{AiProvider, ChatMessage as AiChatMessage, MessageRole};
use stark_core::app_engine::dsl::parser;
use stark_core::app_engine::dsl::ast::DslNode;
use stark_core::app_engine::manifest::AppManifest;
use stark_core::skills_engine::loader::parse_skill;
use stark_core::skills_engine::types::Skill;
use stark_core::data::config::AppConfig;
use stark_core::data::store::DataStore;
use stark_core::tools::registry::ToolRegistry;

use state::{AppState, StateValue};
use types::AppMessage;

pub struct AppInstance {
    pub manifest: AppManifest,
    pub ast: Vec<DslNode>,
    pub state: AppState,
    pub agent_context: AgentContext,
    pub tool_registry: Arc<ToolRegistry>,
    pub skill_bodies: Vec<String>,
    pub parsed_skills: Vec<Skill>,
    pub markdown_cache: Vec<Vec<iced::widget::markdown::Item>>,
    pub image_cache: HashMap<String, iced::widget::image::Handle>,
}

impl AppInstance {
    pub fn load(
        app_dir: &Path,
        global_registry: &Arc<ToolRegistry>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let manifest_path = app_dir.join("app.toml");
        let manifest_content = std::fs::read_to_string(&manifest_path)?;
        let manifest = AppManifest::from_toml(&manifest_content)?;

        let ui_path = app_dir.join(&manifest.ui.entry);
        let ui_content = std::fs::read_to_string(&ui_path)?;
        let ast = parser::parse_dsl(&ui_content)?;

        // Filter tool registry
        let tool_registry = if manifest.agent.tools.is_empty() {
            global_registry.clone()
        } else {
            Arc::new(global_registry.filtered(&manifest.agent.tools))
        };

        // Load skill files
        let mut skill_bodies = Vec::new();
        let mut parsed_skills = Vec::new();
        for skill_path in &manifest.agent.skills {
            let full_path = app_dir.join(skill_path);
            if let Ok(content) = std::fs::read_to_string(&full_path) {
                let body = extract_skill_body(&content);
                skill_bodies.push(body);
                if let Ok(skill) = parse_skill(&content, &full_path.to_string_lossy()) {
                    parsed_skills.push(skill);
                }
            }
        }

        let agent_context = AgentContext::new(
            uuid::Uuid::new_v4().to_string(),
            manifest.agent.system_prompt.clone(),
        );

        let mut state = AppState::new();
        state.set_str("input".into(), String::new());
        state.set_bool("is_loading".into(), false);
        state.set("messages".into(), StateValue::List(Vec::new()));
        state.set_str("image_path".into(), String::new());
        state.set_str("image_name".into(), "No image selected".to_string());

        Ok(Self {
            manifest,
            ast,
            state,
            agent_context,
            tool_registry,
            skill_bodies,
            parsed_skills,
            markdown_cache: Vec::new(),
            image_cache: HashMap::new(),
        })
    }

    pub fn id(&self) -> &str {
        &self.manifest.app.id
    }

    pub fn name(&self) -> &str {
        &self.manifest.app.name
    }

    pub fn view(&self) -> Element<'_, AppMessage> {
        let elements = renderer::render(&self.ast, &self.state, None, &self.markdown_cache, &self.image_cache);
        let mut col = iced::widget::Column::new()
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);
        for el in elements {
            col = col.push(el);
        }
        col.into()
    }

    pub fn update(
        &mut self,
        msg: AppMessage,
        config: &AppConfig,
        store: &DataStore,
    ) -> Task<AppMessage> {
        match msg {
            AppMessage::SetField(key, value) => {
                self.state.set_str(key, value);
                Task::none()
            }
            AppMessage::PickFile(_key) => {
                Task::perform(
                    async {
                        let handle = rfd::AsyncFileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                            .set_title("Select a portrait image")
                            .pick_file()
                            .await;
                        match handle {
                            Some(f) => {
                                let path = f.path().to_string_lossy().to_string();
                                let name = f.file_name();
                                (path, name)
                            }
                            None => (String::new(), String::new()),
                        }
                    },
                    |(path, name)| {
                        if path.is_empty() {
                            AppMessage::Action("noop".into())
                        } else {
                            AppMessage::FileSelected(path, name)
                        }
                    },
                )
            }
            AppMessage::FileSelected(path, name) => {
                self.state.set_str("image_path".into(), path);
                self.state.set_str("image_name".into(), name);
                Task::none()
            }
            AppMessage::Action(action) => match action.as_str() {
                "send" => self.handle_send(config, store),
                "pick_image" => {
                    Task::done(AppMessage::PickFile("image_path".into()))
                }
                "clear" => {
                    self.state
                        .set("messages".into(), StateValue::List(Vec::new()));
                    self.state.set_str("input".into(), String::new());
                    self.markdown_cache.clear();
                    self.agent_context = AgentContext::new(
                        uuid::Uuid::new_v4().to_string(),
                        self.manifest.agent.system_prompt.clone(),
                    );
                    Task::none()
                }
                _ => Task::none(),
            },
            AppMessage::OpenUrl(url) => {
                let _ = open::that(&url);
                Task::none()
            }
            AppMessage::ImageDownloaded(url, bytes) => {
                if !bytes.is_empty() {
                    self.image_cache.insert(
                        url,
                        iced::widget::image::Handle::from_bytes(bytes),
                    );
                }
                Task::none()
            }
            AppMessage::AgentResponse(event) => {
                self.state.set_bool("is_loading".into(), false);
                match event {
                    OrchestratorEvent::AssistantMessage(content) => {
                        let mut item = HashMap::new();
                        item.insert(
                            "label".into(),
                            StateValue::String("Assistant".into()),
                        );
                        item.insert(
                            "content".into(),
                            StateValue::String(content.clone()),
                        );
                        item.insert(
                            "color".into(),
                            StateValue::String("success".into()),
                        );
                        let items: Vec<_> =
                            iced::widget::markdown::parse(&content).collect();
                        let download_tasks = self.download_new_images(&items);
                        self.markdown_cache.push(items);
                        self.state.push_to_list("messages", item);

                        self.agent_context.add_message(AiChatMessage {
                            role: MessageRole::Assistant,
                            content,
                            tool_call_id: None,
                            tool_calls: None,
                        });
                        download_tasks
                    }
                    OrchestratorEvent::Error(e) => {
                        let mut item = HashMap::new();
                        item.insert("label".into(), StateValue::String("Error".into()));
                        item.insert("content".into(), StateValue::String(e.clone()));
                        item.insert("color".into(), StateValue::String("error".into()));
                        self.markdown_cache.push(
                            iced::widget::markdown::parse(&e).collect(),
                        );
                        self.state.push_to_list("messages", item);
                        Task::none()
                    }
                    OrchestratorEvent::Done => Task::none(),
                    _ => Task::none(),
                }
            }
        }
    }

    fn handle_send(&mut self, config: &AppConfig, store: &DataStore) -> Task<AppMessage> {
        let user_text = self.state.get_str("input").trim().to_string();
        if user_text.is_empty() || self.state.get_bool("is_loading") {
            return Task::none();
        }

        self.state.set_str("input".into(), String::new());
        self.state.set_bool("is_loading".into(), true);

        // If an image is selected, include the path in the message to the agent
        let image_path = self.state.get_str("image_path");
        let agent_text = if !image_path.is_empty() {
            format!("[Image: {image_path}]\n{user_text}")
        } else {
            user_text.clone()
        };

        let mut item = HashMap::new();
        item.insert("label".into(), StateValue::String("You".into()));
        item.insert("content".into(), StateValue::String(user_text.clone()));
        item.insert("color".into(), StateValue::String("accent".into()));
        self.markdown_cache.push(
            iced::widget::markdown::parse(&user_text).collect(),
        );
        self.state.push_to_list("messages", item);

        self.agent_context.add_message(AiChatMessage {
            role: MessageRole::User,
            content: agent_text,
            tool_call_id: None,
            tool_calls: None,
        });

        let config = config.clone();
        let store = store.clone();
        let messages = self.agent_context.messages.clone();
        let mut system_prompt = self.agent_context.system_prompt.clone();
        for body in &self.skill_bodies {
            system_prompt.push_str("\n\n");
            system_prompt.push_str(body);
        }
        let tool_reg = self.tool_registry.clone();

        Task::perform(
            run_agent(config, store, messages, system_prompt, tool_reg),
            AppMessage::AgentResponse,
        )
    }

    fn download_new_images(&self, items: &[iced::widget::markdown::Item]) -> Task<AppMessage> {
        let mut tasks = Vec::new();
        for item in items {
            if let iced::widget::markdown::Item::Image { url, .. } = item {
                if !self.image_cache.contains_key(url) && url.starts_with("http") {
                    let url = url.clone();
                    tasks.push(Task::perform(
                        download_image(url.clone()),
                        move |bytes| AppMessage::ImageDownloaded(url.clone(), bytes),
                    ));
                }
            }
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }
}

async fn download_image(url: String) -> Vec<u8> {
    match reqwest::get(&url).await {
        Ok(resp) => resp.bytes().await.map(|b| b.to_vec()).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn extract_skill_body(content: &str) -> String {
    if content.starts_with("---") {
        if let Some(end) = content[3..].find("---") {
            return content[end + 6..].trim().to_string();
        }
    }
    content.to_string()
}

async fn run_agent(
    config: AppConfig,
    store: DataStore,
    messages: Vec<AiChatMessage>,
    system_prompt: String,
    tool_registry: Arc<ToolRegistry>,
) -> OrchestratorEvent {
    let provider: Arc<dyn AiProvider> = match config.provider.as_str() {
        "openai" => Arc::new(OpenAiClient::new(
            store.get_api_key("openai").unwrap_or_default(),
            config.model.clone(),
        )),
        _ => Arc::new(ClaudeClient::new(
            store.get_api_key("anthropic").unwrap_or_default(),
            config.model.clone(),
        )),
    };

    let mut context = AgentContext::new("run".to_string(), system_prompt);
    context.messages = messages;

    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let orchestrator = Orchestrator::new(provider, tool_registry, config.max_tool_iterations);

    tokio::spawn(async move {
        orchestrator.run(&mut context, tx).await;
    });

    let mut last_content = String::new();
    let mut had_error = false;
    let mut error_msg = String::new();

    while let Some(ev) = rx.recv().await {
        match &ev {
            OrchestratorEvent::AssistantMessage(s) => {
                last_content = s.clone();
            }
            OrchestratorEvent::Error(e) => {
                had_error = true;
                error_msg = e.clone();
            }
            _ => {}
        }
    }

    if had_error {
        OrchestratorEvent::Error(error_msg)
    } else if !last_content.is_empty() {
        OrchestratorEvent::AssistantMessage(last_content)
    } else {
        OrchestratorEvent::Done
    }
}

/// Scan a directory for app folders and load them
pub fn load_apps(
    apps_dir: &Path,
    global_registry: &Arc<ToolRegistry>,
) -> (HashMap<String, AppInstance>, Vec<String>) {
    let mut apps = HashMap::new();
    let mut app_order = Vec::new();

    if let Ok(entries) = std::fs::read_dir(apps_dir) {
        let mut dirs: Vec<_> = entries.filter_map(|e| e.ok()).collect();
        dirs.sort_by_key(|e| e.file_name());

        for entry in dirs {
            let path = entry.path();
            if path.is_dir() && path.join("app.toml").exists() {
                match AppInstance::load(&path, global_registry) {
                    Ok(instance) => {
                        let id = instance.id().to_string();
                        app_order.push(id.clone());
                        apps.insert(id, instance);
                    }
                    Err(e) => {
                        eprintln!(
                            "Failed to load app from {}: {e}",
                            path.display()
                        );
                    }
                }
            }
        }
    }

    // Ensure "chat" comes first
    if let Some(pos) = app_order.iter().position(|id| id == "chat") {
        if pos != 0 {
            app_order.remove(pos);
            app_order.insert(0, "chat".into());
        }
    }

    (apps, app_order)
}
