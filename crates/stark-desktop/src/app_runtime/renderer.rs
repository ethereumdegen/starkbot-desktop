use std::collections::HashMap;

use iced::widget::{
    button, column, container, image, row, rule, scrollable, text, text_input,
    markdown,
};
use iced::{Element, Length};

use stark_core::app_engine::dsl::ast::*;

use crate::theme::Theme;

use super::state::{AppState, StateValue};
use super::types::AppMessage;

/// Custom markdown viewer that renders images inline.
pub struct ImageViewer<'a> {
    pub image_cache: &'a HashMap<String, iced::widget::image::Handle>,
}

impl<'a> markdown::Viewer<'a, AppMessage> for ImageViewer<'a> {
    fn on_link_click(url: markdown::Uri) -> AppMessage {
        AppMessage::OpenUrl(url)
    }

    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a markdown::Uri,
        title: &'a str,
        _alt: &markdown::Text,
    ) -> Element<'a, AppMessage> {
        if let Some(handle) = self.image_cache.get(url.as_str()) {
            container(
                image(handle.clone())
                    .width(Length::Fill),
            )
            .max_width(600)
            .padding(settings.spacing.0)
            .into()
        } else {
            // Image not yet loaded — show placeholder
            let label = if title.is_empty() {
                format!("Loading image...")
            } else {
                format!("Loading: {title}")
            };
            text(label)
                .size(12)
                .color(Theme::TEXT_MUTED)
                .into()
        }
    }
}

pub fn render<'a>(
    nodes: &[DslNode],
    state: &AppState,
    scope: Option<&HashMap<String, StateValue>>,
    md_cache: &'a [Vec<iced::widget::markdown::Item>],
    image_cache: &'a HashMap<String, iced::widget::image::Handle>,
) -> Vec<Element<'a, AppMessage>> {
    nodes
        .iter()
        .flat_map(|node| render_node(node, state, scope, md_cache, image_cache))
        .collect()
}

fn render_node<'a>(
    node: &DslNode,
    state: &AppState,
    scope: Option<&HashMap<String, StateValue>>,
    md_cache: &'a [Vec<iced::widget::markdown::Item>],
    image_cache: &'a HashMap<String, iced::widget::image::Handle>,
) -> Vec<Element<'a, AppMessage>> {
    match node {
        DslNode::Widget {
            widget_type,
            props,
            children,
        } => {
            vec![render_widget(widget_type, props, children, state, scope, md_cache, image_cache)]
        }
        DslNode::ForLoop {
            item,
            collection,
            body,
        } => {
            let items = state.get_list(collection);
            items
                .iter()
                .enumerate()
                .flat_map(|(idx, item_data)| {
                    let mut scoped = item_data.clone();
                    // Merge parent scope if present
                    if let Some(parent) = scope {
                        for (k, v) in parent {
                            if !scoped.contains_key(k) {
                                scoped.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    // Store the item name prefix for field access
                    let mut prefixed = HashMap::new();
                    for (k, v) in &scoped {
                        prefixed.insert(format!("{item}.{k}"), v.clone());
                    }
                    // Merge prefixed into scope
                    for (k, v) in item_data {
                        prefixed.insert(format!("{item}.{k}"), v.clone());
                    }
                    // Store loop index for markdown cache lookup
                    prefixed.insert(
                        "__loop_index".to_string(),
                        StateValue::String(idx.to_string()),
                    );
                    render(body, state, Some(&prefixed), md_cache, image_cache)
                })
                .collect()
        }
        DslNode::Conditional {
            condition,
            then_body,
            else_body,
        } => {
            let cond_val = if let Some(scope) = scope {
                scope
                    .get(condition.as_str())
                    .map(|v| v.as_bool())
                    .unwrap_or_else(|| state.get_bool(condition))
            } else {
                state.get_bool(condition)
            };

            if cond_val {
                render(then_body, state, scope, md_cache, image_cache)
            } else {
                render(else_body, state, scope, md_cache, image_cache)
            }
        }
    }
}

fn resolve_value(
    expr: &ValueExpr,
    state: &AppState,
    scope: Option<&HashMap<String, StateValue>>,
) -> String {
    match expr {
        ValueExpr::Literal(s) => s.clone(),
        ValueExpr::StateRef(key) => {
            if let Some(scope) = scope {
                if let Some(val) = scope.get(key.as_str()) {
                    return val.as_str().to_string();
                }
            }
            state.get_str(key).to_string()
        }
        ValueExpr::FieldAccess(obj, field) => {
            let full_key = format!("{obj}.{field}");
            if let Some(scope) = scope {
                if let Some(val) = scope.get(full_key.as_str()) {
                    return val.as_str().to_string();
                }
            }
            state.get_str(&full_key).to_string()
        }
    }
}

fn resolve_color(name: &str) -> iced::Color {
    match name {
        "text_primary" => Theme::TEXT_PRIMARY,
        "text_secondary" => Theme::TEXT_SECONDARY,
        "text_muted" => Theme::TEXT_MUTED,
        "accent" => Theme::ACCENT,
        "bg_surface" => Theme::BG_SURFACE,
        "bg_sidebar" => Theme::BG_SIDEBAR,
        "bg_primary" => Theme::BG_PRIMARY,
        "bg_input" => Theme::BG_INPUT,
        "border" => Theme::BORDER,
        "success" => Theme::SUCCESS,
        "error" => Theme::ERROR,
        "warning" => Theme::WARNING,
        "white" => iced::Color::WHITE,
        "black" => iced::Color::BLACK,
        _ => Theme::TEXT_PRIMARY,
    }
}

fn resolve_padding(p: &Padding) -> iced::Padding {
    match p {
        Padding::Uniform(n) => iced::Padding::from(*n),
        Padding::Axes(v, h) => iced::Padding::from([*v, *h]),
        Padding::Full(t, r, b, l) => iced::Padding {
            top: *t,
            right: *r,
            bottom: *b,
            left: *l,
        },
    }
}

fn render_widget<'a>(
    widget_type: &WidgetType,
    props: &[Property],
    children: &[DslNode],
    state: &AppState,
    scope: Option<&HashMap<String, StateValue>>,
    md_cache: &'a [Vec<iced::widget::markdown::Item>],
    image_cache: &'a HashMap<String, iced::widget::image::Handle>,
) -> Element<'a, AppMessage> {
    match widget_type {
        WidgetType::Column => {
            let child_elements = render(children, state, scope, md_cache, image_cache);
            let mut col = iced::widget::Column::new();
            for child in child_elements {
                col = col.push(child);
            }
            for prop in props {
                match prop {
                    Property::Spacing(s) => col = col.spacing(*s),
                    Property::Padding(p) => col = col.padding(resolve_padding(p)),
                    Property::Fill => {
                        col = col.width(Length::Fill).height(Length::Fill);
                    }
                    Property::FillWidth => {
                        col = col.width(Length::Fill);
                    }
                    Property::Align(a) => {
                        col = col.align_x(match a {
                            Alignment::Start => iced::Alignment::Start,
                            Alignment::Center => iced::Alignment::Center,
                            Alignment::End => iced::Alignment::End,
                        });
                    }
                    _ => {}
                }
            }
            col.into()
        }

        WidgetType::Row => {
            let child_elements = render(children, state, scope, md_cache, image_cache);
            let mut r = iced::widget::Row::new();
            for child in child_elements {
                r = r.push(child);
            }
            for prop in props {
                match prop {
                    Property::Spacing(s) => r = r.spacing(*s),
                    Property::Padding(p) => r = r.padding(resolve_padding(p)),
                    Property::Fill => {
                        r = r.width(Length::Fill).height(Length::Fill);
                    }
                    Property::FillWidth => {
                        r = r.width(Length::Fill);
                    }
                    Property::Align(a) => {
                        r = r.align_y(match a {
                            Alignment::Start => iced::Alignment::Start,
                            Alignment::Center => iced::Alignment::Center,
                            Alignment::End => iced::Alignment::End,
                        });
                    }
                    _ => {}
                }
            }
            r.into()
        }

        WidgetType::Container => {
            let child_elements = render(children, state, scope, md_cache, image_cache);
            let inner: Element<'a, AppMessage> = if child_elements.len() == 1 {
                child_elements.into_iter().next().unwrap()
            } else {
                let mut col = iced::widget::Column::new();
                for child in child_elements {
                    col = col.push(child);
                }
                col.into()
            };

            let mut ctr = container(inner);
            let mut bg_color = None;
            let mut radius_val = 0.0f32;

            for prop in props {
                match prop {
                    Property::Padding(p) => ctr = ctr.padding(resolve_padding(p)),
                    Property::Fill => {
                        ctr = ctr.width(Length::Fill).height(Length::Fill);
                    }
                    Property::FillWidth => {
                        ctr = ctr.width(Length::Fill);
                    }
                    Property::Bg(c) => bg_color = Some(resolve_color(c)),
                    Property::Radius(r) => radius_val = *r,
                    _ => {}
                }
            }

            if bg_color.is_some() || radius_val > 0.0 {
                let bg = bg_color;
                let radius = radius_val;
                ctr = ctr.style(move |_theme| container::Style {
                    background: bg.map(iced::Background::Color),
                    border: iced::Border {
                        radius: radius.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            }

            ctr.into()
        }

        WidgetType::Scrollable => {
            let child_elements = render(children, state, scope, md_cache, image_cache);
            let mut col = iced::widget::Column::new();
            for child in child_elements {
                col = col.push(child);
            }

            let mut has_fill = false;
            for prop in props {
                match prop {
                    Property::Spacing(s) => col = col.spacing(*s),
                    Property::Padding(p) => col = col.padding(resolve_padding(p)),
                    Property::Fill => has_fill = true,
                    _ => {}
                }
            }

            let mut sc = scrollable(col).width(Length::Fill);
            if has_fill {
                sc = sc.height(Length::Fill);
            }
            sc.into()
        }

        WidgetType::Text => {
            let mut content = String::new();
            let mut size = 14.0f32;
            let mut color = Theme::TEXT_PRIMARY;

            for prop in props {
                match prop {
                    Property::Content(expr) => {
                        content = resolve_value(expr, state, scope);
                    }
                    Property::Size(s) => size = *s,
                    Property::Color(c) => color = resolve_color(c),
                    _ => {}
                }
            }

            text(content).size(size).color(color).into()
        }

        WidgetType::Button => {
            let mut label = String::new();
            let mut on_press = None;
            let mut bg_color = Theme::ACCENT;
            let mut fg_color = iced::Color::WHITE;
            let mut radius_val = 6.0f32;

            for prop in props {
                match prop {
                    Property::Content(expr) => {
                        label = resolve_value(expr, state, scope);
                    }
                    Property::OnPress(action) => on_press = Some(action.clone()),
                    Property::Bg(c) => bg_color = resolve_color(c),
                    Property::Color(c) => fg_color = resolve_color(c),
                    Property::Radius(r) => radius_val = *r,
                    _ => {}
                }
            }

            let mut btn = button(text(label).size(14).color(fg_color)).padding([8, 16]);
            if let Some(action) = on_press {
                btn = btn.on_press(AppMessage::Action(action));
            }

            let radius = radius_val;
            btn.style(move |_theme, _status| button::Style {
                background: Some(iced::Background::Color(bg_color)),
                text_color: fg_color,
                border: iced::Border {
                    radius: radius.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
        }

        WidgetType::TextInput => {
            let mut placeholder = String::new();
            let mut bind_field = String::from("input");
            let mut on_submit = None;
            let mut fill = false;

            for prop in props {
                match prop {
                    Property::Placeholder(expr) => {
                        placeholder = resolve_value(expr, state, scope);
                    }
                    Property::Content(expr) => {
                        placeholder = resolve_value(expr, state, scope);
                    }
                    Property::Bind(field) => bind_field = field.clone(),
                    Property::OnSubmit(action) => on_submit = Some(action.clone()),
                    Property::FillWidth | Property::Fill => fill = true,
                    _ => {}
                }
            }

            let current_value = state.get_str(&bind_field).to_string();
            let field_name = bind_field.clone();

            let mut input = text_input(placeholder.as_str(), &current_value)
                .on_input(move |s| AppMessage::SetField(field_name.clone(), s))
                .padding(10);

            if let Some(action) = on_submit {
                input = input.on_submit(AppMessage::Action(action));
            }
            if fill {
                input = input.width(Length::Fill);
            }

            input.into()
        }

        WidgetType::Image => {
            // Placeholder — just show the src path as text
            let mut src = String::new();
            for prop in props {
                if let Property::Src(s) = prop {
                    src = s.clone();
                }
            }
            text(format!("[image: {src}]"))
                .size(12)
                .color(Theme::TEXT_MUTED)
                .into()
        }

        WidgetType::HorizontalRule => {
            let mut height = 1.0f32;
            for prop in props {
                if let Property::Size(s) = prop {
                    height = *s;
                }
            }
            rule::horizontal(height).into()
        }

        WidgetType::Markdown => {
            // Look up the loop index from scope to find cached markdown items
            let idx = scope
                .and_then(|s| s.get("__loop_index"))
                .and_then(|v| v.as_str().parse::<usize>().ok());

            if let Some(items) = idx.and_then(|i| md_cache.get(i)) {
                let viewer = ImageViewer { image_cache };
                markdown::view_with(
                    items,
                    markdown::Settings::with_style(
                        markdown::Style::from_palette(
                            iced::Theme::Dark.palette(),
                        ),
                    ),
                    &viewer,
                )
                .into()
            } else {
                // Fallback: resolve content as plain text
                let mut content = String::new();
                for prop in props {
                    if let Property::Content(expr) = prop {
                        content = resolve_value(expr, state, scope);
                    }
                }
                text(content).size(14).color(Theme::TEXT_PRIMARY).into()
            }
        }
    }
}
