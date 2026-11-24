//! Stone cut-out from a photo on a plain background, by classical image processing (no model):
//! a background colour model from the border, a colour-distance threshold in Lab, morphology, the
//! largest component, hole filling, and a feathered alpha. Reports its own confidence.

use image::{imageops, Rgb, RgbImage, RgbaImage};
use serde::Serialize;

const WORK_SIDE: u32 = 768;
const MAX_CUTOUT_SIDE: u32 = 1600;
const OUTLINE_POINTS: usize = 180;

#[derive(Debug, Serialize, Clone)]
pub struct Colour {
    pub hex: String,
    pub share: f64,
}

/// A through-hole (a donut's centre): background seen through the stone.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Hole {
    /// Centre in the original photo, pixels.
    pub center: [f64; 2],
    /// Diameter in the original photo, pixels.
    pub diameter: f64,
    /// Hole diameter / the stone's longer side.
    pub ratio: f64,
}

#[derive(Debug, Serialize)]
pub struct Cutout {
    #[serde(skip)]
    pub image: RgbaImage,
    /// Width / height of the stone's bounding box in the photo.
    pub aspect: f64,
    /// x, y, width, height in the original photo, in pixels.
    pub bbox: [u32; 4],
    /// Closed outline, counter-clockwise from +X, each point in [-0.5, 0.5] of the box, y up.
    pub outline: Vec<[f64; 2]>,
    pub dominant_colours: Vec<Colour>,
    /// Share of the photo the stone covers.
    pub coverage: f64,
    /// 0 to 1; below 0.6 the cut-out should be checked or the photo retaken.
    pub confidence: f64,
    pub notes: Vec<String>,
    /// A through-hole kept transparent in the cut-out, when the stone has one.
    pub hole: Option<Hole>,
    /// The stone's box inside the cut-out image, as fractions [left, top, right, bottom], inset by one
    /// working pixel so that a texture mapped to it never reaches the feathered edge.
    pub uv_box: [f64; 4],
}

/// Finds a through-hole: an enclosed background region of `filled` that `mask` leaves out, near the
/// stone's centre, round, and at least 0.5 % of the stone's area. Light or dark marks inside the stone
/// do not qualify unless they are round, central background-coloured regions. Returns the hole pixels,
/// their centre and the equivalent diameter (working pixels).
fn find_hole(mask: &Mask, filled: &Mask) -> Option<(Vec<usize>, [f64; 2], f64)> {
    let (w, h) = (mask.w, mask.h);
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    let (mut x0, mut x1) = (w, 0);
    for (i, _) in filled.px.iter().enumerate().filter(|(_, v)| **v) {
        let (x, y) = (i % w, i / w);
        sx += x as f64;
        sy += y as f64;
        n += 1.0;
        x0 = x0.min(x);
        x1 = x1.max(x);
    }
    if n == 0.0 {
        return None;
    }
    let (cx, cy) = (sx / n, sy / n);
    let size = (x1 - x0 + 1) as f64;
    let mut seen = vec![false; w * h];
    let mut best: Option<(Vec<usize>, [f64; 2], f64)> = None;
    for start in 0..w * h {
        if seen[start] || !filled.px[start] || mask.px[start] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            comp.push(i);
            let (x, y) = (i % w, i / w);
            for j in [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ]
            .into_iter()
            .flatten()
            {
                if !seen[j] && filled.px[j] && !mask.px[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let area = comp.len() as f64;
        if area < n * 0.005 {
            continue;
        }
        let (hx, hy) = (
            comp.iter().map(|i| (i % w) as f64).sum::<f64>() / area,
            comp.iter().map(|i| (i / w) as f64).sum::<f64>() / area,
        );
        if ((hx - cx).powi(2) + (hy - cy).powi(2)).sqrt() > size * 0.15 {
            continue;
        }
        let rmax = comp
            .iter()
            .map(|i| (((i % w) as f64 - hx).powi(2) + ((i / w) as f64 - hy).powi(2)).sqrt())
            .fold(0.0, f64::max)
            + 0.5;
        // Round: the region fills most of the circle that encloses it.
        if area / (std::f64::consts::PI * rmax * rmax) < 0.6 {
            continue;
        }
        if best
            .as_ref()
            .map(|b| b.0.len() < comp.len())
            .unwrap_or(true)
        {
            let d = 2.0 * (area / std::f64::consts::PI).sqrt();
            best = Some((comp, [hx, hy], d));
        }
    }
    best
}

pub fn lab(p: Rgb<u8>) -> [f64; 3] {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(p[0]), lin(p[1]), lin(p[2]));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn dist(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

#[derive(Clone)]
struct Mask {
    w: usize,
    h: usize,
    px: Vec<bool>,
}

impl Mask {
    fn at(&self, x: usize, y: usize) -> bool {
        self.px[y * self.w + x]
    }

    /// Min (erode) or max (dilate) over a square of radius r.
    fn filter(&self, r: usize, dilate: bool) -> Mask {
        let (w, h) = (self.w, self.h);
        let mut tmp = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let (lo, hi) = (x.saturating_sub(r), (x + r).min(w - 1));
                let row = &self.px[y * w + lo..=y * w + hi];
                tmp[y * w + x] = if dilate {
                    row.iter().any(|v| *v)
                } else {
                    row.iter().all(|v| *v)
                };
            }
        }
        let mut out = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let (lo, hi) = (y.saturating_sub(r), (y + r).min(h - 1));
                let mut acc = !dilate;
                for yy in lo..=hi {
                    let v = tmp[yy * w + x];
                    if dilate && v {
                        acc = true;
                        break;
                    }
                    if !dilate && !v {
                        acc = false;
                        break;
                    }
                }
                out[y * w + x] = acc;
            }
        }
        Mask { w, h, px: out }
    }

    /// Keeps the largest 4-connected component; returns (mask, its size, all foreground, touches edge).
    fn largest(&self) -> (Mask, usize, usize, bool) {
        let (w, h) = (self.w, self.h);
        let mut label = vec![0u32; w * h];
        let mut best = (0u32, 0usize, false);
        let mut next = 0u32;
        let mut total = 0usize;
        let mut stack = Vec::new();
        for start in 0..w * h {
            if !self.px[start] || label[start] != 0 {
                continue;
            }
            next += 1;
            let (mut size, mut edge) = (0usize, false);
            label[start] = next;
            stack.push(start);
            while let Some(i) = stack.pop() {
                size += 1;
                let (x, y) = (i % w, i / w);
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                    edge = true;
                }
                let mut push = |j: usize| {
                    if self.px[j] && label[j] == 0 {
                        label[j] = next;
                        stack.push(j);
                    }
                };
                if x > 0 {
                    push(i - 1);
                }
                if x + 1 < w {
                    push(i + 1);
                }
                if y > 0 {
                    push(i - w);
                }
                if y + 1 < h {
                    push(i + w);
                }
            }
            total += size;
            if size > best.1 {
                best = (next, size, edge);
            }
        }
        let px = label.iter().map(|l| *l == best.0 && best.0 != 0).collect();
        (Mask { w, h, px }, best.1, total, best.2)
    }

    /// Fills holes: background not reachable from the border becomes foreground.
    fn fill_holes(&mut self) {
        let (w, h) = (self.w, self.h);
        let mut outside = vec![false; w * h];
        let mut stack: Vec<usize> = Vec::new();
        for x in 0..w {
            stack.push(x);
            stack.push((h - 1) * w + x);
        }
        for y in 0..h {
            stack.push(y * w);
            stack.push(y * w + w - 1);
        }
        while let Some(i) = stack.pop() {
            if self.px[i] || outside[i] {
                continue;
            }
            outside[i] = true;
            let (x, y) = (i % w, i / w);
            if x > 0 {
                stack.push(i - 1);
            }
            if x + 1 < w {
                stack.push(i + 1);
            }
            if y > 0 {
                stack.push(i - w);
            }
            if y + 1 < h {
                stack.push(i + w);
            }
        }
        for i in 0..w * h {
            if !outside[i] {
                self.px[i] = true;
            }
        }
    }

    /// Soft value at a fractional position (bilinear over 0/1).
    fn sample(&self, fx: f64, fy: f64) -> f64 {
        let x0 = fx.floor().clamp(0.0, (self.w - 1) as f64) as usize;
        let y0 = fy.floor().clamp(0.0, (self.h - 1) as f64) as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let tx = (fx - x0 as f64).clamp(0.0, 1.0);
        let ty = (fy - y0 as f64).clamp(0.0, 1.0);
        let v = |x, y| if self.at(x, y) { 1.0 } else { 0.0 };
        let top = v(x0, y0) * (1.0 - tx) + v(x1, y0) * tx;
        let bottom = v(x0, y1) * (1.0 - tx) + v(x1, y1) * tx;
        top * (1.0 - ty) + bottom * ty
    }
}

fn hex(c: &[f64; 3]) -> String {
    // Lab back to sRGB for display.
    let fy = (c[0] + 16.0) / 116.0;
    let fx = fy + c[1] / 500.0;
    let fz = fy - c[2] / 200.0;
    let inv = |t: f64| {
        if t.powi(3) > 0.008856 {
            t.powi(3)
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    };
    let (x, y, z) = (inv(fx) * 0.95047, inv(fy), inv(fz) * 1.08883);
    let r = 3.2406 * x - 1.5372 * y - 0.4986 * z;
    let g = -0.9689 * x + 1.8758 * y + 0.0415 * z;
    let b = 0.0557 * x - 0.2040 * y + 1.0570 * z;
    let enc = |c: f64| {
        let c = c.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", enc(r), enc(g), enc(b))
}

fn kmeans(samples: &[[f64; 3]], k: usize) -> Vec<Colour> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mut sorted: Vec<&[f64; 3]> = samples.iter().collect();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut centres: Vec<[f64; 3]> = (0..k)
        .map(|i| *sorted[(i * 2 + 1) * sorted.len() / (2 * k)])
        .collect();
    let mut counts = vec![0usize; k];
    for _ in 0..12 {
        let mut sums = vec![[0.0f64; 3]; k];
        counts = vec![0; k];
        for s in samples {
            let mut bi = 0;
            for (i, c) in centres.iter().enumerate() {
                if dist(s, c) < dist(s, &centres[bi]) {
                    bi = i;
                }
            }
            counts[bi] += 1;
            for d in 0..3 {
                sums[bi][d] += s[d];
            }
        }
        for i in 0..k {
            if counts[i] > 0 {
                for d in 0..3 {
                    centres[i][d] = sums[i][d] / counts[i] as f64;
                }
            }
        }
    }
    let total = samples.len() as f64;
    let mut out: Vec<Colour> = centres
        .iter()
        .zip(&counts)
        .filter(|(_, n)| **n > 0)
        .map(|(c, n)| Colour {
            hex: hex(c),
            share: (*n as f64 / total * 1000.0).round() / 1000.0,
        })
        .collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}

/// Polar outline from the centroid: for each angle, the farthest foreground pixel on the ray.
fn outline(mask: &Mask, bbox: (usize, usize, usize, usize)) -> Vec<[f64; 2]> {
    let (bx, by, bw, bh) = bbox;
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for y in by..by + bh {
        for x in bx..bx + bw {
            if mask.at(x, y) {
                sx += x as f64;
                sy += y as f64;
                n += 1.0;
            }
        }
    }
    if n == 0.0 {
        return Vec::new();
    }
    let (cx, cy) = (sx / n, sy / n);
    let reach = (bw.max(bh) as f64) * 1.5;
    let (mx, my) = (bx as f64 + bw as f64 / 2.0, by as f64 + bh as f64 / 2.0);
    (0..OUTLINE_POINTS)
        .map(|i| {
            let a = i as f64 / OUTLINE_POINTS as f64 * std::f64::consts::TAU;
            let (dx, dy) = (a.cos(), -a.sin()); // image y grows downward
            let mut last = (cx, cy);
            let mut t = 0.0;
            while t < reach {
                let (x, y) = (cx + dx * t, cy + dy * t);
                if x < 0.0 || y < 0.0 || x >= mask.w as f64 || y >= mask.h as f64 {
                    break;
                }
                if mask.at(x as usize, y as usize) {
                    last = (x, y);
                }
                t += 0.5;
            }
            let ux = (last.0 - mx) / bw as f64;
            let uy = -(last.1 - my) / bh as f64;
            [
                (ux.clamp(-0.5, 0.5) * 1000.0).round() / 1000.0,
                (uy.clamp(-0.5, 0.5) * 1000.0).round() / 1000.0,
            ]
        })
        .collect()
}

pub fn cut_out(photo: &RgbImage) -> Cutout {
    let (ow, oh) = photo.dimensions();
    let scale = (f64::from(WORK_SIDE) / f64::from(ow.max(oh))).min(1.0);
    let (w, h) = (
        ((f64::from(ow) * scale).round() as u32).max(8),
        ((f64::from(oh) * scale).round() as u32).max(8),
    );
    let small = imageops::resize(photo, w, h, imageops::FilterType::Triangle);
    let (wu, hu) = (w as usize, h as usize);
    let labs: Vec<[f64; 3]> = small.pixels().map(|p| lab(*p)).collect();

    // Background model from a border band.
    let band = ((wu.min(hu)) / 30).max(2);
    let mut border = Vec::new();
    for y in 0..hu {
        for x in 0..wu {
            if x < band || y < band || x >= wu - band || y >= hu - band {
                border.push(labs[y * wu + x]);
            }
        }
    }
    let bg = [
        median(&mut border.iter().map(|c| c[0]).collect::<Vec<_>>()),
        median(&mut border.iter().map(|c| c[1]).collect::<Vec<_>>()),
        median(&mut border.iter().map(|c| c[2]).collect::<Vec<_>>()),
    ];
    let mut bd: Vec<f64> = border.iter().map(|c| dist(c, &bg)).collect();
    bd.sort_by(|a, b| a.total_cmp(b));
    let spread = bd[(bd.len() * 9) / 10];
    let threshold = (spread * 2.2).max(10.0);
    let border_bg = bd.iter().filter(|d| **d <= threshold).count() as f64 / bd.len() as f64;

    let raw = Mask {
        w: wu,
        h: hu,
        px: labs.iter().map(|c| dist(c, &bg) > threshold).collect(),
    };
    let opened = raw.filter(2, false).filter(2, true);
    let closed = opened.filter(3, true).filter(3, false);
    let (open_mask, size, total, touches) = closed.largest();
    let mut mask = open_mask.clone();
    mask.fill_holes();
    let found_hole = find_hole(&open_mask, &mask);
    if let Some((pixels, _, _)) = &found_hole {
        for i in pixels {
            mask.px[*i] = false;
        }
    }

    let mut notes = Vec::new();
    let (mut x0, mut y0, mut x1, mut y1) = (wu, hu, 0usize, 0usize);
    let mut area = 0usize;
    for y in 0..hu {
        for x in 0..wu {
            if mask.at(x, y) {
                area += 1;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    let coverage = area as f64 / (wu * hu) as f64;
    if area == 0 {
        notes.push("no stone found: the photo looks like plain background".to_string());
        return Cutout {
            image: RgbaImage::new(1, 1),
            aspect: 1.0,
            bbox: [0, 0, ow, oh],
            outline: Vec::new(),
            dominant_colours: Vec::new(),
            coverage: 0.0,
            confidence: 0.0,
            notes,
            hole: None,
            uv_box: [0.0, 0.0, 1.0, 1.0],
        };
    }
    let mut confidence = border_bg * (size as f64 / total.max(1) as f64);
    if border_bg < 0.85 {
        notes.push(
            "the background is not uniform; retake the photo on a plain, evenly lit background"
                .to_string(),
        );
    }
    if touches {
        confidence *= 0.5;
        notes.push("the stone touches the photo edge; leave space around it".to_string());
    }
    if !(0.02..=0.9).contains(&coverage) {
        confidence *= 0.5;
        notes.push("the stone fills too little or too much of the photo".to_string());
    }
    if size * 10 < total * 8 {
        notes.push("several separate objects were found; only the largest was kept".to_string());
    }
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    let outline = outline(&mask, (x0, y0, bw, bh));

    // Colours of the stone.
    let step = (area / 20_000).max(1);
    let samples: Vec<[f64; 3]> = labs
        .iter()
        .enumerate()
        .filter(|(i, _)| mask.px[*i])
        .step_by(step)
        .map(|(_, c)| *c)
        .collect();
    let dominant_colours = kmeans(&samples, 4);

    // Cut-out at full resolution with a soft edge from the work mask.
    let inv = 1.0 / scale;
    let pad = 2.0;
    let fx0 = ((x0 as f64 - pad) * inv).max(0.0) as u32;
    let fy0 = ((y0 as f64 - pad) * inv).max(0.0) as u32;
    let fx1 = (((x1 + 1) as f64 + pad) * inv).min(f64::from(ow)) as u32;
    let fy1 = (((y1 + 1) as f64 + pad) * inv).min(f64::from(oh)) as u32;
    let (cw, ch) = (
        fx1.saturating_sub(fx0).max(1),
        fy1.saturating_sub(fy0).max(1),
    );
    let mut cut = RgbaImage::new(cw, ch);
    for y in 0..ch {
        for x in 0..cw {
            let p = photo.get_pixel(fx0 + x, fy0 + y);
            let a = mask.sample(
                (f64::from(fx0 + x) + 0.5) * scale - 0.5,
                (f64::from(fy0 + y) + 0.5) * scale - 0.5,
            );
            cut.put_pixel(
                x,
                y,
                image::Rgba([p[0], p[1], p[2], (a * 255.0).round() as u8]),
            );
        }
    }
    let longest = cw.max(ch);
    if longest > MAX_CUTOUT_SIDE {
        let s = f64::from(MAX_CUTOUT_SIDE) / f64::from(longest);
        cut = imageops::resize(
            &cut,
            ((f64::from(cw) * s) as u32).max(1),
            ((f64::from(ch) * s) as u32).max(1),
            imageops::FilterType::Lanczos3,
        );
    }
    let frac = |v: f64, origin: u32, size: u32| {
        ((v * inv - f64::from(origin)) / f64::from(size) * 10_000.0).round() / 10_000.0
    };
    let uv_box = [
        frac(x0 as f64 + 1.0, fx0, cw),
        frac(y0 as f64 + 1.0, fy0, ch),
        frac((x1 + 1) as f64 - 1.0, fx0, cw),
        frac((y1 + 1) as f64 - 1.0, fy0, ch),
    ];
    Cutout {
        uv_box,
        image: cut,
        aspect: (bw as f64 / bh as f64 * 1000.0).round() / 1000.0,
        bbox: [
            (x0 as f64 * inv) as u32,
            (y0 as f64 * inv) as u32,
            (bw as f64 * inv) as u32,
            (bh as f64 * inv) as u32,
        ],
        outline,
        dominant_colours,
        coverage: (coverage * 1000.0).round() / 1000.0,
        confidence: (confidence.clamp(0.0, 1.0) * 100.0).round() / 100.0,
        notes,
        hole: found_hole.map(|(_, c, d)| Hole {
            center: [
                ((c[0] + 0.5) * inv * 10.0).round() / 10.0,
                ((c[1] + 0.5) * inv * 10.0).round() / 10.0,
            ],
            diameter: (d * inv * 10.0).round() / 10.0,
            ratio: (d / bw.max(bh) as f64 * 1000.0).round() / 1000.0,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo_with_ellipse(bg: [u8; 3], fg: [u8; 3], noise: bool) -> RgbImage {
        let (w, h) = (400u32, 300u32);
        RgbImage::from_fn(w, h, |x, y| {
            let (dx, dy) = ((x as f64 - 200.0) / 90.0, (y as f64 - 150.0) / 120.0);
            if dx * dx + dy * dy <= 1.0 {
                Rgb(fg)
            } else if noise && ((x / 24) + (y / 24)) % 2 == 0 {
                // A patterned cloth: large squares of another colour.
                Rgb([150, 60, 50])
            } else {
                Rgb(bg)
            }
        })
    }

    #[test]
    fn finds_an_ellipse_on_plain_background() {
        let c = cut_out(&photo_with_ellipse([240, 240, 236], [40, 150, 70], false));
        assert!(c.confidence > 0.9, "{c:?}");
        assert!((c.aspect - 0.75).abs() < 0.05, "aspect {}", c.aspect);
        assert_eq!(c.outline.len(), OUTLINE_POINTS);
        assert!(c.dominant_colours[0].hex.starts_with('#'));
        // Corner transparent, centre opaque.
        assert_eq!(c.image.get_pixel(0, 0)[3], 0);
        let (w, h) = c.image.dimensions();
        assert_eq!(c.image.get_pixel(w / 2, h / 2)[3], 255);
        // The centre keeps the photo's own colour.
        let p = c.image.get_pixel(w / 2, h / 2);
        assert_eq!([p[0], p[1], p[2]], [40, 150, 70]);
    }

    #[test]
    fn busy_background_lowers_confidence() {
        let c = cut_out(&photo_with_ellipse([240, 240, 236], [40, 150, 70], true));
        let plain = cut_out(&photo_with_ellipse([240, 240, 236], [40, 150, 70], false));
        assert!(c.confidence < plain.confidence);
    }

    fn photo_with_donut(inclusion: Option<[u8; 3]>) -> RgbImage {
        RgbImage::from_fn(400, 400, |x, y| {
            let r = ((x as f64 - 200.0).powi(2) + (y as f64 - 200.0).powi(2)).sqrt();
            let mark = ((x as f64 - 150.0).powi(2) + (y as f64 - 150.0).powi(2)).sqrt() < 14.0;
            if r <= 40.0 && inclusion.is_none() {
                Rgb([250, 250, 250])
            } else if r <= 150.0 {
                match inclusion {
                    Some(c) if mark || r <= 40.0 => Rgb(c),
                    _ => Rgb([30, 140, 70]),
                }
            } else {
                Rgb([250, 250, 250])
            }
        })
    }

    #[test]
    fn a_donut_keeps_its_hole() {
        let photo = photo_with_donut(None);
        let c = cut_out(&photo);
        let hole = c.hole.clone().expect("hole found");
        assert!(
            (hole.center[0] - 200.0).abs() < 3.0 && (hole.center[1] - 200.0).abs() < 3.0,
            "{hole:?}"
        );
        assert!((hole.diameter - 80.0).abs() < 6.0, "{hole:?}");
        assert!((hole.ratio - 80.0 / 300.0).abs() < 0.03, "{hole:?}");
        // The stone's box inside the cut-out: just inside the 2 px padding on every side.
        let (w, h) = c.image.dimensions();
        let [l, t, r, b] = c.uv_box;
        assert!(l > 2.0 / w as f64 && l < 4.0 / w as f64, "{:?}", c.uv_box);
        assert!(t > 2.0 / h as f64 && t < 4.0 / h as f64, "{:?}", c.uv_box);
        assert!(
            r < 1.0 - 2.0 / w as f64 && r > 1.0 - 4.5 / w as f64,
            "{:?}",
            c.uv_box
        );
        assert!(
            b < 1.0 - 2.0 / h as f64 && b > 1.0 - 4.5 / h as f64,
            "{:?}",
            c.uv_box
        );
        // The hole is transparent; every opaque pixel is the photo's own.
        // The photo is small (scale 1): the cut-out starts 2 px before the stone's box.
        let (ox, oy) = (c.bbox[0] - 2, c.bbox[1] - 2);
        assert_eq!(
            c.image.get_pixel(200 - ox, 200 - oy)[3],
            0,
            "centre of the hole is transparent"
        );
        for (x, y, p) in c.image.enumerate_pixels() {
            if p[3] == 255 {
                let src = photo.get_pixel(x + ox, y + oy);
                assert_eq!([p[0], p[1], p[2]], [src[0], src[1], src[2]]);
            }
        }
    }

    #[test]
    fn a_dark_inclusion_is_not_a_hole() {
        // Dark green mark off centre, and a dark-green centre: neither is background.
        let c = cut_out(&photo_with_donut(Some([10, 60, 30])));
        assert!(c.hole.is_none(), "{:?}", c.hole);
    }

    #[test]
    fn empty_photo_has_zero_confidence() {
        let img = RgbImage::from_pixel(100, 100, Rgb([250, 250, 250]));
        let c = cut_out(&img);
        assert_eq!(c.confidence, 0.0);
        assert!(!c.notes.is_empty());
    }
}
