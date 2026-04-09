use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum StateValue {
    String(String),
    Bool(bool),
    Number(f64),
    List(Vec<HashMap<String, StateValue>>),
}

impl StateValue {
    pub fn as_str(&self) -> &str {
        match self {
            StateValue::String(s) => s.as_str(),
            _ => "",
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            StateValue::Bool(b) => *b,
            StateValue::String(s) => !s.is_empty(),
            StateValue::Number(n) => *n != 0.0,
            StateValue::List(l) => !l.is_empty(),
        }
    }

    pub fn as_list(&self) -> &[HashMap<String, StateValue>] {
        match self {
            StateValue::List(l) => l,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppState {
    fields: HashMap<String, StateValue>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            fields: HashMap::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&StateValue> {
        self.fields.get(key)
    }

    pub fn get_str(&self, key: &str) -> &str {
        self.fields
            .get(key)
            .map(|v| v.as_str())
            .unwrap_or("")
    }

    pub fn get_bool(&self, key: &str) -> bool {
        self.fields
            .get(key)
            .map(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub fn get_list(&self, key: &str) -> &[HashMap<String, StateValue>] {
        self.fields
            .get(key)
            .map(|v| v.as_list())
            .unwrap_or(&[])
    }

    pub fn set(&mut self, key: String, value: StateValue) {
        self.fields.insert(key, value);
    }

    pub fn set_str(&mut self, key: String, value: String) {
        self.fields.insert(key, StateValue::String(value));
    }

    pub fn set_bool(&mut self, key: String, value: bool) {
        self.fields.insert(key, StateValue::Bool(value));
    }

    pub fn push_to_list(&mut self, key: &str, item: HashMap<String, StateValue>) {
        let list = self
            .fields
            .entry(key.to_string())
            .or_insert_with(|| StateValue::List(Vec::new()));
        if let StateValue::List(l) = list {
            l.push(item);
        }
    }
}
