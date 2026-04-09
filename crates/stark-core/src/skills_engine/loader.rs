use super::types::{Skill, SkillMetadata};

pub fn parse_skill(content: &str, file_path: &str) -> Result<Skill, String> {
    let content = content.trim();
    if !content.starts_with("---") {
        return Err("Skill file must start with YAML frontmatter (---)".to_string());
    }

    let after_first = &content[3..];
    let end = after_first
        .find("---")
        .ok_or("Missing closing --- for YAML frontmatter")?;

    let yaml_str = &after_first[..end].trim();
    let body = after_first[end + 3..].trim().to_string();

    let metadata: SkillMetadata =
        serde_yaml::from_str(yaml_str).map_err(|e| format!("YAML parse error: {e}"))?;

    Ok(Skill {
        metadata,
        body,
        file_path: file_path.to_string(),
    })
}
