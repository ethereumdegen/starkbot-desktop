use iced::widget::{button, column, container, row, text};
use iced::{Element, Length};

use stark_core::skills_engine::registry::SkillRegistry;
use crate::theme::Theme;

#[derive(Debug, Clone)]
pub enum SkillsMessage {
    ToggleSkill(usize),
    SelectSkill(usize),
}

pub struct SkillsState {
    pub registry: SkillRegistry,
    pub selected: Option<usize>,
}

impl SkillsState {
    pub fn new(skills_dir: &std::path::Path) -> Self {
        let mut registry = SkillRegistry::new();
        if let Err(e) = registry.load_from_directory(skills_dir) {
            eprintln!("Failed to load skills: {e}");
        }
        Self {
            registry,
            selected: None,
        }
    }

    pub fn from_parsed_skills(skills: &[stark_core::skills_engine::types::Skill]) -> Self {
        let mut registry = SkillRegistry::new();
        registry.skills = skills.to_vec();
        Self {
            registry,
            selected: None,
        }
    }

    pub fn update(&mut self, message: SkillsMessage) {
        match message {
            SkillsMessage::ToggleSkill(idx) => {
                if let Some(skill) = self.registry.skills.get_mut(idx) {
                    skill.metadata.enabled = !skill.metadata.enabled;
                }
            }
            SkillsMessage::SelectSkill(idx) => {
                self.selected = Some(idx);
            }
        }
    }
}

pub fn view(state: &SkillsState) -> Element<'_, SkillsMessage> {
    let mut skill_list = column![].spacing(8);

    for (idx, skill) in state.registry.skills.iter().enumerate() {
        let status_color = if skill.metadata.enabled {
            Theme::SUCCESS
        } else {
            Theme::TEXT_MUTED
        };
        let status_label = if skill.metadata.enabled {
            "ON"
        } else {
            "OFF"
        };

        let card = button(
            container(
                row![
                    column![
                        text(&skill.metadata.name)
                            .size(15)
                            .color(Theme::TEXT_PRIMARY),
                        text(&skill.metadata.description)
                            .size(13)
                            .color(Theme::TEXT_SECONDARY),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    button(text(status_label).size(12).color(status_color))
                        .on_press(SkillsMessage::ToggleSkill(idx))
                        .padding([4, 12])
                        .style(move |_theme, _status| button::Style {
                            background: Some(iced::Background::Color(Theme::BG_INPUT)),
                            border: iced::Border {
                                radius: 4.0.into(),
                                color: status_color,
                                width: 1.0,
                            },
                            ..Default::default()
                        }),
                ]
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .padding(12),
            )
            .width(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(iced::Background::Color(Theme::BG_SURFACE)),
                border: iced::Border {
                    radius: 8.0.into(),
                    color: Theme::BORDER,
                    width: 1.0,
                },
                ..Default::default()
            }),
        )
        .on_press(SkillsMessage::SelectSkill(idx))
        .width(Length::Fill)
        .padding(0)
        .style(|_theme, _status| button::Style {
            background: None,
            ..Default::default()
        });

        skill_list = skill_list.push(card);
    }

    let detail = if let Some(idx) = state.selected {
        if let Some(skill) = state.registry.skills.get(idx) {
            let tags_str = skill.metadata.tags.join(", ");
            let mut detail_col = column![
                text(&skill.metadata.name)
                    .size(18)
                    .color(Theme::TEXT_PRIMARY),
                text(format!("Tags: {tags_str}"))
                    .size(12)
                    .color(Theme::TEXT_MUTED),
            ]
            .spacing(8);

            if !skill.metadata.requires_api_keys.is_empty() {
                let keys_str = skill.metadata.requires_api_keys.join(", ");
                detail_col = detail_col.push(
                    text(format!("Requires API keys: {keys_str}"))
                        .size(12)
                        .color(Theme::WARNING),
                );
            }

            detail_col.push(
                container(text(&skill.body).size(13).color(Theme::TEXT_SECONDARY))
                    .padding(12)
                    .style(|_theme| container::Style {
                        background: Some(iced::Background::Color(Theme::BG_INPUT)),
                        border: iced::Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            )
        } else {
            column![]
        }
    } else {
        column![text("Select a skill to view details")
            .size(13)
            .color(Theme::TEXT_MUTED)]
    };

    container(
        row![
            column![
                text("Skills").size(24).color(Theme::TEXT_PRIMARY),
                text(format!("{} skills loaded", state.registry.skills.len()))
                    .size(13)
                    .color(Theme::TEXT_SECONDARY),
                skill_list,
            ]
            .spacing(12)
            .width(Length::FillPortion(1)),
            container(detail.padding(20))
                .width(Length::FillPortion(1))
                .height(Length::Fill),
        ]
        .spacing(20)
        .padding(30),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
