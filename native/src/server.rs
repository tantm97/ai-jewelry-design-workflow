//! Loopback HTTP server for the gallery and for rendering. Listens on 127.0.0.1 only, refuses a
//! foreign Host, refuses a POST from a foreign Origin, and serves only fixed asset paths and
//! project files whose names match their patterns.

use crate::assets;
use crate::concepts;
use crate::error::{JdwError, Result};
use crate::feedback;
use crate::ids;
use crate::project;
use crate::sources;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

pub struct Ctx {
    pub dir: PathBuf,
    pub project_id: String,
    /// Draft concepts being previewed (not part of the project).
    pub drafts: Vec<Value>,
    /// Render reports posted by the page: "<concept>/<view>" -> errors.
    pub reports: Mutex<HashMap<String, Value>>,
    /// Showcase renders waiting for their image, by one-time token.
    pub showcase: Mutex<HashMap<String, ShowcaseSlot>>,
}

/// One showcase render: the image size it must have, and what the page delivered.
pub struct ShowcaseSlot {
    pub size: u32,
    /// The PNG, or the reason the page gave up (construction problems, a render error).
    pub result: Option<std::result::Result<Vec<u8>, String>>,
    /// Samples the page reports it reached.
    pub samples: Option<u32>,
}

/// Largest showcase image accepted from the page.
pub const MAX_SHOWCASE_PNG: usize = 40 * 1024 * 1024;

fn query_value(url: &str, key: &str) -> Option<String> {
    url.split_once('?')?.1.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| v.to_string())
    })
}

/// Checks a delivered showcase image: a PNG of exactly `size` x `size`, read without decoding a
/// larger picture than announced.
pub fn check_showcase_png(body: &[u8], size: u32) -> std::result::Result<(), String> {
    let reader =
        image::ImageReader::with_format(std::io::Cursor::new(body), image::ImageFormat::Png);
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("not a PNG: {e}"))?;
    if (w, h) != (size, size) {
        return Err(format!("expected {size}x{size}, got {w}x{h}"));
    }
    image::load_from_memory_with_format(body, image::ImageFormat::Png)
        .map(|_| ())
        .map_err(|e| format!("the PNG does not decode: {e}"))
}

fn showcase_post(mut req: Request, ctx: &Ctx, path: &str, url: &str) {
    let token = query_value(url, "token").unwrap_or_default();
    let known = ctx
        .showcase
        .lock()
        .ok()
        .map(|m| m.get(&token).map(|s| (s.size, s.result.is_some())))
        .unwrap_or(None);
    let Some((size, delivered)) = known else {
        return json_response(req, 403, &json!({ "error": "unknown showcase token" }));
    };
    if delivered {
        return json_response(req, 409, &json!({ "error": "already delivered" }));
    }
    let limit = if path == "/api/showcase/result" {
        MAX_SHOWCASE_PNG
    } else {
        feedback::MAX_BODY
    };
    let mut body = Vec::new();
    let read = req
        .as_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut body);
    if read.is_err() || body.len() > limit {
        return json_response(req, 413, &json!({ "error": "body too large" }));
    }
    let (status, outcome): (u16, std::result::Result<Vec<u8>, String>) =
        if path == "/api/showcase/result" {
            match check_showcase_png(&body, size) {
                Ok(()) => (200, Ok(body)),
                Err(e) => (
                    400,
                    Err(format!("the page delivered an invalid image: {e}")),
                ),
            }
        } else {
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let reasons: Vec<String> = v["problems"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .take(50)
                        .filter_map(|e| e.as_str())
                        .map(|e| e.chars().take(400).collect())
                        .collect()
                })
                .unwrap_or_default();
            let msg = if reasons.is_empty() {
                "the page could not render the concept".to_string()
            } else {
                reasons.join("; ")
            };
            (200, Err(msg))
        };
    let samples = query_value(url, "samples").and_then(|v| v.parse::<u32>().ok());
    if let Ok(mut m) = ctx.showcase.lock() {
        if let Some(slot) = m.get_mut(&token) {
            slot.result = Some(outcome);
            slot.samples = samples;
        }
    }
    let ok = status == 200;
    json_response(req, status, &json!({ "ok": ok }))
}

pub struct Running {
    pub server: Arc<Server>,
    pub port: u16,
    pub workers: Vec<std::thread::JoinHandle<()>>,
}

impl Running {
    pub fn stop(self) {
        self.server.unblock();
        for _ in 1..self.workers.len() {
            self.server.unblock();
        }
        for w in self.workers {
            let _ = w.join();
        }
    }
}

pub fn start(ctx: Arc<Ctx>, port: u16) -> Result<Running> {
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| JdwError::new(format!("could not listen on 127.0.0.1:{port}: {e}")))?;
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .ok_or_else(|| JdwError::new("the server has no TCP address"))?;
    let server = Arc::new(server);
    let workers = (0..4)
        .map(|_| {
            let (s, c) = (Arc::clone(&server), Arc::clone(&ctx));
            std::thread::spawn(move || {
                while let Ok(req) = s.recv() {
                    handle(req, &c, port);
                }
            })
        })
        .collect();
    Ok(Running {
        server,
        port,
        workers,
    })
}

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn respond(req: Request, status: u16, ctype: &str, body: Vec<u8>) {
    let mut resp = Response::from_data(body).with_status_code(status);
    for h in [
        header("Content-Type", ctype),
        header("Cache-Control", "no-store"),
        header("X-Content-Type-Options", "nosniff"),
        header("Referrer-Policy", "no-referrer"),
    ]
    .into_iter()
    .flatten()
    {
        resp.add_header(h);
    }
    let _ = req.respond(resp);
}

fn json_response(req: Request, status: u16, v: &Value) {
    respond(req, status, "application/json", v.to_string().into_bytes());
}

fn get_header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

/// Host must be this server's loopback address; a POST must come from the same origin.
pub fn allowed(host: Option<&str>, origin: Option<&str>, post: bool, port: u16) -> bool {
    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if !host.is_some_and(|h| hosts.iter().any(|x| x == h)) {
        return false;
    }
    if post {
        return origin.is_some_and(|o| hosts.iter().any(|x| o == format!("http://{x}")));
    }
    true
}

fn handle(mut req: Request, ctx: &Ctx, port: u16) {
    let post = *req.method() == Method::Post;
    if !allowed(
        get_header(&req, "Host"),
        get_header(&req, "Origin"),
        post,
        port,
    ) {
        return respond(req, 403, "text/plain", b"forbidden".to_vec());
    }
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();
    if post && (path == "/api/showcase/result" || path == "/api/showcase/failed") {
        return showcase_post(req, ctx, &path, &url);
    }
    if post {
        let mut body = Vec::new();
        let limited = req
            .as_reader()
            .take(feedback::MAX_BODY as u64 + 1)
            .read_to_end(&mut body);
        if limited.is_err() || body.len() > feedback::MAX_BODY {
            return json_response(
                req,
                413,
                &json!({ "error": "body too large", "code": "too_large" }),
            );
        }
        return match path.as_str() {
            "/api/feedback" => match feedback::submit(&ctx.dir, &body) {
                Ok(s) => json_response(
                    req,
                    200,
                    &json!({ "ok": true, "round": s.round, "seq": s.seq }),
                ),
                Err(e) => {
                    let text = e.to_string();
                    json_response(
                        req,
                        400,
                        &json!({ "error": text, "code": feedback_error_code(&text) }),
                    )
                }
            },
            "/api/render-report" => {
                let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                if let (Some(c), Some(view)) = (v["concept"].as_str(), v["view"].as_str()) {
                    // Untrusted body: keep only lists of short strings.
                    let list = |x: &Value| -> Value {
                        Value::Array(
                            x.as_array()
                                .map(|a| {
                                    a.iter()
                                        .take(200)
                                        .filter_map(|e| e.as_str())
                                        .map(|e| json!(e.chars().take(400).collect::<String>()))
                                        .collect()
                                })
                                .unwrap_or_default(),
                        )
                    };
                    if let Ok(mut r) = ctx.reports.lock() {
                        r.insert(
                            format!("{c}/{view}"),
                            // No construction list means the check did not run: not "no problems".
                            json!({ "errors": list(&v["errors"]), "construction": if v["construction"].is_array() { list(&v["construction"]) } else { Value::Null } }),
                        );
                    }
                }
                json_response(req, 200, &json!({ "ok": true }))
            }
            _ => json_response(
                req,
                404,
                &json!({ "error": "not found", "code": "not_found" }),
            ),
        };
    }
    if *req.method() != Method::Get && *req.method() != Method::Head {
        return respond(req, 405, "text/plain", b"method not allowed".to_vec());
    }
    let asset = match path.as_str() {
        "/" => Some("gallery/index.html".to_string()),
        p if p.starts_with("/gallery/") => Some(format!("gallery/{}", &p[9..])),
        p if p.starts_with("/r/") => Some(format!("renderer/{}", &p[3..])),
        _ => None,
    };
    if let Some(a) = asset {
        if assets::exists(&a) {
            if let Ok(bytes) = assets::get(&a) {
                return respond(req, 200, assets::content_type(&a), bytes);
            }
        }
        return respond(req, 404, "text/plain", b"not found".to_vec());
    }
    if path == "/api/project" {
        return match summary(ctx) {
            Ok(v) => json_response(req, 200, &v),
            Err(e) => json_response(
                req,
                500,
                &json!({ "error": e.to_string(), "code": "project_unreadable" }),
            ),
        };
    }
    if path == "/api/showcase" {
        return json_response(req, 200, &showcase_status(&ctx.dir));
    }
    if let Some(id) = path.strip_prefix("/api/concept/") {
        let r = concepts::load(&ctx.dir, id)
            .and_then(|c| Ok(json!({ "concept": c, "sources": sources::render_info(&ctx.dir)? })));
        return match r {
            Ok(v) => json_response(req, 200, &v),
            Err(e) => json_response(req, 404, &json!({ "error": e.to_string() })),
        };
    }
    if let Some(i) = path.strip_prefix("/api/draft/") {
        let found = i.parse::<usize>().ok().and_then(|n| ctx.drafts.get(n));
        let r = match found {
            Some(c) => {
                sources::render_info(&ctx.dir).map(|s| json!({ "concept": c, "sources": s }))
            }
            None => Err(JdwError::new("no such draft")),
        };
        return match r {
            Ok(v) => json_response(req, 200, &v),
            Err(e) => json_response(req, 404, &json!({ "error": e.to_string() })),
        };
    }
    if let Some(f) = path.strip_prefix("/files/") {
        if let Some(file) = project_file(ctx, f) {
            if let Ok(bytes) = std::fs::read(&file) {
                return respond(req, 200, assets::content_type(f), bytes);
            }
        }
    }
    respond(req, 404, "text/plain", b"not found".to_vec())
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Maps /files/... to a project file, only for names that match a known pattern.
pub fn project_file(ctx: &Ctx, rel: &str) -> Option<PathBuf> {
    let (kind, name) = rel.split_once('/')?;
    if name.contains('/') || name.contains('\\') {
        return None;
    }
    match kind {
        "sources" => {
            let ok = match name.split_once('.') {
                Some((stem, "png" | "jpg" | "webp")) if stem.len() == 16 && is_hex(stem) => true,
                Some((stem, "png")) => stem
                    .strip_suffix("-cutout")
                    .is_some_and(|s| ids::parse_source_id(s).is_some()),
                _ => false,
            };
            ok.then(|| ctx.dir.join("sources").join(name))
        }
        "renders" => {
            let stem = name.strip_suffix(".png")?;
            let (id, view) = stem.rsplit_once('-')?;
            let view_ok = ["front", "three", "side", "back", "top", "whole"].contains(&view);
            // "three-quarter" splits as ("R1-01-three", "quarter").
            let (id, ok) = if view == "quarter" {
                (id.strip_suffix("-three")?, true)
            } else {
                (id, view_ok && view != "three")
            };
            let (r, _) = ids::parse_concept_id(id)?;
            ok.then(|| ids::round_dir(&ctx.dir, r).join("renders").join(name))
        }
        "showcase" => {
            let id = crate::showcase::parse_file_name(name)?;
            let (r, _) = ids::parse_concept_id(&id)?;
            Some(ids::round_dir(&ctx.dir, r).join("showcase").join(name))
        }
        _ => None,
    }
}

/// Views rendered for a concept, from the files present.
pub fn rendered_views(dir: &std::path::Path, id: &str) -> Vec<String> {
    let Some((r, _)) = ids::parse_concept_id(id) else {
        return Vec::new();
    };
    let rd = ids::round_dir(dir, r).join("renders");
    ["three-quarter", "front", "side", "back", "top", "whole"]
        .iter()
        .filter(|v| rd.join(format!("{id}-{v}.png")).is_file())
        .map(|v| v.to_string())
        .collect()
}

pub fn summary(ctx: &Ctx) -> Result<Value> {
    let (_, p) = project::open(ctx.dir.parent().unwrap_or(&ctx.dir), &ctx.project_id)?;
    let decisions = project::decisions(&ctx.dir);
    let mut rounds = Vec::new();
    for r in project::rounds(&ctx.dir) {
        let photos = feedback::photo_status(&ctx.dir, r.n);
        let sent = last_sent(&ctx.dir, r.n);
        let mut cs = Vec::new();
        for id in &r.concepts {
            let Ok(mut c) = concepts::load(&ctx.dir, id) else {
                continue;
            };
            let layout = c["model"]["layout"].as_str().unwrap_or("").to_string();
            let (stone_photos, stone_presets) = crate::showcase::stones_of(&c);
            if let Some(o) = c.as_object_mut() {
                o.insert("stone_sources".into(), json!(stone_photos));
                o.insert("simulated_stones".into(), json!(stone_presets));
                o.insert("showcase_meta".into(), showcase_meta(&ctx.dir, id));
                o.insert("last_sent".into(), json!(sent.items.get(id)));
                o.insert("scenes".into(), json!(crate::showcase::scenes_for(&layout)));
                o.insert("photos".into(), json!(photos.get(id)));
                o.remove("model");
                o.insert("renders".into(), json!(rendered_views(&ctx.dir, id)));
                o.insert(
                    "showcase".into(),
                    json!(crate::showcase::files_of(&ctx.dir, id)),
                );
                o.insert("decision".into(), json!(decisions.get(id)));
            }
            cs.push(c);
        }
        rounds.push(json!({ "n": r.n, "created": r.created, "request": r.request, "from_round": r.from_round, "concepts": cs, "last_note": sent.note }));
    }
    let srcs: Vec<Value> = sources::load(&ctx.dir)?
        .sources
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "role": s.role, "note": s.note, "size_mm": s.size_mm, "size_assumed": s.size_assumed,
                "url": format!("/files/sources/{}", s.file),
                "cutout_url": s.stone.as_ref().map(|st| format!("/files/sources/{}", st.cutout)),
                "confidence": s.stone.as_ref().map(|st| st.confidence),
            })
        })
        .collect();
    Ok(json!({
        "project": p,
        "rounds": rounds,
        "sources": srcs,
        "pending_feedback": feedback::pending(&ctx.dir).len(),
        "revision": revision(&ctx.dir),
        "max_photos": feedback::MAX_PHOTOS,
    }))
}

/// A stable code for a refused feedback, so that the page can say it in the user's language. The
/// English text stays the reference; a text this does not know gets the general code.
pub fn feedback_error_code(text: &str) -> &'static str {
    let has = |needle: &str| text.contains(needle);
    if has("invalid JSON") {
        "invalid_json"
    } else if has("feedback is too large") {
        "too_large"
    } else if has("the note is too long") {
        "note_too_long"
    } else if has("is not a concept of round") {
        "unknown_concept"
    } else if has("is named twice in one submission") {
        "design_duplicate"
    } else if has("no concept ") {
        "unknown_concept"
    } else if has("the comment on") && has("too long") {
        "comment_too_long"
    } else if has("an approval is final") {
        "approval_final"
    } else if has("unknown decision") {
        "invalid_decision"
    } else if has("product photos asked for") {
        "too_many_photos"
    } else if has("is asked for twice") {
        "photo_duplicate"
    } else if has("is already on its way") {
        "photo_busy"
    } else if has("unknown scene") || has("the wrist scene is for") {
        "invalid_scene"
    } else if has("send again") {
        "retry"
    } else if has("empty") || has("nothing to send") {
        "empty_feedback"
    } else if has("round") {
        "unknown_round"
    } else {
        "invalid_feedback"
    }
}

/// The first `max` characters of a text read from a project file.
fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// What the user last sent for a round: per design the last comment and shortlist mark, and the
/// last round note.
#[derive(Default)]
struct LastSent {
    items: std::collections::BTreeMap<String, Value>,
    note: Option<Value>,
}

/// Reads the round's feedback files, oldest first. A file that does not read is skipped: this only
/// shows the user what they sent.
fn last_sent(dir: &std::path::Path, round: u32) -> LastSent {
    let mut out = LastSent::default();
    let Ok(rd) = std::fs::read_dir(ids::round_dir(dir, round).join("feedback")) else {
        return out;
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for f in files {
        let Ok(s) = crate::fsx::read_json::<feedback::Saved>(&f) else {
            continue;
        };
        if !s.note.trim().is_empty() {
            out.note = Some(json!({
                "text": clip(s.note.trim(), 5000), "sent": clip(&s.sent, 40), "delivered": s.delivered,
            }));
        }
        for it in s.items.iter().take(400) {
            if ids::parse_concept_id(&it.id).is_none() {
                continue;
            }
            let mut entry = json!({
                "selected": it.selected, "sent": clip(&s.sent, 40), "delivered": s.delivered,
                "comment": Value::Null,
            });
            // The last comment stays when a later send has none for this design.
            if !it.comment.trim().is_empty() {
                entry["comment"] = json!({
                    "text": clip(it.comment.trim(), 2000), "sent": clip(&s.sent, 40), "delivered": s.delivered,
                });
            } else if let Some(old) = out.items.get(&it.id) {
                entry["comment"] = old["comment"].clone();
            }
            out.items.insert(it.id.clone(), entry);
        }
    }
    out
}

/// What was recorded beside each product photo of a design when it was made: the stone photos it
/// uses and the note about reconstructed parts. The file is project state: only short, known
/// values are passed on.
fn showcase_meta(dir: &std::path::Path, id: &str) -> Value {
    let mut out = serde_json::Map::new();
    let Some((r, _)) = ids::parse_concept_id(id) else {
        return Value::Object(out);
    };
    let sdir = ids::round_dir(dir, r).join("showcase");
    for name in crate::showcase::files_of(dir, id) {
        let side = sdir.join(&name).with_extension("json");
        let Ok(v) = crate::fsx::read_json::<Value>(&side) else {
            continue;
        };
        let strings = |x: &Value, keep: &dyn Fn(&str) -> bool| -> Vec<String> {
            x.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|s| keep(s))
                .take(20)
                .map(|s| clip(s, 60))
                .collect()
        };
        let preservation = match v["preservation"].as_str() {
            Some(p @ ("strict" | "creative")) => json!(p),
            _ => Value::Null,
        };
        out.insert(
            name,
            json!({
                "created": v["created"].as_str().map(|s| clip(s, 40)),
                "preservation": preservation,
                "stone_sources": strings(&v["stone_sources"], &|s| ids::parse_source_id(s).is_some()),
                "simulated_stones": strings(&v["simulated_stones"], &|_| true),
                "note": v["note"].as_str().map(|s| clip(s, 400)),
            }),
        );
    }
    Value::Object(out)
}

/// A cheap fingerprint of what the gallery shows: the open page compares it to know that Claude
/// added designs or that a decision was recorded elsewhere.
fn revision(dir: &std::path::Path) -> Value {
    let rounds = project::rounds(dir);
    let concepts: usize = rounds.iter().map(|r| r.concepts.len()).sum();
    // Timestamps have one-second steps: the number of events tells two in the same second apart.
    let text = std::fs::read_to_string(dir.join("events.jsonl")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let events = lines.len();
    let last_event = lines.last().and_then(|line| {
        let ev: Value = serde_json::from_str(line).ok()?;
        ev["ts"].as_str().map(|s| clip(s, 40))
    });
    json!({ "rounds": rounds.len(), "concepts": concepts, "events": events, "last_event": last_event })
}

/// Product photos per concept: the images present and the status of the requested ones; with it
/// the feedback still waiting for Claude and the revision. The open gallery asks for this every
/// few seconds.
fn showcase_status(dir: &std::path::Path) -> Value {
    let mut out = serde_json::Map::new();
    for r in project::rounds(dir) {
        let photos = feedback::photo_status(dir, r.n);
        for id in &r.concepts {
            out.insert(
                id.clone(),
                json!({
                    "showcase": crate::showcase::files_of(dir, id),
                    "showcase_meta": showcase_meta(dir, id),
                    "photos": photos.get(id),
                }),
            );
        }
    }
    json!({
        "concepts": out,
        "pending_feedback": feedback::pending(dir).len(),
        "revision": revision(dir),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Raw HTTP POST to the loopback server; returns the status code.
    fn post(port: u16, path: &str, body: &[u8]) -> u16 {
        post_from(port, &format!("http://127.0.0.1:{port}"), path, body)
    }

    fn post_from(port: u16, origin: &str, path: &str, body: &[u8]) -> u16 {
        use std::io::Write;
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {origin}\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        resp.split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0)
    }

    #[test]
    fn showcase_results_are_checked() {
        let ctx = Arc::new(Ctx {
            dir: PathBuf::from("/nonexistent"),
            project_id: "p".into(),
            drafts: Vec::new(),
            reports: Mutex::new(HashMap::new()),
            showcase: Mutex::new(HashMap::new()),
        });
        ctx.showcase.lock().unwrap().insert(
            "tok".into(),
            ShowcaseSlot {
                size: 64,
                result: None,
                samples: None,
            },
        );
        let running = start(Arc::clone(&ctx), 0).unwrap();
        let mut png = Vec::new();
        image::RgbaImage::new(64, 64)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        // A token no showcase issued: refused, nothing stored.
        assert_eq!(
            post(running.port, "/api/showcase/result?token=nope", &png),
            403
        );
        // Not a PNG for a valid token: refused and recorded as a failed render.
        assert_eq!(
            post(running.port, "/api/showcase/result?token=tok", b"not a png"),
            400
        );
        assert!(matches!(
            ctx.showcase.lock().unwrap()["tok"].result,
            Some(Err(_))
        ));
        // A second delivery for the same token is refused.
        assert_eq!(
            post(
                running.port,
                "/api/showcase/result?token=tok&samples=9",
                &png
            ),
            409
        );
        // A fresh token with a valid PNG of the right size is accepted.
        ctx.showcase.lock().unwrap().insert(
            "ok".into(),
            ShowcaseSlot {
                size: 64,
                result: None,
                samples: None,
            },
        );
        assert_eq!(
            post(
                running.port,
                "/api/showcase/result?token=ok&samples=256",
                &png
            ),
            200
        );
        let slots = ctx.showcase.lock().unwrap();
        assert!(matches!(slots["ok"].result, Some(Ok(_))));
        assert_eq!(slots["ok"].samples, Some(256));
        drop(slots);
        running.stop();
    }

    #[test]
    fn photo_requests_over_http() {
        use crate::fsx;
        let root = project::tests::temp_root("http-photos");
        let (dir, _) = project::create(&root, "H", "en", None).unwrap();
        let mut r = project::new_round(&dir, "", None).unwrap();
        let c = json!({ "id": "R1-01", "model": { "layout": "pendant", "parts": [] } });
        fsx::write_json(&ids::concept_path(&dir, "R1-01").unwrap(), &c).unwrap();
        r.concepts.push("R1-01".into());
        project::save_round(&dir, &r).unwrap();
        let events = fsx::read_string(&dir.join("events.jsonl")).unwrap();
        let ctx = Arc::new(Ctx {
            dir: dir.clone(),
            project_id: "h".into(),
            drafts: Vec::new(),
            reports: Mutex::new(HashMap::new()),
            showcase: Mutex::new(HashMap::new()),
        });
        let running = start(ctx, 0).unwrap();
        let port = running.port;
        let body = |id: &str, scene: &str| {
            format!(r#"{{"round":1,"items":[{{"id":"{id}","showcase":["{scene}"]}}]}}"#)
        };
        let good = body("R1-01", "studio");
        for (want, origin, b) in [
            (403, "http://evil.com", good.clone()),
            (403, "null", good.clone()),
            (400, "", body("R1-01", "beach")),
            (400, "", body("R1-01", "wrist")),
            (400, "", body("R7-01", "studio")),
        ] {
            let own = format!("http://127.0.0.1:{port}");
            let origin = if origin.is_empty() { &own } else { origin };
            assert_eq!(
                post_from(port, origin, "/api/feedback", b.as_bytes()),
                want,
                "{b}"
            );
        }
        assert!(!dir.join("rounds/1/feedback").exists());
        assert_eq!(fsx::read_string(&dir.join("events.jsonl")).unwrap(), events);
        assert_eq!(post(port, "/api/feedback", good.as_bytes()), 200);
        assert_eq!(
            showcase_status(&dir)["concepts"]["R1-01"]["photos"][0]["state"],
            "waiting"
        );
        // Asked again before Claude has it: refused.
        assert_eq!(post(port, "/api/feedback", good.as_bytes()), 400);
        running.stop();
    }

    /// Raw HTTP POST; returns the status code and the JSON body.
    fn post_json(port: u16, path: &str, body: &[u8]) -> (u16, Value) {
        use std::io::Write;
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        let status = resp
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        let json = resp
            .split_once("\r\n\r\n")
            .and_then(|(_, b)| serde_json::from_str(b).ok())
            .unwrap_or(Value::Null);
        (status, json)
    }

    /// A project with round 1 (R1-01 using stone photo S2, R1-02 with a preset stone) and an empty
    /// round 2.
    fn gallery_project(name: &str) -> (PathBuf, Arc<Ctx>) {
        use crate::fsx;
        let root = project::tests::temp_root(name);
        let (dir, p) = project::create(&root, "G", "vi", None).unwrap();
        let mut r = project::new_round(&dir, "a pendant", None).unwrap();
        let photo = json!({ "id": "R1-01", "name": "Lotus", "model": { "layout": "pendant", "parts": [
            { "type": "cabochon", "material": { "photo": "S2" } }, { "type": "bail" } ] } });
        let preset = json!({ "id": "R1-02", "name": "Leaf", "model": { "layout": "pendant", "parts": [
            { "type": "cabochon", "material": "jade-lavender" } ] } });
        for c in [&photo, &preset] {
            let id = c["id"].as_str().unwrap();
            fsx::write_json(&ids::concept_path(&dir, id).unwrap(), c).unwrap();
            r.concepts.push(id.into());
        }
        project::save_round(&dir, &r).unwrap();
        let ctx = Arc::new(Ctx {
            dir: dir.clone(),
            project_id: p.id,
            drafts: Vec::new(),
            reports: Mutex::new(HashMap::new()),
            showcase: Mutex::new(HashMap::new()),
        });
        (dir, ctx)
    }

    #[test]
    fn refused_feedback_has_a_code_and_writes_nothing() {
        use crate::fsx;
        let (dir, ctx) = gallery_project("http-codes");
        let events = fsx::read_string(&dir.join("events.jsonl")).unwrap();
        let running = start(ctx, 0).unwrap();
        let long = "x".repeat(2001);
        for (code, body) in [
            ("invalid_json", "{not json".to_string()),
            ("invalid_json", r#"{"round":1,"extra":true}"#.to_string()),
            (
                "unknown_concept",
                r#"{"round":1,"items":[{"id":"R1-09","selected":true}]}"#.to_string(),
            ),
            (
                "unknown_round",
                r#"{"round":7,"items":[{"id":"R7-01","selected":true}]}"#.to_string(),
            ),
            (
                "comment_too_long",
                format!(r#"{{"round":1,"items":[{{"id":"R1-01","comment":"{long}"}}]}}"#),
            ),
            (
                "note_too_long",
                format!(r#"{{"round":1,"note":"{}"}}"#, "x".repeat(5001)),
            ),
            (
                "invalid_decision",
                r#"{"round":1,"items":[{"id":"R1-01","decision":"maybe"}]}"#.to_string(),
            ),
            (
                "invalid_scene",
                r#"{"round":1,"items":[{"id":"R1-01","showcase":["beach"]}]}"#.to_string(),
            ),
            (
                "invalid_scene",
                r#"{"round":1,"items":[{"id":"R1-01","showcase":["wrist"]}]}"#.to_string(),
            ),
            (
                "photo_duplicate",
                r#"{"round":1,"items":[{"id":"R1-01","showcase":["studio","studio"]}]}"#
                    .to_string(),
            ),
        ] {
            let (status, v) = post_json(running.port, "/api/feedback", body.as_bytes());
            assert_eq!(status, 400, "{body}");
            assert_eq!(v["code"], code, "{v}");
            assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()));
        }
        let (status, v) = post_json(running.port, "/api/nope", b"{}");
        assert_eq!((status, v["code"].as_str()), (404, Some("not_found")));
        assert!(!dir.join("rounds/1/feedback").exists());
        assert_eq!(fsx::read_string(&dir.join("events.jsonl")).unwrap(), events);
        // An approval is recorded only by a send that holds it; rejecting it afterwards is refused.
        assert!(project::decisions(&dir).is_empty());
        let approve = br#"{"round":1,"items":[{"id":"R1-01","decision":"approve"}]}"#;
        assert_eq!(post_json(running.port, "/api/feedback", approve).0, 200);
        assert_eq!(project::decisions(&dir)["R1-01"], "approved");
        let reject = br#"{"round":1,"items":[{"id":"R1-01","decision":"reject"}]}"#;
        let (status, v) = post_json(running.port, "/api/feedback", reject);
        assert_eq!((status, v["code"].as_str()), (400, Some("approval_final")));
        assert_eq!(project::decisions(&dir)["R1-01"], "approved");
        assert_eq!(feedback_error_code("3 is already on its way"), "photo_busy");
        assert_eq!(
            feedback_error_code("9 product photos asked for; the limit is 8 at a time"),
            "too_many_photos"
        );
        assert_eq!(feedback_error_code("something new"), "invalid_feedback");
        running.stop();
    }

    #[test]
    fn summary_tells_what_was_sent_and_which_stones() {
        let (dir, ctx) = gallery_project("http-summary");
        let v = summary(&ctx).unwrap();
        let (c1, c2) = (
            &v["rounds"][0]["concepts"][0],
            &v["rounds"][0]["concepts"][1],
        );
        assert_eq!(c1["stone_sources"], json!(["S2"]));
        assert_eq!(c1["simulated_stones"], json!([]));
        assert_eq!(c2["stone_sources"], json!([]));
        assert_eq!(c2["simulated_stones"], json!(["jade-lavender"]));
        assert!(c1["last_sent"].is_null() && v["rounds"][0]["last_note"].is_null());
        assert_eq!(v["pending_feedback"], 0);
        assert_eq!(v["revision"]["rounds"], 1);
        assert_eq!(v["revision"]["concepts"], 2);
        let before = v["revision"].clone();

        // A rejection, then an approval of the same design: the server takes both.
        let first = br#"{"round":1,"items":[{"id":"R1-01","selected":true,"comment":" thinner bail "},{"id":"R1-02","decision":"reject"}],"note":"warmer gold"}"#;
        feedback::submit(&dir, first).unwrap();
        let second = br#"{"round":1,"items":[{"id":"R1-01","selected":false},{"id":"R1-02","decision":"approve"}]}"#;
        feedback::submit(&dir, second).unwrap();
        assert_eq!(project::decisions(&dir)["R1-02"], "approved");
        let v = summary(&ctx).unwrap();
        let c1 = &v["rounds"][0]["concepts"][0];
        // The comment of the first send stays; the shortlist mark is the one of the last send.
        assert_eq!(c1["last_sent"]["comment"]["text"], "thinner bail");
        assert_eq!(c1["last_sent"]["comment"]["delivered"], false);
        assert_eq!(c1["last_sent"]["selected"], false);
        assert_eq!(v["rounds"][0]["last_note"]["text"], "warmer gold");
        assert_eq!(v["pending_feedback"], 2);
        assert_ne!(v["revision"], before);
        let poll = showcase_status(&dir);
        assert_eq!(poll["pending_feedback"], 2);
        assert_eq!(poll["revision"], v["revision"]);

        // Delivered to Claude: nothing waits, the sent text is still shown.
        for (path, saved) in feedback::pending(&dir) {
            feedback::mark_delivered(&path, &saved).unwrap();
        }
        let v = summary(&ctx).unwrap();
        assert_eq!(v["pending_feedback"], 0);
        assert_eq!(v["rounds"][0]["last_note"]["delivered"], true);
        assert_eq!(
            v["rounds"][0]["concepts"][0]["last_sent"]["comment"]["text"],
            "thinner bail"
        );

        // A new round with a design changes the revision.
        let mut r2 = project::new_round(&dir, "", Some(1)).unwrap();
        assert_eq!(revision(&dir)["rounds"], 2);
        assert_eq!(revision(&dir)["concepts"], 2);
        let c = json!({ "id": "R2-01", "model": { "layout": "pendant", "parts": [] } });
        crate::fsx::write_json(&ids::concept_path(&dir, "R2-01").unwrap(), &c).unwrap();
        r2.concepts.push("R2-01".into());
        project::save_round(&dir, &r2).unwrap();
        assert_eq!(revision(&dir)["concepts"], 3);
    }

    #[test]
    fn showcase_notes_and_order_come_from_the_records() {
        use crate::fsx;
        let (dir, ctx) = gallery_project("http-sidecar");
        let sdir = dir.join("rounds/1/showcase");
        // Written newest first, so that file times disagree with the recorded times.
        for (name, created, note) in [
            ("R1-01-suede.png", "2026-12-10T18:45:57Z", "newest"),
            ("R1-01-studio-2.png", "2026-12-10T18:39:57Z", "middle"),
            ("R1-01-studio.png", "2026-12-10T18:25:47Z", "oldest"),
        ] {
            fsx::write_atomic(&sdir.join(name), b"png").unwrap();
            let side = json!({ "created": created, "preservation": "strict", "note": note,
                "stone_sources": ["S2", "../etc", 7], "simulated_stones": [] });
            fsx::write_json(&sdir.join(name).with_extension("json"), &side).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(
            crate::showcase::files_of(&dir, "R1-01"),
            ["R1-01-studio.png", "R1-01-studio-2.png", "R1-01-suede.png"]
        );
        // A damaged record: the image is still listed, without a note.
        fsx::write_atomic(&sdir.join("R1-01-bokeh-warm.png"), b"png").unwrap();
        fsx::write_atomic(&sdir.join("R1-01-bokeh-warm.json"), b"{broken").unwrap();
        let v = summary(&ctx).unwrap();
        let c1 = &v["rounds"][0]["concepts"][0];
        assert_eq!(c1["showcase"].as_array().unwrap().len(), 4);
        let meta = &c1["showcase_meta"];
        assert_eq!(meta["R1-01-suede.png"]["note"], "newest");
        assert_eq!(meta["R1-01-suede.png"]["preservation"], "strict");
        // Only source ids are passed on.
        assert_eq!(meta["R1-01-suede.png"]["stone_sources"], json!(["S2"]));
        assert!(meta["R1-01-bokeh-warm.png"].is_null());
        assert_eq!(
            showcase_status(&dir)["concepts"]["R1-01"]["showcase_meta"]["R1-01-studio.png"]
                ["created"],
            "2026-12-10T18:25:47Z"
        );
    }

    #[test]
    fn host_and_origin() {
        assert!(allowed(Some("127.0.0.1:4817"), None, false, 4817));
        assert!(allowed(Some("localhost:4817"), None, false, 4817));
        assert!(!allowed(Some("evil.com"), None, false, 4817));
        assert!(!allowed(None, None, false, 4817));
        assert!(!allowed(Some("127.0.0.1:4817"), None, true, 4817));
        assert!(!allowed(
            Some("127.0.0.1:4817"),
            Some("http://evil.com"),
            true,
            4817
        ));
        assert!(allowed(
            Some("127.0.0.1:4817"),
            Some("http://127.0.0.1:4817"),
            true,
            4817
        ));
    }

    #[test]
    fn file_patterns() {
        let ctx = Ctx {
            showcase: Mutex::new(HashMap::new()),
            dir: PathBuf::from("/p"),
            project_id: "p".into(),
            drafts: Vec::new(),
            reports: Mutex::new(HashMap::new()),
        };
        assert!(project_file(&ctx, "sources/0123456789abcdef.jpg").is_some());
        assert!(project_file(&ctx, "sources/S1-cutout.png").is_some());
        assert!(project_file(&ctx, "sources/index.json").is_none());
        assert!(project_file(&ctx, "sources/../project.json").is_none());
        assert!(project_file(&ctx, "renders/R1-02-three-quarter.png").is_some());
        assert!(project_file(&ctx, "renders/R1-02-front.png").is_some());
        assert!(project_file(&ctx, "renders/R1-02-whole.png").is_some());
        // Every view `jdw render` draws is one the gallery and the export show.
        let (dir, _) = gallery_project("gallery-views");
        let renders = dir.join("rounds/1/renders");
        std::fs::create_dir_all(&renders).unwrap();
        for v in crate::render::VIEWS {
            std::fs::write(renders.join(format!("R1-02-{v}.png")), b"png").unwrap();
            assert!(project_file(&ctx, &format!("renders/R1-02-{v}.png")).is_some());
        }
        let mut shown = rendered_views(&dir, "R1-02");
        shown.sort();
        let mut drawn: Vec<String> = crate::render::VIEWS.iter().map(|v| v.to_string()).collect();
        drawn.sort();
        assert_eq!(shown, drawn);
        assert!(project_file(&ctx, "renders/R1-02-evil.png").is_none());
        assert!(project_file(&ctx, "showcase/R1-02-bokeh-blue-2.png").is_some());
        assert!(project_file(&ctx, "showcase/R1-02-evil.png").is_none());
        assert!(project_file(&ctx, "showcase/R1-02-studio.json").is_none());
        assert!(project_file(&ctx, "renders/..-front.png").is_none());
        assert!(project_file(&ctx, "events.jsonl").is_none());
        let p = project_file(&ctx, "renders/R2-03-side.png").unwrap();
        assert!(p.ends_with("rounds/2/renders/R2-03-side.png"));
    }
}
