//! The Canopy HUD: two perspective panels in the bottom corners. Port of kestrel-gnd
//! `render/software/canopy.hpp`, `hud/lvgl/assetgen.cpp` and `hud/lvgl/hud_view.cpp`.
//! Coordinates are those of the original 1200x620 design.

use super::{
    data::{HudData, Panel},
    paint::{Canvas, Mask, Point},
    text, HudTheme, Rgb,
};

const BLEED: f32 = 60.0;
const SLANT: f32 = 0.059_34;
const DROP: f32 = 12.0;
const DEPTH: f32 = 3.2;
const TILT: f32 = 0.26;
const TEXT_BIG: f32 = 0.185;
const TEXT_UNIT: f32 = 0.082;
const TEXT_SMALL: f32 = 0.055;
const TEXT_ROW: f32 = 0.058;
const TEXT_LABEL: f32 = 0.040;
const TEXT_STATE: f32 = 0.125;
const WEDGE_X: [f32; 4] = [-BLEED, 156.0, 252.0, 300.0];
const WEDGE_TOP: [f32; 4] = [462.0, 462.0, 462.0, 526.0];
const WEDGE_BOTTOM: [f32; 4] = [590.0, 590.0, 590.0, 526.0];
const WEDGE_ALPHA: [f32; 4] = [0.66, 0.34, 0.11, 0.0];
const AMBER: Rgb = [1.0, 0.72, 0.15];
const RED: Rgb = [1.0, 0.30, 0.25];
const REST: Rgb = [0.663, 0.706, 0.741];
const BULLET: &str = "\u{2022}";

/// Where the design lands in the 3D space the panels are drawn in.
#[derive(Clone, Copy)]
struct Projection {
    width: f32,
    height: f32,
    frustum_width: f32,
    frustum_height: f32,
    column: f32,
    row: f32,
    edge: f32,
    bottom: f32,
}

impl Projection {
    #[allow(clippy::cast_precision_loss)]
    fn new(width: u32, height: u32) -> Self {
        let (width, height) = (width as f32, height as f32);
        let frustum_height = (0.785_f32 / 2.0).tan() * DEPTH;
        let frustum_width = frustum_height * width / height;
        let overscan = 0.02;
        let target = frustum_width - overscan;
        let edge = target * DEPTH / (TILT.cos() * DEPTH + target * TILT.sin());
        let magnification = DEPTH / (DEPTH - TILT.sin() * edge);
        Self {
            width,
            height,
            frustum_width,
            frustum_height,
            column: frustum_width * 2.0 / 1200.0 / magnification,
            row: frustum_height * 2.0 / 620.0 / magnification,
            edge,
            bottom: (-frustum_height + overscan) / magnification,
        }
    }

    fn world_x(&self, left: bool, x: f32) -> f32 {
        if left {
            -self.edge + x * self.column
        } else {
            self.edge - x * self.column
        }
    }

    fn world_y(&self, y: f32) -> f32 {
        self.bottom + (620.0 - DROP - y) * self.row
    }

    /// Slant and turn a point of a panel, then project it to pixels.
    fn world(&self, left: bool, x: f32, y: f32) -> Point {
        let (px, py) = (self.world_x(left, 56.0), self.world_y(502.0));
        let sign = if left { 1.0 } else { -1.0 };
        let angle = SLANT * sign;
        let (dx, dy) = (x - px, y - py);
        let sx = px + dx * angle.cos() - dy * angle.sin();
        let sy = py + dx * angle.sin() + dy * angle.cos();
        let yaw = TILT * sign;
        let magnification = DEPTH / (DEPTH + sx * yaw.sin());
        (
            self.width * (0.5 + sx * yaw.cos() * magnification / (2.0 * self.frustum_width)),
            self.height * (0.5 - sy * magnification / (2.0 * self.frustum_height)),
        )
    }

    /// Project a design position.
    fn point(&self, left: bool, x: f32, y: f32) -> Point {
        self.world(left, self.world_x(left, x), self.world_y(y))
    }
}

/// How a piece of text or a track is coloured.
#[derive(Clone, Copy)]
struct Ink(Rgb, f32);

struct Painter<'c, 'i> {
    canvas: &'c mut Canvas<'i>,
    projection: Projection,
    scale: f32,
}

/// A level track: its first block position, bottom, height and number of blocks.
struct Track {
    start: f32,
    y: f32,
    height: f32,
    segments: u16,
}

impl Painter<'_, '_> {
    /// Width of a text in design units.
    fn measure(&self, value: &str, size: f32) -> f32 {
        text::advance(value) * size * self.scale / (text::CELL_HEIGHT * self.projection.column)
    }

    /// Width with every digit as wide as a zero, so that readings do not jitter.
    fn measure_digits(&self, value: &str, size: f32) -> f32 {
        let zeros: String = value
            .chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect();
        self.measure(&zeros, size)
    }

    /// Text starting `x` from the panel's outer edge, with its cell bottom at `y`. Text
    /// anchored at its right end grows towards the outer edge on the right panel.
    #[allow(clippy::cast_precision_loss)]
    fn text(&mut self, value: &str, left: bool, (x, y): Point, size: f32, ink: Ink) {
        if value.is_empty() || ink.1 <= 0.0 {
            return;
        }
        let size = size * self.scale;
        let strip = text::rasterize(value);
        let p = &self.projection;
        let mut wx = p.world_x(left, x);
        if !left {
            wx -= text::advance(value) * size / text::CELL_HEIGHT;
        }
        let wy = p.world_y(y);
        let w = strip.width as f32 * size / text::CELL_HEIGHT;
        let quad = [
            p.world(left, wx, wy + size),
            p.world(left, wx + w, wy + size),
            p.world(left, wx + w, wy),
            p.world(left, wx, wy),
        ];
        if let Some(mask) = text::warp(&strip, quad) {
            self.canvas.mask(&mask, ink.0, ink.1);
        }
    }

    /// The shaded ground under a panel, fading towards the centre of the screen.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn wedge(&mut self, left: bool, ink: Ink) {
        if ink.1 <= 0.0 {
            return;
        }
        let p = &self.projection;
        let corner = |i: usize, y: [f32; 4]| (p.point(left, WEDGE_X[i], y[i]), WEDGE_ALPHA[i]);
        let triangles: Vec<[(Point, f32); 3]> = (0..3)
            .flat_map(|i| {
                [
                    [corner(i, WEDGE_TOP), corner(i, WEDGE_BOTTOM), corner(i + 1, WEDGE_TOP)],
                    [
                        corner(i, WEDGE_BOTTOM),
                        corner(i + 1, WEDGE_BOTTOM),
                        corner(i + 1, WEDGE_TOP),
                    ],
                ]
            })
            .collect();

        let all = || triangles.iter().flatten().map(|v| v.0);
        // Not clipped to the screen: Dynamic HUD can bring what is off screen into view
        let min_x = all().map(|v| v.0).fold(f32::MAX, f32::min).floor() - 1.0;
        let min_y = all().map(|v| v.1).fold(f32::MAX, f32::min).floor() - 1.0;
        let max_x = all().map(|v| v.0).fold(f32::MIN, f32::max).ceil() + 1.0;
        let max_y = all().map(|v| v.1).fold(f32::MIN, f32::max).ceil() + 1.0;

        let mut mask = Mask::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x).max(0.0) as u32,
            (max_y - min_y).max(0.0) as u32,
        );
        for row in 0..mask.height {
            for column in 0..mask.width {
                let mut value = 0.0;
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let at = (min_x + column as f32 + dx, min_y + row as f32 + dy);
                    value += triangles.iter().map(|t| interpolate(t, at)).fold(0.0, f32::max) / 4.0;
                }
                mask.pixels[(row * mask.width + column) as usize] = (value * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
        self.canvas.mask(&mask, ink.0, ink.1);
    }

    /// A row of slanted blocks that shows a level.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn track(&mut self, left: bool, track: &Track, level: f32, ink: Ink, reveal: f32) {
        const END: f32 = 271.0;
        let segments = f32::from(track.segments);
        let pitch = (END - track.start) / (segments * (1.0 - 0.32 / 2.0));
        let shown = (level * segments).round() as u16;
        let revealed = ((reveal * segments).round() as u16).min(track.segments);
        let mut cursor = track.start;
        for i in 0..revealed {
            let factor = 1.0 - 0.32 * f32::from(i) / f32::from(track.segments - 1);
            let step = pitch * factor;
            let width = step * 10.0 / 13.0;
            let p = &self.projection;
            let top = track.y - track.height * factor;
            let block = [
                p.point(left, cursor, top),
                p.point(left, cursor + width, top),
                p.point(left, cursor + width, track.y),
                p.point(left, cursor, track.y),
            ];
            let strength = if i < shown {
                0.7 + 0.3 * (1.0 - f32::from(i) / segments)
            } else {
                0.12
            };
            self.canvas.polygon(&block, ink.0, strength * ink.1);
            cursor += step;
        }
    }

    /// Rails above and below the headline, the state word sits in the upper one.
    fn rails(&mut self, p: &Panel, left: bool, state_x: f32, theme: &HudTheme) {
        let projection = self.projection;
        let state_width = self.measure(&p.state, TEXT_STATE);
        let thickness = if p.picked {
            (projection.height / 270.0).floor().max(2.0)
        } else {
            (projection.height / 360.0).floor().max(1.0)
        };
        let rgb = if p.picked || p.armed { theme.accent } else { REST };
        let strength = if p.picked { 1.0 } else { 0.8 * p.rail_dim };
        let reach = if p.picked { 252.0 } else { 252.0 * p.rule };

        for y in [456.0, 596.0] {
            for i in 0..32_u8 {
                let x0 = -BLEED + (252.0 + BLEED) * f32::from(i) / 32.0;
                let x1 = reach.min(-BLEED + (252.0 + BLEED) * f32::from(i + 1) / 32.0);
                if x1 <= x0 {
                    continue;
                }
                let spans = if !p.state.is_empty() && y < 500.0 {
                    [(x0, x1.min(state_x - 8.0)), (x0.max(state_x + state_width + 10.0), x1)]
                } else {
                    [(x0, x1), (0.0, 0.0)]
                };
                for (from, to) in spans {
                    if to <= from {
                        continue;
                    }
                    let taper = ((from - 126.0) / 126.0).clamp(0.0, 1.0);
                    let (a, b) = (projection.point(left, from, y), projection.point(left, to, y));
                    self.canvas.line(a, b, thickness, rgb, (1.0 - taper * taper) * strength);
                }
            }
        }
    }

    /// Headline reading and the smaller one beside it. Returns where the state word goes.
    fn headline(&mut self, p: &Panel, left: bool, content: f32, theme: &HudTheme) -> f32 {
        let projection = self.projection;
        let baseline = |size: f32| 512.0 - (TEXT_BIG - size) * 0.25 / projection.row;
        let gap = 10.0 * projection.row / projection.column;
        let unit_ink = Ink(theme.text, content * 0.72);
        let second_ink = Ink(theme.text, content * 0.82);
        let bullet_ink = Ink(theme.quiet, content);

        if left {
            let battery_alpha = content * if p.primary_blink_dim { 0.22 } else { 1.0 };
            let alerted = (p.primary_alert > 0).then(|| Ink(alert(p.primary_alert, theme, theme.text), battery_alpha));
            let main = if p.primary_unit.is_empty() {
                Ink(theme.quiet, content)
            } else {
                alerted.unwrap_or(Ink(theme.text, content))
            };
            self.text(&p.primary, true, (14.0, 512.0), TEXT_BIG, main);
            let mut x = 14.0 + self.measure_digits(&p.primary, TEXT_BIG);
            if !p.primary_unit.is_empty() {
                let ink = alerted.unwrap_or(unit_ink);
                self.text(&p.primary_unit, true, (x, baseline(TEXT_UNIT)), TEXT_UNIT, ink);
                x += self.measure(&p.primary_unit, TEXT_UNIT);
            }
            if p.secondary.is_empty() {
                return 60.0;
            }
            x += gap;
            self.text(BULLET, true, (x, baseline(TEXT_UNIT)), TEXT_UNIT, bullet_ink);
            x += self.measure(BULLET, TEXT_UNIT) + gap;
            let state_x = x;
            self.text(&p.secondary, true, (x, baseline(TEXT_UNIT)), TEXT_UNIT, second_ink);
            x += self.measure_digits(&p.secondary, TEXT_UNIT);
            self.text(&p.secondary_unit, true, (x, baseline(TEXT_SMALL)), TEXT_SMALL, unit_ink);
            return state_x;
        }

        if p.primary_unit.is_empty() {
            self.text(&p.primary, false, (14.0, 512.0), TEXT_BIG, Ink(theme.quiet, content));
        } else {
            self.text(
                &p.primary_unit,
                false,
                (14.0, baseline(TEXT_SMALL)),
                TEXT_SMALL,
                unit_ink,
            );
            let x = 14.0 + self.measure(&p.primary_unit, TEXT_SMALL);
            self.text(&p.primary, false, (x, 512.0), TEXT_BIG, Ink(theme.text, content));
        }
        if !p.secondary.is_empty() {
            let mut x =
                14.0 + self.measure_digits(&p.primary, TEXT_BIG) + self.measure(&p.primary_unit, TEXT_SMALL) + gap;
            self.text(BULLET, false, (x, baseline(TEXT_UNIT)), TEXT_UNIT, bullet_ink);
            x += self.measure(BULLET, TEXT_UNIT) + gap;
            self.text(
                &p.secondary_unit,
                false,
                (x, baseline(TEXT_SMALL)),
                TEXT_SMALL,
                unit_ink,
            );
            x += self.measure(&p.secondary_unit, TEXT_SMALL);
            self.text(&p.secondary, false, (x, baseline(TEXT_UNIT)), TEXT_UNIT, second_ink);
        }
        150.0
    }

    /// The two level tracks and their names.
    fn levels(&mut self, p: &Panel, left: bool, content: f32, theme: &HudTheme) {
        let upper_width = self.measure(&p.upper_label, TEXT_LABEL);
        let label_width = if left {
            upper_width
        } else {
            upper_width.max(self.measure(&p.lower_label, TEXT_LABEL))
        };
        let start = 14.0 + label_width + 12.0;
        let (label_ink, track_ink) = if left && p.upper_alert > 0 {
            let alpha = content * if p.primary_blink_dim { 0.22 } else { 1.0 };
            (
                Ink(alert(p.upper_alert, theme, theme.text), alpha),
                Ink(alert(p.upper_alert, theme, theme.data), alpha),
            )
        } else {
            (Ink(theme.text, content), Ink(theme.data, content))
        };
        self.text(&p.upper_label, left, (14.0, 527.0), TEXT_LABEL, label_ink);
        let lower_label = Ink(theme.accent, content);
        self.text(&p.lower_label, left, (14.0, 537.0), TEXT_LABEL, lower_label);

        let upper = Track {
            start,
            y: 525.0,
            height: 9.0,
            segments: 20,
        };
        self.track(left, &upper, p.upper_level, track_ink, p.block);
        let lower = Track {
            start,
            y: 534.0,
            height: 4.0,
            segments: if left { 20 } else { 7 },
        };
        let lower_ink = Ink(fixed_alert(p.lower_alert, theme.accent), content);
        self.track(left, &lower, p.lower_level, lower_ink, p.block);
    }

    /// The two rows of small print under the panel.
    fn rows(&mut self, p: &Panel, left: bool, content: f32, theme: &HudTheme) {
        let quiet_or_text = if p.detail1_quiet { theme.quiet } else { theme.text };
        let rows = [
            (
                &p.detail1,
                &p.detail1_tail,
                560.0,
                quiet_or_text,
                fixed_alert(p.detail1_alert, theme.text),
            ),
            (
                &p.detail2,
                &p.detail2_tail,
                584.0,
                fixed_alert(p.detail2_alert, theme.text),
                fixed_alert(p.supply_alert, theme.text),
            ),
        ];
        for (body, tail, y, body_rgb, tail_rgb) in rows {
            // The outer part is the body on the left and the tail on the right
            let mut parts = [(body, body_rgb), (tail, tail_rgb)];
            if !left {
                parts.reverse();
            }
            self.text(parts[0].0, left, (14.0, y), TEXT_ROW, Ink(parts[0].1, content));
            let x = 14.0 + self.measure(parts[0].0, TEXT_ROW);
            self.text(parts[1].0, left, (x, y), TEXT_ROW, Ink(parts[1].1, content));
        }
    }

    fn panel(&mut self, p: &Panel, left: bool, details: bool, theme: &HudTheme) {
        if !p.visible {
            return;
        }
        let projection = self.projection;
        self.wedge(left, Ink(theme.ground, p.dim * p.shade));

        let content = p.dim * p.block * if left && !p.fresh { 0.75 } else { 1.0 };
        let state_x = self.headline(p, left, content, theme);

        if left && !p.recording.is_empty() {
            let at = projection.point(true, 14.0, 440.0);
            let size = (projection.height / 120.0).floor().max(4.0);
            self.canvas.rect(at.0, at.1 - size, size, size, RED, 1.0);
            self.text(&p.recording, true, (30.0, 442.0), TEXT_ROW, Ink(RED, 1.0));
        }

        self.rails(p, left, state_x, theme);
        self.levels(p, left, content, theme);

        if !p.state.is_empty() {
            let rgb = if p.state_alert > 0 {
                alert(p.state_alert, theme, theme.accent)
            } else if left && p.armed {
                theme.accent
            } else {
                theme.quiet
            };
            let alpha = if p.state_alert > 0 && p.primary_blink_dim {
                content * 0.30
            } else if left {
                content * p.state_opacity
            } else {
                p.state_opacity
            };
            let y = 456.0 + TEXT_STATE / projection.row / 2.0;
            self.text(&p.state, left, (state_x, y), TEXT_STATE, Ink(rgb, alpha));
        }

        if details {
            self.rows(p, left, content, theme);
        }
    }
}

/// Warning colours of the selected theme.
fn alert(level: u8, theme: &HudTheme, normal: Rgb) -> Rgb {
    match level {
        2 => theme.crit,
        1 => theme.warn,
        _ => normal,
    }
}

/// Warning colours that kestrel-gnd keeps the same in every theme.
fn fixed_alert(level: u8, normal: Rgb) -> Rgb {
    match level {
        2 => RED,
        1 => AMBER,
        _ => normal,
    }
}

/// Alpha of a triangle at a point, zero outside of it.
fn interpolate(triangle: &[(Point, f32); 3], at: Point) -> f32 {
    let [(a, alpha_a), (b, alpha_b), (c, alpha_c)] = *triangle;
    let det = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
    if det.abs() < 0.0001 {
        return 0.0;
    }
    let u = ((b.1 - c.1) * (at.0 - c.0) + (c.0 - b.0) * (at.1 - c.1)) / det;
    let v = ((c.1 - a.1) * (at.0 - c.0) + (a.0 - c.0) * (at.1 - c.1)) / det;
    let w = 1.0 - u - v;
    if u < 0.0 || v < 0.0 || w < 0.0 {
        0.0
    } else {
        u * alpha_a + v * alpha_b + w * alpha_c
    }
}

pub fn draw(canvas: &mut Canvas, width: u32, height: u32, data: &HudData, theme: &HudTheme, scale: f32) {
    let mut painter = Painter {
        canvas,
        projection: Projection::new(width, height),
        scale,
    };
    for (panel, left) in data.panels.iter().zip([true, false]) {
        painter.panel(panel, left, data.details, theme);
    }
}
