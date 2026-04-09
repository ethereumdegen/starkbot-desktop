use iced::widget::{button, column, container, text, Row};
use iced::{Element, Length};

use crate::theme::Theme;

#[derive(Debug, Clone)]
pub struct AppCard {
    pub id: String,
    pub name: String,
    pub description: String,
}

pub fn view<'a, M: Clone + 'a>(
    apps: &'a [AppCard],
    on_click: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let header = column![
        text("Apps").size(28).color(Theme::TEXT_PRIMARY),
        text("Select an app to get started")
            .size(14)
            .color(Theme::TEXT_SECONDARY),
    ]
    .spacing(4);

    let cards_per_row = 3;
    let mut grid = column![].spacing(12);

    for chunk in apps.chunks(cards_per_row) {
        let mut grid_row = Row::new().spacing(12);
        for card in chunk {
            let card_el = app_card(card, &on_click);
            grid_row = grid_row.push(card_el);
        }
        // Fill remaining slots with empty space
        for _ in chunk.len()..cards_per_row {
            grid_row = grid_row.push(container("").width(Length::FillPortion(1)));
        }
        grid = grid.push(grid_row);
    }

    container(column![header, grid].spacing(24).padding(30))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn app_card<'a, M: Clone + 'a>(
    card: &'a AppCard,
    on_click: &(impl Fn(String) -> M + 'a),
) -> Element<'a, M> {
    let id = card.id.clone();
    button(
        container(
            column![
                text(&card.name).size(16).color(Theme::TEXT_PRIMARY),
                text(&card.description).size(13).color(Theme::TEXT_SECONDARY),
            ]
            .spacing(6)
            .padding(16),
        )
        .width(Length::Fill)
        .style(|_theme| container::Style {
            background: Some(iced::Background::Color(Theme::BG_SURFACE)),
            border: iced::Border {
                radius: 10.0.into(),
                color: Theme::BORDER,
                width: 1.0,
            },
            ..Default::default()
        }),
    )
    .on_press(on_click(id))
    .width(Length::FillPortion(1))
    .padding(0)
    .style(|_theme, status| {
        let border_color = match status {
            button::Status::Hovered => Theme::ACCENT,
            _ => Theme::BORDER,
        };
        button::Style {
            background: None,
            border: iced::Border {
                radius: 10.0.into(),
                color: border_color,
                width: 0.0,
            },
            ..Default::default()
        }
    })
    .into()
}
