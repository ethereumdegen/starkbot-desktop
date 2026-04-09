use rust_embed::RustEmbed;
use std::path::{Path, PathBuf};

#[derive(RustEmbed)]
#[folder = "seed/"]
struct SeedAssets;

pub fn ensure_seed_apps(apps_dir: &Path) {
    if let Err(e) = std::fs::create_dir_all(apps_dir) {
        eprintln!("Failed to create apps dir: {e}");
        return;
    }

    for file_path in SeedAssets::iter() {
        let dest = apps_dir.join(file_path.as_ref());

        // Only write if file doesn't already exist (user may have customized)
        if dest.exists() {
            continue;
        }

        if let Some(content) = SeedAssets::get(file_path.as_ref()) {
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(&dest, content.data.as_ref()) {
                eprintln!("Failed to write seed file {}: {e}", dest.display());
            }
        }
    }
}

pub fn apps_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("stark")
        .join("apps")
}
