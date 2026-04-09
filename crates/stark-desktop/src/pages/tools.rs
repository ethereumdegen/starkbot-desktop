use iced::widget::{column, container, row, text, Row};
use iced::{Color, Element, Length};

use crate::theme::Theme;
use stark_core::tools::registry::ToolRegistry;

/// Categorize a tool by its name
fn tool_category(name: &str) -> &'static str {
    match name {
        "memory" => "Memory",
        "web_fetch" => "Web",
        "read_file" => "Filesystem",
        "bash" => "Exec",
        "generate_image" | "evolve_logo" => "Media",
        _ => "System",
    }
}

/// Colors for each category: (pill_bg, pill_fg)
fn category_colors(category: &str) -> (Color, Color) {
    match category {
        "Memory" => (
            Color::from_rgba(0.95, 0.75, 0.25, 0.15),
            Color::from_rgb(0.95, 0.75, 0.25),
        ),
        "Web" => (
            Color::from_rgba(0.36, 0.52, 0.98, 0.15),
            Color::from_rgb(0.45, 0.60, 1.0),
        ),
        "Filesystem" => (
            Color::from_rgba(0.95, 0.65, 0.25, 0.15),
            Color::from_rgb(0.95, 0.65, 0.25),
        ),
        "Media" => (
            Color::from_rgba(0.70, 0.40, 0.90, 0.15),
            Color::from_rgb(0.70, 0.40, 0.90),
        ),
        "Exec" => (
            Color::from_rgba(0.90, 0.30, 0.30, 0.15),
            Color::from_rgb(0.90, 0.35, 0.35),
        ),
        _ => (
            Color::from_rgba(0.60, 0.60, 0.66, 0.15),
            Theme::TEXT_SECONDARY,
        ),
    }
}

fn category_pill<'a, M: 'a>(category: &'a str) -> Element<'a, M> {
    let (bg, fg) = category_colors(category);
    container(text(category).size(11).color(fg))
        .padding([2, 8])
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                radius: 10.0.into(),
                color: fg.scale_alpha(0.3),
                width: 1.0,
            },
            ..Default::default()
        })
        .into()
}

pub fn view<'a, Message: 'a>(registry: &'a ToolRegistry) -> Element<'a, Message> {
    let tools = registry.list();

    // Group tools by category
    let categories = ["Web", "Filesystem", "Exec", "Media", "Memory", "System"];

    let mut sections = column![].spacing(20);

    for cat in &categories {
        let cat_tools: Vec<_> = tools
            .iter()
            .filter(|(name, _)| tool_category(name) == *cat)
            .collect();

        if cat_tools.is_empty() {
            continue;
        }

        let (cat_bg, cat_fg) = category_colors(cat);

        // Category header with pill
        let cat_header = row![
            container(text(*cat).size(14).color(cat_fg))
                .padding([2, 8])
                .style(move |_theme| container::Style {
                    background: Some(iced::Background::Color(cat_bg)),
                    border: iced::Border {
                        radius: 10.0.into(),
                        color: cat_fg.scale_alpha(0.3),
                        width: 1.0,
                    },
                    ..Default::default()
                }),
            text(format!("{} tools", cat_tools.len()))
                .size(12)
                .color(Theme::TEXT_MUTED),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        // Tool cards as a wrapping row of pills with descriptions
        let mut tool_items = column![].spacing(6);
        for (name, description) in &cat_tools {
            let card = container(
                row![
                    container(text(*name).size(13).color(Theme::TEXT_PRIMARY))
                        .width(Length::Shrink),
                    text(*description).size(12).color(Theme::TEXT_MUTED),
                ]
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .padding(10),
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
            tool_items = tool_items.push(card);
        }

        sections = sections.push(column![cat_header, tool_items].spacing(8));
    }

    // Summary pills at top
    let mut summary_row = Row::new().spacing(6);
    for cat in &categories {
        let count = tools.iter().filter(|(n, _)| tool_category(n) == *cat).count();
        if count > 0 {
            summary_row = summary_row.push(category_pill::<Message>(cat));
        }
    }

    container(
        column![
            text("Tools").size(24).color(Theme::TEXT_PRIMARY),
            row![
                text(format!("{} tools registered", tools.len()))
                    .size(13)
                    .color(Theme::TEXT_SECONDARY),
                summary_row,
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
            sections,
        ]
        .spacing(16)
        .padding(30),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
