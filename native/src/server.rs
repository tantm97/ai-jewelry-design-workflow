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
                    if let Ok(mut r) = ctx.reports.lock() {
                        r.insert(format!("{c}/{view}"), v["errors"].clone());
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
        let mut cs = Vec::new();
        for id in &r.concepts {
            let Ok(mut c) = concepts::load(&ctx.dir, id) else {
                continue;
            };
            if let Some(o) = c.as_object_mut() {
                o.remove("model");
                o.insert("renders".into(), json!(rendered_views(&ctx.dir, id)));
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
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(project_file(&ctx, "renders/..-front.png").is_none());
        assert!(project_file(&ctx, "events.jsonl").is_none());
        let p = project_file(&ctx, "renders/R2-03-side.png").unwrap();
        assert!(p.ends_with("rounds/2/renders/R2-03-side.png"));
    }
}
