//! Chakra Petch text and the three row icons, laid out like kestrel-gnd's glyph atlas
//! (`tools/ui_font_bake.py`): 40 px ink in a 64 px cell with the baseline at 48.

use std::sync::LazyLock;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

use super::paint::{coverage, line_quad, Mask, Point};

pub const PIXELS: f32 = 40.0;
pub const CELL_HEIGHT: f32 = 64.0;
pub const BASELINE: f32 = 48.0;
const ICON_ADVANCE: f32 = 80.0;

static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../../resources/fonts/ChakraPetch-SemiBold.ttf"))
        .expect("Built-in font is valid")
});

/// `PxScale` that makes the font's em square `PIXELS` tall.
fn scale() -> PxScale {
    let units_per_em = FONT.units_per_em().unwrap_or(1000.0);
    PxScale::from(PIXELS * FONT.height_unscaled() / units_per_em)
}

fn is_icon(c: char) -> bool {
    ('\u{e000}'..='\u{e002}').contains(&c)
}

/// Call `place` with the left edge of every character and return the total width.
fn layout(text: &str, mut place: impl FnMut(char, f32)) -> f32 {
    let font = FONT.as_scaled(scale());
    let mut x = 0.0;
    let mut previous = None;
    for c in text.chars() {
        if is_icon(c) {
            place(c, x);
            x += ICON_ADVANCE;
            previous = None;
            continue;
        }
        let id = font.glyph_id(c);
        if let Some(previous) = previous {
            x += font.kern(previous, id);
        }
        place(c, x);
        x += font.h_advance(id);
        previous = Some(id);
    }
    x
}

/// Width of the text in 40 px ink.
pub fn advance(text: &str) -> f32 {
    layout(text, |_, _| {})
}

/// Render the text into a strip `CELL_HEIGHT` tall.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]
pub fn rasterize(text: &str) -> Mask {
    let width = ((advance(text) + 6.0).ceil() as u32 + 15) & !15;
    let mut strip = Mask::new(0, 0, width.min(4096), CELL_HEIGHT as u32);

    layout(text, |c, x| {
        if is_icon(c) {
            draw_icon(&mut strip, c, x);
            return;
        }
        // The atlas leaves 2 px of padding before the ink
        let glyph = FONT
            .glyph_id(c)
            .with_scale_and_position(scale(), ab_glyph::point(x + 2.0, BASELINE));
        if let Some(outline) = FONT.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, value| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                add(&mut strip, px, py, (value.clamp(0.0, 1.0) * 255.0) as u8);
            });
        }
    });
    strip
}

#[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
fn add(strip: &mut Mask, x: i32, y: i32, value: u8) {
    if x >= 0 && y >= 0 && x < strip.width as i32 && y < strip.height as i32 {
        let pixel = &mut strip.pixels[(y as u32 * strip.width + x as u32) as usize];
        *pixel = (*pixel).max(value);
    }
}

#[allow(clippy::cast_possible_wrap)]
fn stamp(strip: &mut Mask, points: &[Point]) {
    let shape = coverage(points);
    for row in 0..shape.height {
        for column in 0..shape.width {
            let value = shape.pixels[(row * shape.width + column) as usize];
            add(strip, shape.x + column as i32, shape.y + row as i32, value);
        }
    }
}

/// The icons from kestrel-gnd: aircraft (E000), VR goggles (E001) and distance (E002).
#[allow(clippy::cast_precision_loss)]
fn draw_icon(strip: &mut Mask, code: char, left: f32) {
    let (unit, ox, oy, origin) = match code {
        '\u{e000}' => (56.0 / 27.8, 14.0, 6.0, (2.1, 2.1)),
        '\u{e002}' => (80.0 / 27.2, 2.0, 34.0 - 14.4 * (80.0 / 27.2) / 2.0, (2.4, 8.8)),
        _ => (80.0 / 29.6, 2.0, 34.0 - 13.6 * (80.0 / 29.6) / 2.0, (1.2, 9.2)),
    };
    let point = |p: Point| (left + ox + (p.0 - origin.0) * unit, oy + (p.1 - origin.1) * unit);
    let mut path = |points: &[Point], width: f32| {
        for pair in points.windows(2) {
            if let Some(quad) = line_quad(point(pair[0]), point(pair[1]), width * unit) {
                stamp(strip, &quad);
            }
        }
    };
    // Points along a circular arc, in degrees clockwise from the right
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| {
        (0..=8).map(move |i| {
            let a = (from + (to - from) * i as f32 / 8.0).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
    };

    match code {
        '\u{e000}' => {
            path(&[(10.5, 10.5), (21.5, 21.5)], 2.6);
            path(&[(21.5, 10.5), (10.5, 21.5)], 2.6);
            for (x, y) in [(7.5, 7.5), (24.5, 7.5), (7.5, 24.5), (24.5, 24.5)] {
                let ring: Vec<_> = (0..4_u8)
                    .flat_map(|q| arc(x, y, 3.0, 90.0 * f32::from(q), 90.0 * f32::from(q + 1)))
                    .collect();
                path(&ring, 2.4);
            }
        }
        '\u{e002}' => {
            path(&[(3.6, 10.0), (3.6, 22.0)], 2.4);
            path(&[(28.4, 10.0), (28.4, 22.0)], 2.4);
            path(&[(3.6, 16.0), (28.4, 16.0)], 2.2);
            path(&[(10.6, 11.6), (6.4, 16.0), (10.6, 20.4)], 2.2);
            path(&[(21.4, 11.6), (25.6, 16.0), (21.4, 20.4)], 2.2);
        }
        _ => {
            for x in [2.4, 17.4] {
                let (l, r, t, b, radius) = (x + 1.2, x + 11.0, 11.6, 20.4, 2.8);
                let mut outline: Vec<_> = arc(l + radius, t + radius, radius, 180.0, 270.0)
                    .chain(arc(r - radius, t + radius, radius, 270.0, 360.0))
                    .chain(arc(r - radius, b - radius, radius, 0.0, 90.0))
                    .chain(arc(l + radius, b - radius, radius, 90.0, 180.0))
                    .collect();
                outline.push(outline[0]);
                path(&outline, 2.4);
            }
            path(&[(14.6, 16.0), (17.4, 16.0)], 2.4);
        }
    }
}

/// Map a text strip onto the quad given as top left, top right, bottom right, bottom left,
/// with true perspective. Port of kestrel-gnd `render/software/projective.hpp`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]
pub fn warp(source: &Mask, quad: [Point; 4]) -> Option<Mask> {
    let q = quad.map(|p| (f64::from(p.0), f64::from(p.1)));
    let (dx1, dx2) = (q[1].0 - q[2].0, q[3].0 - q[2].0);
    let (dy1, dy2) = (q[1].1 - q[2].1, q[3].1 - q[2].1);
    let dx3 = q[0].0 - q[1].0 + q[2].0 - q[3].0;
    let dy3 = q[0].1 - q[1].1 + q[2].1 - q[3].1;
    let det = dx1 * dy2 - dx2 * dy1;
    if det.abs() < 1e-12 {
        return None;
    }
    let g = (dx3 * dy2 - dx2 * dy3) / det;
    let h = (dx1 * dy3 - dx3 * dy1) / det;
    let m = [
        q[1].0 - q[0].0 + g * q[1].0,
        q[3].0 - q[0].0 + h * q[3].0,
        q[0].0,
        q[1].1 - q[0].1 + g * q[1].1,
        q[3].1 - q[0].1 + h * q[3].1,
        q[0].1,
        g,
        h,
        1.0,
    ];
    let inverse = [
        m[4] * m[8] - m[5] * m[7],
        m[2] * m[7] - m[1] * m[8],
        m[1] * m[5] - m[2] * m[4],
        m[5] * m[6] - m[3] * m[8],
        m[0] * m[8] - m[2] * m[6],
        m[2] * m[3] - m[0] * m[5],
        m[3] * m[7] - m[4] * m[6],
        m[1] * m[6] - m[0] * m[7],
        m[0] * m[4] - m[1] * m[3],
    ];

    let min_x = quad.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor();
    let min_y = quad.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor();
    let max_x = quad.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil();
    let max_y = quad.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil();
    let width = (max_x - min_x).clamp(0.0, 4096.0) as u32;
    let height = (max_y - min_y).clamp(0.0, 1024.0) as u32;
    let mut out = Mask::new(min_x as i32, min_y as i32, width, height);

    let at = |x: i64, y: i64| -> f64 {
        if x < 0 || y < 0 || x >= i64::from(source.width) || y >= i64::from(source.height) {
            0.0
        } else {
            f64::from(source.pixels[(y * i64::from(source.width) + x) as usize])
        }
    };

    for row in 0..height {
        for column in 0..width {
            let px = f64::from(min_x) + f64::from(column) + 0.5;
            let py = f64::from(min_y) + f64::from(row) + 0.5;
            let w = inverse[6] * px + inverse[7] * py + inverse[8];
            if w.abs() < 1e-12 {
                continue;
            }
            let u = (inverse[0] * px + inverse[1] * py + inverse[2]) / w;
            let v = (inverse[3] * px + inverse[4] * py + inverse[5]) / w;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let sx = u * f64::from(source.width) - 0.5;
            let sy = v * f64::from(source.height) - 0.5;
            let (ix, iy) = (sx.floor() as i64, sy.floor() as i64);
            let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
            let value = (at(ix, iy) * (1.0 - fx) + at(ix + 1, iy) * fx) * (1.0 - fy)
                + (at(ix, iy + 1) * (1.0 - fx) + at(ix + 1, iy + 1) * fx) * fy;
            out.pixels[(row * width + column) as usize] = value.round() as u8;
        }
    }
    Some(out)
}
