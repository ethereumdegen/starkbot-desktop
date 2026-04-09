use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// File-backed store for service API keys.
/// Keys are persisted in `<data_dir>/stark/apikeys.json`.
#[derive(Debug, Clone)]
pub struct DataStore {
    data_dir: PathBuf,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ApiKeys(BTreeMap<String, String>);

impl DataStore {
    pub fn new() -> Self {
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("stark");
        std::fs::create_dir_all(&data_dir).ok();
        Self { data_dir }
    }

    fn keys_path(&self) -> PathBuf {
        self.data_dir.join("apikeys.json")
    }

    fn load_keys(&self) -> ApiKeys {
        match std::fs::read_to_string(self.keys_path()) {
            Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
            Err(_) => ApiKeys::default(),
        }
    }

    fn save_keys(&self, keys: &ApiKeys) -> Result<(), String> {
        let json = serde_json::to_string_pretty(keys).map_err(|e| e.to_string())?;
        std::fs::write(self.keys_path(), json).map_err(|e| e.to_string())
    }

    pub fn get_api_key(&self, service: &str) -> Option<String> {
        self.load_keys().0.get(service).cloned()
    }

    pub fn list_api_keys(&self) -> Vec<(String, String)> {
        self.load_keys().0.into_iter().collect()
    }

    pub fn set_api_key(&self, service: &str, key: &str) -> Result<(), String> {
        let mut keys = self.load_keys();
        keys.0.insert(service.to_string(), key.to_string());
        self.save_keys(&keys)
    }

    pub fn delete_api_key(&self, service: &str) -> Result<bool, String> {
        let mut keys = self.load_keys();
        let existed = keys.0.remove(service).is_some();
        self.save_keys(&keys)?;
        Ok(existed)
    }
}
