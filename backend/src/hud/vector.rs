//! The Vector HUD. Port of kestrel-gnd `hud/lvgl/vector_hud.cpp`.

use super::{
    data::{metric as id, HudData, Metric},
    paint::Canvas,
    text, HudTheme, Rgb,
};

const BACKING: Rgb = [5.0 / 255.0, 15.0 / 255.0, 20.0 / 255.0];

struct Painter<'c, 'i, 'd> {
    canvas: &'c mut Canvas<'i>,
    data: &'d HudData,
    theme: &'d HudTheme,
    width: f32,
    height: f32,
    u: f32,
    scale: f32,
}

/// How a piece of text looks: size in design units, opacity, alignment and colour.
#[derive(Clone, Copy)]
struct Style {
    size: f32,
    alpha: f32,
    right: bool,
    accent: bool,
}

fn style(size: f32, alpha: f32) -> Style {
    Style {
        size,
        alpha,
        right: false,
        accent: false,
    }
}

impl Style {
    fn right(self, right: bool) -> Self {
        Self { right, ..self }
    }

    fn accent(self, accent: bool) -> Self {
        Self { accent, ..self }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]
impl Painter<'_, '_, '_> {
    /// A pale instrument palette that keeps the theme's hue for active readings.
    fn tint(&self, accent: bool) -> Rgb {
        let rgb = if accent { self.theme.data } else { self.theme.text };
        [0.72 + 0.28 * rgb[0], 0.82 + 0.18 * rgb[1], 0.79 + 0.21 * rgb[2]]
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), alpha: f32, width: f32) {
        let rgb = self.tint(true);
        let width = (width * self.u).round().max(1.0);
        self.canvas.line(from, to, width, rgb, alpha);
    }

    /// An arc from `start` to `end` degrees.
    fn arc(&mut self, (x, y): (f32, f32), radius: f32, (start, end): (f32, f32), alpha: f32, width: f32) {
        let steps = (((end - start).abs() / 3.0) as u32).max(2);
        let at = |i: u32| {
            let a = (start + (end - start) * i as f32 / steps as f32).to_radians();
            (x + radius * a.cos(), y + radius * a.sin())
        };
        for i in 0..steps {
            self.line(at(i), at(i + 1), alpha, width);
        }
    }

    fn backing(&mut self, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
        self.canvas.rect(x, y, w, h, BACKING, alpha);
    }

    fn flat_text(&mut self, value: &str, (x, baseline): (f32, f32), look: Style, rgb: Rgb, alpha: f32) {
        if value.is_empty() || alpha <= 0.0 {
            return;
        }
        let scale = look.size * self.u * self.scale / text::PIXELS;
        let strip = text::rasterize(value);
        let x = if look.right {
            x - text::advance(value) * scale
        } else {
            x
        }
        .round();
        let top = (baseline - text::BASELINE * scale).round();
        let (w, h) = (strip.width as f32 * scale, text::CELL_HEIGHT * scale);
        let quad = [(x, top), (x + w, top), (x + w, top + h), (x, top + h)];
        if let Some(mask) = text::warp(&strip, quad) {
            self.canvas.mask(&mask, rgb, alpha);
        }
    }

    fn text(&mut self, value: &str, (x, baseline): (f32, f32), look: Style) {
        let rgb = self.tint(look.accent);
        // A restrained shadow keeps the thin type legible over bright video
        let shadow = (x + self.u, baseline + self.u);
        self.flat_text(value, shadow, look, [0.0; 3], look.alpha * 0.45);
        self.flat_text(value, (x, baseline), look, rgb, look.alpha);
    }

    fn centered(&mut self, value: &str, (x, baseline): (f32, f32), look: Style) {
        let x = x - text::advance(value) * look.size * self.u / (2.0 * text::PIXELS);
        self.text(value, (x, baseline), look);
    }

    fn metric(&self, id: u16) -> Metric {
        self.data
            .metrics
            .iter()
            .find(|m| m.id == id)
            .cloned()
            .unwrap_or_else(|| Metric {
                value: "--".into(),
                ..Metric::default()
            })
    }

    fn row(&mut self, id: u16, x: f32, y: f32, w: f32) {
        let item = self.metric(id);
        self.text(&item.label, (x, y), style(13.0, 0.60));
        let value = if item.unit.is_empty() {
            item.value.clone()
        } else {
            format!("{} {}", item.value, item.unit)
        };
        let alpha = if item.valid { 0.92 } else { 0.38 };
        self.text(&value, (x + w, y), style(16.0, alpha).right(true).accent(item.valid));
    }

    fn gauge(&mut self, value: &Metric, left: bool) {
        let (u, cy, radius) = (self.u, self.height * 0.485, self.height * 0.135);
        let cx = self.width * if left { 0.355 } else { 0.645 };
        let (begin, end) = if left { (120.0, 240.0) } else { (60.0, -60.0) };
        let picked = self.data.panels[usize::from(!left)].picked;
        self.arc((cx, cy), radius, (begin, end), 0.09, 5.0);
        let (alpha, width) = if picked { (0.95, 2.0) } else { (0.70, 1.0) };
        self.arc((cx, cy), radius, (begin, end), alpha, width);
        let level_angle = begin + (end - begin) * value.level;
        if value.valid && value.metered {
            self.arc((cx, cy), radius, (begin, level_angle), 0.95, 2.0);
        }

        // Position at a distance from the centre of the gauge
        let polar = |r: f32, degrees: f32| {
            let a = degrees.to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        };
        for i in 0..=24 {
            let a = begin + (end - begin) * i as f32 / 24.0;
            let length = if i % 6 == 0 { 15.0 } else { 7.0 } * u;
            let outer = radius + if left { length } else { -length };
            let alpha = if i % 6 == 0 { 0.55 } else { 0.25 };
            self.line(polar(radius, a), polar(outer, a), alpha, 1.0);
        }
        for (i, label) in value.scale.iter().enumerate() {
            let steps = value.scale.len().saturating_sub(1).max(1);
            let a = begin + (end - begin) * i as f32 / steps as f32;
            let (x, y) = polar(radius + if left { 36.0 } else { 28.0 } * u, a);
            self.text(label, (x, y + 5.0 * u), style(13.0, 0.65).right(left));
        }
        if value.valid && value.metered {
            let (px, py) = polar(radius - 9.0 * u, level_angle);
            let s = if left { -1.0 } else { 1.0 };
            let needle = [
                (px + s * 7.0 * u, py),
                (px - s * 3.0 * u, py - 6.0 * u),
                (px - s * 3.0 * u, py + 6.0 * u),
            ];
            let rgb = self.tint(true);
            self.canvas.polygon(&needle, rgb, 1.0);
        }

        let tx = self.width * if left { 0.17 } else { 0.83 };
        let backing_x = tx - if left { 8.0 } else { 180.0 } * u;
        self.backing(backing_x, cy - 66.0 * u, 188.0 * u, 119.0 * u, 0.06);
        let label = if value.label.is_empty() {
            "TELEMETRY"
        } else {
            &value.label
        };
        let valid_alpha = if value.valid { 1.0 } else { 0.38 };
        self.text(label, (tx, cy - 35.0 * u), style(20.0, 0.90).right(!left));
        let big = style(52.0, valid_alpha).right(!left).accent(true);
        self.text(&value.value, (tx, cy + 15.0 * u), big);
        self.text(&value.unit, (tx, cy + 43.0 * u), style(16.0, 0.68).right(!left));
        if left {
            let current = self.metric(id::CURRENT);
            let line = format!("{}  {} {}", current.label, current.value, current.unit);
            let alpha = if current.valid { 0.75 } else { 0.38 };
            self.text(&line, (tx, cy + 83.0 * u), style(13.0, alpha));
        }
    }

    /// Lines given as fractions of the screen.
    fn lines(&mut self, segments: &[(f32, f32, f32, f32, f32)]) {
        let (w, h) = (self.width, self.height);
        for &(x1, y1, x2, y2, alpha) in segments {
            self.line((w * x1, h * y1), (w * x2, h * y2), alpha, 1.0);
        }
    }

    fn header(&mut self) {
        let (w, h) = (self.width, self.height);
        let data = self.data;

        // Top left: name and flight controller
        self.backing(w * 0.026, h * 0.035, w * 0.22, h * 0.15, 0.08);
        self.lines(&[
            (0.020, 0.045, 0.035, 0.024, 0.85),
            (0.035, 0.024, 0.15, 0.024, 0.85),
            (0.15, 0.024, 0.235, 0.060, 0.40),
            (0.020, 0.065, 0.020, 0.197, 0.28),
        ]);
        self.text("KESTREL", (w * 0.037, h * 0.068), style(27.0, 0.98));
        let source = if data.simulated {
            "SIMULATED TELEMETRY"
        } else {
            "VRX / TELEMETRY"
        };
        self.text(source, (w * 0.037, h * 0.097), style(13.0, 0.80).accent(true));
        self.row(id::FC_VARIANT, w * 0.037, h * 0.137, w * 0.182);
        self.row(id::FC_FIRMWARE, w * 0.037, h * 0.167, w * 0.182);
        if data.details {
            self.row(id::UI_CADENCE, w * 0.037, h * 0.197, w * 0.182);
        }

        // Top centre: link state
        let link = self.metric(id::RF_STATE);
        let (value, alpha) = if link.valid {
            (link.value.as_str(), 0.86)
        } else {
            (data.status.as_str(), 0.50)
        };
        self.centered(value, (w * 0.5, h * 0.070), style(17.0, alpha));
        self.lines(&[
            (0.32, 0.105, 0.46, 0.105, 0.40),
            (0.54, 0.105, 0.68, 0.105, 0.40),
            (0.295, 0.051, 0.310, 0.073, 0.37),
            (0.310, 0.073, 0.33, 0.073, 0.37),
            (0.705, 0.051, 0.690, 0.073, 0.37),
            (0.690, 0.073, 0.67, 0.073, 0.37),
        ]);
        self.centered("RX LINK", (w * 0.5, h * 0.128), style(11.0, 0.48));

        // Top right: control link
        self.lines(&[
            (0.765, 0.060, 0.85, 0.024, 0.40),
            (0.85, 0.024, 0.965, 0.024, 0.85),
            (0.965, 0.024, 0.980, 0.045, 0.85),
            (0.980, 0.065, 0.980, 0.197, 0.28),
        ]);
        self.backing(w * 0.77, h * 0.035, w * 0.204, h * 0.16, 0.08);
        let rc = self.metric(id::RC);
        self.text(&rc.label, (w * 0.795, h * 0.068), style(14.0, 0.88));
        let alpha = if rc.valid { 0.95 } else { 0.38 };
        let value = format!("{}{}", rc.value, rc.unit);
        self.text(
            &value,
            (w * 0.966, h * 0.106),
            style(24.0, alpha).right(true).accent(true),
        );
        for i in 0..8 {
            let x = w * 0.89 + i as f32 * 8.0 * self.u;
            let bottom = h * 0.066;
            let lit = rc.valid && i < (rc.level * 8.0 + 0.5) as i32;
            let top = bottom - (5 + i * 3) as f32 * self.u;
            self.line((x, bottom), (x, top), if lit { 0.92 } else { 0.17 }, 3.0);
        }
        self.row(id::VOLTAGE, w * 0.795, h * 0.145, w * 0.171);
        self.row(id::MCS, w * 0.795, h * 0.180, w * 0.171);
    }

    fn sides(&mut self) {
        let (w, h, u) = (self.width, self.height, self.u);
        for left in [true, false] {
            let x = w * if left { 0.019 } else { 0.981 };
            let inner = x + if left { 12.0 } else { -12.0 } * u;
            self.line((x, h * 0.32), (inner, h * 0.338), 0.62, 1.0);
            self.line((inner, h * 0.338), (inner, h * 0.58), 0.58, 1.0);
            self.line((inner, h * 0.58), (x, h * 0.60), 0.62, 1.0);
            let item = self.metric(if left { id::VOLTAGE } else { id::RC });
            self.gauge(&item, left);
        }
    }

    fn footer(&mut self) {
        let (w, h, u) = (self.width, self.height, self.u);
        let details = self.data.details;
        let y = h * 0.865;
        self.lines(&[
            (0.018, 0.913, 0.038, 0.967, 0.75),
            (0.038, 0.967, 0.238, 0.967, 0.75),
            (0.238, 0.967, 0.272, 0.93, 0.35),
            (0.982, 0.913, 0.962, 0.967, 0.75),
            (0.962, 0.967, 0.762, 0.967, 0.75),
            (0.762, 0.967, 0.728, 0.93, 0.35),
        ]);
        self.backing(w * 0.03, h * 0.798, w * 0.235, h * 0.151, 0.09);
        self.backing(w * 0.735, h * 0.798, w * 0.235, h * 0.151, 0.09);

        let title = style(15.0, 0.83).accent(true);
        self.text("RECEIVER", (w * 0.040, h * 0.822), title);
        self.row(id::RECEIVER_VOLTAGE, w * 0.040, y, w * 0.205);
        self.row(id::CPU_TEMPERATURE, w * 0.040, y + 29.0 * u, w * 0.205);
        if details {
            self.row(id::RF_TEMPERATURE, w * 0.040, y + 58.0 * u, w * 0.205);
        }
        self.text("RADIO", (w * 0.753, h * 0.822), title);
        self.row(id::MCS, w * 0.753, y, w * 0.207);
        self.row(id::FREQUENCY, w * 0.753, y + 29.0 * u, w * 0.207);
        if details {
            self.row(id::QUALITY, w * 0.753, y + 58.0 * u, w * 0.207);
        }

        let state = self.metric(id::FLIGHT_STATE);
        let feed = self.metric(id::MSP_FEED);
        let (bx, by) = (w * 0.405, h * 0.877);
        self.backing(bx, by - 25.0 * u, w * 0.19, 61.0 * u, 0.13);
        self.line((bx, by - 25.0 * u), (bx + w * 0.19, by - 25.0 * u), 0.45, 1.0);
        self.line((bx, by + 36.0 * u), (bx + w * 0.19, by + 36.0 * u), 0.45, 1.0);
        let (value, alpha) = if state.valid {
            (state.value.as_str(), 0.92)
        } else {
            ("FC STATE --", 0.40)
        };
        self.centered(value, (w * 0.5, by), style(19.0, alpha).accent(true));
        let msp = if feed.valid { "MSP ACTIVE" } else { "MSP --" };
        self.centered(msp, (w * 0.5, by + 24.0 * u), style(12.0, 0.58));

        let mode = self.metric(id::FLIGHT_MODE);
        let timer = self.metric(id::FLIGHT_TIMER);
        if details && (mode.valid || timer.valid) {
            let mut line = String::new();
            if mode.valid {
                line = format!("MODE {}", mode.value);
            }
            if timer.valid {
                line = format!("{line}  FLIGHT {} {}", timer.value, timer.unit);
            }
            self.centered(&line, (w * 0.5, h * 0.963), style(12.0, 0.60));
        }
    }

    /// Fixed optical sight in the middle.
    fn sight(&mut self) {
        let (w, h, u) = (self.width, self.height, self.u);
        let (cx, cy, r) = (w * 0.5, h * 0.485, 19.0 * u);
        for start in [15.0, 105.0, 195.0, 285.0] {
            self.arc((cx, cy), r, (start, start + 60.0), 0.48, 1.0);
        }
        for s in [-1.0, 1.0] {
            self.line((cx + s * 29.0 * u, cy), (cx + s * 23.0 * u, cy), 0.65, 2.0);
            self.line((cx, cy + s * 29.0 * u), (cx, cy + s * 23.0 * u), 0.65, 2.0);
        }
        self.line((w * 0.35, cy), (cx - 48.0 * u, cy), 0.34, 1.0);
        self.line((cx + 48.0 * u, cy), (w * 0.65, cy), 0.34, 1.0);
    }
}

#[allow(clippy::cast_precision_loss)]
pub fn draw(canvas: &mut Canvas, width: u32, height: u32, data: &HudData, theme: &HudTheme, scale: f32) {
    let (width, height) = (width as f32, height as f32);
    let mut painter = Painter {
        canvas,
        data,
        theme,
        width,
        height,
        u: (width / 1536.0).min(height / 1024.0),
        scale,
    };
    painter.header();
    painter.sides();
    painter.footer();
    painter.sight();
}
