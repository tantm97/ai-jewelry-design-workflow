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
    "renderer/showcase.html",
    "renderer/showcase.js",
    "renderer/scenes.js",
    "renderer/specks.js",
    "renderer/vendor/three-gpu-pathtracer.module.js",
    "renderer/vendor/three-mesh-bvh.module.js",
    "renderer/vendor/Pass.js",
    "renderer/build.js",
    "renderer/parts.js",
    "renderer/layouts.js",
    "renderer/geometry.js",
    "renderer/materials.js",
    "renderer/check.js",
    "renderer/threads.js",
    "renderer/parts.json",
    "renderer/vendor/three.module.js",
    "renderer/vendor/three.core.js",
    "renderer/vendor/OrbitControls.js",
    "renderer/vendor/RoomEnvironment.js",
    "renderer/vendor/HDRLoader.js",
    "renderer/vendor/studio_small_09_1k.hdr",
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

/// Every asset path, in a fixed order.
pub fn paths() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(p, _)| *p)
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
        "hdr" => "image/vnd.radiance",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A script that is missing from the list is a page that never loads, noticed only at the deadline.
    #[test]
    fn every_browser_script_is_embedded() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for dir in ["renderer", "gallery"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                if name.ends_with(".js") {
                    assert!(exists(&format!("{dir}/{name}")), "{dir}/{name}");
                }
            }
        }
    }
}
