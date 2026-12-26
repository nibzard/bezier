use core::f32::consts::{PI, TAU};

unsafe extern "C" {
    fn sinf(x: f32) -> f32;
    fn cosf(x: f32) -> f32;
    fn powf(x: f32, y: f32) -> f32;
    fn floorf(x: f32) -> f32;
}

#[inline]
fn fsin(x: f32) -> f32 {
    unsafe { sinf(x) }
}
#[inline]
fn fcos(x: f32) -> f32 {
    unsafe { cosf(x) }
}
#[inline]
fn fpow(x: f32, y: f32) -> f32 {
    unsafe { powf(x, y) }
}
#[inline]
fn ffloor(x: f32) -> f32 {
    unsafe { floorf(x) }
}
#[inline]
fn fabs(x: f32) -> f32 {
    if x < 0.0 { -x } else { x }
}
#[inline]
fn rem_euclid_f32(x: f32, m: f32) -> f32 {
    let r = x - ffloor(x / m) * m;
    if r < 0.0 { r + m } else { r }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Point2C {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StrokeC {
    pub offset: u32,
    pub count: u32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
    pub width: f32,
    pub closed: u8,
    pub glow: u8,
    pub _pad0: u8,
    pub _pad1: u8,
}

#[repr(C)]
pub struct FrameViewC {
    pub points: *const Point2C,
    pub points_len: usize,
    pub strokes: *const StrokeC,
    pub strokes_len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Bezier,
    Superformula,
    Attractor,
    Lissajous,
    Maurer,
    Epicycle,
    Pendulum,
}

impl Mode {
    pub const ALL: [Mode; 7] = [
        Mode::Bezier,
        Mode::Superformula,
        Mode::Attractor,
        Mode::Lissajous,
        Mode::Maurer,
        Mode::Epicycle,
        Mode::Pendulum,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn index(self) -> usize {
        let mut i = 0;
        while i < Self::ALL.len() {
            if Self::ALL[i] as u8 == self as u8 {
                return i;
            }
            i += 1;
        }
        0
    }

    pub fn parse(s: &[u8]) -> Option<Self> {
        if eq_ascii_ci(s, b"bezier") || eq_ascii_ci(s, b"beziers") {
            Some(Mode::Bezier)
        } else if eq_ascii_ci(s, b"superformula") || eq_ascii_ci(s, b"super") {
            Some(Mode::Superformula)
        } else if eq_ascii_ci(s, b"attractor") || eq_ascii_ci(s, b"aizawa") || eq_ascii_ci(s, b"chaos") {
            Some(Mode::Attractor)
        } else if eq_ascii_ci(s, b"lissajous") || eq_ascii_ci(s, b"harmonograph") || eq_ascii_ci(s, b"knot") {
            Some(Mode::Lissajous)
        } else if eq_ascii_ci(s, b"maurer") || eq_ascii_ci(s, b"rose") {
            Some(Mode::Maurer)
        } else if eq_ascii_ci(s, b"epicycle") || eq_ascii_ci(s, b"epicycles") || eq_ascii_ci(s, b"spirograph") || eq_ascii_ci(s, b"fourier") {
            Some(Mode::Epicycle)
        } else if eq_ascii_ci(s, b"pendulum") || eq_ascii_ci(s, b"double-pendulum") {
            Some(Mode::Pendulum)
        } else {
            None
        }
    }
}

pub fn eq_ascii_ci(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    true
}

// --- Zero-heap fixed-capacity helpers ---

struct Ring<T: Copy, const N: usize> {
    data: [T; N],
    head: usize,
    len: usize,
}

impl<T: Copy + Default, const N: usize> Ring<T, N> {
    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[inline]
    fn get(&self, idx: usize) -> T {
        self.data[(self.head + idx) % N]
    }

    fn push(&mut self, val: T, max_len: usize) {
        let cap = if max_len < N { max_len } else { N };
        if cap == 0 {
            return;
        }
        if self.len >= cap {
            self.head = (self.head + 1) % N;
            self.len = cap - 1;
        }
        let slot = (self.head + self.len) % N;
        self.data[slot] = val;
        self.len += 1;
    }
}

struct Buf<T: Copy, const N: usize> {
    data: [T; N],
    len: usize,
}

impl<T: Copy + Default, const N: usize> Buf<T, N> {
    #[inline]
    fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[inline]
    fn push(&mut self, val: T) {
        if self.len < N {
            self.data[self.len] = val;
            self.len += 1;
        }
    }

    #[inline]
    fn extend_slice(&mut self, src: &[T]) {
        let avail = N.saturating_sub(self.len);
        let n = if src.len() < avail { src.len() } else { avail };
        if n > 0 {
            self.data[self.len..self.len + n].copy_from_slice(&src[..n]);
            self.len += n;
        }
    }

    #[inline]
    fn as_slice(&self) -> &[T] {
        &self.data[..self.len]
    }

    #[inline]
    fn as_ptr(&self) -> *const T {
        self.data.as_ptr()
    }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        let s = if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed };
        Self(s ^ 0xa076_1d64_78bd_642f)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

// --- Mode 1: Classic Bouncing Closed Bézier Ribbon ---

#[derive(Clone, Copy, Default)]
struct BouncePoint {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}

#[derive(Clone, Copy, Default)]
struct QuadSnap {
    pts: [(f32, f32); 4],
    hue: f32,
}

struct ClassicBezier {
    points: [BouncePoint; 4],
    history: Ring<QuadSnap, 60>,
    max_trails: usize,
    hue: f32,
    frame_counter: usize,
}

impl ClassicBezier {
    fn init(&mut self, rng: &mut Rng, max_trails: usize) {
        for p in &mut self.points {
            p.x = rng.range(0.08, 0.92);
            p.y = rng.range(0.08, 0.92);
            let angle = rng.range(0.0, TAU);
            let speed = rng.range(0.11, 0.22);
            p.vx = fcos(angle) * speed;
            p.vy = fsin(angle) * speed;
        }
        self.history.clear();
        self.max_trails = max_trails.clamp(4, 60);
        self.hue = rng.range(0.0, 360.0);
        self.frame_counter = 0;
        for _ in 0..18 {
            self.step(1.0 / 24.0);
        }
    }

    fn step(&mut self, dt: f32) {
        // Slight overshoot lets the inward-curving closed C1 Bézier sweep all 4 screen corners.
        const MARGIN: f32 = -0.14;
        for p in &mut self.points {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            if p.x < MARGIN {
                p.x = MARGIN + (MARGIN - p.x);
                p.vx = fabs(p.vx);
            } else if p.x > 1.0 - MARGIN {
                p.x = (1.0 - MARGIN) - (p.x - (1.0 - MARGIN));
                p.vx = -fabs(p.vx);
            }
            if p.y < MARGIN {
                p.y = MARGIN + (MARGIN - p.y);
                p.vy = fabs(p.vy);
            } else if p.y > 1.0 - MARGIN {
                p.y = (1.0 - MARGIN) - (p.y - (1.0 - MARGIN));
                p.vy = -fabs(p.vy);
            }
        }
        self.hue = rem_euclid_f32(self.hue + 26.0 * dt, 360.0);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        if self.history.len() == 0 || self.frame_counter % 2 == 0 {
            let snap = QuadSnap {
                pts: [
                    (self.points[0].x, self.points[0].y),
                    (self.points[1].x, self.points[1].y),
                    (self.points[2].x, self.points[2].y),
                    (self.points[3].x, self.points[3].y),
                ],
                hue: self.hue,
            };
            self.history.push(snap, self.max_trails);
        }
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        let count = self.history.len();
        let denom = count.saturating_sub(1).max(1) as f32;
        for idx in 0..count {
            let snap = self.history.get(idx);
            let age = idx as f32 / denom;
            let alpha = 0.08 + 0.92 * fpow(age, 1.65);
            let (r, g, b) = hsv_to_rgb(snap.hue, 0.88, 1.0);
            emit_closed_quad_spline(
                &snap.pts,
                r,
                g,
                b,
                alpha,
                1.7,
                alpha > 0.45,
                points,
                strokes,
            );
        }
    }
}

fn emit_closed_quad_spline<const NP: usize, const NS: usize>(
    pts: &[(f32, f32); 4],
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    width: f32,
    glow: bool,
    points: &mut Buf<Point2C, NP>,
    strokes: &mut Buf<StrokeC, NS>,
) {
    const SUBDIVS: usize = 18;
    let offset = points.len() as u32;
    for seg in 0..4 {
        let p0 = pts[seg];
        let p1 = pts[(seg + 1) & 3];
        let p2 = pts[(seg + 2) & 3];
        let ax = (p0.0 + p1.0) * 0.5;
        let ay = (p0.1 + p1.1) * 0.5;
        let cx = (p1.0 + p2.0) * 0.5;
        let cy = (p1.1 + p2.1) * 0.5;
        for s in 0..SUBDIVS {
            let t = s as f32 / SUBDIVS as f32;
            let inv = 1.0 - t;
            points.push(Point2C {
                x: inv * inv * ax + 2.0 * inv * t * p1.0 + t * t * cx,
                y: inv * inv * ay + 2.0 * inv * t * p1.1 + t * t * cy,
            });
        }
    }
    let count = (points.len() as u32).saturating_sub(offset);
    strokes.push(StrokeC {
        offset,
        count,
        r,
        g,
        b,
        a,
        width,
        closed: 1,
        glow: u8::from(glow),
        _pad0: 0,
        _pad1: 0,
    });
}

// --- Mode 2: Gielis Superformula Morphing Ribbons ---

struct SuperformulaPreset {
    m: f32,
    n1: f32,
    n2: f32,
    n3: f32,
}

const SUPER_PRESETS: [SuperformulaPreset; 6] = [
    SuperformulaPreset { m: 5.0, n1: 0.35, n2: 1.7, n3: 1.7 },
    SuperformulaPreset { m: 6.0, n1: 0.8, n2: 0.45, n3: 0.45 },
    SuperformulaPreset { m: 7.0, n1: 0.4, n2: 1.25, n3: 1.25 },
    SuperformulaPreset { m: 4.0, n1: 0.3, n2: 1.5, n3: 1.5 },
    SuperformulaPreset { m: 8.0, n1: 0.55, n2: 0.75, n3: 1.7 },
    SuperformulaPreset { m: 3.0, n1: 0.45, n2: 1.8, n3: 1.2 },
];

struct SuperformulaScene {
    t: f32,
    hue: f32,
    max_trails: usize,
}

impl SuperformulaScene {
    fn init(&mut self, rng: &mut Rng, max_trails: usize) {
        self.t = rng.range(1.5, 4.5);
        self.hue = rng.range(0.0, 360.0);
        self.max_trails = max_trails.clamp(8, 28);
    }

    fn eval_preset(p: &SuperformulaPreset, theta: f32) -> f32 {
        let a = fpow(fabs(fcos(p.m * theta * 0.25)), p.n2);
        let b = fpow(fabs(fsin(p.m * theta * 0.25)), p.n3);
        let sum = (a + b).max(1e-6);
        fpow(sum, -1.0 / p.n1)
    }

    fn step(&mut self, dt: f32) {
        self.t += dt;
        self.hue = rem_euclid_f32(self.hue + 20.0 * dt, 360.0);
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        aspect: f32,
        drift: Drift,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        const SAMPLES: usize = 144;
        let trails = self.max_trails.min(20);
        let denom = trails.saturating_sub(1).max(1) as f32;

        let mut radii_a = [0.0f32; SAMPLES];
        let mut radii_b = [0.0f32; SAMPLES];

        for i in 0..trails {
            let age = i as f32 / denom;
            let ti = self.t - (1.0 - age) * 1.65;
            let phase = rem_euclid_f32(ti * 0.22, SUPER_PRESETS.len() as f32);
            let idx_a = (ffloor(phase) as usize) % SUPER_PRESETS.len();
            let idx_b = (idx_a + 1) % SUPER_PRESETS.len();
            let frac = smoothstep(phase - ffloor(phase));

            let pa = &SUPER_PRESETS[idx_a];
            let pb = &SUPER_PRESETS[idx_b];

            let mut max_a = 1e-4f32;
            let mut max_b = 1e-4f32;
            for k in 0..SAMPLES {
                let theta = (k as f32 / SAMPLES as f32) * TAU;
                let ra = Self::eval_preset(pa, theta);
                let rb = Self::eval_preset(pb, theta);
                radii_a[k] = ra;
                radii_b[k] = rb;
                if ra > max_a { max_a = ra; }
                if rb > max_b { max_b = rb; }
            }

            let rot = ti * 0.38;
            let scale = 0.22 + 0.21 * age;
            let alpha = 0.08 + 0.92 * fpow(age, 1.6);
            let hue = rem_euclid_f32(self.hue - (1.0 - age) * 75.0, 360.0);
            let (r, g, b) = hsv_to_rgb(hue, 0.88, 1.0);

            let offset = points.len() as u32;
            for k in 0..SAMPLES {
                let theta = (k as f32 / SAMPLES as f32) * TAU;
                let norm_r = (radii_a[k] / max_a) * (1.0 - frac) + (radii_b[k] / max_b) * frac;
                let rad = norm_r * scale;
                let ang = theta + rot;
                points.push(aspect_point(rad * fcos(ang), rad * fsin(ang), aspect, drift));
            }
            strokes.push(StrokeC {
                offset,
                count: (points.len() as u32).saturating_sub(offset),
                r,
                g,
                b,
                a: alpha,
                width: 1.5,
                closed: 1,
                glow: u8::from(i + 3 >= trails),
                _pad0: 0,
                _pad1: 0,
            });
        }
    }
}

// --- Mode 3: 3D Strange Attractor (Aizawa Toroidal Chaos) ---

struct AttractorScene {
    trail: Ring<[f32; 3], 1600>,
    state: [f32; 3],
    rot_y: f32,
    rot_x: f32,
    hue: f32,
}

impl AttractorScene {
    const MAX_POINTS: usize = 1600;

    fn init(&mut self, rng: &mut Rng) {
        self.trail.clear();
        self.state = [0.1, 0.0, 0.0];
        self.rot_y = rng.range(0.0, TAU);
        self.rot_x = 0.55;
        self.hue = rng.range(0.0, 360.0);

        for _ in 0..1000 {
            self.rk4_step(0.012);
        }
        for _ in 0..Self::MAX_POINTS {
            self.rk4_step(0.012);
            self.trail.push(self.state, Self::MAX_POINTS);
        }
    }

    fn deriv(p: [f32; 3]) -> [f32; 3] {
        const A: f32 = 0.95;
        const B: f32 = 0.7;
        const C: f32 = 0.6;
        const D: f32 = 3.5;
        const E: f32 = 0.25;
        const F: f32 = 0.1;
        let (x, y, z) = (p[0], p[1], p[2]);
        [
            (z - B) * x - D * y,
            D * x + (z - B) * y,
            C + A * z - (z * z * z) / 3.0 - (x * x + y * y) * (1.0 + E * z) + F * z * x * x * x,
        ]
    }

    fn rk4_step(&mut self, h: f32) {
        let p = self.state;
        let k1 = Self::deriv(p);
        let p2 = [p[0] + 0.5 * h * k1[0], p[1] + 0.5 * h * k1[1], p[2] + 0.5 * h * k1[2]];
        let k2 = Self::deriv(p2);
        let p3 = [p[0] + 0.5 * h * k2[0], p[1] + 0.5 * h * k2[1], p[2] + 0.5 * h * k2[2]];
        let k3 = Self::deriv(p3);
        let p4 = [p[0] + h * k3[0], p[1] + h * k3[1], p[2] + h * k3[2]];
        let k4 = Self::deriv(p4);

        let next = [
            p[0] + (h / 6.0) * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]),
            p[1] + (h / 6.0) * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]),
            p[2] + (h / 6.0) * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]),
        ];

        if next[0].is_finite() && next[1].is_finite() && next[2].is_finite() && fabs(next[0]) < 10.0 {
            self.state = next;
        } else {
            self.state = [0.1, 0.0, 0.0];
        }
    }

    fn step(&mut self, dt: f32) {
        let substeps = ((dt * 120.0 + 0.5) as usize).clamp(1, 10);
        for _ in 0..substeps {
            self.rk4_step(0.012);
            self.trail.push(self.state, Self::MAX_POINTS);
        }
        self.rot_y = rem_euclid_f32(self.rot_y + 0.28 * dt, TAU);
        self.rot_x = 0.55 + 0.28 * fsin(self.rot_y * 0.5);
        self.hue = rem_euclid_f32(self.hue + 14.0 * dt, 360.0);
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        aspect: f32,
        drift: Drift,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        const SEGMENTS: usize = 32;
        let total = self.trail.len();
        if total < 4 {
            return;
        }
        let sy = fsin(self.rot_y);
        let cy = fcos(self.rot_y);
        let sx = fsin(self.rot_x);
        let cx = fcos(self.rot_x);

        let seg_len = (total / SEGMENTS).max(2);
        for s in 0..SEGMENTS {
            let start = s * seg_len;
            let end = if s + 1 == SEGMENTS {
                total
            } else {
                ((s + 1) * seg_len + 1).min(total)
            };
            if end <= start + 1 {
                continue;
            }
            let age = s as f32 / (SEGMENTS - 1) as f32;
            let alpha = 0.10 + 0.90 * fpow(age, 1.3);
            let hue = rem_euclid_f32(self.hue + age * 150.0, 360.0);
            let (r, g, b) = hsv_to_rgb(hue, 0.88, 1.0);

            let offset = points.len() as u32;
            for idx in start..end {
                let p = self.trail.get(idx);
                let px = p[0];
                let py = p[1];
                let pz = p[2] - 0.7;

                let rx = px * cy - py * sy;
                let ry = px * sy + py * cy;
                let ty = ry * cx - pz * sx;
                let tz = ry * sx + pz * cx;

                let denom = (3.8 - tz).max(0.8);
                let persp = 2.6 / denom;
                points.push(aspect_point(rx * persp * 0.27, ty * persp * 0.27, aspect, drift));
            }
            strokes.push(StrokeC {
                offset,
                count: (points.len() as u32).saturating_sub(offset),
                r,
                g,
                b,
                a: alpha,
                width: 1.45 + 0.65 * age,
                closed: 0,
                glow: u8::from(s + 5 >= SEGMENTS),
                _pad0: 0,
                _pad1: 0,
            });
        }
    }
}

// --- Mode 4: Drifting Harmonograph / Lissajous 3D-Folding Knots ---

struct LissajousScene {
    t: f32,
    hue: f32,
    max_trails: usize,
}

impl LissajousScene {
    fn init(&mut self, rng: &mut Rng, max_trails: usize) {
        self.t = rng.range(0.0, 20.0);
        self.hue = rng.range(0.0, 360.0);
        self.max_trails = max_trails.clamp(8, 24);
    }

    fn step(&mut self, dt: f32) {
        self.t += dt;
        self.hue = rem_euclid_f32(self.hue + 22.0 * dt, 360.0);
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        aspect: f32,
        drift: Drift,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        const SAMPLES: usize = 180;
        let trails = self.max_trails.min(18);
        let denom = trails.saturating_sub(1).max(1) as f32;

        for i in 0..trails {
            let age = i as f32 / denom;
            let ti = self.t - (1.0 - age) * 0.75;
            let alpha = 0.08 + 0.92 * fpow(age, 1.65);
            let hue = rem_euclid_f32(self.hue - (1.0 - age) * 90.0, 360.0);
            let (r, g, b) = hsv_to_rgb(hue, 0.88, 1.0);

            let p1 = ti * 0.61;
            let p2 = ti * 0.43;
            let p3 = ti * 0.53;
            let p4 = ti * 0.37;

            let offset = points.len() as u32;
            for k in 0..SAMPLES {
                let u = (k as f32 / SAMPLES as f32) * TAU;
                let nx = (0.62 * fsin(3.0 * u + p1) + 0.34 * fsin(2.0 * u - p2)) * 0.44;
                let ny = (0.62 * fsin(4.0 * u + p3) + 0.34 * fsin(5.0 * u + p4)) * 0.44;
                points.push(aspect_point(nx, ny, aspect, drift));
            }
            strokes.push(StrokeC {
                offset,
                count: (points.len() as u32).saturating_sub(offset),
                r,
                g,
                b,
                a: alpha,
                width: 1.45,
                closed: 1,
                glow: u8::from(i + 3 >= trails),
                _pad0: 0,
                _pad1: 0,
            });
        }
    }
}

// --- Mode 5: Maurer Rose Crystalline Moiré Webs ---

struct MaurerScene {
    d_deg: f32,
    n_idx: usize,
    rot: f32,
    hue: f32,
}

impl MaurerScene {
    const PETALS: [f32; 5] = [6.0, 5.0, 7.0, 4.0, 8.0];

    fn init(&mut self, rng: &mut Rng) {
        self.d_deg = 71.0;
        self.n_idx = (rng.next_u64() as usize) % Self::PETALS.len();
        self.rot = 0.0;
        self.hue = rng.range(0.0, 360.0);
    }

    fn step(&mut self, dt: f32) {
        self.d_deg += 1.35 * dt;
        if self.d_deg >= 180.0 {
            self.d_deg -= 179.0;
            self.n_idx = (self.n_idx + 1) % Self::PETALS.len();
        }
        self.rot = rem_euclid_f32(self.rot + 0.08 * dt, TAU);
        self.hue = rem_euclid_f32(self.hue + 18.0 * dt, 360.0);
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        aspect: f32,
        drift: Drift,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        let n = Self::PETALS[self.n_idx];
        let d_rad = self.d_deg * (PI / 180.0);
        const SCALE: f32 = 0.43;

        const BANDS: usize = 6;
        const PER_BAND: usize = 60;
        for b_idx in 0..BANDS {
            let start = b_idx * PER_BAND;
            let end = start + PER_BAND;
            let hue = rem_euclid_f32(self.hue + b_idx as f32 * 22.0, 360.0);
            let (r, g, b) = hsv_to_rgb(hue, 0.85, 1.0);

            let offset = points.len() as u32;
            for k in start..=end {
                let theta = k as f32 * d_rad;
                let rad = fsin(n * theta) * SCALE;
                let ang = theta + self.rot;
                points.push(aspect_point(rad * fcos(ang), rad * fsin(ang), aspect, drift));
            }
            strokes.push(StrokeC {
                offset,
                count: (points.len() as u32).saturating_sub(offset),
                r,
                g,
                b,
                a: 0.46,
                width: 1.0,
                closed: 0,
                glow: 0,
                _pad0: 0,
                _pad1: 0,
            });
        }

        const ROSE_SAMPLES: usize = 220;
        let (rr, rg, rb) = hsv_to_rgb(rem_euclid_f32(self.hue + 150.0, 360.0), 0.90, 1.0);
        let offset = points.len() as u32;
        for k in 0..ROSE_SAMPLES {
            let theta = (k as f32 / ROSE_SAMPLES as f32) * TAU;
            let rad = fsin(n * theta) * SCALE;
            let ang = theta + self.rot;
            points.push(aspect_point(rad * fcos(ang), rad * fsin(ang), aspect, drift));
        }
        strokes.push(StrokeC {
            offset,
            count: (points.len() as u32).saturating_sub(offset),
            r: rr,
            g: rg,
            b: rb,
            a: 0.95,
            width: 1.9,
            closed: 1,
            glow: 1,
            _pad0: 0,
            _pad1: 0,
        });
    }
}

// --- Mode 6: Fourier Epicycles / Blooming Spirograph Mandalas ---

struct EpicycleScene {
    t: f32,
    hue: f32,
    max_trails: usize,
}

impl EpicycleScene {
    fn init(&mut self, rng: &mut Rng, max_trails: usize) {
        self.t = rng.range(0.0, 15.0);
        self.hue = rng.range(0.0, 360.0);
        self.max_trails = max_trails.clamp(8, 22);
    }

    fn step(&mut self, dt: f32) {
        self.t += dt;
        self.hue = rem_euclid_f32(self.hue + 20.0 * dt, 360.0);
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        aspect: f32,
        drift: Drift,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        const SAMPLES: usize = 200;
        let trails = self.max_trails.min(16);
        let denom = trails.saturating_sub(1).max(1) as f32;

        for i in 0..trails {
            let age = i as f32 / denom;
            let ti = self.t - (1.0 - age) * 1.1;
            let alpha = 0.08 + 0.92 * fpow(age, 1.65);
            let hue = rem_euclid_f32(self.hue - (1.0 - age) * 100.0, 360.0);
            let (r, g, b) = hsv_to_rgb(hue, 0.88, 1.0);

            let r1 = 0.22;
            let r2 = 0.11 + 0.05 * fsin(ti * 0.45);
            let r3 = 0.065 + 0.035 * fcos(ti * 0.67);
            let r4 = 0.035 + 0.02 * fsin(ti * 0.89);

            let p1 = ti * 0.31;
            let p2 = -ti * 0.53;
            let p3 = ti * 0.79;
            let p4 = -ti * 0.41;

            let offset = points.len() as u32;
            for k in 0..SAMPLES {
                let u = (k as f32 / SAMPLES as f32) * TAU;
                let a1 = u + p1;
                let a2 = -3.0 * u + p2;
                let a3 = 7.0 * u + p3;
                let a4 = -11.0 * u + p4;
                let nx = r1 * fcos(a1) + r2 * fcos(a2) + r3 * fcos(a3) + r4 * fcos(a4);
                let ny = r1 * fsin(a1) + r2 * fsin(a2) + r3 * fsin(a3) + r4 * fsin(a4);
                points.push(aspect_point(nx, ny, aspect, drift));
            }
            strokes.push(StrokeC {
                offset,
                count: (points.len() as u32).saturating_sub(offset),
                r,
                g,
                b,
                a: alpha,
                width: 1.45,
                closed: 1,
                glow: u8::from(i + 3 >= trails),
                _pad0: 0,
                _pad1: 0,
            });
        }
    }
}

// --- Mode 7: Chaotic Twin Double-Pendulum Bézier Ribbon ---

#[derive(Clone, Copy, Default)]
struct DoublePendulum {
    th1: f32,
    th2: f32,
    w1: f32,
    w2: f32,
}

impl DoublePendulum {
    fn deriv(s: [f32; 4]) -> [f32; 4] {
        const G: f32 = 9.81;
        let (th1, th2, w1, w2) = (s[0], s[1], s[2], s[3]);
        let delta = th2 - th1;
        let sd = fsin(delta);
        let cd = fcos(delta);
        let denom1 = (2.0 - cd * cd).max(0.25);

        let a1 = (w2 * w2 * sd
            + G * fsin(th2) * cd
            + w1 * w1 * sd * cd
            - 2.0 * G * fsin(th1))
            / denom1;
        let a2 = (-w2 * w2 * sd * cd
            + 2.0 * G * fsin(th1) * cd
            - 2.0 * w1 * w1 * sd
            - 2.0 * G * fsin(th2))
            / denom1;
        [w1, w2, a1, a2]
    }

    fn step_rk4(&mut self, dt: f32) {
        let s = [self.th1, self.th2, self.w1, self.w2];
        let k1 = Self::deriv(s);
        let s2 = [s[0] + 0.5 * dt * k1[0], s[1] + 0.5 * dt * k1[1], s[2] + 0.5 * dt * k1[2], s[3] + 0.5 * dt * k1[3]];
        let k2 = Self::deriv(s2);
        let s3 = [s[0] + 0.5 * dt * k2[0], s[1] + 0.5 * dt * k2[1], s[2] + 0.5 * dt * k2[2], s[3] + 0.5 * dt * k2[3]];
        let k3 = Self::deriv(s3);
        let s4 = [s[0] + dt * k3[0], s[1] + dt * k3[1], s[2] + dt * k3[2], s[3] + dt * k3[3]];
        let k4 = Self::deriv(s4);

        self.th1 += (dt / 6.0) * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]);
        self.th2 += (dt / 6.0) * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]);
        self.w1 = (self.w1 + (dt / 6.0) * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2])).clamp(-9.0, 9.0);
        self.w2 = (self.w2 + (dt / 6.0) * (k1[3] + 2.0 * k2[3] + 2.0 * k3[3] + k4[3])).clamp(-11.0, 11.0);
    }

    fn bobs(&self, pivot_x: f32, pivot_y: f32, arm: f32) -> ((f32, f32), (f32, f32)) {
        let x1 = pivot_x + arm * fsin(self.th1);
        let y1 = pivot_y - arm * fcos(self.th1);
        let x2 = x1 + arm * fsin(self.th2);
        let y2 = y1 - arm * fcos(self.th2);
        ((x1, y1), (x2, y2))
    }
}

struct PendulumScene {
    left: DoublePendulum,
    right: DoublePendulum,
    history: Ring<QuadSnap, 40>,
    max_trails: usize,
    hue: f32,
    frame_counter: usize,
}

impl PendulumScene {
    fn init(&mut self, rng: &mut Rng, max_trails: usize) {
        self.left = DoublePendulum {
            th1: rng.range(1.6, 2.7),
            th2: rng.range(1.8, 3.0),
            w1: rng.range(-1.5, 1.5),
            w2: rng.range(-2.0, 2.0),
        };
        self.right = DoublePendulum {
            th1: rng.range(-2.7, -1.6),
            th2: rng.range(-3.0, -1.8),
            w1: rng.range(-1.5, 1.5),
            w2: rng.range(-2.0, 2.0),
        };
        self.history.clear();
        self.max_trails = max_trails.clamp(8, 40);
        self.hue = rng.range(0.0, 360.0);
        self.frame_counter = 0;
        for _ in 0..24 {
            self.step(1.0 / 24.0);
        }
    }

    fn step(&mut self, dt: f32) {
        let h = (dt * 0.55) / 4.0;
        for _ in 0..4 {
            self.left.step_rk4(h);
            self.right.step_rk4(h);
        }
        self.hue = rem_euclid_f32(self.hue + 24.0 * dt, 360.0);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        if self.history.len() == 0 || self.frame_counter % 2 == 0 {
            let (l1, l2) = self.left.bobs(-0.22, 0.04, 0.21);
            let (r1, r2) = self.right.bobs(0.22, 0.04, 0.21);
            self.history.push(
                QuadSnap {
                    pts: [l1, l2, r2, r1],
                    hue: self.hue,
                },
                self.max_trails,
            );
        }
    }

    fn emit<const NP: usize, const NS: usize>(
        &self,
        aspect: f32,
        drift: Drift,
        points: &mut Buf<Point2C, NP>,
        strokes: &mut Buf<StrokeC, NS>,
    ) {
        let count = self.history.len();
        let denom = count.saturating_sub(1).max(1) as f32;
        for idx in 0..count {
            let snap = self.history.get(idx);
            let age = idx as f32 / denom;
            let alpha = 0.08 + 0.92 * fpow(age, 1.65);
            let (r, g, b) = hsv_to_rgb(snap.hue, 0.88, 1.0);
            let mut screen_pts = [(0.0f32, 0.0f32); 4];
            for k in 0..4 {
                let p = aspect_point(snap.pts[k].0, snap.pts[k].1, aspect, drift);
                screen_pts[k] = (p.x, p.y);
            }
            emit_closed_quad_spline(
                &screen_pts,
                r,
                g,
                b,
                alpha,
                1.7,
                alpha > 0.45,
                points,
                strokes,
            );
        }
    }
}

// --- Unified Zero-Heap Scene Manager with Smooth Random Morph Transitions ---

const MORPH_SAMPLES: usize = 160;
const MORPH_TRAILS: usize = 10;
const TMP_PTS_CAP: usize = 4608;
const OUT_PTS_CAP: usize = 11264;
const TMP_STK_CAP: usize = 64;
const OUT_STK_CAP: usize = 160;

#[derive(Clone, Copy)]
struct MorphFrame {
    pts: [Point2C; MORPH_SAMPLES],
    col: [f32; 3],
}

impl Default for MorphFrame {
    fn default() -> Self {
        Self {
            pts: [Point2C { x: 0.5, y: 0.5 }; MORPH_SAMPLES],
            col: [1.0, 1.0, 1.0],
        }
    }
}

struct Transition {
    active: bool,
    target: Mode,
    elapsed: f32,
    duration: f32,
    morph_history: Ring<MorphFrame, MORPH_TRAILS>,
    frame_counter: usize,
}

#[derive(Clone, Copy)]
struct Drift {
    cx: f32,
    cy: f32,
    scale: f32,
}

struct DriftState {
    t: f32,
    phi_x: f32,
    phi_y: f32,
    phi_s: f32,
}

impl DriftState {
    fn init(&mut self, rng: &mut Rng) {
        self.t = 0.0;
        self.phi_x = rng.range(0.0, TAU);
        self.phi_y = rng.range(0.0, TAU);
        self.phi_s = rng.range(0.0, TAU);
    }

    fn step(&mut self, dt: f32) {
        self.t += dt;
    }

    fn current(&self) -> Drift {
        // Incommensurate frequencies smoothly glide the center across the full 16:10 canvas
        // while gently breathing scale so every edge and corner gets swept over time.
        Drift {
            cx: 0.5 + 0.38 * fsin(self.t * 0.173 + self.phi_x),
            cy: 0.5 + 0.28 * fsin(self.t * 0.131 + self.phi_y),
            scale: 1.12 + 0.26 * fsin(self.t * 0.107 + self.phi_s),
        }
    }
}

pub struct SceneManager {
    rng: Rng,
    drift: DriftState,
    mode: Mode,
    auto_cycle: bool,
    cycle_secs: f32,
    blend_secs: f32,
    cycle_elapsed: f32,
    shuffle_bag: [Mode; 7],
    shuffle_len: usize,
    transition: Transition,

    bezier: ClassicBezier,
    superformula: SuperformulaScene,
    attractor: AttractorScene,
    lissajous: LissajousScene,
    maurer: MaurerScene,
    epicycle: EpicycleScene,
    pendulum: PendulumScene,

    tmp_pts_a: Buf<Point2C, TMP_PTS_CAP>,
    tmp_stk_a: Buf<StrokeC, TMP_STK_CAP>,
    tmp_pts_b: Buf<Point2C, TMP_PTS_CAP>,
    tmp_stk_b: Buf<StrokeC, TMP_STK_CAP>,
    points_buf: Buf<Point2C, OUT_PTS_CAP>,
    strokes_buf: Buf<StrokeC, OUT_STK_CAP>,
}

impl SceneManager {
    /// Initializes an already zeroed `SceneManager` in-place (avoids large stack frames in `no_std`).
    pub fn init(
        &mut self,
        seed: u64,
        mode: Option<Mode>,
        auto_cycle: bool,
        cycle_secs: f32,
        blend_secs: f32,
        max_trails: usize,
    ) {
        self.rng = Rng::new(seed);
        self.drift.init(&mut self.rng);
        self.mode = mode.unwrap_or_else(|| Mode::from_index(self.rng.next_u64() as usize));
        self.auto_cycle = auto_cycle;
        self.cycle_secs = cycle_secs.max(1.5);
        self.blend_secs = blend_secs.clamp(0.5, 15.0);
        self.cycle_elapsed = 0.0;
        self.shuffle_bag = Mode::ALL;
        self.shuffle_len = 0;
        self.transition.active = false;
        self.transition.target = Mode::Bezier;
        self.transition.elapsed = 0.0;
        self.transition.duration = 4.5;
        self.transition.morph_history.clear();
        self.transition.frame_counter = 0;

        self.bezier.init(&mut self.rng, max_trails);
        self.superformula.init(&mut self.rng, max_trails);
        self.attractor.init(&mut self.rng);
        self.lissajous.init(&mut self.rng, max_trails);
        self.maurer.init(&mut self.rng);
        self.epicycle.init(&mut self.rng, max_trails);
        self.pendulum.init(&mut self.rng, max_trails);

        self.tmp_pts_a.clear();
        self.tmp_stk_a.clear();
        self.tmp_pts_b.clear();
        self.tmp_stk_b.clear();
        self.points_buf.clear();
        self.strokes_buf.clear();

        self.refill_bag();
    }

    fn refill_bag(&mut self) {
        self.shuffle_bag = Mode::ALL;
        self.shuffle_len = Mode::ALL.len();
        let mut i = self.shuffle_len - 1;
        while i > 0 {
            let j = (self.rng.next_u64() as usize) % (i + 1);
            self.shuffle_bag.swap(i, j);
            i -= 1;
        }
        let last = self.shuffle_len - 1;
        if self.shuffle_bag[last] == self.mode {
            self.shuffle_bag.swap(0, last);
        }
    }

    fn pick_next_random(&mut self) -> Mode {
        if self.shuffle_len == 0 {
            self.refill_bag();
        }
        self.shuffle_len -= 1;
        let next = self.shuffle_bag[self.shuffle_len];
        if next == self.mode {
            if self.shuffle_len == 0 {
                self.refill_bag();
            }
            self.shuffle_len -= 1;
            self.shuffle_bag[self.shuffle_len]
        } else {
            next
        }
    }

    fn start_transition(&mut self, target: Mode, duration: f32) {
        if self.transition.active {
            self.mode = self.transition.target;
        }
        if target == self.mode {
            self.transition.active = false;
            return;
        }
        self.transition.active = true;
        self.transition.target = target;
        self.transition.elapsed = 0.0;
        self.transition.duration = duration.max(0.4);
        self.transition.morph_history.clear();
        self.transition.frame_counter = 0;
        self.cycle_elapsed = 0.0;
    }

    pub fn change_mode(&mut self, delta_or_index: i32, absolute: bool) {
        let current = if self.transition.active {
            self.transition.target
        } else {
            self.mode
        };
        let len = Mode::ALL.len() as i32;
        let next_idx = if absolute {
            delta_or_index.clamp(0, len - 1) as usize
        } else {
            (current.index() as i32 + delta_or_index).rem_euclid(len) as usize
        };
        let target = Mode::from_index(next_idx);
        let manual_blend = self.blend_secs.min(2.0);
        self.start_transition(target, manual_blend);
    }

    #[allow(clippy::too_many_arguments)]
    fn step_mode<const NP: usize, const NS: usize>(
        mode: Mode,
        dt: f32,
        aspect: f32,
        drift: Drift,
        bezier: &mut ClassicBezier,
        superformula: &mut SuperformulaScene,
        attractor: &mut AttractorScene,
        lissajous: &mut LissajousScene,
        maurer: &mut MaurerScene,
        epicycle: &mut EpicycleScene,
        pendulum: &mut PendulumScene,
        pts: &mut Buf<Point2C, NP>,
        stks: &mut Buf<StrokeC, NS>,
    ) {
        pts.clear();
        stks.clear();
        match mode {
            Mode::Bezier => {
                bezier.step(dt);
                bezier.emit(pts, stks);
            }
            Mode::Superformula => {
                superformula.step(dt);
                superformula.emit(aspect, drift, pts, stks);
            }
            Mode::Attractor => {
                attractor.step(dt);
                attractor.emit(aspect, drift, pts, stks);
            }
            Mode::Lissajous => {
                lissajous.step(dt);
                lissajous.emit(aspect, drift, pts, stks);
            }
            Mode::Maurer => {
                maurer.step(dt);
                maurer.emit(aspect, drift, pts, stks);
            }
            Mode::Epicycle => {
                epicycle.step(dt);
                epicycle.emit(aspect, drift, pts, stks);
            }
            Mode::Pendulum => {
                pendulum.step(dt);
                pendulum.emit(aspect, drift, pts, stks);
            }
        }
    }

    pub fn step_and_build(&mut self, dt: f32, width: f32, height: f32, cpu_load: f32) -> FrameViewC {
        let base_dt = dt.clamp(0.001, 0.1);
        let load = cpu_load.clamp(0.0, 1.0);
        // Ambient workload pulse: calm serene drift when idle, livelier sweep when agents crunch.
        let pulse = 0.65 + 1.05 * load;
        let sim_dt = (base_dt * pulse).clamp(0.001, 0.16);
        let aspect = if height > 1.0 { width / height } else { 1.6 };
        self.drift.step(sim_dt);
        let drift = self.drift.current();

        if self.auto_cycle && !self.transition.active {
            self.cycle_elapsed += base_dt;
            if self.cycle_elapsed >= self.cycle_secs {
                let next = self.pick_next_random();
                self.start_transition(next, self.blend_secs);
            }
        }

        self.points_buf.clear();
        self.strokes_buf.clear();

        if self.transition.active {
            self.transition.elapsed += base_dt;
            let raw_t = (self.transition.elapsed / self.transition.duration).clamp(0.0, 1.0);
            let blend = smoothstep(raw_t);
            let target = self.transition.target;

            Self::step_mode(
                self.mode,
                sim_dt,
                aspect,
                drift,
                &mut self.bezier,
                &mut self.superformula,
                &mut self.attractor,
                &mut self.lissajous,
                &mut self.maurer,
                &mut self.epicycle,
                &mut self.pendulum,
                &mut self.tmp_pts_a,
                &mut self.tmp_stk_a,
            );
            Self::step_mode(
                target,
                sim_dt,
                aspect,
                drift,
                &mut self.bezier,
                &mut self.superformula,
                &mut self.attractor,
                &mut self.lissajous,
                &mut self.maurer,
                &mut self.epicycle,
                &mut self.pendulum,
                &mut self.tmp_pts_b,
                &mut self.tmp_stk_b,
            );

            // 1. Fade out Mode A trails.
            let fade_a = fpow(1.0 - blend, 1.45);
            if fade_a > 0.01 {
                append_scaled_strokes(
                    self.tmp_pts_a.as_slice(),
                    self.tmp_stk_a.as_slice(),
                    fade_a,
                    &mut self.points_buf,
                    &mut self.strokes_buf,
                );
            }

            // 2. Morph primary contour directly from Mode A into Mode B with gentle swirl + trail.
            let mut contour_a = [Point2C::default(); MORPH_SAMPLES];
            let mut contour_b = [Point2C::default(); MORPH_SAMPLES];
            let col_a = sample_primary_contour(
                self.tmp_pts_a.as_slice(),
                self.tmp_stk_a.as_slice(),
                &mut contour_a,
            );
            let col_b = sample_primary_contour(
                self.tmp_pts_b.as_slice(),
                self.tmp_stk_b.as_slice(),
                &mut contour_b,
            );

            let swirl = fsin(blend * PI) * 0.22;
            let sw_s = fsin(swirl);
            let sw_c = fcos(swirl);
            let mut mf = MorphFrame::default();
            for k in 0..MORPH_SAMPLES {
                let x = contour_a[k].x * (1.0 - blend) + contour_b[k].x * blend;
                let y = contour_a[k].y * (1.0 - blend) + contour_b[k].y * blend;
                let dx = (x - drift.cx) * aspect;
                let dy = y - drift.cy;
                let rx = dx * sw_c - dy * sw_s;
                let ry = dx * sw_s + dy * sw_c;
                mf.pts[k] = Point2C {
                    x: drift.cx + rx / aspect.max(0.5),
                    y: drift.cy + ry,
                };
            }
            mf.col = [
                col_a[0] * (1.0 - blend) + col_b[0] * blend,
                col_a[1] * (1.0 - blend) + col_b[1] * blend,
                col_a[2] * (1.0 - blend) + col_b[2] * blend,
            ];

            self.transition.frame_counter = self.transition.frame_counter.wrapping_add(1);
            if self.transition.morph_history.len() == 0 || self.transition.frame_counter % 2 == 0 {
                self.transition.morph_history.push(mf, MORPH_TRAILS);
            }

            let envelope = fpow(fsin(blend * PI).max(0.0), 0.85);
            let m_count = self.transition.morph_history.len();
            let m_denom = m_count.saturating_sub(1).max(1) as f32;
            for idx in 0..m_count {
                let item = self.transition.morph_history.get(idx);
                let age = idx as f32 / m_denom;
                let alpha = (0.12 + 0.88 * fpow(age, 1.5)) * envelope * 0.85;
                if alpha <= 0.01 {
                    continue;
                }
                let offset = self.points_buf.len() as u32;
                self.points_buf.extend_slice(&item.pts);
                self.strokes_buf.push(StrokeC {
                    offset,
                    count: (self.points_buf.len() as u32).saturating_sub(offset),
                    r: item.col[0],
                    g: item.col[1],
                    b: item.col[2],
                    a: alpha,
                    width: 1.75,
                    closed: 1,
                    glow: u8::from(idx + 2 >= m_count),
                    _pad0: 0,
                    _pad1: 0,
                });
            }

            // 3. Bloom Mode B trails in.
            let fade_b = fpow(blend, 1.45);
            if fade_b > 0.01 {
                append_scaled_strokes(
                    self.tmp_pts_b.as_slice(),
                    self.tmp_stk_b.as_slice(),
                    fade_b,
                    &mut self.points_buf,
                    &mut self.strokes_buf,
                );
            }

            if raw_t >= 1.0 {
                self.mode = target;
                self.transition.active = false;
                self.cycle_elapsed = 0.0;
            }
        } else {
            Self::step_mode(
                self.mode,
                sim_dt,
                aspect,
                drift,
                &mut self.bezier,
                &mut self.superformula,
                &mut self.attractor,
                &mut self.lissajous,
                &mut self.maurer,
                &mut self.epicycle,
                &mut self.pendulum,
                &mut self.points_buf,
                &mut self.strokes_buf,
            );
        }

        FrameViewC {
            points: self.points_buf.as_ptr(),
            points_len: self.points_buf.len(),
            strokes: self.strokes_buf.as_ptr(),
            strokes_len: self.strokes_buf.len(),
        }
    }
}

fn append_scaled_strokes<const NP: usize, const NS: usize>(
    src_pts: &[Point2C],
    src_stks: &[StrokeC],
    alpha_scale: f32,
    dst_pts: &mut Buf<Point2C, NP>,
    dst_stks: &mut Buf<StrokeC, NS>,
) {
    let base_offset = dst_pts.len() as u32;
    dst_pts.extend_slice(src_pts);
    let new_len = dst_pts.len() as u32;
    for &st in src_stks {
        let mut s = st;
        s.offset += base_offset;
        if s.offset + s.count > new_len {
            continue;
        }
        s.a *= alpha_scale;
        if s.a > 0.01 {
            dst_stks.push(s);
        }
    }
}

fn sample_primary_contour(
    pts: &[Point2C],
    stks: &[StrokeC],
    out: &mut [Point2C; MORPH_SAMPLES],
) -> [f32; 3] {
    let Some(st) = stks.last() else {
        for p in out.iter_mut() {
            *p = Point2C { x: 0.5, y: 0.5 };
        }
        return [1.0, 1.0, 1.0];
    };

    let start = st.offset as usize;
    let end = (start + st.count as usize).min(pts.len());
    let slice = &pts[start..end];
    if slice.len() < 2 {
        for p in out.iter_mut() {
            *p = Point2C { x: 0.5, y: 0.5 };
        }
        return [st.r, st.g, st.b];
    }

    let n = slice.len();
    let closed = st.closed != 0;
    let segs = if closed { n } else { n - 1 };
    for (k, dst) in out.iter_mut().enumerate() {
        let u = (k as f32 / MORPH_SAMPLES as f32) * segs as f32;
        let i0 = (ffloor(u) as usize).min(segs - 1);
        let i1 = if closed { (i0 + 1) % n } else { (i0 + 1).min(n - 1) };
        let t = u - ffloor(u);
        *dst = Point2C {
            x: slice[i0].x * (1.0 - t) + slice[i1].x * t,
            y: slice[i0].y * (1.0 - t) + slice[i1].y * t,
        };
    }

    [st.r, st.g, st.b]
}

#[inline]
fn aspect_point(nx: f32, ny: f32, aspect: f32, drift: Drift) -> Point2C {
    Point2C {
        x: drift.cx + (nx * drift.scale) / aspect.max(0.5),
        y: drift.cy + ny * drift.scale,
    }
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = rem_euclid_f32(h, 360.0);
    let c = v * s;
    let x = c * (1.0 - fabs(rem_euclid_f32(h / 60.0, 2.0) - 1.0));
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alloc_scene(mode: Option<Mode>, auto_cycle: bool, cycle: f32, blend: f32) -> Box<SceneManager> {
        let mut boxed: Box<SceneManager> = unsafe {
            let layout = std::alloc::Layout::new::<SceneManager>();
            let ptr = std::alloc::alloc_zeroed(layout) as *mut SceneManager;
            assert!(!ptr.is_null());
            Box::from_raw(ptr)
        };
        boxed.init(123456789, mode, auto_cycle, cycle, blend, 20);
        boxed
    }

    #[test]
    fn all_modes_produce_valid_finite_geometry() {
        for &mode in &Mode::ALL {
            let mut mgr = alloc_scene(Some(mode), false, 30.0, 4.0);
            for _ in 0..10 {
                let frame = mgr.step_and_build(1.0 / 24.0, 1440.0, 900.0, 0.4);
                assert!(frame.points_len > 0, "mode {mode:?} emitted 0 points");
                assert!(frame.strokes_len > 0, "mode {mode:?} emitted 0 strokes");
                let pts = unsafe { core::slice::from_raw_parts(frame.points, frame.points_len) };
                for p in pts {
                    assert!(p.x.is_finite() && p.y.is_finite(), "NaN/inf in {mode:?}");
                }
            }
        }
    }

    #[test]
    fn smooth_random_morph_transitions_complete_cleanly() {
        let mut mgr = alloc_scene(Some(Mode::Bezier), true, 1.5, 2.0);
        let initial = mgr.mode;
        let mut saw_transition = false;
        for _ in 0..120 {
            let frame = mgr.step_and_build(1.0 / 24.0, 1440.0, 900.0, 0.5);
            assert!(frame.points_len > 0 && frame.strokes_len > 0);
            if mgr.transition.active {
                saw_transition = true;
            }
        }
        assert!(saw_transition, "expected auto random transition to trigger");
        assert_ne!(mgr.mode, initial, "expected mode to switch after transition");
    }

    #[test]
    fn hsv_primary_colors() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), (1.0, 0.0, 0.0));
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0), (0.0, 1.0, 0.0));
        assert_eq!(hsv_to_rgb(240.0, 1.0, 1.0), (0.0, 0.0, 1.0));
    }

    #[test]
    fn full_screen_coverage_reaches_every_cell_and_corner() {
        const W: usize = 64;
        const H: usize = 40;
        let mut hit = vec![false; W * H];
        let mut mgr = alloc_scene(None, true, 12.0, 3.0);

        // Simulate 150 seconds at 10 Hz (1500 frames) on a 16:10 display.
        for _ in 0..1500 {
            let frame = mgr.step_and_build(0.1, 1440.0, 900.0, 0.4);
            let pts = unsafe { core::slice::from_raw_parts(frame.points, frame.points_len) };
            let stks = unsafe { core::slice::from_raw_parts(frame.strokes, frame.strokes_len) };
            for st in stks {
                let start = st.offset as usize;
                let n = st.count as usize;
                if n < 2 || start + n > pts.len() {
                    continue;
                }
                let segs = if st.closed != 0 { n } else { n - 1 };
                for s in 0..segs {
                    let a = pts[start + s];
                    let b = pts[start + ((s + 1) % n)];
                    // Walk segment in small steps so fast lines mark every crossed cell.
                    let dx = (b.x - a.x) * W as f32;
                    let dy = (b.y - a.y) * H as f32;
                    let steps = (dx.abs().max(dy.abs()).ceil() as usize).clamp(1, 64);
                    for k in 0..=steps {
                        let t = k as f32 / steps as f32;
                        let x = a.x + (b.x - a.x) * t;
                        let y = a.y + (b.y - a.y) * t;
                        if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
                            let gx = ((x * W as f32) as usize).min(W - 1);
                            let gy = ((y * H as f32) as usize).min(H - 1);
                            hit[gy * W + gx] = true;
                        }
                    }
                }
            }
        }

        let covered = hit.iter().filter(|&&v| v).count();
        assert_eq!(
            covered,
            W * H,
            "expected 100% screen coverage ({} / {} cells hit)",
            covered,
            W * H
        );
        // Explicitly verify all 4 extreme corner cells.
        assert!(hit[0] && hit[W - 1] && hit[(H - 1) * W] && hit[H * W - 1]);
    }
}
