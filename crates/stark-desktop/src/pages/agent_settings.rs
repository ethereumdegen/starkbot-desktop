use iced::widget::{button, column, container, horizontal_rule, pick_list, row, scrollable, text, text_input};
use iced::{Element, Length};

use stark_core::data::config::AppConfig;
use stark_core::data::store::DataStore;
use crate::theme::Theme;

/// Well-known API key names shown as suggestions.
const RECOMMENDED_KEYS: &[(&str, &str)] = &[
    ("anthropic", "Anthropic (Claude)"),
    ("openai", "OpenAI (GPT)"),
    ("fal", "fal.ai (Image Generation)"),
];

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    ProviderChanged(String),
    ModelChanged(String),
    KeyValueChanged(usize, String),
    AddKey,
    NewKeyNameChanged(String),
    RemoveKey(usize),
    PickRecommended(String),
    Save,
    BrowseFiles,
}

/// A single API key entry being edited.
#[derive(Debug, Clone)]
pub struct KeyEntry {
    pub service: String,
    pub value: String,
}

pub struct SettingsState {
    pub config: AppConfig,
    pub store: DataStore,
    pub keys: Vec<KeyEntry>,
    pub new_key_name: String,
    pub status_message: Option<String>,
}

impl SettingsState {
    pub fn new(store: DataStore) -> Self {
        let config = AppConfig::load();
        let stored = store.list_api_keys();
        let keys: Vec<KeyEntry> = stored
            .into_iter()
            .map(|(service, value)| KeyEntry { service, value })
            .collect();
        Self {
            config,
            store,
            keys,
            new_key_name: String::new(),
            status_message: None,
        }
    }

    pub fn update(&mut self, message: SettingsMessage) {
        match message {
            SettingsMessage::ProviderChanged(p) => self.config.provider = p,
            SettingsMessage::ModelChanged(m) => self.config.model = m,
            SettingsMessage::KeyValueChanged(idx, val) => {
                if let Some(entry) = self.keys.get_mut(idx) {
                    entry.value = val;
                }
            }
            SettingsMessage::NewKeyNameChanged(name) => {
                self.new_key_name = name;
            }
            SettingsMessage::AddKey => {
                let name = self.new_key_name.trim().to_string();
                if !name.is_empty() && !self.keys.iter().any(|k| k.service == name) {
                    self.keys.push(KeyEntry {
                        service: name,
                        value: String::new(),
                    });
                    self.new_key_name.clear();
                }
            }
            SettingsMessage::PickRecommended(name) => {
                if !self.keys.iter().any(|k| k.service == name) {
                    self.keys.push(KeyEntry {
                        service: name,
                        value: String::new(),
                    });
                }
            }
            SettingsMessage::RemoveKey(idx) => {
                if idx < self.keys.len() {
                    let entry = self.keys.remove(idx);
                    let _ = self.store.delete_api_key(&entry.service);
                }
            }
            SettingsMessage::BrowseFiles => {
                let data_dir = dirs::data_dir()
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
                    .join("stark");
                let _ = open::that(&data_dir);
            }
            SettingsMessage::Save => {
                let mut errors = Vec::new();
                if let Err(e) = self.config.save() {
                    errors.push(format!("config: {e}"));
                }
                for entry in &self.keys {
                    if let Err(e) = self.store.set_api_key(&entry.service, &entry.value) {
                        errors.push(format!("{}: {e}", entry.service));
                    }
                }
                self.status_message = Some(if errors.is_empty() {
                    "Settings saved.".to_string()
                } else {
                    format!("Errors: {}", errors.join(", "))
                });
            }
        }
    }
}

const PROVIDERS: &[&str] = &["anthropic", "openai"];

fn models_for_provider(provider: &str) -> &'static [&'static str] {
    match provider {
        "anthropic" => &[
            "claude-sonnet-4-20250514",
            "claude-opus-4-20250514",
            "claude-haiku-35-20241022",
        ],
        "openai" => &["gpt-4o", "gpt-4o-mini", "o1-preview"],
        _ => &[],
    }
}

pub fn view(state: &SettingsState) -> Element<'_, SettingsMessage> {
    let provider_list: Vec<String> = PROVIDERS.iter().map(|s| s.to_string()).collect();
    let model_list: Vec<String> = models_for_provider(&state.config.provider)
        .iter()
        .map(|s| s.to_string())
        .collect();

    let status = if let Some(msg) = &state.status_message {
        text(msg.as_str()).size(13).color(Theme::SUCCESS)
    } else {
        text("").size(13)
    };

    // --- Provider / Model section ---
    let provider_section = column![
        text("Agent Settings").size(24).color(Theme::TEXT_PRIMARY),
        text("Provider").size(13).color(Theme::TEXT_SECONDARY),
        pick_list(provider_list, Some(state.config.provider.clone()), SettingsMessage::ProviderChanged)
            .width(300),
        text("Model").size(13).color(Theme::TEXT_SECONDARY),
        pick_list(model_list, Some(state.config.model.clone()), SettingsMessage::ModelChanged)
            .width(300),
    ]
    .spacing(8);

    // --- API Keys section ---
    let mut keys_col = column![
        text("API Keys").size(20).color(Theme::TEXT_PRIMARY),
        text("Add keys for the services your apps use. Keys are stored locally.")
            .size(13)
            .color(Theme::TEXT_SECONDARY),
    ]
    .spacing(8);

    // Existing key rows
    for (idx, entry) in state.keys.iter().enumerate() {
        let label = recommended_label(&entry.service);
        let key_row = row![
            column![
                text(label).size(14).color(Theme::TEXT_PRIMARY),
                text(&entry.service).size(11).color(Theme::TEXT_MUTED),
            ]
            .spacing(2)
            .width(180),
            text_input("Enter API key...", &entry.value)
                .on_input(move |v| SettingsMessage::KeyValueChanged(idx, v))
                .width(Length::Fill)
                .secure(true),
            button(text("Remove").size(12).color(Theme::ERROR))
                .on_press(SettingsMessage::RemoveKey(idx))
                .padding([4, 10])
                .style(|_theme, _status| button::Style {
                    background: None,
                    text_color: Theme::ERROR,
                    border: iced::Border {
                        radius: 4.0.into(),
                        color: Theme::BORDER,
                        width: 1.0,
                    },
                    ..Default::default()
                }),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);

        keys_col = keys_col.push(
            container(key_row.padding(10))
                .width(Length::Fill)
                .style(|_theme| container::Style {
                    background: Some(iced::Background::Color(Theme::BG_SURFACE)),
                    border: iced::Border {
                        radius: 6.0.into(),
                        color: Theme::BORDER,
                        width: 1.0,
                    },
                    ..Default::default()
                }),
        );
    }

    // Add new key row
    let add_row = row![
        text_input("Key name (e.g. MY_SERVICE_KEY)", &state.new_key_name)
            .on_input(SettingsMessage::NewKeyNameChanged)
            .on_submit(SettingsMessage::AddKey)
            .width(300),
        button(text("+ Add Key").size(13).color(iced::Color::WHITE))
            .on_press(SettingsMessage::AddKey)
            .padding([6, 14])
            .style(|_theme, _status| button::Style {
                background: Some(iced::Background::Color(Theme::ACCENT)),
                text_color: iced::Color::WHITE,
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);

    keys_col = keys_col.push(add_row);

    // Recommended keys quick-add
    let existing_names: Vec<&str> = state.keys.iter().map(|k| k.service.as_str()).collect();
    let missing: Vec<&(&str, &str)> = RECOMMENDED_KEYS
        .iter()
        .filter(|(name, _)| !existing_names.contains(name))
        .collect();

    if !missing.is_empty() {
        let mut rec_row = row![
            text("Quick add:").size(12).color(Theme::TEXT_MUTED),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);

        for (name, label) in missing {
            let name_owned = name.to_string();
            rec_row = rec_row.push(
                button(text(format!("+ {label}")).size(12).color(Theme::ACCENT))
                    .on_press(SettingsMessage::PickRecommended(name_owned))
                    .padding([4, 10])
                    .style(|_theme, _status| button::Style {
                        background: Some(iced::Background::Color(Theme::BG_INPUT)),
                        text_color: Theme::ACCENT,
                        border: iced::Border {
                            radius: 4.0.into(),
                            color: Theme::BORDER,
                            width: 1.0,
                        },
                        ..Default::default()
                    }),
            );
        }

        keys_col = keys_col.push(rec_row);
    }

    // --- Save ---
    let save_row = row![
        button(text("Save").size(14).color(iced::Color::WHITE))
            .on_press(SettingsMessage::Save)
            .padding([8, 24])
            .style(|_theme, _status| button::Style {
                background: Some(iced::Background::Color(Theme::ACCENT)),
                text_color: iced::Color::WHITE,
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        button(text("Browse Files").size(14).color(Theme::TEXT_SECONDARY))
            .on_press(SettingsMessage::BrowseFiles)
            .padding([8, 24])
            .style(|_theme, _status| button::Style {
                background: Some(iced::Background::Color(Theme::BG_SURFACE)),
                text_color: Theme::TEXT_SECONDARY,
                border: iced::Border {
                    radius: 6.0.into(),
                    color: Theme::BORDER,
                    width: 1.0,
                },
                ..Default::default()
            }),
        status,
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center);

    container(
        scrollable(
            column![
                provider_section,
                horizontal_rule(1),
                keys_col,
                horizontal_rule(1),
                save_row,
            ]
            .spacing(20)
            .padding(30),
        ),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Return a friendly label for a service name, falling back to the raw name.
fn recommended_label(service: &str) -> String {
    for (name, label) in RECOMMENDED_KEYS {
        if *name == service {
            return label.to_string();
        }
    }
    service.to_string()
}
