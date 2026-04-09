use iced::Color;

pub struct Theme;

impl Theme {
    pub const BG_PRIMARY: Color = Color::from_rgb(0.11, 0.11, 0.14);
    pub const BG_SIDEBAR: Color = Color::from_rgb(0.08, 0.08, 0.10);
    pub const BG_SURFACE: Color = Color::from_rgb(0.15, 0.15, 0.19);
    pub const BG_INPUT: Color = Color::from_rgb(0.13, 0.13, 0.16);
    pub const ACCENT: Color = Color::from_rgb(0.36, 0.52, 0.98);
    pub const ACCENT_HOVER: Color = Color::from_rgb(0.46, 0.62, 1.0);
    pub const TEXT_PRIMARY: Color = Color::from_rgb(0.93, 0.93, 0.96);
    pub const TEXT_SECONDARY: Color = Color::from_rgb(0.60, 0.60, 0.66);
    pub const TEXT_MUTED: Color = Color::from_rgb(0.40, 0.40, 0.45);
    pub const BORDER: Color = Color::from_rgb(0.22, 0.22, 0.28);
    pub const SUCCESS: Color = Color::from_rgb(0.30, 0.78, 0.48);
    pub const ERROR: Color = Color::from_rgb(0.90, 0.30, 0.30);
    pub const WARNING: Color = Color::from_rgb(0.95, 0.75, 0.25);
}
