//! Renders concepts to PNG through a headless browser pointed at the loopback server.

use crate::browser;
use crate::error::{fail, JdwError, Result};
use crate::ids;
use crate::project;
use crate::server;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const VIEWS: [&str; 5] = ["front", "three-quarter", "side", "back", "top"];

pub struct Request<'a> {
    pub round: Option<u32>,
    pub concepts: &'a [String],
    pub views: &'a [String],
    pub size: u32,
}

pub fn run(root: &Path, project_id: &str, req: &Request) -> Result<Value> {
    let (dir, _) = project::open(root, project_id)?;
    for v in req.views {
        if !VIEWS.contains(&v.as_str()) {
            return Err(JdwError::new(format!("unknown view {v:?}"))
                .hint(format!("views: {}", VIEWS.join(", "))));
        }
    }
    if !(300..=2400).contains(&req.size) {
        return fail("size must be from 300 to 2400 pixels");
    }
    let targets: Vec<String> = if req.concepts.is_empty() {
        let rounds = project::rounds(&dir);
        let r = match req.round {
            Some(n) => project::load_round(&dir, n)?,
            None => rounds
                .last()
                .cloned()
                .ok_or_else(|| JdwError::new("the project has no rounds yet"))?,
        };
        r.concepts
    } else {
        for c in req.concepts {
            if ids::concept_path(&dir, c).map(|p| p.is_file()) != Some(true) {
                return fail(format!("no concept {c} in this project"));
            }
        }
        req.concepts.to_vec()
    };
    if targets.is_empty() {
        return fail("nothing to render: the round has no concepts");
    }
    let views: Vec<String> = if req.views.is_empty() {
        vec!["three-quarter".to_string()]
    } else {
        req.views.to_vec()
    };
    let browser = browser::find()?;
    let decisions = project::decisions(&dir);
    let ctx = Arc::new(server::Ctx {
        dir: dir.clone(),
        project_id: project_id.to_string(),
        drafts: Vec::new(),
        reports: Mutex::new(HashMap::new()),
        showcase: Mutex::new(HashMap::new()),
    });
    let running = server::start(Arc::clone(&ctx), 0)?;
    let profile = std::env::temp_dir().join(format!("jdw-browser-{}", std::process::id()));
    let mut results = Vec::new();
    let started = Instant::now();
    for id in &targets {
        let Some((r, _)) = ids::parse_concept_id(id) else {
            continue;
        };
        let rdir = ids::round_dir(&dir, r).join("renders");
        for view in &views {
            let file = rdir.join(format!("{id}-{view}.png"));
            if decisions.get(id).map(String::as_str) == Some("approved") && file.is_file() {
                results.push(json!({ "concept": id, "view": view, "file": file, "kept": "approved designs are never re-rendered" }));
                continue;
            }
            let tmp = rdir.join(format!(".{id}-{view}.tmp.png"));
            let url = format!(
                "http://127.0.0.1:{}/r/render.html?concept={id}&view={view}&report=1",
                running.port
            );
            let shot = Job {
                browser: &browser,
                profile: &profile,
                url: &url,
                tmp: &tmp,
                file: &file,
                size: req.size,
                ctx: &ctx,
                key: format!("{id}/{view}"),
            };
            let mut r = shoot(&shot);
            r["concept"] = json!(id);
            r["view"] = json!(view);
            results.push(r);
        }
    }
    running.stop();
    let _ = std::fs::remove_dir_all(&profile);
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    project::log(
        &dir,
        "rendered",
        json!({ "concepts": targets, "views": views, "failed": failed }),
    )?;
    Ok(json!({
        "results": results,
        "failed": failed,
        "seconds": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        "browser": browser,
    }))
}

struct Job<'a> {
    browser: &'a Path,
    profile: &'a Path,
    url: &'a str,
    tmp: &'a Path,
    file: &'a Path,
    size: u32,
    ctx: &'a server::Ctx,
    /// Report key the page posts under: "<concept or draft>/<view>".
    key: String,
}

/// One screenshot, saved atomically, with the page's own error report. A shot is retried once when
/// the browser fails or when the page never reported that it finished drawing (a blank capture).
fn shoot(j: &Job) -> Value {
    let t0 = Instant::now();
    let mut last: Value = json!({ "error": "not run" });
    for attempt in 0..2 {
        if let Ok(mut m) = j.ctx.reports.lock() {
            m.remove(&j.key);
        }
        let outcome = browser::screenshot(&browser::Shot {
            browser: j.browser,
            profile: j.profile,
            url: j.url,
            out: j.tmp,
            width: j.size,
            height: j.size,
            deadline: Duration::from_secs(60),
        });
        if let Err(e) = outcome {
            let _ = std::fs::remove_file(j.tmp);
            last = json!({ "error": e.to_string() });
            continue;
        }
        // The page posts its own report when it has drawn; give a late report a moment.
        let wait = Instant::now();
        let report = loop {
            let r = j
                .ctx
                .reports
                .lock()
                .ok()
                .and_then(|m| m.get(&j.key).cloned());
            if r.is_some() || wait.elapsed() > Duration::from_millis(1500) {
                break r;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if report.is_none() && attempt == 0 {
            let _ = std::fs::remove_file(j.tmp);
            continue;
        }
        if let Err(e) = std::fs::rename(j.tmp, j.file) {
            let _ = std::fs::remove_file(j.tmp);
            return json!({ "error": format!("could not save {}: {e}", j.file.display()) });
        }
        return match report {
            Some(r) => json!({
                "file": j.file,
                "ms": t0.elapsed().as_millis() as u64,
                "spec_errors": r["errors"],
                "construction": r["construction"],
            }),
            None => json!({
                "file": j.file,
                "ms": t0.elapsed().as_millis() as u64,
                "spec_errors": "not reported: the page did not finish; check the image",
            }),
        };
    }
    last
}

/// Validates draft files and renders them to <project>/drafts/previews/ without adding them.
pub fn preview(
    root: &Path,
    project_id: &str,
    files: &[std::path::PathBuf],
    views: &[String],
    size: u32,
) -> Result<Value> {
    let (dir, _) = project::open(root, project_id)?;
    let views: Vec<String> = if views.is_empty() {
        vec!["three-quarter".to_string()]
    } else {
        views.to_vec()
    };
    for v in &views {
        if !VIEWS.contains(&v.as_str()) {
            return Err(JdwError::new(format!("unknown view {v:?}"))
                .hint(format!("views: {}", VIEWS.join(", "))));
        }
    }
    if !(300..=2400).contains(&size) {
        return fail("size must be from 300 to 2400 pixels");
    }
    let mut drafts = Vec::new();
    let mut problems = Vec::new();
    for f in files {
        match crate::concepts::check_file(&dir, f) {
            Ok(mut v) => {
                let stem = f
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                v["id"] = json!(format!("draft {stem}"));
                drafts.push((stem, v));
            }
            Err(e) => problems.push(e.message),
        }
    }
    if !problems.is_empty() {
        return Err(JdwError::new(format!(
            "fix these drafts first:\n  {}",
            problems.join("\n  ")
        )));
    }
    let browser = browser::find()?;
    let ctx = Arc::new(server::Ctx {
        dir: dir.clone(),
        project_id: project_id.to_string(),
        drafts: drafts.iter().map(|(_, v)| v.clone()).collect(),
        reports: Mutex::new(HashMap::new()),
        showcase: Mutex::new(HashMap::new()),
    });
    let running = server::start(Arc::clone(&ctx), 0)?;
    let profile = std::env::temp_dir().join(format!("jdw-browser-{}", std::process::id()));
    let out = dir.join("drafts").join("previews");
    crate::fsx::create_dir(&out)?;
    let started = Instant::now();
    let mut results = Vec::new();
    for (i, (stem, _)) in drafts.iter().enumerate() {
        let safe: String = stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        for view in &views {
            let file = out.join(format!("{safe}-{view}.png"));
            let tmp = out.join(format!(".{safe}-{view}.tmp.png"));
            let url = format!(
                "http://127.0.0.1:{}/r/render.html?draft={i}&view={view}&report=1",
                running.port
            );
            let mut r = shoot(&Job {
                browser: &browser,
                profile: &profile,
                url: &url,
                tmp: &tmp,
                file: &file,
                size,
                ctx: &ctx,
                key: format!("draft-{i}/{view}"),
            });
            r["draft"] = json!(stem);
            r["view"] = json!(view);
            if let Some(list) = r["construction"].as_array() {
                let problems: Vec<String> = list
                    .iter()
                    .filter_map(|e| e.as_str().map(str::to_string))
                    .collect();
                crate::concepts::record_check(&dir, &drafts[i].1, &problems)?;
            }
            results.push(r);
        }
    }
    running.stop();
    let _ = std::fs::remove_dir_all(&profile);
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    Ok(
        json!({ "results": results, "failed": failed, "seconds": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0 }),
    )
}
