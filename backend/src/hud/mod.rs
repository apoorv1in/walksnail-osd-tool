//! The fpvOS HUD, ported from kestrel-gnd: `hud/lvgl/hud_view.cpp` (Canopy),
//! `hud/lvgl/vector_hud.cpp` (Vector) and `hud/hud_theme.cpp` (colours). It draws what the
//! goggles recorded in the `hud_v1` telemetry field.

mod canopy;
mod data;
mod motion;
mod paint;
mod srt;
mod text;
mod vector;
mod warp;

use std::{fmt::Display, sync::Arc};

pub use data::{Hud, HudData};
use image::RgbaImage;
pub use motion::VideoMotion;
use serde::{Deserialize, Serialize};
pub use warp::{overlay_warp, Warp, WarpFrame, WarpInput, WarpSource};

use crate::srt::SrtFrameData;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudStyle {
    #[default]
    Off,
    Canopy,
    CanopyWarnings,
    Vector,
}

impl HudStyle {
    pub const ALL: [Self; 4] = [Self::Off, Self::Canopy, Self::CanopyWarnings, Self::Vector];
}

impl Display for HudStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "Off",
            Self::Canopy => "Canopy",
            Self::CanopyWarnings => "Canopy + Warnings",
            Self::Vector => "Vector",
        })
    }
}

/// Where the movement of the HUD ("Dynamic HUD") comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionSource {
    Off,
    /// What the goggles recorded.
    #[default]
    Recorded,
    /// Estimated from the movement of the picture.
    Video,
}

impl MotionSource {
    pub const ALL: [Self; 3] = [Self::Off, Self::Recorded, Self::Video];
}

impl Display for MotionSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "Off",
            Self::Recorded => "Recorded",
            Self::Video => "From video",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudOptions {
    pub style: HudStyle,
    /// Index into [`THEMES`].
    pub theme: usize,
    /// Show the voltage per cell on the Canopy, otherwise the pack voltage.
    pub per_cell: bool,
    pub motion_source: MotionSource,
    /// How far the HUD moves, 100 is what fpvOS does on "Medium".
    pub motion_percent: u32,
    /// Streaks flying out from the middle that follow the throttle, drawn without or with the HUD.
    pub warp: bool,
    pub warp_source: WarpSource,
    /// Level of the lines when they do not follow a recording.
    pub warp_manual_percent: u32,
    /// Share of the recording's top speed below which the lines hardly show.
    pub warp_min_percent: u32,
    /// How strongly the lines react above that, 100 reaches full at the top speed.
    pub warp_coupling_percent: u32,
    /// How much turning counts next to forward flight when the lines follow the video.
    pub warp_turn_percent: u32,
    /// Brightness of the lines.
    pub warp_strength: u32,
}

impl HudOptions {
    /// Whether the render has to measure the movement of the picture.
    pub fn needs_video_motion(&self) -> bool {
        self.style != HudStyle::Off && self.motion_source == MotionSource::Video
    }

    /// Whether the lines need the movement of the picture measured while rendering.
    pub fn warp_needs_video_motion(&self) -> bool {
        self.warp && self.warp_source == WarpSource::Video
    }

    /// What the lines follow at one moment, before it is shaped by the threshold and the
    /// coupling. Recorded readings are 0 to 1, flight measured from the video is not limited
    /// because [`Warp`] scales it against the rest of the video.
    #[allow(clippy::cast_precision_loss)]
    pub fn warp_measured(&self, input: &WarpInput) -> Option<f32> {
        match self.warp_source {
            WarpSource::Video => input.video.map(|(forward, turn_dps)| {
                // A forward rate of 1.5 a second (the scenery growing by 150% a second, a hard
                // dash through a room) and a turn of 360 degrees a second count as 1 each
                let turn = (turn_dps / 360.0).clamp(0.0, 3.0) * self.warp_turn_percent as f32 / 100.0;
                ((forward - 0.03).max(0.0) / 1.5).clamp(0.0, 3.0) + turn
            }),
            WarpSource::Speed => input.speed.or(input.current),
            WarpSource::Current => input.current,
            WarpSource::Manual => None,
        }
    }

    /// How strongly the warp lines show, between 0 and 1, out of what they follow.
    #[allow(clippy::cast_precision_loss)]
    pub fn warp_shape(&self, measured: Option<f32>) -> f32 {
        let manual = (self.warp_manual_percent as f32 / 100.0).clamp(0.0, 1.0);
        let Some(measured) = measured else {
            return manual;
        };
        let min = (self.warp_min_percent as f32 / 100.0).min(0.95);
        let above = ((measured.min(1.0) - min) / (1.0 - min)).clamp(0.0, 1.0);
        (above * self.warp_coupling_percent as f32 / 100.0).clamp(0.0, 1.0)
    }

    /// [`Self::warp_shape`] of [`Self::warp_measured`], for a single moment.
    pub fn warp_level(&self, input: &WarpInput) -> f32 {
        self.warp_shape(self.warp_measured(input))
    }

    /// The motion to draw with, out of what was recorded and what was estimated.
    pub fn motion(&self, recorded: [f32; 2], from_video: [f32; 2]) -> [f32; 2] {
        match self.motion_source {
            MotionSource::Off => [0.0; 2],
            MotionSource::Recorded => recorded,
            MotionSource::Video => from_video,
        }
    }
}

impl Default for HudOptions {
    fn default() -> Self {
        Self {
            style: HudStyle::Off,
            theme: 0,
            per_cell: true,
            motion_source: MotionSource::Recorded,
            motion_percent: 100,
            warp: false,
            warp_source: WarpSource::Video,
            warp_manual_percent: 60,
            warp_min_percent: 30,
            warp_coupling_percent: 100,
            warp_turn_percent: 60,
            warp_strength: 100,
        }
    }
}

type Rgb = [f32; 3];

pub struct HudTheme {
    pub name: &'static str,
    text: Rgb,
    data: Rgb,
    accent: Rgb,
    ground: Rgb,
    quiet: Rgb,
    warn: Rgb,
    crit: Rgb,
}

#[rustfmt::skip]
pub const THEMES: [HudTheme; 5] = [
    HudTheme { name: "KESTREL", text: [1.0, 1.0, 1.0], data: [0.0, 0.90, 1.0], accent: [0.70, 1.0, 0.0],
        ground: [0.024, 0.125, 0.200], quiet: [0.55, 0.62, 0.70], warn: [1.0, 0.72, 0.15], crit: [1.0, 0.30, 0.25] },
    HudTheme { name: "EMBER", text: [1.0, 0.96, 0.90], data: [1.0, 0.69, 0.13], accent: [1.0, 0.42, 0.10],
        ground: [0.102, 0.055, 0.024], quiet: [0.70, 0.63, 0.56], warn: [1.0, 0.91, 0.22], crit: [1.0, 0.14, 0.14] },
    HudTheme { name: "ICE", text: [1.0, 1.0, 1.0], data: [0.56, 0.83, 1.0], accent: [0.0, 0.90, 1.0],
        ground: [0.024, 0.094, 0.169], quiet: [0.58, 0.66, 0.74], warn: [1.0, 0.72, 0.15], crit: [1.0, 0.30, 0.25] },
    HudTheme { name: "MONO", text: [1.0, 1.0, 1.0], data: [0.81, 0.85, 0.87], accent: [1.0, 1.0, 1.0],
        ground: [0.063, 0.075, 0.078], quiet: [0.50, 0.54, 0.56], warn: [1.0, 0.72, 0.15], crit: [1.0, 0.23, 0.19] },
    HudTheme { name: "VIOLET", text: [1.0, 1.0, 1.0], data: [0.49, 0.77, 1.0], accent: [0.83, 0.42, 1.0],
        ground: [0.090, 0.031, 0.169], quiet: [0.62, 0.58, 0.72], warn: [1.0, 0.77, 0.18], crit: [1.0, 0.22, 0.22] },
];

/// The HUD to draw at one moment. That is the one fpvOS recorded or, for videos without
/// one (`srt_based`), a HUD built from the SRT readings.
pub fn hud_at(
    options: &HudOptions,
    recorded: Option<&Arc<Hud>>,
    srt: Option<&SrtFrameData>,
    srt_based: bool,
) -> Option<Arc<Hud>> {
    if options.style == HudStyle::Off {
        None
    } else if srt_based {
        srt.map(|data| Arc::new(Hud::from_srt(data)))
    } else {
        recorded.cloned()
    }
}

/// Draw the recorded HUD in the selected style over a video frame. `motion` is how far it
/// moved with the aircraft and `offset` the width of the black bar left of a padded frame.
pub fn overlay_hud(image: &mut RgbaImage, hud: &Hud, options: &HudOptions, motion: [f32; 2], offset: u32) {
    if options.style == HudStyle::Off || !hud.data.enabled {
        return;
    }
    // The HUD is laid out on the video area, which is narrower than a padded frame
    let width = image.width().saturating_sub(2 * offset);
    let height = image.height();
    let theme = THEMES.get(options.theme).unwrap_or(&THEMES[0]);
    let scale = f32::from(hud.data.text_scale) / 10.0;
    let shift = shift(motion, height, options.motion_percent);
    let left = i32::try_from(offset).unwrap_or(0);
    let mut canvas = paint::Canvas::new(image, (left + shift.0, shift.1));

    match options.style {
        HudStyle::Off => {}
        HudStyle::Canopy | HudStyle::CanopyWarnings => {
            canopy::draw(&mut canvas, width, height, &adjusted(hud, options), theme, scale);
        }
        HudStyle::Vector => vector::draw(&mut canvas, width, height, &hud.data, theme, scale),
    }
}

/// Recorded motion in pixels, see kestrel-gnd `hud/lvgl/view.cpp`. The panels move
/// sideways and up and down but stay level.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn shift([dx, dy]: [f32; 2], height: u32, percent: u32) -> (i32, i32) {
    let pixels_per_world = height as f32 / (2.0 * (0.785_f32 / 2.0).tan() * 3.2) * percent as f32 / 100.0;
    (
        (dx * pixels_per_world).round() as i32,
        -(dy * pixels_per_world).round() as i32,
    )
}

/// Apply the Canopy settings to what was recorded.
fn adjusted(hud: &Hud, options: &HudOptions) -> HudData {
    let mut data = hud.data.clone();
    let left = &mut data.panels[0];

    let voltage = if options.per_cell { hud.cell_v } else { hud.pack_v };
    if let Some(voltage) = voltage.filter(|_| !left.primary_unit.is_empty()) {
        left.primary = format!("{voltage:.2}");
    }

    if options.style == HudStyle::Canopy {
        if left.state_alert != 0 {
            left.state.clear();
            left.state_alert = 0;
        }
        left.primary_alert = 0;
        left.upper_alert = 0;
        left.primary_blink_dim = false;
    }
    data
}
