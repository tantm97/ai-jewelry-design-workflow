//! Renders concepts to PNG through a headless browser pointed at the loopback server.

use crate::browser;
use crate::error::{fail, JdwError, Result};
use crate::ids;
use crate::lock;
use crate::project;
use crate::server;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const VIEWS: [&str; 6] = ["front", "three-quarter", "side", "back", "top", "whole"];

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
    let ctx = Arc::new(server::Ctx {
        dir: dir.clone(),
        project_id: project_id.to_string(),
        drafts: Vec::new(),
        reports: Mutex::new(HashMap::new()),
        showcase: Mutex::new(HashMap::new()),
    });
    let running = server::start(Arc::clone(&ctx), 0)?;
    let session = browser::Session::start("browser", &[]);
    let mut results = Vec::new();
    let started = Instant::now();
    for id in &targets {
        let Some((r, _)) = ids::parse_concept_id(id) else {
            continue;
        };
        let rdir = ids::round_dir(&dir, r).join("renders");
        // An approved concept whose file was changed since is not drawn at all.
        let changed = project::check_unchanged(&dir, id).err();
        for view in &views {
            let file = rdir.join(format!("{id}-{view}.png"));
            if let Some(e) = &changed {
                results.push(json!({ "concept": id, "view": view, "error": e.to_string() }));
                continue;
            }
            if keeps_approved(&dir, id, &file) {
                results.push(kept(id, view, &file));
                continue;
            }
            let tmp = rdir.join(format!(".{id}-{view}.tmp.png"));
            let url = format!(
                "http://127.0.0.1:{}/r/render.html?concept={id}&view={view}&report=1",
                running.port
            );
            let shot = Job {
                browser: &browser,
                session: &session,
                url: &url,
                tmp: &tmp,
                file: &file,
                size: req.size,
                ctx: &ctx,
                key: format!("{id}/{view}"),
                concept: Some((&dir, id)),
            };
            let mut r = shoot(&shot);
            r["concept"] = json!(id);
            r["view"] = json!(view);
            results.push(r);
        }
    }
    running.stop();
    drop(session);
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    project::log(
        &dir,
        "rendered",
        json!({ "concepts": targets, "views": views, "failed": failed }),
    )?;
    Ok(json!({
        "problems": problem_count(&results),
        "results": results,
        "failed": failed,
        "seconds": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        "browser": browser,
    }))
}

/// An approved concept keeps the image it has.
fn keeps_approved(dir: &Path, id: &str, file: &Path) -> bool {
    file.is_file() && project::decisions(dir).get(id).map(String::as_str) == Some("approved")
}

fn kept(id: &str, view: &str, file: &Path) -> Value {
    json!({ "concept": id, "view": view, "file": file, "kept": "approved designs are never re-rendered" })
}

/// Moves a finished image into place, unless the concept was approved while it was drawn and
/// already has this image: then the new one is dropped. Ok(false) when the old image was kept.
/// Holds the project's lock, so a decision cannot land between the check and the move.
fn replace_image(dir: &Path, id: &str, tmp: &Path, file: &Path) -> Result<bool> {
    let _lock = lock::project(dir)?;
    if keeps_approved(dir, id, file) {
        let _ = std::fs::remove_file(tmp);
        return Ok(false);
    }
    std::fs::rename(tmp, file)
        .map(|()| true)
        .map_err(|e| JdwError::new(format!("could not save {}: {e}", file.display())))
}

/// How many images were drawn with something wrong: spec errors, construction problems, or no
/// report from the page. Images that failed are counted apart.
fn problem_count(results: &[Value]) -> usize {
    let some = |v: &Value| match v {
        Value::Array(a) => !a.is_empty(),
        Value::String(_) => true,
        _ => false,
    };
    results
        .iter()
        .filter(|r| {
            r.get("error").is_none() && (some(&r["spec_errors"]) || some(&r["construction"]))
        })
        .count()
}

struct Job<'a> {
    browser: &'a Path,
    session: &'a browser::Session,
    url: &'a str,
    tmp: &'a Path,
    file: &'a Path,
    size: u32,
    ctx: &'a server::Ctx,
    /// Report key the page posts under: "<concept or draft>/<view>".
    key: String,
    /// The project and concept the image belongs to; None for a draft preview.
    concept: Option<(&'a Path, &'a str)>,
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
            session: j.session,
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
        let saved = match j.concept {
            Some((dir, id)) => replace_image(dir, id, j.tmp, j.file),
            None => std::fs::rename(j.tmp, j.file)
                .map(|()| true)
                .map_err(|e| JdwError::new(format!("could not save {}: {e}", j.file.display()))),
        };
        match saved {
            Ok(true) => {}
            // Approved while it was being drawn: the image the user approved stays.
            Ok(false) => {
                return json!({ "file": j.file, "kept": "approved designs are never re-rendered" })
            }
            Err(e) => {
                let _ = std::fs::remove_file(j.tmp);
                return json!({ "error": e.to_string() });
            }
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
    let session = browser::Session::start("browser", &[]);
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
                session: &session,
                url: &url,
                tmp: &tmp,
                file: &file,
                size,
                ctx: &ctx,
                key: format!("draft-{i}/{view}"),
                concept: None,
            });
            r["draft"] = json!(stem);
            r["view"] = json!(view);
            record_preview(&dir, &drafts[i].1, &r)?;
            results.push(r);
        }
    }
    running.stop();
    drop(session);
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    Ok(json!({
        "problems": problem_count(&results),
        "results": results,
        "failed": failed,
        "seconds": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
    }))
}

/// Records what one preview image says about its draft, for `jdw concept add`. A check is
/// recorded only when the page sent both lists; a page that reported without the construction
/// list failed before the check ran, so an earlier pass of the same draft is forgotten. No report
/// at all (the browser failed) changes nothing.
fn record_preview(dir: &Path, draft: &Value, result: &Value) -> Result<()> {
    let texts = |v: &Value| -> Option<Vec<String>> {
        Some(
            v.as_array()?
                .iter()
                .filter_map(|e| e.as_str().map(str::to_string))
                .collect(),
        )
    };
    match (
        texts(&result["construction"]),
        texts(&result["spec_errors"]),
    ) {
        (Some(construction), Some(spec)) => {
            crate::concepts::record_check(dir, draft, &construction, &spec)
        }
        (None, Some(_)) => crate::concepts::forget_check(dir, draft),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    #[test]
    fn the_views_are_the_ones_the_renderer_draws() {
        let v: Value =
            serde_json::from_slice(&crate::assets::get("renderer/parts.json").unwrap()).unwrap();
        let listed: Vec<&str> = v["views"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(listed, VIEWS);
        assert!(VIEWS.contains(&"whole"));
        let root = temp_root("render-view");
        project::create(&root, "R", "en", None).unwrap();
        let err = preview(&root, "r", &[], &["entire".to_string()], 640).unwrap_err();
        let text = format!("{err:?}");
        assert!(
            text.contains("entire")
                && text.contains("front, three-quarter, side, back, top, whole"),
            "{text}"
        );
    }

    #[test]
    fn problems_are_counted_apart_from_failures() {
        let results = [
            json!({ "file": "a.png", "spec_errors": [], "construction": [] }),
            json!({ "file": "b.png", "spec_errors": ["part 2: link 99"], "construction": [] }),
            json!({ "file": "c.png", "spec_errors": [], "construction": ["part 3 floats"] }),
            json!({ "file": "d.png", "spec_errors": "not reported: the page did not finish; check the image" }),
            json!({ "error": "the browser did not finish within 60 s" }),
            json!({ "file": "e.png", "kept": "approved designs are never re-rendered" }),
        ];
        assert_eq!(problem_count(&results), 3);
    }

    #[test]
    fn an_approval_during_a_render_keeps_the_image() {
        let root = temp_root("render-approved");
        let (dir, _) = project::create(&root, "R", "en", None).unwrap();
        project::new_round(&dir, "", None).unwrap();
        crate::fsx::write_atomic(&ids::concept_path(&dir, "R1-01").unwrap(), b"{}").unwrap();
        let rdir = ids::round_dir(&dir, 1).join("renders");
        let file = rdir.join("R1-01-front.png");
        let tmp = rdir.join(".R1-01-front.tmp.png");
        std::fs::write(&file, b"first").unwrap();
        // Not approved: a new render replaces the image.
        std::fs::write(&tmp, b"second").unwrap();
        assert!(replace_image(&dir, "R1-01", &tmp, &file).unwrap());
        assert_eq!(std::fs::read(&file).unwrap(), b"second");
        // The render started, then the user approved: the approved image stays.
        std::fs::write(&tmp, b"third").unwrap();
        project::decide(&dir, "R1-01", true, "gallery", "").unwrap();
        assert!(!replace_image(&dir, "R1-01", &tmp, &file).unwrap());
        assert_eq!(std::fs::read(&file).unwrap(), b"second");
        assert!(!tmp.exists());
        // A view the approved concept does not have yet may still be drawn.
        let side = rdir.join("R1-01-side.png");
        std::fs::write(&tmp, b"side").unwrap();
        assert!(replace_image(&dir, "R1-01", &tmp, &side).unwrap());
    }

    #[test]
    fn only_a_complete_report_records_a_check() {
        let root = temp_root("render-record");
        let (dir, _) = project::create(&root, "R", "en", None).unwrap();
        let draft = json!({ "model": { "layout": "pendant", "parts": [] } });
        let checks = || -> serde_json::Map<String, Value> {
            crate::fsx::read_json(&dir.join(crate::concepts::CHECKS_FILE)).unwrap_or_default()
        };
        // The browser failed: nothing known.
        record_preview(&dir, &draft, &json!({ "error": "no screenshot" })).unwrap();
        // The page never reported.
        record_preview(
            &dir,
            &draft,
            &json!({ "file": "a.png", "spec_errors": "not reported" }),
        )
        .unwrap();
        assert!(checks().is_empty());
        record_preview(
            &dir,
            &draft,
            &json!({ "file": "a.png", "spec_errors": ["link 99"], "construction": [] }),
        )
        .unwrap();
        let all = checks();
        let rec = &all[&crate::concepts::model_key(&draft)];
        assert_eq!(rec["spec_errors"], json!(["link 99"]));
        assert_eq!(rec["construction"], json!([]));
        // The page failed before the construction check (errors, no list): not a clean check,
        // and the earlier one is dropped.
        record_preview(
            &dir,
            &draft,
            &json!({ "file": "a.png", "spec_errors": ["TypeError"], "construction": null }),
        )
        .unwrap();
        assert!(checks().is_empty());
    }

    #[test]
    fn a_report_without_a_construction_list_is_not_a_pass() {
        use std::io::{Read, Write};
        let root = temp_root("render-report");
        let (dir, p) = project::create(&root, "R", "en", None).unwrap();
        let ctx = Arc::new(server::Ctx {
            dir,
            project_id: p.id,
            drafts: Vec::new(),
            reports: Mutex::new(HashMap::new()),
            showcase: Mutex::new(HashMap::new()),
        });
        let running = server::start(Arc::clone(&ctx), 0).unwrap();
        let post = |body: Value| {
            let body = body.to_string();
            let port = running.port;
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let head = format!(
                "POST /api/render-report HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            s.write_all(head.as_bytes()).unwrap();
            s.write_all(body.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        };
        post(json!({ "concept": "draft-0", "view": "front", "errors": ["TypeError: x"] }));
        post(json!({ "concept": "draft-1", "view": "front", "errors": [], "construction": [] }));
        post(
            json!({ "concept": "draft-2", "view": "front", "errors": [], "construction": "none" }),
        );
        let reports = ctx.reports.lock().unwrap().clone();
        running.stop();
        assert_eq!(reports["draft-0/front"]["errors"], json!(["TypeError: x"]));
        assert!(reports["draft-0/front"]["construction"].is_null());
        assert_eq!(reports["draft-1/front"]["construction"], json!([]));
        assert!(reports["draft-2/front"]["construction"].is_null());
        // And the draft whose page failed gets no check recorded.
        let draft = json!({ "model": { "layout": "pendant", "parts": [] } });
        let r = &reports["draft-0/front"];
        let result = json!({ "file": "a.png", "spec_errors": r["errors"], "construction": r["construction"] });
        record_preview(&ctx.dir, &draft, &result).unwrap();
        assert!(!ctx.dir.join(crate::concepts::CHECKS_FILE).exists());
    }
}
