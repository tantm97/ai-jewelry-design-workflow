//! Source images of a project: validated, copied under a content hash, never modified.
//! A stone source also gets a cut-out PNG and facts (aspect, outline, colours, confidence).

use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::project;
use crate::segment;
use image::ImageReader;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::Path;

pub const MAX_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_SIDE: u32 = 8000;
pub const ROLES: [&str; 6] = [
    "stone",
    "structure",
    "style",
    "material",
    "element",
    "design",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoneFacts {
    pub cutout: String,
    pub aspect: f64,
    pub bbox: [u32; 4],
    pub outline: Vec<[f64; 2]>,
    pub dominant_colours: Vec<serde_json::Value>,
    pub coverage: f64,
    pub confidence: f64,
    pub notes: Vec<String>,
    /// Through-hole kept transparent in the cut-out (centre and diameter in photo pixels, ratio to the
    /// stone's longer side, and millimetres when the size is known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<serde_json::Value>,
    /// Where the stone sits inside the cut-out image (fractions left, top, right, bottom).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uv_box: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub role: String,
    pub file: String,
    pub sha256: String,
    pub original_name: String,
    pub width: u32,
    pub height: u32,
    /// Length, width, height in millimetres when the user gave them.
    #[serde(default)]
    pub size_mm: Option<[f64; 3]>,
    #[serde(default)]
    pub note: String,
    pub added: String,
    #[serde(default)]
    pub stone: Option<StoneFacts>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Index {
    pub sources: Vec<Source>,
}

pub fn load(dir: &Path) -> Result<Index> {
    let f = dir.join("sources").join("index.json");
    if !f.is_file() {
        return Ok(Index::default());
    }
    fsx::read_json(&f)
}

/// "20x15x7" or "20x15" (length x width [x height], mm).
pub fn parse_size(s: &str) -> Result<[f64; 3]> {
    let parts: Vec<&str> = s.split(['x', 'X', '*', '×']).map(str::trim).collect();
    let nums: Vec<f64> = parts.iter().filter_map(|p| p.parse::<f64>().ok()).collect();
    if !(2..=3).contains(&parts.len())
        || nums.len() != parts.len()
        || nums
            .iter()
            .any(|n| !n.is_finite() || *n <= 0.0 || *n > 500.0)
    {
        return Err(JdwError::new(format!("invalid size {s:?}"))
            .hint("give length x width [x height] in millimetres, e.g. 20x15x7"));
    }
    Ok([nums[0], nums[1], nums.get(2).copied().unwrap_or(0.0)])
}

pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Decodes with size limits; the content decides the format, never the file name.
pub fn decode(bytes: &[u8]) -> Result<image::DynamicImage> {
    if sniff(bytes).is_none() {
        return fail("not a PNG, JPEG or WebP image");
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| JdwError::new(format!("could not read the image: {e}")))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    reader.decode().map_err(|e| {
        JdwError::new(format!("could not decode the image: {e}"))
            .hint(format!("images up to {MAX_SIDE} px per side are accepted"))
    })
}

pub fn add(
    dir: &Path,
    file: &Path,
    role: &str,
    size_mm: Option<[f64; 3]>,
    note: &str,
) -> Result<Source> {
    if !ROLES.contains(&role) {
        return Err(JdwError::new(format!("unknown role {role:?}"))
            .hint(format!("roles: {}", ROLES.join(", "))));
    }
    let meta = std::fs::metadata(file)
        .map_err(|e| JdwError::new(format!("could not read {}: {e}", file.display())))?;
    if !meta.is_file() {
        return fail(format!("{} is not a file", file.display()));
    }
    if meta.len() > MAX_BYTES {
        return fail(format!(
            "{} is larger than {} MB",
            file.display(),
            MAX_BYTES / 1024 / 1024
        ));
    }
    let bytes = fsx::read(file)?;
    let ext = sniff(&bytes).ok_or_else(|| JdwError::new("not a PNG, JPEG or WebP image"))?;
    let img = decode(&bytes)?;
    let sha = format!("{:x}", Sha256::digest(&bytes));

    let mut index = load(dir)?;
    if let Some(existing) = index
        .sources
        .iter()
        .find(|s| s.sha256 == sha && s.role == role)
    {
        return Ok(existing.clone());
    }
    let n = index
        .sources
        .iter()
        .filter_map(|s| ids::parse_source_id(&s.id))
        .max()
        .unwrap_or(0)
        + 1;
    let id = format!("S{n}");
    let stored = format!("{}.{ext}", &sha[..16]);
    let src_dir = dir.join("sources");
    fsx::write_atomic(&src_dir.join(&stored), &bytes)?;

    let stone = if role == "stone" {
        let c = segment::cut_out(&img.to_rgb8());
        let cut_name = format!("{id}-cutout.png");
        let mut png = Vec::new();
        c.image
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| JdwError::new(format!("could not encode the cut-out: {e}")))?;
        fsx::write_atomic(&src_dir.join(&cut_name), &png)?;
        Some(StoneFacts {
            cutout: cut_name,
            aspect: c.aspect,
            bbox: c.bbox,
            outline: c.outline,
            dominant_colours: c
                .dominant_colours
                .iter()
                .map(|d| json!({ "hex": d.hex, "share": d.share }))
                .collect(),
            coverage: c.coverage,
            confidence: c.confidence,
            notes: c.notes,
            hole: c.hole.as_ref().map(|h| {
                let mm = size_mm.map(|[l, w, _]| (h.ratio * l.max(w) * 10.0).round() / 10.0);
                json!({ "center": h.center, "diameter": h.diameter, "ratio": h.ratio, "diameter_mm": mm })
            }),
            uv_box: Some(c.uv_box),
        })
    } else {
        None
    };

    let source = Source {
        id: id.clone(),
        role: role.to_string(),
        file: stored,
        sha256: sha,
        original_name: file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        width: img.width(),
        height: img.height(),
        size_mm,
        note: note.to_string(),
        added: clock::now(),
        stone,
    };
    index.sources.push(source.clone());
    fsx::write_json(&src_dir.join("index.json"), &index)?;
    project::log(dir, "source-added", json!({ "source": id, "role": role }))?;
    Ok(source)
}

/// What the renderer needs to know about each stone source.
pub fn render_info(dir: &Path) -> Result<serde_json::Map<String, serde_json::Value>> {
    let mut out = serde_json::Map::new();
    for s in load(dir)?.sources {
        if let Some(st) = &s.stone {
            let (length, width) = match s.size_mm {
                Some([l, w, _]) => (Some(l), Some(w)),
                None => (None, None),
            };
            out.insert(
                s.id.clone(),
                json!({
                    "aspect": st.aspect,
                    "outline": st.outline,
                    "length_mm": length,
                    "width_mm": width,
                    "height_mm": s.size_mm.map(|v| v[2]).filter(|h| *h > 0.0),
                    "hole_ratio": st.hole.as_ref().and_then(|h| h["ratio"].as_f64()),
                    "colour": st.dominant_colours.first().and_then(|c| c["hex"].as_str()),
                    "uv_box": st.uv_box,
                    "cutout_url": format!("/files/sources/{}", st.cutout),
                }),
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    fn write_png(path: &Path) {
        let img = image::RgbImage::from_fn(200, 160, |x, y| {
            let (dx, dy) = ((x as f64 - 100.0) / 50.0, (y as f64 - 80.0) / 60.0);
            if dx * dx + dy * dy <= 1.0 {
                image::Rgb([30, 140, 60])
            } else {
                image::Rgb([245, 244, 240])
            }
        });
        img.save(path).unwrap();
    }

    #[test]
    fn add_stone_photo() {
        let root = temp_root("sources");
        let (dir, _) = project::create(&root, "S", "en", None).unwrap();
        let photo = root.join("jade.png");
        write_png(&photo);
        let s = add(&dir, &photo, "stone", Some([20.0, 15.0, 7.0]), "").unwrap();
        assert_eq!(s.id, "S1");
        let facts = s.stone.as_ref().unwrap();
        assert!(dir.join("sources").join(&facts.cutout).is_file());
        assert!(facts.confidence > 0.8);
        // Same file again: same source, no duplicate.
        assert_eq!(add(&dir, &photo, "stone", None, "").unwrap().id, "S1");
        let info = render_info(&dir).unwrap();
        assert_eq!(info["S1"]["length_mm"], 20.0);
        // The original bytes are stored unchanged.
        let stored = fsx::read(&dir.join("sources").join(&s.file)).unwrap();
        assert_eq!(stored, fsx::read(&photo).unwrap());
    }

    #[test]
    fn refuse_non_images_and_bad_roles() {
        let root = temp_root("sources-bad");
        let (dir, _) = project::create(&root, "S", "en", None).unwrap();
        let fake = root.join("stone.jpg");
        std::fs::write(&fake, b"this is text").unwrap();
        let e = add(&dir, &fake, "stone", None, "").unwrap_err();
        assert!(e.message.contains("not a PNG, JPEG or WebP"));
        assert!(load(&dir).unwrap().sources.is_empty());
        let photo = root.join("ok.png");
        write_png(&photo);
        assert!(add(&dir, &photo, "gem", None, "").is_err());
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("20x15x7").unwrap(), [20.0, 15.0, 7.0]);
        assert_eq!(parse_size("20 x 15").unwrap(), [20.0, 15.0, 0.0]);
        assert!(parse_size("20").is_err());
        assert!(parse_size("-1x2").is_err());
        assert!(parse_size("1x2x3x4").is_err());
    }
}
