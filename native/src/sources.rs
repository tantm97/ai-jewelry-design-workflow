//! Source images of a project: validated, copied under a content hash, never modified.
//! A stone source also gets a cut-out PNG and facts (aspect, outline, colours, confidence).

use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::project;
use crate::segment;
use crate::trace::Ellipse;
use image::{ImageDecoder, ImageReader};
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

/// Where the agent says the stone is: fractions of the upright photo (centre x, centre y, radius x of
/// the width, radius y of the height) and a clockwise rotation in degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hint {
    pub stone: [f64; 4],
    #[serde(default)]
    pub degrees: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<[f64; 4]>,
}

const MIN_STONE_RADIUS: f64 = 12.0;
const MIN_HOLE_RADIUS: f64 = 4.0;

impl Hint {
    /// "cx,cy,rx,ry[,degrees]" for the stone and "cx,cy,rx,ry" for its hole.
    pub fn parse(stone: &str, hole: Option<&str>) -> Result<Hint> {
        let numbers = |text: &str, most: usize| -> Result<Vec<f64>> {
            let v: Vec<f64> = text
                .split(',')
                .filter_map(|p| p.trim().parse().ok())
                .filter(|n: &f64| n.is_finite())
                .collect();
            if v.len() != text.split(',').count() || v.len() < 4 || v.len() > most {
                return Err(JdwError::new(format!("invalid hint {text:?}")).hint(
                    "give cx,cy,rx,ry as fractions of the photo's width and height, e.g. 0.7,0.3,0.12,0.16 (for the stone, a fifth number is its clockwise rotation in degrees)",
                ));
            }
            Ok(v)
        };
        let s = numbers(stone, 5)?;
        let hole = hole.map(|h| numbers(h, 4)).transpose()?;
        Ok(Hint {
            stone: [s[0], s[1], s[2], s[3]],
            degrees: s.get(4).copied().unwrap_or(0.0),
            hole: hole.map(|h| [h[0], h[1], h[2], h[3]]),
        })
    }

    /// The hint in the photo's pixels, refused when it cannot describe a stone in this photo.
    fn place(&self, width: u32, height: u32) -> Result<(Ellipse, Option<Ellipse>)> {
        let (w, h) = (f64::from(width), f64::from(height));
        let ellipse = |v: &[f64; 4], what: &str, least: f64| -> Result<Ellipse> {
            if !(0.0..=1.0).contains(&v[0]) || !(0.0..=1.0).contains(&v[1]) {
                return fail(format!(
                    "the centre of the {what} hint is outside the photo"
                ));
            }
            let (rx, ry) = (v[2] * w, v[3] * h);
            if rx < least || ry < least {
                return Err(JdwError::new(format!(
                    "the {what} hint is too small: {rx:.0} x {ry:.0} px, at least {least} px each way"
                ))
                .hint("use a closer photo"));
            }
            if v[2] > 1.0 || v[3] > 1.0 {
                return fail(format!("the {what} hint is larger than the photo"));
            }
            Ok(Ellipse {
                cx: v[0] * w,
                cy: v[1] * h,
                rx,
                ry,
                turn: self.degrees.rem_euclid(360.0).to_radians(),
            })
        };
        let stone = ellipse(&self.stone, "stone", MIN_STONE_RADIUS)?;
        let hole = self
            .hole
            .as_ref()
            .map(|v| ellipse(v, "hole", MIN_HOLE_RADIUS))
            .transpose()?;
        if let Some(o) = &hole {
            let inside = (0..8).all(|i| {
                let (s, c) = (f64::from(i) * std::f64::consts::FRAC_PI_4).sin_cos();
                stone.contains(o.place(c * o.rx, s * o.ry))
            });
            if !inside {
                return fail("the hole hint is not inside the stone hint");
            }
        }
        Ok((stone, hole))
    }
}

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
    /// The agent's hint this cut-out was found from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<Hint>,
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

/// Decodes with size limits, upright (a phone photo's orientation tag is applied); the content decides
/// the format, never the file name.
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
    let budget = limits.max_alloc;
    reader.limits(limits);
    let upright = || -> image::ImageResult<image::DynamicImage> {
        let mut decoder = reader.into_decoder()?;
        if budget.is_some_and(|b| decoder.total_bytes() > b) {
            return Err(image::ImageError::Limits(
                image::error::LimitError::from_kind(
                    image::error::LimitErrorKind::InsufficientMemory,
                ),
            ));
        }
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut img = image::DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        Ok(img)
    };
    upright().map_err(|e| {
        JdwError::new(format!("could not decode the image: {e}"))
            .hint(format!("images up to {MAX_SIDE} px per side are accepted"))
    })
}

/// Reads and validates an image file given by the user.
fn read_image(file: &Path) -> Result<(Vec<u8>, &'static str, image::DynamicImage)> {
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
    Ok((bytes, ext, img))
}

fn cut_out(photo: &image::RgbImage, hint: Option<&Hint>) -> Result<segment::Cutout> {
    match hint {
        None => Ok(segment::cut_out(photo)),
        Some(h) => {
            let (stone, hole) = h.place(photo.width(), photo.height())?;
            Ok(segment::cut_out_near(photo, &stone, hole.as_ref()))
        }
    }
}

fn png(image: &image::RgbaImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| JdwError::new(format!("could not encode the image: {e}")))?;
    Ok(out)
}

/// What a cut-out would be, without adding anything to the project.
#[derive(Debug, Serialize)]
pub struct Check {
    pub overlay: std::path::PathBuf,
    pub confidence: f64,
    pub hole: Option<segment::Hole>,
    pub bbox: [u32; 4],
    pub notes: Vec<String>,
    /// Whether `source add` would take this cut-out.
    pub accepted: bool,
}

/// Draws the outline over the stone's surroundings in the photo and writes it to the drafts folder.
pub fn check(dir: &Path, file: &Path, hint: Option<&Hint>) -> Result<Check> {
    let (bytes, _, img) = read_image(file)?;
    let photo = img.to_rgb8();
    let c = cut_out(&photo, hint)?;
    let name = format!(
        "{:x}",
        Sha256::digest([&bytes[..], &serde_json::to_vec(&hint)?].concat())
    );
    let overlay = dir
        .join("drafts")
        .join("outlines")
        .join(format!("{}.png", &name[..16]));
    fsx::write_atomic(&overlay, &png(&segment::overlay(&photo, &c))?)?;
    Ok(Check {
        overlay,
        confidence: c.confidence,
        accepted: hint.is_none() || c.confidence >= segment::REFUSE_BELOW,
        hole: c.hole,
        bbox: c.bbox,
        notes: c.notes,
    })
}

pub fn add(
    dir: &Path,
    file: &Path,
    role: &str,
    size_mm: Option<[f64; 3]>,
    note: &str,
    hint: Option<&Hint>,
) -> Result<Source> {
    if !ROLES.contains(&role) {
        return Err(JdwError::new(format!("unknown role {role:?}"))
            .hint(format!("roles: {}", ROLES.join(", "))));
    }
    if hint.is_some() && role != "stone" {
        return fail("a hint is only for a stone photo (--role stone)");
    }
    let (bytes, ext, img) = read_image(file)?;
    let sha = format!("{:x}", Sha256::digest(&bytes));

    let mut index = load(dir)?;
    if let Some(existing) = index.sources.iter().find(|s| {
        s.sha256 == sha && s.role == role && s.stone.as_ref().and_then(|f| f.hint.as_ref()) == hint
    }) {
        return Ok(existing.clone());
    }
    let cut = if role == "stone" {
        let c = cut_out(&img.to_rgb8(), hint)?;
        if hint.is_some() && c.confidence < segment::REFUSE_BELOW {
            return Err(JdwError::new(format!(
                "{} (confidence {}); nothing was added",
                c.notes
                    .iter()
                    .find(|n| n.starts_with("no "))
                    .map_or("the outline could not be found", String::as_str),
                c.confidence
            ))
            .hint("look at the photo again and correct the hint; --check shows the outline without adding"));
        }
        Some(c)
    } else {
        None
    };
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

    let stone = if let Some(c) = cut {
        let cut_name = format!("{id}-cutout.png");
        fsx::write_atomic(&src_dir.join(&cut_name), &png(&c.image)?)?;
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
            hint: hint.cloned(),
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
        let s = add(&dir, &photo, "stone", Some([20.0, 15.0, 7.0]), "", None).unwrap();
        assert_eq!(s.id, "S1");
        let facts = s.stone.as_ref().unwrap();
        assert!(dir.join("sources").join(&facts.cutout).is_file());
        assert!(facts.confidence > 0.8);
        // Same file again: same source, no duplicate.
        assert_eq!(add(&dir, &photo, "stone", None, "", None).unwrap().id, "S1");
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
        let e = add(&dir, &fake, "stone", None, "", None).unwrap_err();
        assert!(e.message.contains("not a PNG, JPEG or WebP"));
        assert!(load(&dir).unwrap().sources.is_empty());
        let photo = root.join("ok.png");
        write_png(&photo);
        assert!(add(&dir, &photo, "gem", None, "", None).is_err());
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("20x15x7").unwrap(), [20.0, 15.0, 7.0]);
        assert_eq!(parse_size("20 x 15").unwrap(), [20.0, 15.0, 0.0]);
        assert!(parse_size("20").is_err());
        assert!(parse_size("-1x2").is_err());
        assert!(parse_size("1x2x3x4").is_err());
    }

    /// Two donuts on a skin-coloured, unevenly lit ground.
    fn pair() -> image::RgbImage {
        image::RgbImage::from_fn(600, 300, |x, y| {
            for cx in [170.0, 400.0] {
                let r = (f64::from(x) - cx).hypot(f64::from(y) - 150.0);
                if (30.0..=80.0).contains(&r) {
                    return image::Rgb([150, 175, 165]);
                }
            }
            let l = (x / 12) as u8;
            image::Rgb([180 + l, 110 + l, 95 + l])
        })
    }

    #[test]
    fn hints() {
        let h = Hint::parse("0.28,0.5,0.13,0.26,-20", Some("0.28, 0.5, 0.05, 0.1")).unwrap();
        assert_eq!(h.stone, [0.28, 0.5, 0.13, 0.26]);
        assert_eq!(h.degrees, -20.0);
        assert!(h.place(600, 300).is_ok());
        for bad in [
            "0.5,abc,0.1,0.1",
            "0.5,0.5,0.1",
            "",
            "0.5,0.5,inf,0.1",
            "0.5,0.5,NaN,0.1",
            "1,1,1,1,1,1",
        ] {
            let e = Hint::parse(bad, None).unwrap_err();
            assert!(e.message.contains("invalid hint"), "{bad}");
        }
        let refused = |stone: &str, hole: Option<&str>| {
            Hint::parse(stone, hole)
                .unwrap()
                .place(600, 300)
                .unwrap_err()
                .message
        };
        assert!(refused("1.2,0.5,0.1,0.1", None).contains("outside the photo"));
        assert!(refused("0.5,0.5,0.01,0.1", None).contains("too small"));
        assert!(refused("0.5,0.5,-0.1,0.1", None).contains("too small"));
        assert!(refused("0.5,0.5,0.1,9", None).contains("larger than the photo"));
        assert!(refused("0.3,0.5,0.1,0.2", Some("0.39,0.5,0.05,0.1")).contains("not inside"));
    }

    #[test]
    fn several_stones_from_one_photo() {
        let root = temp_root("sources-hints");
        let (dir, _) = project::create(&root, "S", "en", None).unwrap();
        let photo = root.join("pair.png");
        pair().save(&photo).unwrap();
        // Off by 8 % of the radius.
        let left = Hint::parse("0.293,0.52,0.14,0.28", Some("0.283,0.5,0.05,0.1")).unwrap();
        let right = Hint::parse("0.667,0.5,0.133,0.267", Some("0.667,0.5,0.05,0.1")).unwrap();

        // Checking adds nothing, and two hints give two pictures.
        let a = check(&dir, &photo, Some(&left)).unwrap();
        let b = check(&dir, &photo, Some(&right)).unwrap();
        assert!(a.accepted && a.overlay.is_file() && a.overlay != b.overlay);
        assert!(load(&dir).unwrap().sources.is_empty());
        let events = std::fs::read_to_string(dir.join("events.jsonl")).unwrap();
        assert!(!events.contains("source-added"));

        let size = Some([18.0, 18.0, 4.0]);
        let s1 = add(&dir, &photo, "stone", size, "", Some(&left)).unwrap();
        let s2 = add(&dir, &photo, "stone", size, "", Some(&right)).unwrap();
        let again = add(&dir, &photo, "stone", size, "", Some(&left)).unwrap();
        assert_eq!(
            (s1.id.as_str(), s2.id.as_str(), again.id.as_str()),
            ("S1", "S2", "S1")
        );
        assert_eq!(s1.file, s2.file);
        let (f1, f2) = (s1.stone.unwrap(), s2.stone.unwrap());
        assert!(
            f1.confidence >= 0.8 && f2.confidence >= 0.8,
            "{f1:?} {f2:?}"
        );
        assert!(f1.bbox[0].abs_diff(90) <= 3 && f2.bbox[0].abs_diff(320) <= 3);
        assert_eq!(f1.hint, Some(left));
        assert!(f1.notes[0].contains("from a hint"));
        let mm = f1.hole.unwrap()["diameter_mm"].as_f64().unwrap();
        assert!((mm - 6.75).abs() < 0.3, "{mm}");
    }

    #[test]
    fn a_hint_on_nothing_adds_nothing() {
        let root = temp_root("sources-nothing");
        let (dir, _) = project::create(&root, "S", "en", None).unwrap();
        let photo = root.join("pair.png");
        pair().save(&photo).unwrap();
        let empty = Hint::parse("0.9,0.5,0.06,0.12", None).unwrap();
        let e = add(&dir, &photo, "stone", None, "", Some(&empty)).unwrap_err();
        assert!(e.message.contains("no stone edge"), "{}", e.message);
        assert!(load(&dir).unwrap().sources.is_empty());
        assert!(!check(&dir, &photo, Some(&empty)).unwrap().accepted);
        assert!(add(&dir, &photo, "style", None, "", Some(&empty)).is_err());
    }

    #[test]
    fn a_sideways_phone_photo_is_read_upright() {
        // Stored lying on its side with the tag "turn 90 degrees clockwise to view".
        let lying = image::imageops::rotate270(&pair());
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95)
            .encode_image(&lying)
            .unwrap();
        let mut exif =
            b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
        let mut tagged = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, exif.len() as u8 + 2];
        tagged.append(&mut exif);
        tagged.extend_from_slice(&jpg[2..]);

        let root = temp_root("sources-exif");
        let (dir, _) = project::create(&root, "S", "en", None).unwrap();
        let photo = root.join("phone.jpg");
        std::fs::write(&photo, &tagged).unwrap();
        let right = Hint::parse("0.667,0.5,0.133,0.267", Some("0.667,0.5,0.05,0.1")).unwrap();
        let s = add(&dir, &photo, "stone", None, "", Some(&right)).unwrap();
        assert_eq!((s.width, s.height), (600, 300));
        let f = s.stone.unwrap();
        assert!(
            f.bbox[0].abs_diff(320) <= 3 && f.bbox[1].abs_diff(70) <= 3,
            "{:?}",
            f.bbox
        );
        assert_eq!(
            fsx::read(&dir.join("sources").join(&s.file)).unwrap(),
            tagged
        );
    }

    #[test]
    fn an_index_from_0_2_0_still_loads() {
        let root = temp_root("sources-old");
        let (dir, _) = project::create(&root, "S", "en", None).unwrap();
        let photo = root.join("jade.png");
        write_png(&photo);
        add(&dir, &photo, "stone", None, "", None).unwrap();
        let f = dir.join("sources").join("index.json");
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(
            !text.contains("\"hint\""),
            "no hint, no field: as 0.2.0 wrote it"
        );
        assert_eq!(load(&dir).unwrap().sources[0].id, "S1");
    }
}
