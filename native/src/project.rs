//! Design projects: jewelry-projects/<id>/ with project.json, events.jsonl, sources/, rounds/, exports/.

use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "jewelry-projects";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub language: String,
    pub created: String,
    pub schema: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Round {
    pub n: u32,
    pub created: String,
    #[serde(default)]
    pub request: String,
    #[serde(default)]
    pub from_round: Option<u32>,
    #[serde(default)]
    pub concepts: Vec<String>,
}

/// The folder holding all projects: --dir, else $JDW_PROJECTS, else ./jewelry-projects.
pub fn root(dir: Option<&Path>) -> Result<PathBuf> {
    if let Some(d) = dir {
        return Ok(d.to_path_buf());
    }
    if let Some(d) = std::env::var_os("JDW_PROJECTS") {
        return Ok(PathBuf::from(d));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| JdwError::new(format!("could not read the current folder: {e}")))?;
    Ok(cwd.join(FOLDER))
}

pub fn check_language(lang: &str) -> Result<()> {
    if ["en", "vi"].contains(&lang) {
        Ok(())
    } else {
        Err(JdwError::new(format!("unsupported language {lang:?}")).hint("use en or vi"))
    }
}

pub fn create(
    root: &Path,
    title: &str,
    language: &str,
    id: Option<&str>,
) -> Result<(PathBuf, Project)> {
    check_language(language)?;
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 120 {
        return fail("a project title is 1 to 120 characters");
    }
    let id = match id {
        Some(i) => i.to_string(),
        None => ids::slugify(title),
    };
    ids::check_project_id(&id)?;
    let dir = root.join(&id);
    if dir.exists() {
        return Err(JdwError::new(format!("project {id} already exists"))
            .hint("pick another title or pass --id"));
    }
    let project = Project {
        id: id.clone(),
        title: title.to_string(),
        language: language.to_string(),
        created: clock::now(),
        schema: 1,
    };
    fsx::create_dir(&dir.join("sources"))?;
    fsx::create_dir(&dir.join("rounds"))?;
    fsx::write_json(&dir.join("project.json"), &project)?;
    log(
        &dir,
        "project-created",
        json!({ "title": project.title, "language": language }),
    )?;
    Ok((dir, project))
}

pub fn open(root: &Path, id: &str) -> Result<(PathBuf, Project)> {
    ids::check_project_id(id)?;
    let dir = root.join(id);
    let file = dir.join("project.json");
    if !file.is_file() {
        return Err(
            JdwError::new(format!("no project {id} in {}", root.display())).hint(
                "list projects with `jdw project list`, or create one with `jdw project new`",
            ),
        );
    }
    let p: Project = fsx::read_json(&file)?;
    if p.id != id {
        return fail(format!(
            "{} names project {}, not {id}",
            file.display(),
            p.id
        ));
    }
    Ok((dir, p))
}

pub fn list(root: &Path) -> Result<Vec<Project>> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return Ok(out);
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if ids::valid_project_id(&name) {
            if let Ok((_, p)) = open(root, &name) {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| a.created.cmp(&b.created));
    Ok(out)
}

pub fn set_language(dir: &Path, project: &mut Project, language: &str) -> Result<()> {
    check_language(language)?;
    project.language = language.to_string();
    fsx::write_json(&dir.join("project.json"), project)?;
    log(dir, "language-changed", json!({ "language": language }))
}

/// Appends an event with a timestamp to events.jsonl.
pub fn log(dir: &Path, kind: &str, fields: Value) -> Result<()> {
    let mut ev = json!({ "ts": clock::now(), "kind": kind });
    if let (Some(obj), Value::Object(extra)) = (ev.as_object_mut(), fields) {
        for (k, v) in extra {
            obj.insert(k, v);
        }
    }
    fsx::append_line(&dir.join("events.jsonl"), &ev.to_string())
}

/// All readable events; unreadable lines are counted, not fatal.
pub fn events(dir: &Path) -> (Vec<Value>, usize) {
    let Ok(text) = std::fs::read_to_string(dir.join("events.jsonl")) else {
        return (Vec::new(), 0);
    };
    let mut bad = 0;
    let evs = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| match serde_json::from_str::<Value>(l) {
            Ok(v) => Some(v),
            Err(_) => {
                bad += 1;
                None
            }
        })
        .collect();
    (evs, bad)
}

/// The decision on each concept: "approved" or "rejected". An approval is final.
pub fn decisions(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for ev in events(dir).0 {
        if ev["kind"] != "decision" {
            continue;
        }
        let (Some(c), Some(d)) = (ev["concept"].as_str(), ev["decision"].as_str()) else {
            continue;
        };
        if out.get(c).map(String::as_str) == Some("approved") {
            continue;
        }
        out.insert(c.to_string(), d.to_string());
    }
    out
}

/// Records a decision the user made. Refuses to change an approval.
pub fn decide(dir: &Path, concept: &str, approve: bool, by: &str, note: &str) -> Result<()> {
    if ids::concept_path(dir, concept).map(|p| p.is_file()) != Some(true) {
        return fail(format!("no concept {concept} in this project"));
    }
    if decisions(dir).get(concept).map(String::as_str) == Some("approved") {
        if approve {
            return Ok(());
        }
        return Err(
            JdwError::new(format!("{concept} is approved; an approval is final"))
                .hint("to change it, refine it into a new concept"),
        );
    }
    let decision = if approve { "approved" } else { "rejected" };
    log(
        dir,
        "decision",
        json!({ "concept": concept, "decision": decision, "by": by, "note": note }),
    )
}

pub fn rounds(dir: &Path) -> Vec<Round> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir.join("rounds")) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Ok(n) = name.parse::<u32>() {
            if let Ok(r) = fsx::read_json::<Round>(&ids::round_dir(dir, n).join("round.json")) {
                out.push(r);
            }
        }
    }
    out.sort_by_key(|r| r.n);
    out
}

pub fn new_round(dir: &Path, request: &str, from_round: Option<u32>) -> Result<Round> {
    let existing = rounds(dir);
    if let Some(f) = from_round {
        if !existing.iter().any(|r| r.n == f) {
            return fail(format!("round {f} does not exist"));
        }
    }
    let n = existing.last().map(|r| r.n + 1).unwrap_or(1);
    let round = Round {
        n,
        created: clock::now(),
        request: request.to_string(),
        from_round,
        concepts: Vec::new(),
    };
    let rd = ids::round_dir(dir, n);
    fsx::create_dir(&rd.join("concepts"))?;
    fsx::create_dir(&rd.join("renders"))?;
    fsx::write_json(&rd.join("round.json"), &round)?;
    log(
        dir,
        "round-created",
        json!({ "round": n, "request": request, "from_round": from_round }),
    )?;
    Ok(round)
}

pub fn load_round(dir: &Path, n: u32) -> Result<Round> {
    let file = ids::round_dir(dir, n).join("round.json");
    if !file.is_file() {
        return Err(JdwError::new(format!("round {n} does not exist"))
            .hint("start one with `jdw round new <project>`"));
    }
    fsx::read_json(&file)
}

pub fn save_round(dir: &Path, round: &Round) -> Result<()> {
    fsx::write_json(&ids::round_dir(dir, round.n).join("round.json"), round)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn temp_root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jdw-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn create_open_list() {
        let root = temp_root("project");
        let (dir, p) = create(&root, "Lotus Pendant", "vi", None).unwrap();
        assert_eq!(p.id, "lotus-pendant");
        assert!(dir.join("events.jsonl").is_file());
        assert!(create(&root, "Lotus Pendant", "en", None).is_err());
        assert_eq!(open(&root, "lotus-pendant").unwrap().1.language, "vi");
        assert!(open(&root, "../etc").is_err());
        assert_eq!(list(&root).unwrap().len(), 1);
        assert!(create(&root, "x", "fr", None).is_err());
    }

    #[test]
    fn rounds_count_up() {
        let root = temp_root("rounds");
        let (dir, _) = create(&root, "R", "en", None).unwrap();
        assert_eq!(new_round(&dir, "first", None).unwrap().n, 1);
        assert_eq!(new_round(&dir, "second", Some(1)).unwrap().n, 2);
        assert!(new_round(&dir, "bad", Some(9)).is_err());
        assert_eq!(rounds(&dir).len(), 2);
    }

    #[test]
    fn approval_is_final() {
        let root = temp_root("decide");
        let (dir, _) = create(&root, "D", "en", None).unwrap();
        new_round(&dir, "", None).unwrap();
        let c = ids::concept_path(&dir, "R1-01").unwrap();
        fsx::write_atomic(&c, b"{}").unwrap();
        assert!(decide(&dir, "R1-02", true, "test", "").is_err());
        decide(&dir, "R1-01", false, "test", "").unwrap();
        decide(&dir, "R1-01", true, "test", "").unwrap();
        assert!(decide(&dir, "R1-01", false, "test", "").is_err());
        assert_eq!(decisions(&dir)["R1-01"], "approved");
    }
}
