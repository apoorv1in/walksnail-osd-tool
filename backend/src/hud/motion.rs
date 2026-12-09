//! Dynamic HUD motion estimated from the video, for recordings that carry none.
//!
//! The camera's turn is measured as the shift of the whole picture between two frames and
//! then fed through the same model as fpvOS (kestrel-gnd `msp/msp_osd.cpp`, `update_physics`):
//! a turn rate pushes the HUD with the scenery, nothing under 3 deg/s counts, 360 deg/s is the
//! full offset, and a spring brings the HUD back to the centre when the camera is still.

use rayon::prelude::*;

/// Picture width assumed for converting pixels to degrees. The real lens is not known.
const HORIZONTAL_FOV_DEG: f32 = 120.0;
const DEAD_ZONE_DPS: f32 = 3.0;
const FULL_DPS: f32 = 360.0;
/// Largest offset in world units, fpvOS "Medium".
const MAX_OFFSET: f32 = 0.12;
const STIFFNESS: f32 = 220.0;
const DAMPING: f32 = 16.0;
/// The video is analysed at a quarter of its size.
const FIRST_LEVEL_DIVISOR: usize = 4;
const LEVELS: usize = 3;
/// Seconds over which the forward and turn readings are smoothed.
const SMOOTHING_SECS: f32 = 0.15;

#[derive(Debug)]
struct Gray {
    width: usize,
    height: usize,
    pixels: Vec<f32>,
}

impl Gray {
    /// Average the luma of `divisor` x `divisor` blocks of an RGBA image.
    fn from_rgba(rgba: &[u8], width: usize, height: usize, divisor: usize) -> Self {
        let (w, h) = (width / divisor, height / divisor);
        let mut pixels = vec![0.0; w * h];
        pixels.par_chunks_mut(w.max(1)).enumerate().for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let mut sum = 0u32;
                for j in 0..divisor {
                    let start = ((y * divisor + j) * width + x * divisor) * 4;
                    for pixel in rgba[start..start + divisor * 4].as_chunks::<4>().0 {
                        sum += u32::from(pixel[0]) * 77 + u32::from(pixel[1]) * 150 + u32::from(pixel[2]) * 29;
                    }
                }
                #[allow(clippy::cast_precision_loss)]
                {
                    *out = sum as f32 / (256.0 * (divisor * divisor) as f32);
                }
            }
        });
        Self {
            width: w,
            height: h,
            pixels,
        }
    }

    fn halved(&self) -> Self {
        let (w, h) = (self.width / 2, self.height / 2);
        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let at = |dx, dy| self.pixels[(2 * y + dy) * self.width + 2 * x + dx];
                pixels.push((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4.0);
            }
        }
        Self {
            width: w,
            height: h,
            pixels,
        }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        self.pixels[y * self.width + x]
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn sample(&self, x: f32, y: f32) -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as usize, y0 as usize);
        let top = self.at(x0, y0) * (1.0 - fx) + self.at(x0 + 1, y0) * fx;
        let bottom = self.at(x0, y0 + 1) * (1.0 - fx) + self.at(x0 + 1, y0 + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    }
}

/// Solve a 3x3 system, `None` if it has no clear answer.
#[allow(clippy::many_single_char_names)]
fn solve3(m: [[f32; 3]; 3], b: [f32; 3]) -> Option<[f32; 3]> {
    let det = |m: [[f32; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(m);
    if d.abs() <= 1e-6 * (m[0][0] * m[1][1] * m[2][2]).abs() {
        return None;
    }
    Some([0, 1, 2].map(|column| {
        let mut replaced = m;
        for row in 0..3 {
            replaced[row][column] = b[row];
        }
        det(replaced) / d
    }))
}

/// How the picture moved: a shift plus an expansion about its centre, in pixels of the
/// analysed picture. `edge` is how far the picture moved outwards at its left and right
/// edges, which is what flying forward looks like.
#[derive(Debug, Clone, Copy, Default)]
struct Flow {
    u: f32,
    v: f32,
    edge: f32,
}

/// Refine the flow from `before` to `after`, starting from `flow`.
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)]
fn refine(before: &Gray, after: &Gray, mut flow: Flow) -> Flow {
    const MARGIN: usize = 2;
    let (cx, cy) = (before.width as f32 / 2.0, before.height as f32 / 2.0);
    for _ in 0..4 {
        let mut a = [[0.0_f32; 3]; 3];
        let mut b = [0.0_f32; 3];
        let mut n = 0.0;
        for y in MARGIN..before.height - MARGIN {
            let yn = (y as f32 - cy) / cx;
            let wy = y as f32 + flow.v + flow.edge * yn;
            if wy < 1.0 || wy > (after.height - 2) as f32 {
                continue;
            }
            for x in MARGIN..before.width - MARGIN {
                let xn = (x as f32 - cx) / cx;
                let wx = x as f32 + flow.u + flow.edge * xn;
                if wx < 1.0 || wx > (after.width - 2) as f32 {
                    continue;
                }
                let ix = (before.at(x + 1, y) - before.at(x - 1, y)) / 2.0;
                let iy = (before.at(x, y + 1) - before.at(x, y - 1)) / 2.0;
                let it = after.sample(wx, wy) - before.at(x, y);
                let g = [ix, iy, ix * xn + iy * yn];
                for row in 0..3 {
                    for column in 0..3 {
                        a[row][column] += g[row] * g[column];
                    }
                    b[row] -= g[row] * it;
                }
                n += 1.0;
            }
        }
        // Not enough texture to say anything
        let Some([du, dv, de]) = solve3(a, b).filter(|_| n >= 100.0) else {
            break;
        };
        flow.u += du;
        flow.v += dv;
        flow.edge += de;
        if du.abs() < 0.01 && dv.abs() < 0.01 && de.abs() < 0.01 {
            break;
        }
    }
    flow
}

/// Flow of the picture in pixels of the analysed size, coarse to fine.
fn estimate(before: &[Gray], after: &[Gray]) -> Flow {
    let mut flow = Flow::default();
    for level in (0..before.len()).rev() {
        flow = refine(&before[level], &after[level], flow);
        if level > 0 {
            flow.u *= 2.0;
            flow.v *= 2.0;
            flow.edge *= 2.0;
        }
    }
    flow
}

fn pyramid(rgba: &[u8], width: usize, height: usize) -> Vec<Gray> {
    let mut levels = vec![Gray::from_rgba(rgba, width, height, FIRST_LEVEL_DIVISOR)];
    for _ in 1..LEVELS {
        let next = levels.last().map(Gray::halved);
        levels.extend(next);
    }
    levels
}

/// Where a rate pushes the HUD. Positive is with the scenery.
fn target(rate_dps: f32) -> f32 {
    if rate_dps.abs() < DEAD_ZONE_DPS {
        0.0
    } else {
        (rate_dps / FULL_DPS * MAX_OFFSET).clamp(-MAX_OFFSET, MAX_OFFSET)
    }
}

/// Estimates HUD offsets frame by frame. Call [`Self::update`] on every video frame in order.
#[derive(Debug, Default)]
pub struct VideoMotion {
    previous: Option<(Vec<Gray>, f32)>,
    position: [f32; 2],
    velocity: [f32; 2],
    forward: f32,
    turn: f32,
}

impl VideoMotion {
    pub fn new() -> Self {
        Self::default()
    }

    /// How fast the picture is expanding, per second: forward flight towards the scenery.
    /// Zero when still or flying backwards.
    pub fn forward_rate(&self) -> f32 {
        self.forward
    }

    /// How fast the camera turns, in degrees a second.
    pub fn turn_dps(&self) -> f32 {
        self.turn
    }

    /// The HUD offset (right, up) in the units of the recorded `motion.dx` and `motion.dy`.
    #[allow(clippy::cast_precision_loss)]
    pub fn update(&mut self, rgba: &[u8], width: u32, height: u32, secs: f32) -> [f32; 2] {
        let (width, height) = (width as usize, height as usize);
        if width < 64 * FIRST_LEVEL_DIVISOR || height < 64 * FIRST_LEVEL_DIVISOR || rgba.len() < width * height * 4 {
            return [0.0; 2];
        }
        let current = pyramid(rgba, width, height);
        let mut targets = [0.0; 2];
        let mut dt = 1.0 / 60.0;

        if let Some((before, before_secs)) = &self.previous {
            dt = (secs - before_secs).clamp(1.0 / 240.0, 0.1);
            let Flow { u, v, edge } = estimate(before, &current);
            // Pixels of the analysed picture to degrees a second
            let degrees = HORIZONTAL_FOV_DEG / current[0].width as f32 / dt;
            // Smoothed over about a sixth of a second, the readings are noisy
            let follow = 1.0 - (-dt / SMOOTHING_SECS).exp();
            let expansion = edge / (current[0].width as f32 / 2.0) / dt;
            self.forward += (expansion.max(0.0) - self.forward) * follow;
            self.turn += (u.hypot(v) * degrees - self.turn) * follow;
            // The HUD goes the way the picture goes: right when turning left, down when nose up
            targets = [target(u * degrees), target(-v * degrees)];
        }
        self.previous = Some((current, secs));
        self.step(targets, dt);
        self.position
    }

    /// The HUD's mass on a spring, in steps of at most 10 ms.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn step(&mut self, targets: [f32; 2], dt: f32) {
        let steps = (dt / 0.010) as u32 + 1;
        let h = dt / steps as f32;
        for _ in 0..steps {
            for axis in 0..2 {
                let acceleration = -STIFFNESS * (self.position[axis] - targets[axis]) - DAMPING * self.velocity[axis];
                self.velocity[axis] += acceleration * h;
                self.position[axis] += self.velocity[axis] * h;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A smooth texture that can be sampled at any position.
    fn texture(x: f32, y: f32) -> u8 {
        let v = 128.0
            + 40.0 * (x * 0.031).sin() * (y * 0.023).cos()
            + 30.0 * (x * 0.071 + y * 0.047).sin()
            + 20.0 * (y * 0.113).sin();
        v as u8
    }

    fn image(shift_x: f32, shift_y: f32) -> Vec<u8> {
        let (w, h) = (960, 540);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let v = texture(x as f32 - shift_x, y as f32 - shift_y);
                rgba.extend([v, v, v, 255]);
            }
        }
        rgba
    }

    #[test]
    fn picture_shift_is_measured() {
        let before = pyramid(&image(0.0, 0.0), 960, 540);
        let after = pyramid(&image(13.0, -9.0), 960, 540);
        let Flow { u, v, edge } = estimate(&before, &after);
        // In pixels of the quarter size picture
        assert!((u - 13.0 / 4.0).abs() < 0.3, "u = {u}");
        assert!((v + 9.0 / 4.0).abs() < 0.3, "v = {v}");
        assert!(edge.abs() < 0.3, "edge = {edge}");
    }

    #[test]
    fn expansion_is_measured_as_forward_flight() {
        let zoom = |s: f32| {
            let (w, h) = (960, 540);
            let mut rgba = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                for x in 0..w {
                    let v = texture(
                        (x as f32 - 480.0) / (1.0 + s) + 480.0,
                        (y as f32 - 270.0) / (1.0 + s) + 270.0,
                    );
                    rgba.extend([v, v, v, 255]);
                }
            }
            rgba
        };
        let flow = estimate(&pyramid(&zoom(0.0), 960, 540), &pyramid(&zoom(0.02), 960, 540));
        // Two percent growth moves the edge of the quarter size picture (120 px from the middle) by 2.4 px
        assert!((flow.edge - 2.4).abs() < 0.6, "edge = {}", flow.edge);
        assert!(flow.u.abs() < 0.3 && flow.v.abs() < 0.3, "{flow:?}");
    }

    #[test]
    fn hud_follows_a_turn_and_settles() {
        let mut motion = VideoMotion::new();
        let still = image(0.0, 0.0);
        assert_eq!(motion.update(&still, 960, 540, 0.0), [0.0; 2]);
        // The picture runs left, as when turning right
        let mut x = 0.0;
        let mut position = [0.0; 2];
        for frame in 1..=20_u8 {
            x -= 24.0;
            position = motion.update(&image(x, 0.0), 960, 540, f32::from(frame) / 60.0);
        }
        assert!(position[0] < -0.03, "{position:?}");
        assert!(position[1].abs() < 0.01, "{position:?}");

        for frame in 21..=90_u8 {
            position = motion.update(&image(x, 0.0), 960, 540, f32::from(frame) / 60.0);
        }
        assert!(position[0].abs() < 0.005, "{position:?}");
    }
}
