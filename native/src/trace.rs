//! Finds a stone's edge near a rough ellipse, by classical image processing (no model): the ellipse is
//! fitted to the strongest colour step across the edge, then the outline is refined in a narrow band
//! around it. Each angle's contribution is capped, so highlights do not win over the real edge.

const FIT_ANGLES: usize = 120;
pub const ANGLES: usize = 360;
/// Radial steps of the refinement band, and its half width as a fraction of the radius.
const BAND_STEPS: usize = 41;
const BAND: f64 = 0.06;
/// Lab distance a single angle can contribute at most: low when other things surround the stone, high on
/// a plain background, where the stone's own edge is stronger than its shadow's.
const CAP_BUSY: f64 = 12.0;
const CAP_PLAIN: f64 = 40.0;

/// What one angle adds: the step up to the cap, and a little of the rest so that the middle of a strong
/// edge still beats its sides.
fn worth(step: f64, cap: f64) -> f64 {
    step.min(cap) + 0.15 * (step - cap).max(0.0)
}
/// Lab distance across the outline that counts as a visible edge.
pub const VISIBLE: f64 = 8.0;

/// Centre, radii (pixels) and clockwise rotation (radians, image coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse {
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
    pub turn: f64,
}

impl Ellipse {
    /// A point of the ellipse's own frame, in image coordinates.
    pub fn place(&self, x: f64, y: f64) -> [f64; 2] {
        let (s, c) = self.turn.sin_cos();
        [self.cx + x * c - y * s, self.cy + x * s + y * c]
    }

    pub fn contains(&self, p: [f64; 2]) -> bool {
        let (s, c) = self.turn.sin_cos();
        let (dx, dy) = (p[0] - self.cx, p[1] - self.cy);
        let (x, y) = (dx * c + dy * s, -dx * s + dy * c);
        (x / self.rx).powi(2) + (y / self.ry).powi(2) <= 1.0
    }

    fn values(&self) -> [f64; 5] {
        [self.cx, self.cy, self.rx, self.ry, self.turn]
    }

    fn from_values(v: [f64; 5]) -> Ellipse {
        Ellipse {
            cx: v[0],
            cy: v[1],
            rx: v[2].max(1.0),
            ry: v[3].max(1.0),
            turn: v[4],
        }
    }
}

/// An image as Lab colours.
pub struct Field<'a> {
    pub w: usize,
    pub h: usize,
    pub labs: &'a [[f64; 3]],
}

impl Field<'_> {
    fn sample(&self, p: [f64; 2]) -> [f64; 3] {
        let x = p[0].clamp(0.0, (self.w - 1) as f64);
        let y = p[1].clamp(0.0, (self.h - 1) as f64);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (x - x0 as f64, y - y0 as f64);
        let at = |x: usize, y: usize| &self.labs[y * self.w + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let mut out = [0.0; 3];
        for i in 0..3 {
            out[i] =
                (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty;
        }
        out
    }

    /// Colour step across a line through `p` along the unit direction `n` (two samples a side).
    pub fn step(&self, p: [f64; 2], n: [f64; 2], gap: f64) -> f64 {
        let q = |k: f64| self.sample([p[0] + n[0] * k, p[1] + n[1] * k]);
        let (a, b, c, d) = (q(-gap), q(-2.0 * gap), q(gap), q(2.0 * gap));
        (0..3)
            .map(|i| ((a[i] + b[i] - c[i] - d[i]) / 2.0).powi(2))
            .sum::<f64>()
            .sqrt()
    }
}

/// How far from an edge its two sides are compared, for a shape of this smaller radius.
pub fn gap(radius: f64) -> f64 {
    (radius * 0.025).max(1.5)
}

fn score(f: &Field, e: &Ellipse, cap: f64) -> f64 {
    let g = gap(e.rx.min(e.ry));
    let (s, c) = e.turn.sin_cos();
    (0..FIT_ANGLES)
        .map(|i| {
            let (sa, ca) = (i as f64 / FIT_ANGLES as f64 * std::f64::consts::TAU).sin_cos();
            let (nx, ny) = (ca / e.rx, sa / e.ry);
            let len = nx.hypot(ny);
            let (nx, ny) = (nx / len, ny / len);
            let step = f.step(
                e.place(ca * e.rx, sa * e.ry),
                [nx * c - ny * s, nx * s + ny * c],
                g,
            );
            worth(step, cap)
        })
        .sum::<f64>()
        / FIT_ANGLES as f64
}

/// The ellipse near `hint` whose edge is the strongest. Deterministic.
fn fit(f: &Field, hint: &Ellipse, cap: f64) -> Ellipse {
    let h = hint.values();
    let long = (hint.rx - hint.ry).abs() > 0.05 * hint.rx.min(hint.ry);
    let reach = [
        0.12 * hint.rx,
        0.12 * hint.ry,
        0.12 * hint.rx,
        0.12 * hint.ry,
        if long { 0.35 } else { 0.05 },
    ];
    let value = |v: &[f64; 5]| {
        let away: f64 = (0..5).map(|i| ((v[i] - h[i]) / reach[i]).powi(2)).sum();
        score(f, &Ellipse::from_values(*v), cap) - away / 5.0
    };
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let mut starts = vec![(value(&h), h)];
    for _ in 0..300 {
        let mut v = h;
        for i in 0..5 {
            v[i] += random() * reach[i];
        }
        starts.push((value(&v), v));
    }
    starts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut best = starts[0];
    for (mut now, mut v) in starts.into_iter().take(6) {
        let mut step = 0.3;
        while step > 0.01 {
            let mut moved = false;
            for i in 0..5 {
                for d in [-step, step] {
                    let mut t = v;
                    t[i] += d * reach[i];
                    let s = value(&t);
                    if s > now {
                        (now, v, moved) = (s, t, true);
                    }
                }
            }
            if !moved {
                step /= 2.0;
            }
        }
        if now > best.0 {
            best = (now, v);
        }
    }
    Ellipse::from_values(best.1)
}

#[derive(Debug)]
pub struct Traced {
    /// Closed outline in pixels, one point per degree.
    pub points: Vec<[f64; 2]>,
    /// Share of the outline that follows a visible edge, 0 to 1.
    pub visible: f64,
}

/// The stone's (or hole's) edge near `hint`, whatever surrounds the stone.
pub fn trace(f: &Field, hint: &Ellipse) -> Traced {
    refine(f, &fit(f, hint, CAP_BUSY), CAP_BUSY)
}

/// The edge near `start`, the box of a mask made from a plain background. The mask may include a shadow,
/// so the search starts again from its own result until it stays put.
pub fn trace_plain(f: &Field, start: &Ellipse) -> Traced {
    let mut e = *start;
    for _ in 0..5 {
        let next = fit(f, &e, CAP_PLAIN);
        let moved = (0..4)
            .map(|i| (next.values()[i] - e.values()[i]).abs())
            .fold(0.0, f64::max);
        e = next;
        if moved < 0.5 {
            break;
        }
    }
    refine(f, &e, CAP_PLAIN)
}

fn refine(f: &Field, e: &Ellipse, cap: f64) -> Traced {
    let g = gap(e.rx.min(e.ry));
    let ratio = |k: usize| 1.0 + BAND * (2.0 * k as f64 / (BAND_STEPS - 1) as f64 - 1.0);
    let at = |i: usize, k: usize| {
        let (s, c) = (i as f64 / ANGLES as f64 * std::f64::consts::TAU).sin_cos();
        e.place(c * e.rx * ratio(k), s * e.ry * ratio(k))
    };
    // Per angle and radius: the step at the fit's distance, and the mean with a close one, which says
    // where exactly a wide step sits.
    let steps: Vec<Vec<(f64, f64)>> = (0..ANGLES)
        .map(|i| {
            let (a, b) = (at(i, 0), at(i, BAND_STEPS - 1));
            let len = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let n = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            (0..BAND_STEPS)
                .map(|k| {
                    let wide = f.step(at(i, k), n, g);
                    (wide, (wide + f.step(at(i, k), n, g.min(1.5))) / 2.0)
                })
                .collect()
        })
        .collect();
    // Best path over two turns; the middle turn is closed because both its ends have settled.
    let gain = |i: usize, k: usize| {
        worth(steps[i][k].1, cap) - 5.0 * (2.0 * k as f64 / (BAND_STEPS - 1) as f64 - 1.0).powi(2)
    };
    let mut total = vec![0.0; BAND_STEPS];
    let mut from: Vec<Vec<usize>> = Vec::with_capacity(2 * ANGLES);
    for i in 0..2 * ANGLES {
        let mut next = vec![0.0; BAND_STEPS];
        let mut back = vec![0; BAND_STEPS];
        for k in 0..BAND_STEPS {
            let mut best = (total[k], k);
            for j in [k.wrapping_sub(1), k + 1] {
                if j < BAND_STEPS && total[j] - 3.0 > best.0 {
                    best = (total[j] - 3.0, j);
                }
            }
            next[k] = best.0 + gain(i % ANGLES, k);
            back[k] = best.1;
        }
        total = next;
        from.push(back);
    }
    let mut k = (0..BAND_STEPS)
        .max_by(|a, b| total[*a].total_cmp(&total[*b]))
        .unwrap_or(BAND_STEPS / 2);
    let mut path = vec![0; 2 * ANGLES];
    for i in (0..2 * ANGLES).rev() {
        path[i] = k;
        k = from[i][k];
    }
    let half = ANGLES / 2;
    let chosen: Vec<usize> = (0..ANGLES)
        .map(|i| if i < half { path[i + ANGLES] } else { path[i] })
        .collect();
    let seen = (0..ANGLES)
        .filter(|i| steps[*i][chosen[*i]].0 > VISIBLE)
        .count();
    Traced {
        points: (0..ANGLES).map(|i| at(i, chosen[i])).collect(),
        visible: seen as f64 / ANGLES as f64,
    }
}
