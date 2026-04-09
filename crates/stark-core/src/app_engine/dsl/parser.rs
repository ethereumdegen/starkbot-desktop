use pest::Parser;
use pest_derive::Parser;

use super::ast::*;

#[derive(Parser)]
#[grammar = "app_engine/dsl/grammar.pest"]
struct DslParser;

#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DSL parse error: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

pub fn parse_dsl(input: &str) -> Result<Vec<DslNode>, ParseError> {
    let pairs = DslParser::parse(Rule::file, input)
        .map_err(|e| ParseError(e.to_string()))?;

    let mut nodes = Vec::new();
    for pair in pairs {
        // The top-level rule is `file`, descend into it
        let inner = match pair.as_rule() {
            Rule::file => pair.into_inner(),
            _ => continue,
        };
        for child in inner {
            match child.as_rule() {
                Rule::node => {
                    nodes.push(parse_node(child)?);
                }
                Rule::EOI => {}
                _ => {}
            }
        }
    }
    Ok(nodes)
}

fn parse_node(pair: pest::iterators::Pair<Rule>) -> Result<DslNode, ParseError> {
    let inner = pair.into_inner().next().unwrap();
    match inner.as_rule() {
        Rule::widget => parse_widget(inner),
        Rule::for_loop => parse_for_loop(inner),
        Rule::conditional => parse_conditional(inner),
        _ => Err(ParseError(format!("unexpected rule: {:?}", inner.as_rule()))),
    }
}

fn parse_widget(pair: pest::iterators::Pair<Rule>) -> Result<DslNode, ParseError> {
    let mut inner = pair.into_inner();

    let name = inner.next().unwrap().as_str();
    let widget_type = match name {
        "column" => WidgetType::Column,
        "row" => WidgetType::Row,
        "container" => WidgetType::Container,
        "scrollable" => WidgetType::Scrollable,
        "text" => WidgetType::Text,
        "button" => WidgetType::Button,
        "text_input" => WidgetType::TextInput,
        "image" => WidgetType::Image,
        "horizontal_rule" => WidgetType::HorizontalRule,
        "markdown" => WidgetType::Markdown,
        _ => return Err(ParseError(format!("unknown widget: {name}"))),
    };

    let prop_list = inner.next().unwrap();
    let props = parse_prop_list(prop_list, &widget_type)?;

    let mut children = Vec::new();
    for child in inner {
        if child.as_rule() == Rule::node {
            children.push(parse_node(child)?);
        }
    }

    Ok(DslNode::Widget {
        widget_type,
        props,
        children,
    })
}

fn parse_for_loop(pair: pest::iterators::Pair<Rule>) -> Result<DslNode, ParseError> {
    let mut inner = pair.into_inner();

    let item = inner.next().unwrap().as_str().to_string();
    let collection = inner.next().unwrap().as_str().to_string();

    let mut body = Vec::new();
    for child in inner {
        if child.as_rule() == Rule::node {
            body.push(parse_node(child)?);
        }
    }

    Ok(DslNode::ForLoop {
        item,
        collection,
        body,
    })
}

fn parse_conditional(pair: pest::iterators::Pair<Rule>) -> Result<DslNode, ParseError> {
    let mut inner = pair.into_inner();

    let condition = inner.next().unwrap().as_str().to_string();

    let mut then_body = Vec::new();
    let mut else_body = Vec::new();
    let mut in_else = false;

    for child in inner {
        match child.as_rule() {
            Rule::node => {
                if in_else {
                    else_body.push(parse_node(child)?);
                } else {
                    then_body.push(parse_node(child)?);
                }
            }
            _ => {
                // After then_body nodes, remaining nodes are else_body
                // The grammar structure puts else nodes after then nodes
                in_else = true;
                if child.as_rule() == Rule::node {
                    else_body.push(parse_node(child)?);
                }
            }
        }
    }

    Ok(DslNode::Conditional {
        condition,
        then_body,
        else_body,
    })
}

fn parse_prop_list(
    pair: pest::iterators::Pair<Rule>,
    widget_type: &WidgetType,
) -> Result<Vec<Property>, ParseError> {
    let mut props = Vec::new();
    let mut positional_idx = 0;

    for prop_pair in pair.into_inner() {
        if prop_pair.as_rule() != Rule::prop {
            continue;
        }
        let inner = prop_pair.into_inner().next().unwrap();
        match inner.as_rule() {
            Rule::key_value => {
                let mut kv = inner.into_inner();
                let key = kv.next().unwrap().as_str();
                let val = kv.next().unwrap();
                props.push(parse_key_value(key, val)?);
            }
            Rule::flag => {
                let flag_inner = inner.into_inner().next().unwrap();
                let flag_str = flag_inner.as_str();
                match flag_str {
                    "fill" => props.push(Property::Fill),
                    "fill_width" => props.push(Property::FillWidth),
                    _ => {
                        // Positional argument: treat as content for text/button, placeholder for text_input
                        let expr = parse_value_expr_from_str(flag_str);
                        match widget_type {
                            WidgetType::Text | WidgetType::Button | WidgetType::Markdown => {
                                if positional_idx == 0 {
                                    props.push(Property::Content(expr));
                                }
                            }
                            WidgetType::TextInput => {
                                if positional_idx == 0 {
                                    props.push(Property::Placeholder(expr));
                                }
                            }
                            _ => {}
                        }
                        positional_idx += 1;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(props)
}

fn parse_key_value(
    key: &str,
    val: pest::iterators::Pair<Rule>,
) -> Result<Property, ParseError> {
    match key {
        "spacing" => Ok(Property::Spacing(parse_f32(val)?)),
        "size" => Ok(Property::Size(parse_f32(val)?)),
        "radius" => Ok(Property::Radius(parse_f32(val)?)),
        "color" => Ok(Property::Color(val_to_string(val))),
        "bg" => Ok(Property::Bg(val_to_string(val))),
        "padding" => Ok(Property::Padding(parse_padding(val)?)),
        "bind" => Ok(Property::Bind(val_to_string(val))),
        "on_press" => Ok(Property::OnPress(val_to_string(val))),
        "on_submit" => Ok(Property::OnSubmit(val_to_string(val))),
        "src" => Ok(Property::Src(val_to_string(val))),
        "align" => {
            let s = val_to_string(val);
            let align = match s.as_str() {
                "center" => Alignment::Center,
                "end" => Alignment::End,
                _ => Alignment::Start,
            };
            Ok(Property::Align(align))
        }
        _ => Err(ParseError(format!("unknown property: {key}"))),
    }
}

fn parse_f32(val: pest::iterators::Pair<Rule>) -> Result<f32, ParseError> {
    let inner = val.into_inner().next().unwrap();
    inner
        .as_str()
        .parse::<f32>()
        .map_err(|e| ParseError(e.to_string()))
}

fn parse_padding(val: pest::iterators::Pair<Rule>) -> Result<Padding, ParseError> {
    let inner = val.into_inner().next().unwrap();
    match inner.as_rule() {
        Rule::number => {
            let n = inner.as_str().parse::<f32>().map_err(|e| ParseError(e.to_string()))?;
            Ok(Padding::Uniform(n))
        }
        Rule::array => {
            let nums: Vec<f32> = inner
                .into_inner()
                .map(|p| p.as_str().parse::<f32>().unwrap_or(0.0))
                .collect();
            match nums.len() {
                2 => Ok(Padding::Axes(nums[0], nums[1])),
                4 => Ok(Padding::Full(nums[0], nums[1], nums[2], nums[3])),
                _ => Ok(Padding::Uniform(nums.first().copied().unwrap_or(0.0))),
            }
        }
        _ => Ok(Padding::Uniform(0.0)),
    }
}

fn val_to_string(val: pest::iterators::Pair<Rule>) -> String {
    let inner = val.into_inner().next().unwrap();
    let s = inner.as_str();
    // Strip quotes from string literals
    if s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn parse_value_expr_from_str(s: &str) -> ValueExpr {
    let s = if s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        return ValueExpr::Literal(inner.to_string());
    } else {
        s
    };

    if let Some((obj, field)) = s.split_once('.') {
        ValueExpr::FieldAccess(obj.to_string(), field.to_string())
    } else {
        ValueExpr::StateRef(s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple() {
        let input = r#"
            column(spacing=8) {
                text("Hello", size=24, color=text_primary)
            }
        "#;
        let nodes = parse_dsl(input).unwrap();
        assert_eq!(nodes.len(), 1);
    }

    #[test]
    fn test_parse_for_loop() {
        let input = r#"
            column(spacing=0) {
                @for msg in messages {
                    text(msg.content, size=14)
                }
            }
        "#;
        let nodes = parse_dsl(input).unwrap();
        assert_eq!(nodes.len(), 1);
    }

    #[test]
    fn test_parse_conditional() {
        let input = r#"
            column(spacing=0) {
                @if is_loading {
                    text("Loading...", size=13)
                }
            }
        "#;
        let nodes = parse_dsl(input).unwrap();
        assert_eq!(nodes.len(), 1);
    }
}
