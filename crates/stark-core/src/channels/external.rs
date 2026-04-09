use std::sync::Arc;

use axum::{
    extract::{
        ws::{Message as WsMessage, WebSocket, WebSocketUpgrade},
        State,
    },
    response::IntoResponse,
    routing::get,
    Router,
};
use futures::stream::StreamExt;
use futures::SinkExt;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::agent::context::AgentContext;
use crate::agent::orchestrator::{Orchestrator, OrchestratorEvent};
use crate::ai::claude::ClaudeClient;
use crate::ai::openai::OpenAiClient;
use crate::ai::types::AiProvider;
use crate::data::config::AppConfig;
use crate::data::store::DataStore;
use crate::skills_engine::registry::SkillRegistry;
use crate::tools::registry::ToolRegistry;

#[derive(Clone)]
struct ChannelState {
    tool_registry: Arc<ToolRegistry>,
    config: AppConfig,
    skill_registry: Arc<SkillRegistry>,
}

#[derive(Debug, Deserialize)]
struct IncomingMessage {
    #[serde(rename = "type")]
    msg_type: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct OutgoingMessage {
    #[serde(rename = "type")]
    msg_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub struct ExternalChannel {
    port: u16,
    tool_registry: Arc<ToolRegistry>,
    config: AppConfig,
    skill_registry: Arc<SkillRegistry>,
}

impl ExternalChannel {
    pub fn new(
        port: u16,
        tool_registry: Arc<ToolRegistry>,
        config: AppConfig,
        skill_registry: Arc<SkillRegistry>,
    ) -> Self {
        Self {
            port,
            tool_registry,
            config,
            skill_registry,
        }
    }

    pub async fn run(self, shutdown_rx: oneshot::Receiver<()>) {
        let state = ChannelState {
            tool_registry: self.tool_registry,
            config: self.config,
            skill_registry: self.skill_registry,
        };

        let app = Router::new()
            .route("/ws", get(ws_handler))
            .with_state(state);

        let addr = format!("0.0.0.0:{}", self.port);
        let listener = match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("External channel: failed to bind {addr}: {e}");
                return;
            }
        };

        eprintln!("External channel listening on ws://{addr}/ws");

        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await
            .ok();
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<ChannelState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: ChannelState) {
    let (mut sender, mut receiver) = socket.split();

    while let Some(Ok(msg)) = receiver.next().await {
        let text = match msg {
            WsMessage::Text(t) => t.to_string(),
            WsMessage::Close(_) => break,
            _ => continue,
        };

        let incoming: IncomingMessage = match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                let err = OutgoingMessage {
                    msg_type: "error".to_string(),
                    error: Some(format!("Invalid JSON: {e}")),
                    content: None,
                    name: None,
                    id: None,
                    output: None,
                };
                let _ = sender
                    .send(WsMessage::Text(serde_json::to_string(&err).unwrap().into()))
                    .await;
                continue;
            }
        };

        match incoming.msg_type.as_str() {
            "chat" => {
                handle_chat(&mut sender, &state, &incoming.content).await;
            }
            other => {
                let err = OutgoingMessage {
                    msg_type: "error".to_string(),
                    error: Some(format!("Unknown message type: {other}")),
                    content: None,
                    name: None,
                    id: None,
                    output: None,
                };
                let _ = sender
                    .send(WsMessage::Text(serde_json::to_string(&err).unwrap().into()))
                    .await;
            }
        }
    }
}

async fn handle_chat(
    sender: &mut futures::stream::SplitSink<WebSocket, WsMessage>,
    state: &ChannelState,
    content: &str,
) {
    let store = DataStore::new();

    // Build provider
    let provider: Arc<dyn AiProvider> = match state.config.provider.as_str() {
        "openai" => {
            let key = store.get_api_key("openai").unwrap_or_default();
            Arc::new(OpenAiClient::new(key, state.config.model.clone()))
        }
        _ => {
            let key = store.get_api_key("anthropic").unwrap_or_default();
            Arc::new(ClaudeClient::new(key, state.config.model.clone()))
        }
    };

    // Build system prompt with enabled skills
    let mut system_prompt = String::from("You are a helpful AI assistant.");
    let enabled_skills: Vec<_> = state
        .skill_registry
        .skills
        .iter()
        .filter(|s| s.metadata.enabled)
        .collect();
    if !enabled_skills.is_empty() {
        system_prompt.push_str("\n\n# Skills\n");
        for skill in &enabled_skills {
            system_prompt.push_str(&format!("\n## {}\n{}\n", skill.metadata.name, skill.body));
        }
    }

    let session_id = uuid::Uuid::new_v4().to_string();
    let mut context = AgentContext::new(session_id, system_prompt);

    // Add user message
    context.add_message(crate::ai::types::ChatMessage {
        role: crate::ai::types::MessageRole::User,
        content: content.to_string(),
        tool_call_id: None,
        tool_calls: None,
    });

    let orchestrator = Orchestrator::new(
        provider,
        state.tool_registry.clone(),
        state.config.max_tool_iterations,
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel(32);

    tokio::spawn(async move {
        orchestrator.run(&mut context, tx).await;
    });

    while let Some(event) = rx.recv().await {
        let msg = match &event {
            OrchestratorEvent::AssistantMessage(text) => OutgoingMessage {
                msg_type: "assistant_message".to_string(),
                content: Some(text.clone()),
                name: None,
                id: None,
                output: None,
                error: None,
            },
            OrchestratorEvent::ToolCallStart { name, id } => OutgoingMessage {
                msg_type: "tool_call_start".to_string(),
                content: None,
                name: Some(name.clone()),
                id: Some(id.clone()),
                output: None,
                error: None,
            },
            OrchestratorEvent::ToolCallResult { id, output } => OutgoingMessage {
                msg_type: "tool_call_result".to_string(),
                content: None,
                name: None,
                id: Some(id.clone()),
                output: Some(output.clone()),
                error: None,
            },
            OrchestratorEvent::Error(e) => OutgoingMessage {
                msg_type: "error".to_string(),
                content: None,
                name: None,
                id: None,
                output: None,
                error: Some(e.clone()),
            },
            OrchestratorEvent::Done => OutgoingMessage {
                msg_type: "done".to_string(),
                content: None,
                name: None,
                id: None,
                output: None,
                error: None,
            },
        };

        let json = serde_json::to_string(&msg).unwrap();
        if sender.send(WsMessage::Text(json.into())).await.is_err() {
            break;
        }

        if matches!(event, OrchestratorEvent::Done) {
            break;
        }
    }
}
