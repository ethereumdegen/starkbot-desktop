use iced::widget::{button, column, container, row, text};
use iced::{Element, Length};

use stark_core::channels::manager::ChannelManager;
use crate::theme::Theme;

#[derive(Debug, Clone)]
pub enum ChannelsMessage {
    Toggle(String),
    ChannelStarted(String),
    ChannelStopped(String),
    ChannelError(String, String),
    CreateExternal,
    Delete(String),
}

pub struct ChannelsState {
    pub manager: ChannelManager,
}

impl ChannelsState {
    pub fn new() -> Self {
        Self {
            manager: ChannelManager::load(),
        }
    }
}

pub fn view(state: &ChannelsState) -> Element<'_, ChannelsMessage> {
    let channels = state.manager.list_channels();

    let mut channel_list = column![].spacing(8);

    if channels.is_empty() {
        channel_list = channel_list.push(
            container(
                column![
                    text("No channels configured")
                        .size(14)
                        .color(Theme::TEXT_MUTED),
                    text("Create an External channel to accept WebSocket commands")
                        .size(12)
                        .color(Theme::TEXT_MUTED),
                ]
                .spacing(4)
                .align_x(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding(30)
            .center_x(Length::Fill),
        );
    }

    for channel in channels {
        let is_running = state.manager.is_running(&channel.id);
        let id = channel.id.clone();
        let toggle_id = channel.id.clone();
        let delete_id = channel.id.clone();

        let status_color = if is_running {
            Theme::SUCCESS
        } else {
            Theme::TEXT_MUTED
        };
        let status_label = if is_running { "ON" } else { "OFF" };

        let type_pill = container(
            text(channel.channel_type.to_string().to_uppercase())
                .size(10)
                .color(Theme::BG_PRIMARY),
        )
        .padding([2, 8])
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(Theme::SUCCESS)),
            border: iced::Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

        let port_info = text(format!("Port {}", channel.port()))
            .size(12)
            .color(Theme::TEXT_MUTED);

        let toggle_btn = button(text(status_label).size(12).color(status_color))
            .on_press(ChannelsMessage::Toggle(toggle_id))
            .padding([4, 12])
            .style(move |_theme, _status| button::Style {
                background: Some(iced::Background::Color(Theme::BG_INPUT)),
                border: iced::Border {
                    radius: 4.0.into(),
                    color: status_color,
                    width: 1.0,
                },
                ..Default::default()
            });

        let delete_btn = button(text("Delete").size(11).color(Theme::ERROR))
            .on_press(ChannelsMessage::Delete(delete_id))
            .padding([4, 8])
            .style(|_theme, _status| button::Style {
                background: Some(iced::Background::Color(Theme::BG_INPUT)),
                border: iced::Border {
                    radius: 4.0.into(),
                    color: Theme::ERROR,
                    width: 1.0,
                },
                ..Default::default()
            });

        let card = container(
            row![
                column![
                    row![
                        text(&channel.name)
                            .size(15)
                            .color(Theme::TEXT_PRIMARY),
                        type_pill,
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                    port_info,
                ]
                .spacing(4)
                .width(Length::Fill),
                row![toggle_btn, delete_btn].spacing(6).align_y(iced::Alignment::Center),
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
        });

        let _ = id; // suppress warning
        channel_list = channel_list.push(card);
    }

    let add_btn = button(
        text("+ New External Channel")
            .size(13)
            .color(Theme::ACCENT),
    )
    .on_press(ChannelsMessage::CreateExternal)
    .padding([8, 16])
    .style(|_theme, _status| button::Style {
        background: Some(iced::Background::Color(Theme::BG_SURFACE)),
        border: iced::Border {
            radius: 6.0.into(),
            color: Theme::ACCENT,
            width: 1.0,
        },
        ..Default::default()
    });

    container(
        column![
            text("Channels").size(24).color(Theme::TEXT_PRIMARY),
            text(format!(
                "{} channel{} configured",
                channels.len(),
                if channels.len() == 1 { "" } else { "s" }
            ))
            .size(13)
            .color(Theme::TEXT_SECONDARY),
            channel_list,
            add_btn,
        ]
        .spacing(12)
        .padding(30),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
