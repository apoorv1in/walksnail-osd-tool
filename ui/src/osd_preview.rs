use backend::{
    font,
    hud::{hud_at, overlay_hud, overlay_warp, WarpFrame, WarpInput},
    osd::{self, OsdOptions},
    overlay::{overlay_osd, overlay_srt_data},
    srt::{self, SrtOptions},
};
use image::RgbaImage;

#[tracing::instrument(skip(osd_frame, srt_frame, font), level = "debug")]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
pub fn create_osd_preview(
    width: u32,
    height: u32,
    osd_frame: Option<&osd::Frame>,
    srt_frame: Option<&srt::SrtFrame>,
    font: Option<&font::FontFile>,
    srt_font: &ab_glyph::FontArc,
    osd_options: &OsdOptions,
    srt_options: &SrtOptions,
    pad_4_3_to_16_9: bool,
    srt_based_hud: bool,
) -> RgbaImage {
    let is_4_3 = (width as f32 / height as f32) < 1.5;
    let (final_width, final_height, x_offset) = if pad_4_3_to_16_9 && is_4_3 {
        (height * 16 / 9, height, (height * 16 / 9 - width) / 2)
    } else {
        (width, height, 0)
    };

    let mut image = RgbaImage::new(final_width, final_height);
    if pad_4_3_to_16_9 && is_4_3 {
        // Only fill the letterbox bars (left and right) with opaque black,
        // leaving the video area transparent so bg_fill shows through in preview
        let black = image::Rgba([0, 0, 0, 255]);
        for y in 0..final_height {
            for x in 0..x_offset {
                image.put_pixel(x, y, black);
            }
            for x in (x_offset + width)..final_width {
                image.put_pixel(x, y, black);
            }
        }
    }

    // If we're not padding, the image is just width x height transparent
    // In preview we probably want to see where the video would be
    // But Render is usually on top of video.
    // For preview, we just want to ensure OSD/SRT are positioned correctly.

    if osd_options.hud.warp {
        let level = osd_options.hud.warp_level(&WarpInput {
            speed: osd_frame.and_then(|f| f.speed),
            current: osd_frame.and_then(|f| f.throttle),
            video: None,
        });
        overlay_warp(&mut image, WarpFrame::steady(level), &osd_options.hud, x_offset);
    }

    if let (Some(osd_frame), Some(font)) = (osd_frame.filter(|_| osd_options.show_osd), font) {
        overlay_osd(&mut image, osd_frame, font, osd_options, (x_offset as i32, 0));
    }
    // fpvOS draws its HUD over the flight controller OSD
    let srt_data = srt_frame.and_then(|f| f.data.as_ref());
    let recorded_hud = osd_frame.and_then(|f| f.hud.as_ref());
    if let Some(hud) = hud_at(&osd_options.hud, recorded_hud, srt_data, srt_based_hud) {
        // The movement of the picture is only measured while rendering
        let motion = osd_options
            .hud
            .motion(osd_frame.map_or([0.0; 2], |f| f.hud_motion), [0.0; 2]);
        overlay_hud(&mut image, &hud, &osd_options.hud, motion, x_offset);
    }
    if let Some(srt_frame) = srt_frame {
        if let Some(srt_data) = &srt_frame.data {
            overlay_srt_data(&mut image, srt_data, srt_font, srt_options, (x_offset as i32, 0));
        }
    }

    image
}

#[tracing::instrument(level = "debug")]
#[allow(clippy::cast_possible_wrap, dead_code)]
pub fn calculate_horizontal_offset(width: u32, osd_frame: &osd::Frame, character_size: &font::CharacterSize) -> i32 {
    if osd_frame.glyphs.is_empty() {
        return 0;
    }
    let min_x_grid = osd_frame.glyphs.iter().map(|g| g.grid_position.x).min().unwrap() as i32;
    let max_x_grid = osd_frame.glyphs.iter().map(|g| g.grid_position.x).max().unwrap() as i32;
    let char_width = character_size.width() as i32;
    let pixel_range = (max_x_grid - min_x_grid + 1) * char_width;
    (width as i32 - pixel_range) / 2 - min_x_grid * char_width
}

#[tracing::instrument(level = "debug")]
#[allow(clippy::cast_possible_wrap, dead_code)]
pub fn calculate_vertical_offset(height: u32, osd_frame: &osd::Frame, character_size: &font::CharacterSize) -> i32 {
    if osd_frame.glyphs.is_empty() {
        return 0;
    }
    let min_y_grid = osd_frame.glyphs.iter().map(|g| g.grid_position.y).min().unwrap() as i32;
    let max_y_grid = osd_frame.glyphs.iter().map(|g| g.grid_position.y).max().unwrap() as i32;
    let char_height = character_size.height() as i32;
    let pixel_range = (max_y_grid - min_y_grid + 1) * char_height;
    (height as i32 - pixel_range) / 2 - min_y_grid * char_height
}
