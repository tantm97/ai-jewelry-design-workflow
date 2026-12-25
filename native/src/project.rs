//! Design projects: jewelry-projects/<id>/ with project.json, events.jsonl, sources/, rounds/, exports/.

use crate::catalog;
use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::lock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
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
    if id == catalog::FOLDER {
        return Err(JdwError::new(format!(
            "the project id {id} is reserved for the component catalogue"
        ))
        .hint("pass another id with --id"));
    }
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
        if ids::valid_project_id(&name) && name != catalog::FOLDER {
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
    let _lock = lock::project(dir)?;
    project.language = language.to_string();
    fsx::write_json(&dir.join("project.json"), project)?;
    log(dir, "language-changed", json!({ "language": language }))
}

/// Appends an event with a timestamp to events.jsonl. Takes no lock (it is called by functions
/// that hold the project's): the event is one write on a file opened for append.
pub fn log(dir: &Path, kind: &str, fields: Value) -> Result<()> {
    let mut ev = json!({ "ts": clock::now(), "kind": kind });
    if let (Some(obj), Value::Object(extra)) = (ev.as_object_mut(), fields) {
        for (k, v) in extra {
            obj.insert(k, v);
        }
    }
    fsx::append_line(&dir.join("events.jsonl"), &ev.to_string())
}

/// The events of one line. A line that is several events back to back (written by a version whose
/// appends could run into each other) yields all of them; anything else unreadable yields None.
fn line_events(line: &str) -> Option<Vec<Value>> {
    if let Ok(v) = serde_json::from_str::<Value>(line) {
        return Some(vec![v]);
    }
    let mut out = Vec::new();
    for v in serde_json::Deserializer::from_str(line).into_iter::<Value>() {
        match v {
            Ok(v) if v.is_object() => out.push(v),
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

/// All readable events; unreadable lines are counted, not fatal.
pub fn events(dir: &Path) -> (Vec<Value>, usize) {
    let Ok(bytes) = std::fs::read(dir.join("events.jsonl")) else {
        return (Vec::new(), 0);
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut bad = 0;
    let mut evs = Vec::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        match line_events(l) {
            Some(list) => evs.extend(list),
            None => bad += 1,
        }
    }
    (evs, bad)
}

/// The decision on each concept and, for an approval that recorded one, the fingerprint of the
/// concept as approved. An approval is final.
fn decided(dir: &Path) -> BTreeMap<String, (String, Option<String>)> {
    let mut out: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    for ev in events(dir).0 {
        if ev["kind"] != "decision" {
            continue;
        }
        let (Some(c), Some(d)) = (ev["concept"].as_str(), ev["decision"].as_str()) else {
            continue;
        };
        if out.get(c).map(|x| x.0.as_str()) == Some("approved") {
            continue;
        }
        let hash = ev["hash"].as_str().map(str::to_string);
        out.insert(c.to_string(), (d.to_string(), hash));
    }
    out
}

/// The decision on each concept: "approved" or "rejected". An approval is final.
pub fn decisions(dir: &Path) -> BTreeMap<String, String> {
    decided(dir).into_iter().map(|(c, (d, _))| (c, d)).collect()
}

/// Fingerprint of a concept file: its JSON in canonical form (keys sorted, no layout), so that
/// reformatting is not a change; the bytes themselves when it is not JSON.
pub fn concept_hash(dir: &Path, concept: &str) -> Result<String> {
    let path = ids::concept_path(dir, concept)
        .ok_or_else(|| JdwError::new(format!("invalid concept id {concept:?}")))?;
    let bytes = fsx::read(&path)?;
    let canonical = match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) => v.to_string().into_bytes(),
        Err(_) => bytes,
    };
    Ok(format!("{:x}", Sha256::digest(&canonical)))
}

/// Refuses an approved concept whose file is no longer the one that was approved. Approvals
/// recorded without a fingerprint (before 0.3) and concepts not approved pass.
pub fn check_unchanged(dir: &Path, concept: &str) -> Result<()> {
    let Some(("approved", Some(hash))) = decided(dir)
        .get(concept)
        .map(|(d, h)| (d.as_str(), h.clone()))
    else {
        return Ok(());
    };
    if concept_hash(dir, concept)? == hash {
        return Ok(());
    }
    Err(JdwError::new(format!(
        "{concept} is approved, but its concept file was changed after the approval; an approved design is never changed"
    ))
    .hint("restore the file as it was approved, or add the changed design as a new concept with this one as parent"))
}

/// `decide_locked` for a caller that does not hold the lock yet.
#[cfg(test)]
pub fn decide(dir: &Path, concept: &str, approve: bool, by: &str, note: &str) -> Result<()> {
    let _lock = lock::project(dir)?;
    decide_locked(dir, concept, approve, by, note)
}

/// Records a decision the user made. Refuses to change an approval. The caller holds the
/// project's lock (it is not re-entrant).
pub fn decide_locked(dir: &Path, concept: &str, approve: bool, by: &str, note: &str) -> Result<()> {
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
    let mut ev = json!({ "concept": concept, "decision": "rejected", "by": by, "note": note });
    if approve {
        ev["decision"] = json!("approved");
        // What exactly was approved: render, showcase and export refuse a file that differs.
        ev["hash"] = json!(concept_hash(dir, concept)?);
    }
    log(dir, "decision", ev)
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
    let _lock = lock::project(dir)?;
    let existing = rounds(dir);
    if let Some(f) = from_round {
        if !existing.iter().any(|r| r.n == f) {
            return fail(format!("round {f} does not exist"));
        }
    }
    // Count a round folder whose round.json is missing or unreadable too: never reuse its number.
    let on_disk = std::fs::read_dir(dir.join("rounds"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    let n = existing.last().map(|r| r.n).unwrap_or(0).max(on_disk) + 1;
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

    /// Removes the test folders of a thread when it ends (each test runs in its own thread).
    struct Cleanup(Vec<PathBuf>);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            for d in &self.0 {
                let _ = std::fs::remove_dir_all(d);
            }
        }
    }

    thread_local! {
        static CLEANUP: std::cell::RefCell<Cleanup> = const { std::cell::RefCell::new(Cleanup(Vec::new())) };
    }

    /// A fresh folder for one test, removed when the test ends, passed or failed.
    pub fn temp_root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jdw-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        CLEANUP.with(|c| c.borrow_mut().0.push(d.clone()));
        d
    }

    #[test]
    fn the_catalogue_folder_is_not_a_project() {
        let root = temp_root("project-reserved");
        for (title, id) in [("Catalog", Some("catalog")), ("Catalog", None)] {
            let e = create(&root, title, "en", id).unwrap_err();
            assert!(e.message.contains("reserved"), "{}", e.message);
        }
        assert!(!root.join("catalog").exists());
        create(&root, "Lotus", "en", None).unwrap();
        catalog::add(&root, &catalog::tests::bead("Spacer")).unwrap();
        let listed: Vec<String> = list(&root).unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(listed, ["lotus"]);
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

    #[test]
    fn test_folders_remove_themselves() {
        let d = std::thread::spawn(|| {
            let d = temp_root("cleanup");
            std::fs::write(d.join("x"), b"x").unwrap();
            d
        })
        .join()
        .unwrap();
        assert!(!d.exists());
    }

    #[test]
    fn merged_event_lines_are_recovered() {
        let root = temp_root("events-merged");
        let (dir, _) = create(&root, "E", "en", None).unwrap();
        let log_file = dir.join("events.jsonl");
        let mut text = std::fs::read_to_string(&log_file).unwrap();
        // Two events run together by 0.2.0 (the newlines came after), a torn line and plain junk.
        text.push_str(
            r#"{"ts":"t","kind":"decision","concept":"R1-01","decision":"approved","by":"gallery","note":""}{"ts":"t","kind":"language-changed","language":"vi"}"#,
        );
        text.push_str(
            "\n\n{\"ts\":\"t\",\"kind\":\"decision\",\"concept\":\"R1-02\",\"deci\n1 2 3\n",
        );
        std::fs::write(&log_file, text).unwrap();
        let (evs, bad) = events(&dir);
        assert_eq!(evs.len(), 3);
        assert_eq!(bad, 2);
        let d = decisions(&dir);
        assert_eq!(d["R1-01"], "approved");
        assert!(!d.contains_key("R1-02"));
    }

    #[test]
    fn parallel_writers_lose_nothing() {
        let root = temp_root("parallel");
        let (dir, p) = create(&root, "P", "en", None).unwrap();
        std::thread::scope(|s| {
            for i in 0..8 {
                let (dir, mut p) = (dir.clone(), p.clone());
                s.spawn(move || {
                    for _ in 0..10 {
                        set_language(&dir, &mut p, if i % 2 == 0 { "vi" } else { "en" }).unwrap();
                    }
                    new_round(&dir, "r", None).unwrap();
                });
            }
        });
        let (evs, bad) = events(&dir);
        assert_eq!(bad, 0);
        assert_eq!(evs.len(), 1 + 80 + 8);
        let ns: Vec<u32> = rounds(&dir).iter().map(|r| r.n).collect();
        assert_eq!(ns, (1..=8).collect::<Vec<_>>());
    }

    #[test]
    fn parallel_decisions_keep_the_approval() {
        let root = temp_root("decide-parallel");
        let (dir, _) = create(&root, "D", "en", None).unwrap();
        new_round(&dir, "", None).unwrap();
        fsx::write_atomic(&ids::concept_path(&dir, "R1-01").unwrap(), b"{}").unwrap();
        std::thread::scope(|s| {
            for i in 0..12 {
                let dir = dir.clone();
                s.spawn(move || {
                    let _ = decide(&dir, "R1-01", i % 2 == 0, "test", "");
                });
            }
        });
        let (evs, bad) = events(&dir);
        assert_eq!(bad, 0);
        let kinds: Vec<&str> = evs
            .iter()
            .filter(|e| e["kind"] == "decision")
            .filter_map(|e| e["decision"].as_str())
            .collect();
        // Exactly one approval, and nothing recorded after it.
        assert_eq!(kinds.iter().filter(|k| **k == "approved").count(), 1);
        assert_eq!(kinds.last(), Some(&"approved"));
        assert_eq!(decisions(&dir)["R1-01"], "approved");
    }

    #[test]
    fn approved_concepts_are_fingerprinted() {
        let root = temp_root("fingerprint");
        let (dir, _) = create(&root, "F", "en", None).unwrap();
        new_round(&dir, "", None).unwrap();
        let file = ids::concept_path(&dir, "R1-01").unwrap();
        fsx::write_atomic(&file, br#"{"name":"A","model":{"parts":[]}}"#).unwrap();
        // Not approved: any content passes.
        check_unchanged(&dir, "R1-01").unwrap();
        decide(&dir, "R1-01", true, "test", "").unwrap();
        check_unchanged(&dir, "R1-01").unwrap();
        // Layout is not content.
        fsx::write_atomic(
            &file,
            b"{ \"model\": { \"parts\": [] },\n \"name\": \"A\" }",
        )
        .unwrap();
        check_unchanged(&dir, "R1-01").unwrap();
        fsx::write_atomic(&file, br#"{"name":"B","model":{"parts":[]}}"#).unwrap();
        let e = check_unchanged(&dir, "R1-01").unwrap_err();
        assert!(e.message.contains("changed after the approval"), "{e}");
        // An approval from before fingerprints keeps working.
        let old = ids::concept_path(&dir, "R1-02").unwrap();
        fsx::write_atomic(&old, b"{}").unwrap();
        log(
            &dir,
            "decision",
            json!({ "concept": "R1-02", "decision": "approved", "by": "gallery", "note": "" }),
        )
        .unwrap();
        fsx::write_atomic(&old, br#"{"name":"edited"}"#).unwrap();
        check_unchanged(&dir, "R1-02").unwrap();
        assert_eq!(decisions(&dir)["R1-02"], "approved");
    }

    #[test]
    fn parallel_source_adds_get_their_own_ids() {
        let root = temp_root("sources-parallel");
        let (dir, _) = create(&root, "S", "en", None).unwrap();
        let photos: Vec<PathBuf> = (0..6u8)
            .map(|i| {
                let f = root.join(format!("{i}.png"));
                image::RgbImage::from_pixel(80, 64, image::Rgb([40 * i, 90, 120]))
                    .save(&f)
                    .unwrap();
                f
            })
            .collect();
        let mut got: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = photos
                .iter()
                .map(|f| {
                    let dir = &dir;
                    s.spawn(move || {
                        crate::sources::add(dir, f, "style", None, "", None)
                            .unwrap()
                            .id
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        got.sort();
        assert_eq!(got, ["S1", "S2", "S3", "S4", "S5", "S6"]);
        assert_eq!(crate::sources::load(&dir).unwrap().sources.len(), 6);
    }
}
