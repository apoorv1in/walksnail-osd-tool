//! "Warp lines": streaks that fly out from the middle of the picture. They speed up, get
//! longer and turn from the theme colour towards its warning colour as the throttle rises.
//!
//! The animation is a pure function of a phase that the (serial) frame iterator advances, so
//! frames can still be drawn in parallel.

use std::fmt::Display;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use super::{paint::Canvas, HudOptions, Rgb, THEMES};

const LINES: u32 = 150;
/// Cycles per second of the slowest and the fastest line at idle and at full throttle.
const IDLE_SPEED: f32 = 0.06;
const FULL_SPEED: f32 = 0.68;
/// Seconds the shown level takes to follow the real one.
const SMOOTHING_SECS: f32 = 0.3;
/// Flight measured from the video only counts above what it was over the last few seconds,
/// so cruising fades out and picking up speed or turning hard shows.
const BASELINE_SECS: f32 = 2.5;
/// The strongest recent pick-up counts as full, forgetting it over this long.
const PEAK_SECS: f32 = 20.0;
/// Smallest pick-up that can count as full, so that noise in a steady flight stays quiet.
const PEAK_FLOOR: f32 = 0.25;

/// What the lines follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarpSource {
    /// Forward flight and turn rate, measured from the picture while rendering.
    #[default]
    Video,
    /// The speed the flight controller reported. Without one the current draw is used.
    Speed,
    /// The current drawn from the battery, which follows the throttle.
    Current,
    /// A fixed level.
    Manual,
}

impl WarpSource {
    pub const ALL: [Self; 4] = [Self::Video, Self::Speed, Self::Current, Self::Manual];
}

impl Display for WarpSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Video => "Flight (video)",
            Self::Speed => "Speed",
            Self::Current => "Current draw",
            Self::Manual => "Manual",
        })
    }
}

/// What to draw for one video frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct WarpFrame {
    /// How strongly the lines show, between 0 and 1.
    pub level: f32,
    /// How far the lines have travelled, in cycles.
    pub phase: f32,
}

impl WarpFrame {
    /// A still picture of the lines, for the preview.
    pub fn steady(level: f32) -> Self {
        Self { level, phase: 0.31 }
    }
}

/// What is known about the flight at one video frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct WarpInput {
    /// Recorded speed and current draw, scaled between 0 and the recording's peak.
    pub speed: Option<f32>,
    pub current: Option<f32>,
    /// Measured from the picture: how fast it expands (per second) and how fast the camera
    /// turns (degrees a second).
    pub video: Option<(f32, f32)>,
}

/// Follows the flight frame by frame. Used in order, frames must not be skipped.
#[derive(Debug, Clone)]
pub struct Warp {
    options: HudOptions,
    level: f32,
    phase: f32,
    last_secs: Option<f32>,
    baseline: Option<f32>,
    peak: f32,
}

impl Warp {
    pub fn new(options: &HudOptions) -> Self {
        Self {
            options: *options,
            level: 0.0,
            phase: 0.0,
            last_secs: None,
            baseline: None,
            peak: PEAK_FLOOR,
        }
    }

    /// Scale flight measured from the video against its own recent past: the part above the
    /// last few seconds, relative to the strongest such pick-up so far.
    fn relative(&mut self, measured: f32, dt: f32) -> f32 {
        let baseline = self.baseline.get_or_insert(measured);
        *baseline += (measured - *baseline) * (1.0 - (-dt / BASELINE_SECS).exp());
        let pick_up = (measured - *baseline).max(0.0);
        self.peak = (self.peak * (-dt / PEAK_SECS).exp()).max(pick_up).max(PEAK_FLOOR);
        (pick_up / self.peak).clamp(0.0, 1.0)
    }

    /// Advance to the video frame at `secs`.
    pub fn update(&mut self, input: &WarpInput, secs: f32) -> WarpFrame {
        let dt = self.last_secs.map_or(0.0, |last| (secs - last).clamp(0.0, 0.25));
        let mut measured = self.options.warp_measured(input);
        if self.options.warp_source == WarpSource::Video {
            measured = measured.map(|m| self.relative(m, dt));
        }
        let target = self.options.warp_shape(measured);
        match self.last_secs.replace(secs) {
            None => self.level = target,
            Some(_) => {
                self.level += (target - self.level) * (1.0 - (-dt / SMOOTHING_SECS).exp());
                self.phase += dt * (IDLE_SPEED + (FULL_SPEED - IDLE_SPEED) * self.level);
            }
        }
        WarpFrame {
            level: self.level,
            phase: self.phase,
        }
    }
}

/// A repeatable pseudo random number between 0 and 1.
#[allow(clippy::cast_precision_loss)]
fn unit(index: u32, salt: u32) -> f32 {
    let mut x = index.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / 16_777_216.0
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Draw the lines over a video frame. `offset` is the width of the black bar left of a
/// padded frame.
#[allow(clippy::cast_precision_loss)]
pub fn overlay_warp(image: &mut RgbaImage, frame: WarpFrame, options: &HudOptions, offset: u32) {
    if !options.warp || options.warp_strength == 0 {
        return;
    }
    let width = image.width().saturating_sub(2 * offset) as f32;
    let height = image.height() as f32;
    let (cx, cy) = (offset as f32 + width / 2.0, height / 2.0);
    let theme = THEMES.get(options.theme).unwrap_or(&THEMES[0]);
    let colour = mix(theme.data, theme.warn, frame.level.clamp(0.0, 1.0));
    let strength = options.warp_strength as f32 / 100.0;
    let scale = height / 540.0;
    let (inner, outer) = (height * 0.03, width.hypot(height) / 2.0 * 1.02);
    let mut canvas = Canvas::new(image, (0, 0));

    for index in 0..LINES {
        let angle = unit(index, 1) * std::f32::consts::TAU;
        let speed = 0.7 + 0.6 * unit(index, 3);
        // How far along its flight the line is, from the middle to the edge
        let flight = (unit(index, 2) + frame.phase * speed).fract();
        // Lines accelerate as they leave the middle
        let radius = inner * (outer / inner).powf(flight);
        let k = ((radius - inner) / (outer - inner)).clamp(0.0, 1.0);
        let length = (0.02 + 0.1 * frame.level) * (1.0 + 2.0 * k);
        let (cos, sin) = (angle.cos(), angle.sin());
        let head = (cx + cos * radius, cy + sin * radius);
        let tail = (cx + cos * radius * (1.0 - length), cy + sin * radius * (1.0 - length));

        let fade_in = (flight * 12.0).min(1.0);
        // Barely there at the bottom of the range so that normal speed stays clean
        let alpha = (strength * (0.05 + 0.75 * k * k) * fade_in * (0.06 + 0.94 * frame.level)).min(1.0);
        let thickness = (0.6 + 2.0 * k) * scale;
        canvas.streak(tail, head, thickness * 3.0, colour, [0.0, alpha * 0.25]);
        canvas.streak(tail, head, thickness, colour, [alpha * 0.15, alpha]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speed(speed: f32) -> WarpInput {
        WarpInput {
            speed: Some(speed),
            ..WarpInput::default()
        }
    }

    fn options() -> HudOptions {
        HudOptions {
            warp: true,
            warp_source: WarpSource::Speed,
            ..HudOptions::default()
        }
    }

    #[test]
    fn higher_speed_travels_further() {
        let mut slow = Warp::new(&options());
        let mut fast = Warp::new(&options());
        let (mut a, mut b) = (WarpFrame::default(), WarpFrame::default());
        for frame in 0..60 {
            let secs = frame as f32 / 30.0;
            a = slow.update(
                &WarpInput {
                    speed: Some(0.5),
                    ..WarpInput::default()
                },
                secs,
            );
            b = fast.update(
                &WarpInput {
                    speed: Some(1.0),
                    ..WarpInput::default()
                },
                secs,
            );
        }
        assert!(b.phase > a.phase * 2.0, "{} vs {}", a.phase, b.phase);
    }

    #[test]
    fn level_follows_the_target_gradually() {
        let mut warp = Warp::new(&options());
        assert!(warp.update(&speed(0.0), 0.0).level < 1e-6);
        let step = warp.update(&speed(1.0), 1.0 / 30.0).level;
        assert!(step > 0.0 && step < 0.5);
    }

    #[test]
    fn manual_level_ignores_the_recording() {
        let manual = HudOptions {
            warp_source: WarpSource::Manual,
            warp_manual_percent: 40,
            ..options()
        };
        assert!(
            (manual.warp_level(&WarpInput {
                speed: Some(0.9),
                current: Some(0.9),
                video: None
            }) - 0.4)
                .abs()
                < 1e-6
        );
        // Without any recorded value the manual level is used
        assert!((options().warp_level(&WarpInput::default()) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn nothing_shows_below_the_threshold_and_coupling_scales_the_rest() {
        let o = HudOptions {
            warp_min_percent: 40,
            warp_coupling_percent: 100,
            ..options()
        };
        assert!(o.warp_level(&speed(0.4)) < 1e-6);
        assert!((o.warp_level(&speed(0.7)) - 0.5).abs() < 1e-6);
        assert!((o.warp_level(&speed(1.0)) - 1.0).abs() < 1e-6);
        let strong = HudOptions {
            warp_coupling_percent: 200,
            ..o
        };
        assert!((strong.warp_level(&speed(0.7)) - 1.0).abs() < 1e-6);
        let weak = HudOptions {
            warp_coupling_percent: 50,
            ..o
        };
        assert!((weak.warp_level(&speed(1.0)) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn speed_falls_back_to_current_draw() {
        let o = HudOptions {
            warp_min_percent: 0,
            ..options()
        };
        assert!(
            (o.warp_level(&WarpInput {
                current: Some(0.8),
                ..WarpInput::default()
            }) - 0.8)
                .abs()
                < 1e-6
        );
        assert!(
            (o.warp_level(&WarpInput {
                speed: Some(0.3),
                current: Some(0.8),
                video: None
            }) - 0.3)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn forward_flight_and_turning_both_raise_the_lines() {
        let o = HudOptions {
            warp_source: WarpSource::Video,
            warp_min_percent: 0,
            warp_turn_percent: 100,
            ..options()
        };
        let level = |forward, turn| {
            o.warp_level(&WarpInput {
                video: Some((forward, turn)),
                ..WarpInput::default()
            })
        };
        assert!(level(0.0, 0.0) < 1e-6);
        assert!(level(1.0, 0.0) > 0.4);
        assert!(level(0.0, 180.0) > 0.4);
        assert!(level(1.0, 180.0) > level(1.0, 0.0));
        // Turning counts for less when asked to
        let calm = HudOptions {
            warp_turn_percent: 0,
            ..o
        };
        assert!(
            calm.warp_level(&WarpInput {
                video: Some((0.0, 300.0)),
                ..WarpInput::default()
            }) < 1e-6
        );
    }

    #[test]
    fn steady_flight_fades_out_and_a_pick_up_shows() {
        let options = HudOptions {
            warp_source: WarpSource::Video,
            warp_min_percent: 0,
            warp_turn_percent: 0,
            ..options()
        };
        let mut warp = Warp::new(&options);
        let flying = |forward| WarpInput {
            video: Some((forward, 0.0)),
            ..WarpInput::default()
        };
        let mut level = 0.0;
        // Ten seconds of the same brisk forward flight
        for frame in 0..300 {
            level = warp.update(&flying(1.0), frame as f32 / 30.0).level;
        }
        assert!(level < 0.1, "steady flight still shows {level}");
        // Then accelerating
        for frame in 300..330 {
            level = warp.update(&flying(2.5), frame as f32 / 30.0).level;
        }
        assert!(level > 0.5, "a pick-up shows only {level}");
    }

    #[test]
    fn lines_are_drawn_and_can_be_switched_off() {
        let mut image = RgbaImage::new(320, 180);
        overlay_warp(&mut image, WarpFrame::steady(1.0), &HudOptions::default(), 0);
        assert!(image.pixels().all(|p| p[3] == 0));
        overlay_warp(&mut image, WarpFrame::steady(1.0), &options(), 0);
        assert!(image.pixels().any(|p| p[3] > 0));
    }
}
