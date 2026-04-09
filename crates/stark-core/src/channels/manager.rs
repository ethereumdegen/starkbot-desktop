use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::oneshot;

use crate::data::config::AppConfig;
use crate::skills_engine::registry::SkillRegistry;
use crate::tools::registry::ToolRegistry;

use super::external::ExternalChannel;
use super::types::{ChannelConfig, ChannelType};

struct ChannelHandle {
    shutdown_tx: oneshot::Sender<()>,
}

pub struct ChannelManager {
    channels: Vec<ChannelConfig>,
    running: HashMap<String, ChannelHandle>,
    config_path: PathBuf,
}

impl ChannelManager {
    pub fn load() -> Self {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("starkbot");
        std::fs::create_dir_all(&config_dir).ok();
        let config_path = config_dir.join("channels.json");

        let channels = match std::fs::read_to_string(&config_path) {
            Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
            Err(_) => Vec::new(),
        };

        Self {
            channels,
            running: HashMap::new(),
            config_path,
        }
    }

    fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.channels).map_err(|e| e.to_string())?;
        std::fs::write(&self.config_path, json).map_err(|e| e.to_string())
    }

    pub fn create_channel(
        &mut self,
        channel_type: ChannelType,
        name: String,
        settings: HashMap<String, String>,
    ) -> Result<ChannelConfig, String> {
        let id = uuid::Uuid::new_v4().to_string();
        let config = ChannelConfig {
            id,
            channel_type,
            name,
            enabled: false,
            settings,
        };
        self.channels.push(config.clone());
        self.save()?;
        Ok(config)
    }

    pub fn delete_channel(&mut self, id: &str) -> Result<(), String> {
        // Stop if running
        if self.running.contains_key(id) {
            self.stop_channel(id);
        }
        let len_before = self.channels.len();
        self.channels.retain(|c| c.id != id);
        if self.channels.len() == len_before {
            return Err(format!("Channel not found: {id}"));
        }
        self.save()
    }

    pub fn update_channel(
        &mut self,
        id: &str,
        settings: HashMap<String, String>,
    ) -> Result<(), String> {
        let channel = self
            .channels
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("Channel not found: {id}"))?;
        channel.settings = settings;
        self.save()
    }

    pub fn list_channels(&self) -> &[ChannelConfig] {
        &self.channels
    }

    pub fn get_channel(&self, id: &str) -> Option<&ChannelConfig> {
        self.channels.iter().find(|c| c.id == id)
    }

    pub fn get_channel_mut(&mut self, id: &str) -> Option<&mut ChannelConfig> {
        self.channels.iter_mut().find(|c| c.id == id)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), String> {
        let channel = self
            .channels
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("Channel not found: {id}"))?;
        channel.enabled = enabled;
        self.save()
    }

    pub fn start_channel(
        &mut self,
        id: &str,
        tool_registry: Arc<ToolRegistry>,
        config: AppConfig,
        skill_registry: Arc<SkillRegistry>,
    ) -> Result<(), String> {
        if self.running.contains_key(id) {
            return Err("Channel is already running".to_string());
        }

        // Extract what we need before save
        let channel = self
            .channels
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("Channel not found: {id}"))?;
        channel.enabled = true;
        let channel_type = channel.channel_type.clone();
        let port = channel.port();

        self.save()?;

        let (shutdown_tx, shutdown_rx) = oneshot::channel();

        match channel_type {
            ChannelType::External => {
                let ext = ExternalChannel::new(
                    port,
                    tool_registry,
                    config,
                    skill_registry,
                );
                tokio::spawn(async move {
                    ext.run(shutdown_rx).await;
                });
            }
        }

        self.running.insert(id.to_string(), ChannelHandle { shutdown_tx });
        Ok(())
    }

    pub fn stop_channel(&mut self, id: &str) {
        if let Some(handle) = self.running.remove(id) {
            let _ = handle.shutdown_tx.send(());
        }
        if let Some(channel) = self.channels.iter_mut().find(|c| c.id == id) {
            channel.enabled = false;
            let _ = self.save();
        }
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running.contains_key(id)
    }
}
