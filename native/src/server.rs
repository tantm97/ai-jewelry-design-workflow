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
            return json_response(req, 413, &json!({ "error": "body too large" }));
        }
        return match path.as_str() {
            "/api/feedback" => match feedback::submit(&ctx.dir, &body) {
                Ok(s) => json_response(
                    req,
                    200,
                    &json!({ "ok": true, "round": s.round, "seq": s.seq }),
                ),
                Err(e) => json_response(req, 400, &json!({ "error": e.to_string() })),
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
                            json!({ "errors": list(&v["errors"]), "construction": list(&v["construction"]) }),
                        );
                    }
                }
                json_response(req, 200, &json!({ "ok": true }))
            }
            _ => json_response(req, 404, &json!({ "error": "not found" })),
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
            Err(e) => json_response(req, 500, &json!({ "error": e.to_string() })),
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
            let view_ok = ["front", "three", "side", "back", "top"].contains(&view);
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
    ["three-quarter", "front", "side", "back", "top"]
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
        let mut cs = Vec::new();
        for id in &r.concepts {
            let Ok(mut c) = concepts::load(&ctx.dir, id) else {
                continue;
            };
            let layout = c["model"]["layout"].as_str().unwrap_or("").to_string();
            if let Some(o) = c.as_object_mut() {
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
        rounds.push(json!({ "n": r.n, "created": r.created, "request": r.request, "from_round": r.from_round, "concepts": cs }));
    }
    let srcs: Vec<Value> = sources::load(&ctx.dir)?
        .sources
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "role": s.role, "note": s.note, "size_mm": s.size_mm,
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
        "max_photos": feedback::MAX_PHOTOS,
    }))
}

/// Product photos per concept: the images present and the status of the requested ones. The open
/// gallery asks for this every few seconds.
fn showcase_status(dir: &std::path::Path) -> Value {
    let mut out = serde_json::Map::new();
    for r in project::rounds(dir) {
        let photos = feedback::photo_status(dir, r.n);
        for id in &r.concepts {
            out.insert(
                id.clone(),
                json!({ "showcase": crate::showcase::files_of(dir, id), "photos": photos.get(id) }),
            );
        }
    }
    json!({ "concepts": out })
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
