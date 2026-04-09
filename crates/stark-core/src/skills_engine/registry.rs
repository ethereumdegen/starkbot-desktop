use std::path::Path;

use super::loader::parse_skill;
use super::types::Skill;

pub struct SkillRegistry {
    pub skills: Vec<Skill>,
}

impl SkillRegistry {
    pub fn new() -> Self {
        Self { skills: Vec::new() }
    }

    pub fn load_from_directory(&mut self, dir: &Path) -> Result<(), String> {
        if !dir.exists() {
            return Ok(());
        }

        let entries = std::fs::read_dir(dir).map_err(|e| e.to_string())?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map_or(false, |ext| ext == "md") {
                let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                match parse_skill(&content, &path.to_string_lossy()) {
                    Ok(skill) => self.skills.push(skill),
                    Err(e) => eprintln!("Warning: failed to parse {}: {e}", path.display()),
                }
            }
        }

        Ok(())
    }

    pub fn enabled_skills(&self) -> Vec<&Skill> {
        self.skills.iter().filter(|s| s.metadata.enabled).collect()
    }
}
