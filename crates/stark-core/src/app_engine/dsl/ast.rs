#[derive(Debug, Clone)]
pub enum DslNode {
    Widget {
        widget_type: WidgetType,
        props: Vec<Property>,
        children: Vec<DslNode>,
    },
    ForLoop {
        item: String,
        collection: String,
        body: Vec<DslNode>,
    },
    Conditional {
        condition: String,
        then_body: Vec<DslNode>,
        else_body: Vec<DslNode>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum WidgetType {
    Column,
    Row,
    Container,
    Scrollable,
    Text,
    Button,
    TextInput,
    Image,
    HorizontalRule,
    Markdown,
}

#[derive(Debug, Clone)]
pub enum Property {
    Fill,
    FillWidth,
    Spacing(f32),
    Padding(Padding),
    Color(String),
    Bg(String),
    Size(f32),
    Radius(f32),
    Content(ValueExpr),
    Bind(String),
    OnPress(String),
    OnSubmit(String),
    Placeholder(ValueExpr),
    Src(String),
    Align(Alignment),
}

#[derive(Debug, Clone)]
pub enum Padding {
    Uniform(f32),
    Axes(f32, f32),
    Full(f32, f32, f32, f32),
}

#[derive(Debug, Clone)]
pub enum Alignment {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone)]
pub enum ValueExpr {
    Literal(String),
    StateRef(String),
    FieldAccess(String, String),
}
