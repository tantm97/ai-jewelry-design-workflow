//! Showcase renders: product-photo images of a concept in a named scene, path traced by the local
//! headless browser in real time. The page delivers the PNG to the loopback server with a one-time
//! token; images are never overwritten.

use crate::browser;
use crate::clock;
use crate::concepts;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::lock;
use crate::project;
use crate::server;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SCENES: [&str; 5] = ["studio", "bokeh-blue", "bokeh-warm", "suede", "wrist"];
const WRIST_LAYOUTS: [&str; 2] = ["bracelet", "bangle"];
const DEADLINE: Duration = Duration::from_secs(600);
/// How often a working command refreshes its status records, and the age at which a record that
/// still says queued or running is taken as left by a stopped process.
const BEAT: Duration = Duration::from_secs(5);
const STALE_SECS: u64 = 30;

/// The scenes that suit a layout.
pub fn scenes_for(layout: &str) -> Vec<&'static str> {
    SCENES
        .into_iter()
        .filter(|s| *s != "wrist" || WRIST_LAYOUTS.contains(&layout))
        .collect()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// What the newest showcase command did for one concept and scene:
/// rounds/<n>/showcase/status/<id>-<scene>.json.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub concept: String,
    pub scene: String,
    /// queued, running, done or failed.
    pub state: String,
    /// When the command started.
    pub created: String,
    /// Unix seconds of the last sign of life.
    pub beat: u64,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

impl Record {
    fn unfinished(&self) -> bool {
        self.state == "queued" || self.state == "running"
    }

    /// A process is still working on it.
    pub fn live(&self) -> bool {
        self.unfinished() && unix_now().abs_diff(self.beat) <= STALE_SECS
    }
}

fn record_path(dir: &Path, concept: &str, scene: &str) -> Option<PathBuf> {
    let (r, _) = ids::parse_concept_id(concept)?;
    SCENES.contains(&scene).then(|| {
        ids::round_dir(dir, r)
            .join("showcase")
            .join("status")
            .join(format!("{concept}-{scene}.json"))
    })
}

/// The record of a concept and scene; None when absent, unreadable or not about this pair.
pub fn record(dir: &Path, concept: &str, scene: &str) -> Option<Record> {
    let rec: Record = fsx::read_json(&record_path(dir, concept, scene)?).ok()?;
    let file_ok = rec
        .file
        .as_deref()
        .is_none_or(|f| parse_file_name(f).as_deref() == Some(concept));
    (rec.concept == concept && rec.scene == scene && file_ok).then_some(rec)
}

/// Marks the record in this file as failed when it still says queued or running: the command that
/// wrote it was stopped. Called by the watchdog; a file that is not a status record is left alone.
pub fn mark_interrupted(path: &Path) {
    let Ok(mut rec) = fsx::read_json::<Record>(path) else {
        return;
    };
    if rec.unfinished() {
        rec.state = "failed".into();
        rec.beat = unix_now();
        rec.error =
            Some("interrupted: the command was stopped before this image was finished".into());
        let _ = fsx::write_json(path, &rec);
    }
}

/// The status records of one command. Dropping it marks what was not finished as failed. A record
/// that cannot be written is reported on stderr and never stops a render.
struct Progress<'a> {
    dir: &'a Path,
    records: Vec<Record>,
    last: Instant,
}

impl<'a> Progress<'a> {
    fn start(dir: &'a Path, concept: &str, scenes: &[String]) -> Self {
        let created = clock::now();
        let records = scenes
            .iter()
            .map(|s| Record {
                concept: concept.to_string(),
                scene: s.clone(),
                state: "queued".into(),
                created: created.clone(),
                beat: unix_now(),
                file: None,
                error: None,
            })
            .collect();
        let p = Progress {
            dir,
            records,
            last: Instant::now(),
        };
        p.records.iter().for_each(|r| p.write(r));
        p
    }

    fn write(&self, r: &Record) {
        if let Some(path) = record_path(self.dir, &r.concept, &r.scene) {
            if let Err(e) = fsx::write_json(&path, r) {
                eprintln!("jdw: {e}");
            }
        }
    }

    fn set(&mut self, i: usize, state: &str, file: Option<String>, error: Option<String>) {
        if let Some(r) = self.records.get_mut(i) {
            r.state = state.into();
            r.beat = unix_now();
            r.file = file;
            r.error = error.map(|e| e.chars().take(600).collect());
        }
        if let Some(r) = self.records.get(i) {
            self.write(r);
        }
    }

    /// Refreshes the unfinished records, at most once per BEAT.
    fn beat(&mut self) {
        if self.last.elapsed() < BEAT {
            return;
        }
        self.last = Instant::now();
        for r in self.records.iter_mut().filter(|r| r.unfinished()) {
            r.beat = unix_now();
        }
        self.records
            .iter()
            .filter(|r| r.unfinished())
            .for_each(|r| self.write(r));
    }

    fn fail_rest(&mut self, why: &str) {
        for i in 0..self.records.len() {
            if self.records[i].unfinished() {
                self.set(i, "failed", None, Some(why.to_string()));
            }
        }
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        self.fail_rest("the command stopped before this image was finished");
    }
}

pub struct Request<'a> {
    pub concept: &'a str,
    pub scenes: &'a [String],
    pub size: u32,
    pub samples: u32,
}

/// Every scene must exist and suit the layout.
pub fn check_scenes(layout: &str, scenes: &[String]) -> Result<()> {
    for s in scenes {
        if !SCENES.contains(&s.as_str()) {
            return Err(JdwError::new(format!("unknown scene {s:?}"))
                .hint(format!("scenes: {}", SCENES.join(", "))));
        }
        if s == "wrist" && !WRIST_LAYOUTS.contains(&layout) {
            return fail(format!(
                "the wrist scene is for bracelets and bangles; this concept is a {layout}"
            ));
        }
    }
    Ok(())
}

/// Checks the request against the concept before any browser starts.
pub fn check_request(layout: &str, scenes: &[String], size: u32, samples: u32) -> Result<()> {
    check_scenes(layout, scenes)?;
    if !(600..=2400).contains(&size) {
        return fail("size must be from 600 to 2400 pixels");
    }
    if !(16..=4096).contains(&samples) {
        return fail("samples must be from 16 to 4096");
    }
    Ok(())
}

/// The photo sources and presets a concept's stones use (for honest metadata).
pub fn stones_of(concept: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
    let stone_types = ["cabochon", "plaque", "donut", "bead", "faceted"];
    let (mut photos, mut presets) = (BTreeSet::new(), BTreeSet::new());
    for p in concept["model"]["parts"].as_array().into_iter().flatten() {
        if !stone_types.contains(&p["type"].as_str().unwrap_or("")) {
            continue;
        }
        match &p["material"] {
            Value::Object(m) => {
                if let Some(id) = m.get("photo").and_then(Value::as_str) {
                    photos.insert(id.to_string());
                }
            }
            Value::String(s) => {
                presets.insert(s.clone());
            }
            _ => {
                presets.insert(
                    if p["type"] == "faceted" {
                        "diamond"
                    } else {
                        "jade-apple-green"
                    }
                    .into(),
                );
            }
        }
    }
    (photos, presets)
}

/// The concept id of a showcase file name `<id>-<scene>[-k].png`, or None if the name is not one.
pub fn parse_file_name(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".png")?;
    let stem = match stem.rsplit_once('-') {
        Some((head, k))
            if !k.is_empty() && k.len() <= 4 && k.bytes().all(|b| b.is_ascii_digit()) =>
        {
            head
        }
        _ => stem,
    };
    SCENES.iter().find_map(|scene| {
        let id = stem.strip_suffix(scene)?.strip_suffix('-')?;
        ids::parse_concept_id(id).map(|_| id.to_string())
    })
}

/// Showcase image file names of a concept, oldest first by the `created` time recorded in the
/// file beside each image (file times change when a project is copied or restored). An image
/// without a readable record is placed by its file time.
pub fn files_of(dir: &Path, id: &str) -> Vec<String> {
    let Some((r, _)) = ids::parse_concept_id(id) else {
        return Vec::new();
    };
    let sdir = ids::round_dir(dir, r).join("showcase");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&sdir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (parse_file_name(&name).as_deref() == Some(id)).then(|| {
                let recorded = fsx::read_json::<Value>(&e.path().with_extension("json"))
                    .ok()
                    .and_then(|v| v["created"].as_str().map(str::to_string))
                    .filter(|c| c.len() == 20 && c.ends_with('Z'));
                let created = recorded.unwrap_or_else(|| {
                    let secs = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    let (y, mo, d, h, mi, s) = clock::civil(secs);
                    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
                });
                (created, name)
            })
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, n)| n).collect()
}

/// `<id>-<scene>.png`, else `-2`, `-3`, ... : the first name not taken.
pub fn free_name(dir: &Path, id: &str, scene: &str) -> PathBuf {
    let first = dir.join(format!("{id}-{scene}.png"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|k| dir.join(format!("{id}-{scene}-{k}.png")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Saves an image under the first free name, holding the project's lock and creating the file
/// only if it does not exist: two commands that finish together never share or replace a file.
fn save_image(
    project: &Path,
    out_dir: &Path,
    id: &str,
    scene: &str,
    png: &[u8],
) -> Result<PathBuf> {
    let _lock = lock::project(project)?;
    for _ in 0..10_000 {
        let file = free_name(out_dir, id, scene);
        if fsx::write_new(&file, png)? {
            return Ok(file);
        }
    }
    fail(format!("no free file name for {id} in {scene}"))
}

/// The label written with an image: the concept's own. `strict` is only repeated when a stone
/// really shows a photo source; a concept without a label (written outside `jdw`) gets the label
/// its stones give it.
fn preservation_of(concept: &Value, photos: &BTreeSet<String>) -> &'static str {
    match concept["preservation"].as_str() {
        Some("creative") => "creative",
        _ if photos.is_empty() => "creative",
        _ => "strict",
    }
}

fn token(seed: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(format!("{nanos}:{}:{seed}", std::process::id()));
    // Mix in the address of a fresh allocation: varies between runs on the same nanosecond.
    let probe = Box::new(0u8);
    h.update(format!("{:p}", &*probe));
    format!("{:x}", h.finalize())[..32].to_string()
}

pub fn run(root: &Path, project_id: &str, req: &Request) -> Result<Value> {
    let (dir, _) = project::open(root, project_id)?;
    let concept = concepts::load(&dir, req.concept)?;
    // An approved design is shown as it was approved, or not at all.
    project::check_unchanged(&dir, req.concept)?;
    let layout = concept["model"]["layout"].as_str().unwrap_or("");
    let mut scenes: Vec<String> = if req.scenes.is_empty() {
        vec!["studio".to_string()]
    } else {
        req.scenes.to_vec()
    };
    // A scene named twice is one image.
    let mut seen = BTreeSet::new();
    scenes.retain(|s| seen.insert(s.clone()));
    check_request(layout, &scenes, req.size, req.samples)?;
    let progress = RefCell::new(Progress::start(&dir, req.concept, &scenes));
    let outcome = render_scenes(&dir, project_id, &concept, &scenes, req, &progress);
    if let Err(e) = &outcome {
        progress.borrow_mut().fail_rest(&e.message);
    }
    outcome
}

fn render_scenes(
    dir: &Path,
    project_id: &str,
    concept: &Value,
    scenes: &[String],
    req: &Request,
    progress: &RefCell<Progress>,
) -> Result<Value> {
    let (round, _) = ids::parse_concept_id(req.concept)
        .ok_or_else(|| JdwError::new(format!("invalid concept id {:?}", req.concept)))?;
    let out_dir = ids::round_dir(dir, round).join("showcase");
    fsx::create_dir(&out_dir)?;
    let browser = browser::find()?;
    let ctx = Arc::new(server::Ctx {
        dir: dir.to_path_buf(),
        project_id: project_id.to_string(),
        drafts: Vec::new(),
        reports: Mutex::new(HashMap::new()),
        showcase: Mutex::new(HashMap::new()),
    });
    let running = server::start(Arc::clone(&ctx), 0)?;
    let records: Vec<PathBuf> = scenes
        .iter()
        .filter_map(|s| record_path(dir, req.concept, s))
        .collect();
    let session = browser::Session::start("showcase", &records);
    let (photos, presets) = stones_of(concept);
    let mut results = Vec::new();
    // Images the page itself refused (construction problems, a render error), among the failed.
    let mut problems = 0;
    for (i, scene) in scenes.iter().enumerate() {
        let started = Instant::now();
        progress.borrow_mut().set(i, "running", None, None);
        let mut outcome = Err("not run".to_string());
        let mut samples = None;
        let mut refused_by_page = false;
        // A first headless launch with a new profile sometimes dies early: one retry.
        for _ in 0..2 {
            let tok = token(&format!("{}/{scene}", req.concept));
            if let Ok(mut m) = ctx.showcase.lock() {
                m.insert(
                    tok.clone(),
                    server::ShowcaseSlot {
                        size: req.size,
                        result: None,
                        samples: None,
                    },
                );
            }
            let url = format!(
                "http://127.0.0.1:{}/r/showcase.html?concept={}&scene={scene}&size={}&samples={}&token={tok}",
                running.port, req.concept, req.size, req.samples
            );
            let done = || {
                progress.borrow_mut().beat();
                ctx.showcase
                    .lock()
                    .map(|m| m.get(&tok).is_some_and(|s| s.result.is_some()))
                    .unwrap_or(false)
            };
            let ran = browser::run_until(
                &browser, &session, &url, req.size, req.size, DEADLINE, &done,
            );
            let slot = ctx.showcase.lock().ok().and_then(|mut m| m.remove(&tok));
            match (ran, slot.and_then(|s| s.result.map(|r| (r, s.samples)))) {
                (_, Some((r, n))) => {
                    refused_by_page = r.is_err();
                    outcome = r;
                    samples = n;
                    break;
                }
                (Err(e), None) => {
                    outcome = Err(e.to_string());
                    if e.message.contains("within") {
                        break; // deadline: do not try again
                    }
                }
                (Ok(()), None) => outcome = Err("no image was delivered".into()),
            }
        }
        let seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        match outcome {
            Ok(png) => {
                let file = save_image(dir, &out_dir, req.concept, scene, &png)?;
                let meta = json!({
                    "concept": req.concept,
                    "scene": scene,
                    "size": req.size,
                    "samples": samples,
                    "seconds": seconds,
                    "created": clock::now(),
                    "stone_sources": photos,
                    "simulated_stones": presets,
                    "preservation": preservation_of(concept, &photos),
                    "note": if photos.is_empty() {
                        "Conceptual visualisation; the stone is simulated with a preset.".to_string()
                    } else {
                        "Conceptual visualisation; the stone's face shows the photo's own pixels, its rim, sides, back and the lighting outside the face are reconstructed.".to_string()
                    },
                });
                fsx::write_json(&file.with_extension("json"), &meta)?;
                let name = file.file_name().map(|n| n.to_string_lossy().to_string());
                progress.borrow_mut().set(i, "done", name, None);
                results.push(
                    json!({ "scene": scene, "file": file, "samples": samples, "seconds": seconds }),
                );
            }
            Err(e) => {
                problems += usize::from(refused_by_page);
                progress
                    .borrow_mut()
                    .set(i, "failed", None, Some(e.clone()));
                results.push(json!({ "scene": scene, "error": e, "seconds": seconds }));
            }
        }
    }
    running.stop();
    drop(session);
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    project::log(
        dir,
        "showcased",
        json!({ "concept": req.concept, "scenes": scenes, "failed": failed }),
    )?;
    Ok(
        json!({ "concept": req.concept, "results": results, "failed": failed, "problems": problems }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    #[test]
    fn scenes_and_limits_are_checked() {
        let one = |s: &str| vec![s.to_string()];
        assert!(check_request("necklace", &one("bokeh-blue"), 1200, 256).is_ok());
        let e = check_request("necklace", &one("beach"), 1200, 256).unwrap_err();
        assert!(e.to_string().contains("beach"));
        assert!(e.hint.as_deref().unwrap_or("").contains("studio"));
        let e = check_request("pendant", &one("wrist"), 1200, 256).unwrap_err();
        assert!(e.to_string().contains("bracelets and bangles"));
        assert!(check_request("bracelet", &one("wrist"), 1200, 256).is_ok());
        assert!(check_request("bracelet", &one("studio"), 100, 256).is_err());
        assert!(check_request("bracelet", &one("studio"), 1200, 1).is_err());
    }

    #[test]
    fn images_are_never_overwritten() {
        let root = temp_root("showcase");
        let a = free_name(&root, "R1-02", "studio");
        assert!(a.ends_with("R1-02-studio.png"));
        std::fs::write(&a, b"x").unwrap();
        let b = free_name(&root, "R1-02", "studio");
        assert!(b.ends_with("R1-02-studio-2.png"));
        std::fs::write(&b, b"x").unwrap();
        assert!(free_name(&root, "R1-02", "studio").ends_with("R1-02-studio-3.png"));
        assert_eq!(std::fs::read(&a).unwrap(), b"x");
    }

    #[test]
    fn file_names_are_strict() {
        assert_eq!(
            parse_file_name("R1-02-studio.png").as_deref(),
            Some("R1-02")
        );
        assert_eq!(
            parse_file_name("R1-02-bokeh-blue-3.png").as_deref(),
            Some("R1-02")
        );
        assert_eq!(
            parse_file_name("R12-104-wrist.png").as_deref(),
            Some("R12-104")
        );
        assert!(parse_file_name("R1-02-beach.png").is_none());
        assert!(parse_file_name("..-studio.png").is_none());
        assert!(parse_file_name("R1-02-studio.json").is_none());
        assert!(parse_file_name("R1-02-studio-x.png").is_none());
    }

    #[test]
    fn status_records_follow_the_command() {
        let dir = temp_root("status");
        let scenes = vec!["studio".to_string(), "suede".to_string()];
        let mut p = Progress::start(&dir, "R1-02", &scenes);
        p.set(0, "running", None, None);
        let rec = |s: &str| record(&dir, "R1-02", s).unwrap();
        assert_eq!(rec("studio").state, "running");
        assert_eq!(rec("suede").state, "queued");
        assert!(rec("studio").live() && rec("suede").live());
        p.set(0, "done", Some("R1-02-studio.png".into()), None);
        assert_eq!(rec("studio").file.as_deref(), Some("R1-02-studio.png"));
        assert!(!rec("studio").live());
        // The command ends early: the scene it never reached is failed, the finished one is kept.
        drop(p);
        assert_eq!(rec("suede").state, "failed");
        assert!(rec("suede").error.is_some());
        assert_eq!(rec("studio").state, "done");
    }

    #[test]
    fn abandoned_and_damaged_records() {
        let dir = temp_root("status-bad");
        let path = record_path(&dir, "R1-02", "studio").unwrap();
        let write = |v: Value| fsx::write_json(&path, &v).unwrap();
        let base = json!({ "concept": "R1-02", "scene": "studio", "state": "running",
            "created": "2026-01-01T00:00:00Z", "beat": unix_now() - STALE_SECS - 5 });
        write(base.clone());
        assert!(!record(&dir, "R1-02", "studio").unwrap().live());
        let mut other = base.clone();
        other["concept"] = json!("R1-03");
        write(other);
        assert!(record(&dir, "R1-02", "studio").is_none());
        let mut outside = base;
        outside["file"] = json!("../../project.json");
        write(outside);
        assert!(record(&dir, "R1-02", "studio").is_none());
        std::fs::write(&path, b"{ broken").unwrap();
        assert!(record(&dir, "R1-02", "studio").is_none());
        assert!(record_path(&dir, "../x", "studio").is_none());
        assert!(record_path(&dir, "R1-02", "../x").is_none());
    }

    #[test]
    fn stones_are_disclosed() {
        let c = json!({ "model": { "parts": [
            { "type": "donut", "material": { "photo": "S6" } },
            { "type": "accent-row", "gem": "diamond" },
            { "type": "bead", "material": "jade-icy" }
        ]}});
        let (photos, presets) = stones_of(&c);
        assert_eq!(photos.into_iter().collect::<Vec<_>>(), vec!["S6"]);
        assert_eq!(presets.into_iter().collect::<Vec<_>>(), vec!["jade-icy"]);
    }

    #[test]
    fn delivered_images_are_checked() {
        let mut png = Vec::new();
        image::RgbaImage::new(600, 600)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(server::check_showcase_png(&png, 600).is_ok());
        assert!(server::check_showcase_png(&png, 1200)
            .unwrap_err()
            .contains("expected 1200x1200"));
        assert!(server::check_showcase_png(b"GIF89a....", 600)
            .unwrap_err()
            .contains("not a PNG"));
    }

    #[test]
    fn images_saved_together_get_their_own_names() {
        let root = temp_root("showcase-save");
        let out = root.join("rounds").join("1").join("showcase");
        let mut names: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..8u8)
                .map(|i| {
                    let (root, out) = (&root, &out);
                    s.spawn(move || {
                        let f = save_image(root, out, "R1-02", "studio", &[i; 64]).unwrap();
                        // Each command reads back its own image.
                        assert_eq!(std::fs::read(&f).unwrap(), [i; 64]);
                        f.file_name().unwrap().to_string_lossy().to_string()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 8);
        assert_eq!(files_of(&root, "R1-02").len(), 8);
    }

    #[test]
    fn the_label_is_the_concepts() {
        let photos: BTreeSet<String> = ["S6".to_string()].into();
        let none = BTreeSet::new();
        assert_eq!(
            preservation_of(&json!({ "preservation": "strict" }), &photos),
            "strict"
        );
        assert_eq!(
            preservation_of(&json!({ "preservation": "creative" }), &photos),
            "creative"
        );
        assert_eq!(
            preservation_of(&json!({ "preservation": "creative" }), &none),
            "creative"
        );
        // Never strict for a simulated stone, whatever the file says.
        assert_eq!(
            preservation_of(&json!({ "preservation": "strict" }), &none),
            "creative"
        );
        assert_eq!(preservation_of(&json!({}), &photos), "strict");
        assert_eq!(preservation_of(&json!({}), &none), "creative");
    }

    #[test]
    fn interrupted_records_are_marked_once() {
        let dir = temp_root("status-interrupted");
        let scenes = vec!["studio".to_string(), "suede".to_string()];
        let mut p = Progress::start(&dir, "R1-02", &scenes);
        p.set(0, "done", Some("R1-02-studio.png".into()), None);
        p.set(1, "running", None, None);
        // The command is killed: no destructor runs.
        std::mem::forget(p);
        for s in &scenes {
            mark_interrupted(&record_path(&dir, "R1-02", s).unwrap());
        }
        let rec = |s: &str| record(&dir, "R1-02", s).unwrap();
        assert_eq!(rec("studio").state, "done");
        assert_eq!(rec("studio").file.as_deref(), Some("R1-02-studio.png"));
        assert_eq!(rec("suede").state, "failed");
        assert!(rec("suede").error.unwrap().starts_with("interrupted"));
        // Not a status record: untouched.
        let other = dir.join("other.json");
        std::fs::write(&other, b"{\"state\": \"running\"}").unwrap();
        mark_interrupted(&other);
        assert_eq!(std::fs::read(&other).unwrap(), b"{\"state\": \"running\"}");
    }

    #[test]
    fn a_changed_approved_concept_is_refused() {
        let root = temp_root("showcase-approved");
        let (dir, p) = project::create(&root, "S", "en", None).unwrap();
        project::new_round(&dir, "", None).unwrap();
        let file = ids::concept_path(&dir, "R1-01").unwrap();
        let concept = json!({ "id": "R1-01", "model": { "layout": "pendant", "parts": [] } });
        fsx::write_json(&file, &concept).unwrap();
        project::decide(&dir, "R1-01", true, "test", "").unwrap();
        let mut edited = concept.clone();
        edited["model"]["layout"] = json!("ring");
        fsx::write_json(&file, &edited).unwrap();
        let req = Request {
            concept: "R1-01",
            scenes: &[],
            size: 600,
            samples: 16,
        };
        let e = run(&root, &p.id, &req).unwrap_err();
        assert!(e.message.contains("changed after the approval"), "{e}");
        // Refused before anything was started or recorded.
        assert!(record(&dir, "R1-01", "studio").is_none());
    }
}
