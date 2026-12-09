//! The few antialiased shapes the HUD needs, blended with straight alpha so the same code
//! draws on video frames and on the transparent preview.

use image::{Rgba, RgbaImage};

use super::Rgb;

pub type Point = (f32, f32);

/// An alpha-only bitmap placed at `x`, `y`.
pub struct Mask {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Mask {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            pixels: vec![0; width as usize * height as usize],
        }
    }
}

pub struct Canvas<'a> {
    image: &'a mut RgbaImage,
    offset: (i32, i32),
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]
impl<'a> Canvas<'a> {
    pub fn new(image: &'a mut RgbaImage, offset: (i32, i32)) -> Self {
        Self { image, offset }
    }

    fn blend(&mut self, x: i32, y: i32, rgb: Rgb, alpha: f32) {
        let (x, y) = (x + self.offset.0, y + self.offset.1);
        if alpha <= 0.0 || x < 0 || y < 0 || x >= self.image.width() as i32 || y >= self.image.height() as i32 {
            return;
        }
        let pixel = self.image.get_pixel_mut(x as u32, y as u32);
        let alpha = alpha.min(1.0);
        let below = f32::from(pixel[3]) / 255.0 * (1.0 - alpha);
        let out = alpha + below;
        let mix = |top: f32, bottom: u8| ((top * 255.0 * alpha + f32::from(bottom) * below) / out).round() as u8;
        *pixel = Rgba([
            mix(rgb[0], pixel[0]),
            mix(rgb[1], pixel[1]),
            mix(rgb[2], pixel[2]),
            (out * 255.0).round() as u8,
        ]);
    }

    pub fn mask(&mut self, mask: &Mask, rgb: Rgb, alpha: f32) {
        for row in 0..mask.height {
            for column in 0..mask.width {
                let value = mask.pixels[(row * mask.width + column) as usize];
                if value > 0 {
                    let coverage = f32::from(value) / 255.0;
                    self.blend(mask.x + column as i32, mask.y + row as i32, rgb, alpha * coverage);
                }
            }
        }
    }

    pub fn polygon(&mut self, points: &[Point], rgb: Rgb, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let mask = coverage(points);
        self.mask(&mask, rgb, alpha);
    }

    pub fn line(&mut self, from: Point, to: Point, width: f32, rgb: Rgb, alpha: f32) {
        if let Some(quad) = line_quad(from, to, width) {
            self.polygon(&quad, rgb, alpha);
        }
    }

    /// A long thin line that fades from `alpha[0]` at `from` to `alpha[1]` at `to`. Much
    /// cheaper than [`Self::line`] for lines across the picture, it steps along the longer
    /// axis and covers the pixels either side of the line.
    pub fn streak(&mut self, from: Point, to: Point, width: f32, rgb: Rgb, alpha: [f32; 2]) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let major = dx.abs().max(dy.abs());
        let steps = major.ceil() as i32;
        if steps == 0 {
            return;
        }
        let horizontal = dx.abs() >= dy.abs();
        // Distance from the line is the distance along the shorter axis times this
        let squeeze = major / dx.hypot(dy);
        let half = width / 2.0;
        let reach = (half / squeeze + 1.0).ceil() as i32;
        for i in 0..=steps {
            let f = i as f32 / steps as f32;
            let (x, y) = (from.0 + dx * f, from.1 + dy * f);
            let (along, across) = if horizontal { (x, y) } else { (y, x) };
            let a = alpha[0] + (alpha[1] - alpha[0]) * f;
            for k in -reach..=reach {
                let pixel = across.floor() as i32 + k;
                let distance = ((pixel as f32 + 0.5) - across).abs() * squeeze;
                let coverage = (half + 0.5 - distance).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    let (px, py) = if horizontal {
                        (along.floor() as i32, pixel)
                    } else {
                        (pixel, along.floor() as i32)
                    };
                    self.blend(px, py, rgb, a * coverage);
                }
            }
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, rgb: Rgb, alpha: f32) {
        self.polygon(
            &[(x, y), (x + width, y), (x + width, y + height), (x, y + height)],
            rgb,
            alpha,
        );
    }
}

pub fn line_quad(from: Point, to: Point, width: f32) -> Option<[Point; 4]> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length < 1e-3 {
        return None;
    }
    let (nx, ny) = (-dy / length * width / 2.0, dx / length * width / 2.0);
    Some([
        (from.0 + nx, from.1 + ny),
        (to.0 + nx, to.1 + ny),
        (to.0 - nx, to.1 - ny),
        (from.0 - nx, from.1 - ny),
    ])
}

/// Coverage of a polygon, sampled 4x4 per pixel.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn coverage(points: &[Point]) -> Mask {
    const SAMPLES: u32 = 4;
    let min_x = points.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor();
    let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor();
    let max_x = points.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil();
    let max_y = points.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil();
    let width = (max_x - min_x).clamp(0.0, 4096.0) as u32;
    let height = (max_y - min_y).clamp(0.0, 4096.0) as u32;
    let mut mask = Mask::new(min_x as i32, min_y as i32, width, height);
    let mut counts = vec![0u32; width as usize];
    let mut crossings = Vec::with_capacity(points.len());

    for row in 0..height {
        counts.fill(0);
        for sample in 0..SAMPLES {
            let y = min_y + row as f32 + (sample as f32 + 0.5) / SAMPLES as f32;
            crossings.clear();
            for (i, a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                if (a.1 <= y) != (b.1 <= y) {
                    crossings.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) - min_x);
                }
            }
            crossings.sort_by(f32::total_cmp);
            for span in crossings.as_chunks::<2>().0 {
                // Sample columns are at (n + 0.5) / SAMPLES
                let first = (span[0] * SAMPLES as f32 - 0.5).ceil().max(0.0) as u32;
                let end = (span[1] * SAMPLES as f32 - 0.5).ceil().max(0.0) as u32;
                for n in first..end.min(width * SAMPLES) {
                    counts[(n / SAMPLES) as usize] += 1;
                }
            }
        }
        for (column, count) in counts.iter().enumerate() {
            mask.pixels[(row * width) as usize + column] = (count * 255 / (SAMPLES * SAMPLES)) as u8;
        }
    }
    mask
}
