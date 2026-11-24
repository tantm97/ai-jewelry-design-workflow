//! Renderer and gallery files embedded in the binary. With JDW_PLUGIN_ROOT set (development),
//! the same files are read from that folder instead, so browser code changes need no rebuild.

use crate::error::{JdwError, Result};

macro_rules! embed {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../../", $path)) as &[u8])),*]
    };
}

static FILES: &[(&str, &[u8])] = embed!(
    "renderer/render.html",
    "renderer/render.js",
    "renderer/build.js",
    "renderer/parts.js",
    "renderer/layouts.js",
    "renderer/geometry.js",
    "renderer/materials.js",
    "renderer/parts.json",
    "renderer/vendor/three.module.js",
    "renderer/vendor/three.core.js",
    "renderer/vendor/OrbitControls.js",
    "renderer/vendor/RoomEnvironment.js",
    "gallery/index.html",
    "gallery/gallery.css",
    "gallery/gallery.js",
);

/// The file at a fixed asset path ("renderer/render.js"); unknown paths are an error.
pub fn get(path: &str) -> Result<Vec<u8>> {
    let Some((_, bytes)) = FILES.iter().find(|(p, _)| *p == path) else {
        return Err(JdwError::new(format!("no asset {path}")));
    };
    if let Some(root) = std::env::var_os("JDW_PLUGIN_ROOT") {
        let disk = std::path::Path::new(&root).join(path);
        if let Ok(b) = std::fs::read(&disk) {
            return Ok(b);
        }
    }
    Ok(bytes.to_vec())
}

pub fn exists(path: &str) -> bool {
    FILES.iter().any(|(p, _)| *p == path)
}

pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}
