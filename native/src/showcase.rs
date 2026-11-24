//! Showcase renders: product-photo images of a concept in a named scene, path traced by the local
//! headless browser in real time. The page delivers the PNG to the loopback server with a one-time
//! token; images are never overwritten.

use crate::browser;
use crate::clock;
use crate::concepts;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::project;
use crate::server;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SCENES: [&str; 5] = ["studio", "bokeh-blue", "bokeh-warm", "suede", "wrist"];
const WRIST_LAYOUTS: [&str; 2] = ["bracelet", "bangle"];
const DEADLINE: Duration = Duration::from_secs(600);

pub struct Request<'a> {
    pub concept: &'a str,
    pub scenes: &'a [String],
    pub size: u32,
    pub samples: u32,
}

/// Checks the request against the concept before any browser starts.
pub fn check_request(layout: &str, scenes: &[String], size: u32, samples: u32) -> Result<()> {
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

/// Showcase image file names of a concept, oldest first.
pub fn files_of(dir: &Path, id: &str) -> Vec<String> {
    let Some((r, _)) = ids::parse_concept_id(id) else {
        return Vec::new();
    };
    let sdir = ids::round_dir(dir, r).join("showcase");
    let mut out: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(&sdir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (parse_file_name(&name).as_deref() == Some(id)).then(|| {
                let t = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                (t, name)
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
    let layout = concept["model"]["layout"].as_str().unwrap_or("");
    let scenes: Vec<String> = if req.scenes.is_empty() {
        vec!["studio".to_string()]
    } else {
        req.scenes.to_vec()
    };
    check_request(layout, &scenes, req.size, req.samples)?;
    let (round, _) = ids::parse_concept_id(req.concept)
        .ok_or_else(|| JdwError::new(format!("invalid concept id {:?}", req.concept)))?;
    let out_dir = ids::round_dir(&dir, round).join("showcase");
    fsx::create_dir(&out_dir)?;
    let browser = browser::find()?;
    let ctx = Arc::new(server::Ctx {
        dir: dir.clone(),
        project_id: project_id.to_string(),
        drafts: Vec::new(),
        reports: Mutex::new(HashMap::new()),
        showcase: Mutex::new(HashMap::new()),
    });
    let running = server::start(Arc::clone(&ctx), 0)?;
    let profile = std::env::temp_dir().join(format!("jdw-showcase-{}", std::process::id()));
    let (photos, presets) = stones_of(&concept);
    let mut results = Vec::new();
    for scene in &scenes {
        let started = Instant::now();
        let mut outcome = Err("not run".to_string());
        let mut samples = None;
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
                ctx.showcase
                    .lock()
                    .map(|m| m.get(&tok).is_some_and(|s| s.result.is_some()))
                    .unwrap_or(false)
            };
            let ran = browser::run_until(
                &browser, &profile, &url, req.size, req.size, DEADLINE, &done,
            );
            let slot = ctx.showcase.lock().ok().and_then(|mut m| m.remove(&tok));
            match (ran, slot.and_then(|s| s.result.map(|r| (r, s.samples)))) {
                (_, Some((r, n))) => {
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
                let file = free_name(&out_dir, req.concept, scene);
                fsx::write_atomic(&file, &png)?;
                let meta = json!({
                    "concept": req.concept,
                    "scene": scene,
                    "size": req.size,
                    "samples": samples,
                    "seconds": seconds,
                    "created": clock::now(),
                    "stone_sources": photos,
                    "simulated_stones": presets,
                    "preservation": if photos.is_empty() { "creative" } else { "strict" },
                    "note": if photos.is_empty() {
                        "Conceptual visualisation; the stone is simulated with a preset.".to_string()
                    } else {
                        "Conceptual visualisation; the stone's face shows the photo's own pixels, its sides, back and the lighting outside the face are reconstructed.".to_string()
                    },
                });
                fsx::write_json(&file.with_extension("json"), &meta)?;
                results.push(
                    json!({ "scene": scene, "file": file, "samples": samples, "seconds": seconds }),
                );
            }
            Err(e) => results.push(json!({ "scene": scene, "error": e, "seconds": seconds })),
        }
    }
    running.stop();
    let _ = std::fs::remove_dir_all(&profile);
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    project::log(
        &dir,
        "showcased",
        json!({ "concept": req.concept, "scenes": scenes, "failed": failed }),
    )?;
    Ok(json!({ "concept": req.concept, "results": results, "failed": failed }))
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
}
