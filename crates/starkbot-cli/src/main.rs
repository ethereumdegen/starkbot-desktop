use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::{Parser, Subcommand};

use clap::ValueEnum;

use stark_core::agent::context::AgentContext;
use stark_core::agent::orchestrator::{Orchestrator, OrchestratorEvent};
use stark_core::ai::claude::ClaudeClient;
use stark_core::ai::openai::OpenAiClient;
use stark_core::ai::types::AiProvider;
use stark_core::ai::types::{ChatMessage, MessageRole};
use stark_core::app_engine::dsl::parser::parse_dsl;
use stark_core::app_engine::manifest::AppManifest;
use stark_core::data::config::AppConfig;
use stark_core::data::store::DataStore;
use stark_core::skills_engine::loader::parse_skill;
use stark_core::skills_engine::registry::SkillRegistry;
use stark_core::tools::builtin;
use stark_core::tools::registry::ToolRegistry;

#[derive(Parser)]
#[command(name = "starkbot", about = "Stark AI assistant CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Interactive chat REPL
    Chat {
        /// Run within the context of an app (e.g. logo-creator, chat)
        #[arg(long)]
        app: Option<String>,
    },
    /// Run a one-shot prompt
    Run {
        /// The prompt to send
        prompt: String,
        /// Run within the context of an app (e.g. logo-creator, chat)
        #[arg(long)]
        app: Option<String>,
        /// Output format
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// List and inspect available apps
    Apps {
        #[command(subcommand)]
        action: AppsAction,
    },
    /// Manage configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Manage API keys
    ApiKeys {
        #[command(subcommand)]
        action: ApiKeysAction,
    },
    /// Manage skills
    Skills {
        #[command(subcommand)]
        action: SkillsAction,
    },
    /// Manage tools
    Tools {
        #[command(subcommand)]
        action: ToolsAction,
    },
    /// Parse and validate a .stark DSL file or inline DSL string
    Dsl {
        #[command(subcommand)]
        action: DslAction,
    },
    /// Manage channels (External WebSocket, etc.)
    Channels {
        #[command(subcommand)]
        action: ChannelsAction,
    },
}

#[derive(Clone, ValueEnum)]
enum OutputFormat {
    /// Human-readable output
    Text,
    /// JSON output (for programmatic use)
    Json,
}

#[derive(Subcommand)]
enum AppsAction {
    /// List all available apps
    List,
    /// Show details about a specific app
    Show {
        /// App ID (e.g. logo-creator)
        id: String,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Show current configuration
    Show,
    /// Set a configuration value
    Set {
        /// Config key (provider, model, max_tool_iterations)
        key: String,
        /// Value to set
        value: String,
    },
}

#[derive(Subcommand)]
enum ApiKeysAction {
    /// List stored API keys
    List,
    /// Set an API key for a service
    Set {
        /// Service name (e.g. anthropic, openai)
        service: String,
        /// The API key value
        key: String,
    },
    /// Delete an API key
    Delete {
        /// Service name to delete
        service: String,
    },
}

#[derive(Subcommand)]
enum SkillsAction {
    /// List all skills
    List,
    /// Show a skill's details
    Show { name: String },
    /// Enable a skill
    Enable { name: String },
    /// Disable a skill
    Disable { name: String },
}

#[derive(Subcommand)]
enum ToolsAction {
    /// List all registered tools
    List,
}

#[derive(Subcommand)]
enum DslAction {
    /// Parse a .stark file or inline DSL and report errors
    Parse {
        /// Path to a .stark file, or inline DSL string if --inline is used
        input: String,
        /// Treat input as an inline DSL string instead of a file path
        #[arg(long)]
        inline: bool,
        /// Output format
        #[arg(long, value_enum, default_value_t = DslOutputFormat::Text)]
        format: DslOutputFormat,
    },
}

#[derive(Subcommand)]
enum ChannelsAction {
    /// List all channels
    List,
    /// Create a new channel
    Create {
        /// Channel type (e.g. external)
        #[arg(value_name = "TYPE")]
        channel_type: String,
        /// Channel name
        #[arg(long, default_value = "External")]
        name: String,
        /// Port for external channels
        #[arg(long, default_value = "9848")]
        port: String,
    },
    /// Delete a channel
    Delete {
        /// Channel ID
        id: String,
    },
    /// Enable a channel
    Enable {
        /// Channel ID
        id: String,
    },
    /// Disable a channel
    Disable {
        /// Channel ID
        id: String,
    },
}

#[derive(Clone, ValueEnum)]
enum DslOutputFormat {
    /// Human-readable output
    Text,
    /// JSON output (for programmatic use)
    Json,
}

// --- App loading ---

fn apps_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("stark")
        .join("apps")
}

fn find_app_dir(app_id: &str) -> Result<PathBuf, String> {
    let dir = apps_dir().join(app_id);
    if dir.join("app.toml").exists() {
        return Ok(dir);
    }
    Err(format!(
        "App '{}' not found. Run the desktop app once to seed apps, or check `starkbot apps list`.",
        app_id
    ))
}

fn load_app_manifest(app_dir: &Path) -> Result<AppManifest, String> {
    let manifest_path = app_dir.join("app.toml");
    let content = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Failed to read {}: {e}", manifest_path.display()))?;
    AppManifest::from_toml(&content).map_err(|e| format!("Failed to parse manifest: {e}"))
}

fn build_app_system_prompt(manifest: &AppManifest, app_dir: &Path) -> String {
    let mut prompt = manifest.agent.system_prompt.clone();

    for skill_path in &manifest.agent.skills {
        let full_path = app_dir.join(skill_path);
        if let Ok(content) = std::fs::read_to_string(&full_path) {
            if let Ok(skill) = parse_skill(&content, &full_path.to_string_lossy()) {
                if skill.metadata.enabled {
                    prompt.push_str("\n\n");
                    prompt.push_str(&skill.body);
                }
            }
        }
    }

    prompt
}

fn build_app_tool_registry(manifest: &AppManifest, _base_registry: &ToolRegistry) -> Arc<ToolRegistry> {
    // The base registry may not have image tools registered.
    // Build a full registry with image tools, then filter.
    let data_store = DataStore::new();
    let mut full = ToolRegistry::new();
    full.register(Arc::new(
        builtin::generate_image::GenerateImageTool::new(data_store.clone()),
    ));
    full.register(Arc::new(
        builtin::generate_image::EvolveLogoTool::new(data_store),
    ));

    if manifest.agent.tools.is_empty() {
        // No tool filter — return all tools
        Arc::new(full)
    } else {
        Arc::new(full.filtered(&manifest.agent.tools))
    }
}

// --- Provider + prompt helpers ---

fn build_provider(config: &AppConfig, store: &DataStore) -> Arc<dyn AiProvider> {
    match config.provider.as_str() {
        "openai" => Arc::new(OpenAiClient::new(
            store.get_api_key("openai").unwrap_or_default(),
            config.model.clone(),
        )),
        _ => Arc::new(ClaudeClient::new(
            store.get_api_key("anthropic").unwrap_or_default(),
            config.model.clone(),
        )),
    }
}

fn build_system_prompt(registry: &SkillRegistry) -> String {
    let mut s = "You are Starkbot, a helpful AI assistant with tool-calling capabilities.".to_string();
    for skill in registry.enabled_skills() {
        s.push_str("\n\n");
        s.push_str(&skill.body);
    }
    s
}

// --- Run prompt ---

async fn run_prompt(
    prompt: &str,
    config: &AppConfig,
    store: &DataStore,
    system_prompt: &str,
    tool_registry: Arc<ToolRegistry>,
    context: &mut AgentContext,
    json_output: bool,
) {
    context.add_message(ChatMessage {
        role: MessageRole::User,
        content: prompt.to_string(),
        tool_call_id: None,
        tool_calls: None,
    });

    let provider = build_provider(config, store);
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let orchestrator = Orchestrator::new(provider, tool_registry, config.max_tool_iterations);

    let mut ctx = AgentContext::new("cli".to_string(), system_prompt.to_string());
    ctx.messages = context.messages.clone();

    tokio::spawn(async move {
        orchestrator.run(&mut ctx, tx).await;
    });

    let mut final_content = String::new();
    let mut tool_calls_log: Vec<serde_json::Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    while let Some(ev) = rx.recv().await {
        match ev {
            OrchestratorEvent::AssistantMessage(content) => {
                if !json_output {
                    println!("{content}");
                }
                final_content = content.clone();
                context.add_message(ChatMessage {
                    role: MessageRole::Assistant,
                    content,
                    tool_call_id: None,
                    tool_calls: None,
                });
            }
            OrchestratorEvent::ToolCallStart { name, id } => {
                if !json_output {
                    eprintln!("[tool] {name} ({id})");
                }
                tool_calls_log.push(serde_json::json!({
                    "tool": name,
                    "id": id,
                }));
            }
            OrchestratorEvent::ToolCallResult { id, output } => {
                if !json_output {
                    let truncated = if output.len() > 500 {
                        format!("{}...", &output[..500])
                    } else {
                        output.clone()
                    };
                    eprintln!("[result] {truncated}");
                }
                // Update the last tool call entry with the result
                if let Some(last) = tool_calls_log.iter_mut().rev().find(|tc| tc["id"] == id) {
                    last["output"] = serde_json::Value::String(output);
                }
            }
            OrchestratorEvent::Error(e) => {
                if !json_output {
                    eprintln!("Error: {e}");
                }
                errors.push(e);
            }
            OrchestratorEvent::Done => {}
        }
    }

    if json_output {
        let result = serde_json::json!({
            "ok": errors.is_empty(),
            "content": final_content,
            "tool_calls": tool_calls_log,
            "errors": errors,
        });
        println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
    }
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let config = AppConfig::load();
    let store = DataStore::new();
    let skills_dir = std::path::PathBuf::from("skills");
    let mut skill_registry = SkillRegistry::new();
    if let Err(e) = skill_registry.load_from_directory(&skills_dir) {
        eprintln!("Warning: failed to load skills: {e}");
    }
    let base_tool_registry = Arc::new(ToolRegistry::new());

    match cli.command {
        Commands::Chat { app } => {
            let (system_prompt, tool_registry) = if let Some(app_id) = &app {
                match find_app_dir(app_id) {
                    Ok(app_dir) => {
                        let manifest = match load_app_manifest(&app_dir) {
                            Ok(m) => m,
                            Err(e) => {
                                eprintln!("Error: {e}");
                                std::process::exit(1);
                            }
                        };
                        let prompt = build_app_system_prompt(&manifest, &app_dir);
                        let tools = build_app_tool_registry(&manifest, &base_tool_registry);
                        eprintln!("Loaded app: {} ({})", manifest.app.name, app_id);
                        eprintln!("Tools: {}", manifest.agent.tools.join(", "));
                        (prompt, tools)
                    }
                    Err(e) => {
                        eprintln!("Error: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                (build_system_prompt(&skill_registry), base_tool_registry.clone())
            };

            println!("Starkbot CLI — type 'exit' or Ctrl-C to quit");
            let mut context = AgentContext::new("cli-session".to_string(), system_prompt.clone());

            loop {
                print!("> ");
                io::stdout().flush().unwrap();

                let mut input = String::new();
                if io::stdin().read_line(&mut input).is_err() || input.trim().is_empty() {
                    continue;
                }
                let input = input.trim();
                if input == "exit" || input == "quit" {
                    break;
                }

                run_prompt(
                    input,
                    &config,
                    &store,
                    &system_prompt,
                    tool_registry.clone(),
                    &mut context,
                    false,
                )
                .await;
            }
        }
        Commands::Run { prompt, app, format } => {
            let json_output = matches!(format, OutputFormat::Json);

            let (system_prompt, tool_registry) = if let Some(app_id) = &app {
                match find_app_dir(app_id) {
                    Ok(app_dir) => {
                        let manifest = match load_app_manifest(&app_dir) {
                            Ok(m) => m,
                            Err(e) => {
                                if json_output {
                                    println!("{}", serde_json::json!({"ok": false, "error": e}));
                                } else {
                                    eprintln!("Error: {e}");
                                }
                                std::process::exit(1);
                            }
                        };
                        let prompt = build_app_system_prompt(&manifest, &app_dir);
                        let tools = build_app_tool_registry(&manifest, &base_tool_registry);
                        if !json_output {
                            eprintln!("App: {} ({})", manifest.app.name, app_id);
                        }
                        (prompt, tools)
                    }
                    Err(e) => {
                        if json_output {
                            println!("{}", serde_json::json!({"ok": false, "error": e}));
                        } else {
                            eprintln!("Error: {e}");
                        }
                        std::process::exit(1);
                    }
                }
            } else {
                (build_system_prompt(&skill_registry), base_tool_registry)
            };

            let mut context = AgentContext::new("cli-oneshot".to_string(), system_prompt.clone());
            run_prompt(
                &prompt,
                &config,
                &store,
                &system_prompt,
                tool_registry,
                &mut context,
                json_output,
            )
            .await;
        }
        Commands::Apps { action } => match action {
            AppsAction::List => {
                let dir = apps_dir();
                if !dir.exists() {
                    println!("No apps found. Run the desktop app once to seed default apps.");
                    println!("Apps directory: {}", dir.display());
                    return;
                }
                let entries = match std::fs::read_dir(&dir) {
                    Ok(e) => e,
                    Err(e) => {
                        eprintln!("Failed to read apps directory: {e}");
                        return;
                    }
                };
                let mut found = false;
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() && path.join("app.toml").exists() {
                        if let Ok(manifest) = load_app_manifest(&path) {
                            found = true;
                            println!(
                                "{} — {} (tools: {})",
                                manifest.app.id,
                                manifest.app.description,
                                manifest.agent.tools.join(", ")
                            );
                        }
                    }
                }
                if !found {
                    println!("No apps found in {}", dir.display());
                }
            }
            AppsAction::Show { id } => {
                match find_app_dir(&id) {
                    Ok(app_dir) => match load_app_manifest(&app_dir) {
                        Ok(manifest) => {
                            println!("Name: {}", manifest.app.name);
                            println!("ID: {}", manifest.app.id);
                            println!("Version: {}", manifest.app.version);
                            println!("Description: {}", manifest.app.description);
                            println!("Tools: {}", manifest.agent.tools.join(", "));
                            println!("Skills: {}", manifest.agent.skills.join(", "));
                            println!("---");
                            println!("System prompt:");
                            println!("{}", manifest.agent.system_prompt);
                        }
                        Err(e) => eprintln!("Error: {e}"),
                    },
                    Err(e) => eprintln!("Error: {e}"),
                }
            }
        },
        Commands::Config { action } => match action {
            ConfigAction::Show => {
                println!("provider: {}", config.provider);
                println!("model: {}", config.model);
                println!("max_tool_iterations: {}", config.max_tool_iterations);
            }
            ConfigAction::Set { key, value } => {
                let mut cfg = config;
                match key.as_str() {
                    "provider" => cfg.provider = value,
                    "model" => cfg.model = value,
                    "max_tool_iterations" => {
                        cfg.max_tool_iterations = value.parse().unwrap_or_else(|_| {
                            eprintln!("Invalid number, using default");
                            25
                        });
                    }
                    _ => {
                        eprintln!("Unknown config key: {key}");
                        eprintln!("Valid keys: provider, model, max_tool_iterations");
                        eprintln!("For API keys, use: starkbot api-keys set <service> <key>");
                        std::process::exit(1);
                    }
                }
                match cfg.save() {
                    Ok(_) => println!("Config saved."),
                    Err(e) => eprintln!("Failed to save config: {e}"),
                }
            }
        },
        Commands::ApiKeys { action } => match action {
            ApiKeysAction::List => {
                let keys = store.list_api_keys();
                if keys.is_empty() {
                    println!("No API keys stored.");
                } else {
                    for (service, key) in keys {
                        let masked = if key.len() > 8 {
                            format!("{}...{}", &key[..4], &key[key.len()-4..])
                        } else {
                            "***".to_string()
                        };
                        println!("{service}: {masked}");
                    }
                }
            }
            ApiKeysAction::Set { service, key } => {
                match store.set_api_key(&service, &key) {
                    Ok(_) => println!("API key for '{service}' saved."),
                    Err(e) => eprintln!("Failed to save API key: {e}"),
                }
            }
            ApiKeysAction::Delete { service } => {
                match store.delete_api_key(&service) {
                    Ok(true) => println!("API key for '{service}' deleted."),
                    Ok(false) => println!("No API key found for '{service}'."),
                    Err(e) => eprintln!("Failed to delete API key: {e}"),
                }
            }
        },
        Commands::Skills { action } => match action {
            SkillsAction::List => {
                if skill_registry.skills.is_empty() {
                    println!("No skills loaded.");
                } else {
                    for skill in &skill_registry.skills {
                        let status = if skill.metadata.enabled { "ON" } else { "OFF" };
                        println!("[{status}] {} — {}", skill.metadata.name, skill.metadata.description);
                    }
                }
            }
            SkillsAction::Show { name } => {
                match skill_registry.skills.iter().find(|s| s.metadata.name == name) {
                    Some(skill) => {
                        println!("Name: {}", skill.metadata.name);
                        println!("Description: {}", skill.metadata.description);
                        println!("Tags: {}", skill.metadata.tags.join(", "));
                        println!("Enabled: {}", skill.metadata.enabled);
                        println!("---");
                        println!("{}", skill.body);
                    }
                    None => eprintln!("Skill not found: {name}"),
                }
            }
            SkillsAction::Enable { name } => {
                match skill_registry.skills.iter_mut().find(|s| s.metadata.name == name) {
                    Some(skill) => {
                        skill.metadata.enabled = true;
                        println!("Enabled: {name}");
                    }
                    None => eprintln!("Skill not found: {name}"),
                }
            }
            SkillsAction::Disable { name } => {
                match skill_registry.skills.iter_mut().find(|s| s.metadata.name == name) {
                    Some(skill) => {
                        skill.metadata.enabled = false;
                        println!("Disabled: {name}");
                    }
                    None => eprintln!("Skill not found: {name}"),
                }
            }
        },
        Commands::Tools { action } => match action {
            ToolsAction::List => {
                let tools = base_tool_registry.list();
                if tools.is_empty() {
                    println!("No tools registered.");
                } else {
                    for (name, desc) in tools {
                        println!("{name} — {desc}");
                    }
                }
            }
        },
        Commands::Dsl { action } => match action {
            DslAction::Parse { input, inline, format } => {
                let source = if inline {
                    input.clone()
                } else {
                    match std::fs::read_to_string(&input) {
                        Ok(s) => s,
                        Err(e) => {
                            match format {
                                DslOutputFormat::Json => {
                                    println!("{}", serde_json::json!({
                                        "ok": false,
                                        "error": format!("Failed to read file: {e}"),
                                    }));
                                }
                                DslOutputFormat::Text => {
                                    eprintln!("Failed to read file '{}': {e}", input);
                                }
                            }
                            std::process::exit(1);
                        }
                    }
                };

                match parse_dsl(&source) {
                    Ok(nodes) => {
                        match format {
                            DslOutputFormat::Json => {
                                println!("{}", serde_json::json!({
                                    "ok": true,
                                    "node_count": nodes.len(),
                                }));
                            }
                            DslOutputFormat::Text => {
                                println!("OK — parsed {} top-level node(s)", nodes.len());
                            }
                        }
                    }
                    Err(e) => {
                        match format {
                            DslOutputFormat::Json => {
                                println!("{}", serde_json::json!({
                                    "ok": false,
                                    "error": e.to_string(),
                                }));
                            }
                            DslOutputFormat::Text => {
                                eprintln!("{e}");
                            }
                        }
                        std::process::exit(1);
                    }
                }
            }
        },
        Commands::Channels { action } => {
            use stark_core::channels::manager::ChannelManager;
            use stark_core::channels::types::ChannelType;
            let mut manager = ChannelManager::load();
            match action {
                ChannelsAction::List => {
                    let channels = manager.list_channels();
                    if channels.is_empty() {
                        println!("No channels configured.");
                    } else {
                        for ch in channels {
                            let status = if ch.enabled { "enabled" } else { "disabled" };
                            println!(
                                "{} — {} ({}) [{}] port={}",
                                ch.id, ch.name, ch.channel_type, status, ch.port()
                            );
                        }
                    }
                }
                ChannelsAction::Create { channel_type, name, port } => {
                    let ct: ChannelType = match channel_type.parse() {
                        Ok(t) => t,
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    };
                    let mut settings = std::collections::HashMap::new();
                    settings.insert("port".to_string(), port);
                    match manager.create_channel(ct, name, settings) {
                        Ok(ch) => println!("Created channel: {} ({})", ch.id, ch.name),
                        Err(e) => {
                            eprintln!("Failed to create channel: {e}");
                            std::process::exit(1);
                        }
                    }
                }
                ChannelsAction::Delete { id } => {
                    match manager.delete_channel(&id) {
                        Ok(_) => println!("Deleted channel: {id}"),
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    }
                }
                ChannelsAction::Enable { id } => {
                    match manager.set_enabled(&id, true) {
                        Ok(_) => println!("Enabled channel: {id}"),
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    }
                }
                ChannelsAction::Disable { id } => {
                    match manager.set_enabled(&id, false) {
                        Ok(_) => println!("Disabled channel: {id}"),
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    }
                }
            }
        },
    }
}
