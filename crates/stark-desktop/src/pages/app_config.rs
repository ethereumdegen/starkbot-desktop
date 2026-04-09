use iced::widget::{column, container, row, text, Row};
use iced::{Element, Length};

use crate::app_runtime::AppInstance;
use crate::theme::Theme;

/// Pill colors for tool categories
fn tool_pill_color(name: &str) -> (iced::Color, iced::Color) {
    // (bg, text) — muted background, brighter text
    match name {
        "memory" => (
            iced::Color::from_rgba(0.95, 0.75, 0.25, 0.15),
            iced::Color::from_rgb(0.95, 0.75, 0.25),
        ),
        "web_fetch" => (
            iced::Color::from_rgba(0.36, 0.52, 0.98, 0.15),
            iced::Color::from_rgb(0.45, 0.60, 1.0),
        ),
        "read_file" => (
            iced::Color::from_rgba(0.95, 0.65, 0.25, 0.15),
            iced::Color::from_rgb(0.95, 0.65, 0.25),
        ),
        "bash" => (
            iced::Color::from_rgba(0.90, 0.30, 0.30, 0.15),
            iced::Color::from_rgb(0.90, 0.35, 0.35),
        ),
        "generate_image" | "evolve_logo" => (
            iced::Color::from_rgba(0.70, 0.40, 0.90, 0.15),
            iced::Color::from_rgb(0.70, 0.40, 0.90),
        ),
        _ => (
            iced::Color::from_rgba(0.60, 0.60, 0.66, 0.15),
            Theme::TEXT_SECONDARY,
        ),
    }
}

fn pill<'a, M: 'a>(label: &'a str, bg: iced::Color, fg: iced::Color) -> Element<'a, M> {
    container(text(label).size(12).color(fg))
        .padding([4, 10])
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                radius: 12.0.into(),
                color: fg.scale_alpha(0.3),
                width: 1.0,
            },
            ..Default::default()
        })
        .into()
}

fn pill_row<'a, M: 'a>(pills: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut r = Row::new().spacing(6);
    for p in pills {
        r = r.push(p);
    }
    r.wrap().into()
}

pub fn view<'a, M: 'a>(instance: &'a AppInstance) -> Element<'a, M> {
    let manifest = &instance.manifest;

    // Header
    let header = column![
        text(&manifest.app.name).size(24).color(Theme::TEXT_PRIMARY),
        text(format!("v{}", manifest.app.version))
            .size(13)
            .color(Theme::TEXT_MUTED),
        text(&manifest.app.description)
            .size(14)
            .color(Theme::TEXT_SECONDARY),
    ]
    .spacing(4);

    // Info section
    let info = container(
        column![
            text("App Info").size(16).color(Theme::TEXT_PRIMARY),
            row![
                text("ID: ").size(13).color(Theme::TEXT_MUTED),
                text(&manifest.app.id).size(13).color(Theme::TEXT_SECONDARY),
            ],
        ]
        .spacing(8)
        .padding(16),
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
    });

    // Tools section — pills
    let tool_names: Vec<&str> = instance.tool_registry.list().iter().map(|(n, _)| *n).collect();
    let tools_section = {
        let pills: Vec<Element<'a, M>> = tool_names
            .iter()
            .map(|name| {
                let (bg, fg) = tool_pill_color(name);
                pill(name, bg, fg)
            })
            .collect();

        container(
            column![
                row![
                    text("Tools").size(16).color(Theme::TEXT_PRIMARY),
                    text(format!("({})", tool_names.len()))
                        .size(13)
                        .color(Theme::TEXT_MUTED),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                pill_row(pills),
            ]
            .spacing(12)
            .padding(16),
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
        })
    };

    // Skills section — pills
    let skills_section = {
        let skill_names: Vec<&str> = instance
            .parsed_skills
            .iter()
            .map(|s| s.metadata.name.as_str())
            .collect();

        let skill_bg = iced::Color::from_rgba(0.30, 0.78, 0.48, 0.15);
        let skill_fg = Theme::SUCCESS;

        let skills_content: Element<'a, M> = if skill_names.is_empty() {
            text("No skills configured")
                .size(13)
                .color(Theme::TEXT_MUTED)
                .into()
        } else {
            let pills: Vec<Element<'a, M>> = skill_names
                .iter()
                .map(|name| pill(name, skill_bg, skill_fg))
                .collect();
            pill_row(pills)
        };

        container(
            column![
                row![
                    text("Skills").size(16).color(Theme::TEXT_PRIMARY),
                    text(format!("({})", skill_names.len()))
                        .size(13)
                        .color(Theme::TEXT_MUTED),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                skills_content,
            ]
            .spacing(12)
            .padding(16),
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
        })
    };

    container(
        column![header, info, tools_section, skills_section]
            .spacing(16)
            .padding(30),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
