use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use std::fs;

#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    pub descriptions: String,
    pub metadata: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct Frontmatter {
    pub name: String,
    pub description: String,
}

pub fn load_skills(path: &Path) -> Result<HashMap<String, Skill>> {
    ensure!(path.is_dir(), "Invalid skills directory: {:?}", path);

    let mut skills = HashMap::new();

    println!("path directory: {:?}", path);
    println!("skills: {:?}", skills);
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let file = entry.path().join("SKILL.md");
        if !file.is_file() {
            continue;
        }

        println!("path: {:?}", file);
        let content =
            fs::read_to_string(&file).with_context(|| format!("Failed to read: {:?}", file))?;
        let (fm, body) = parse_skills(&content)
            .with_context(|| format!("Invalid skill format in: {:?}", file))?;

        ensure!(
            !skills.contains_key(&fm.name),
            "Duplicate skill: {}",
            fm.name
        );

        skills.insert(
            fm.name.clone(),
            Skill {
                metadata: format!("-{}: {}", fm.name, fm.description),
                name: fm.name,
                descriptions: fm.description,
                content: body.to_string(),
            },
        );
    }

    Ok(skills)
}

fn parse_skills(raw: &str) -> Result<(Frontmatter, &str)> {
    let rest = raw
        .trim_start()
        .strip_prefix("---")
        .context("Missing Opening '---'")?;

    let (yaml, body) = rest.split_once("\n---").context("Missing closing '---'")?;

    let fm: Frontmatter = serde_yaml::from_str(yaml)?;
    ensure!(
        !fm.name.trim().is_empty() && !fm.description.trim().is_empty(),
        "Empty name or description"
    );

    Ok((fm, body.trim()))
}
