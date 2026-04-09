mod app;
mod app_runtime;
mod graph;
mod pages;
mod theme;

use app::App;
use iced::window;

fn main() -> iced::Result {
    // Default to OpenGL backend on X11 to avoid GLX visual mismatch panics with NVIDIA drivers.
    // Users can override by setting WGPU_BACKEND explicitly (e.g. WGPU_BACKEND=vulkan).
    if std::env::var("WGPU_BACKEND").is_err() {
        std::env::set_var("WGPU_BACKEND", "gl");
    }

    iced::application(App::new, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .theme(App::theme)
        .window(window::Settings {
            size: iced::Size::new(1100.0, 700.0),
            min_size: Some(iced::Size::new(800.0, 500.0)),
            ..Default::default()
        })
        .run()
}
