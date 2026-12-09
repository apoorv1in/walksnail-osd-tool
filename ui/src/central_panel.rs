use std::time::Instant;

use backend::{
    hud::{HudStyle, MotionSource, WarpSource, THEMES},
    overlay::get_character_size,
    util::Coordinates,
};
use egui::{
    vec2, Button, CentralPanel, Checkbox, CollapsingHeader, Color32, CursorIcon, Grid, Image, Rect, RichText,
    ScrollArea, Sense, Slider, Stroke, Ui, Vec2,
};

use crate::{
    util::{separator_with_space, tooltip_text},
    WalksnailOsdTool,
};

impl WalksnailOsdTool {
    pub fn render_central_panel(&mut self, root_ui: &mut Ui) {
        let ctx = root_ui.ctx().clone();
        let ctx = &ctx;
        CentralPanel::default().show_inside(root_ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.style_mut().spacing.slider_width = self.ui_dimensions.osd_position_sliders_length;

                self.osd_options(ui, ctx);

                separator_with_space(ui, 10.0);

                // The HUD comes from fpvOS recordings or is built from SRT readings
                if self.srt_file.is_some()
                    || self
                        .osd_file
                        .as_ref()
                        .is_some_and(|f| f.frames.iter().any(|f| f.hud.is_some()))
                {
                    self.hud_options(ui, ctx);

                    separator_with_space(ui, 10.0);
                }

                self.srt_options(ui, ctx);

                separator_with_space(ui, 10.0);

                self.osd_preview(ui, ctx);

                separator_with_space(ui, 10.0);

                self.rendering_options(ui, ctx);
            });
        });
    }

    #[allow(clippy::too_many_lines)]
    fn osd_options(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut changed = false;

        CollapsingHeader::new(RichText::new("OSD Options").heading())
            .default_open(true)
            .show_unindented(ui, |ui| {
                if self.artlynk_extraction_promise.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Scanning for OSD data...").color(Color32::DEBUG_COLOR));
                    });
                    ui.add_space(5.0);
                }
                Grid::new("osd_options")
                    .min_col_width(self.ui_dimensions.options_column1_width)
                    .show(ui, |ui| {
                        ui.label("Show OSD")
                            .on_hover_text(tooltip_text("Draw the flight controller OSD. Switch off to show only the HUD or SRT data."));
                        changed |= ui.add(Checkbox::without_text(&mut self.osd_options.show_osd)).changed();
                        ui.end_row();

                        ui.label("Horizontal position")
                            .on_hover_text(tooltip_text("Horizontal position of the flight controller OSD (pixels from the left edge of the video)."));
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Slider::new(&mut self.osd_options.position.x, -500..=700).text("Pixels"))
                                .changed();

                            if ui.button("Center").clicked() {
                                self.auto_center_horizontal();
                                changed |= true;
                            }

                            if ui.button("Reset").clicked() {
                                self.osd_options.position.x = 0;
                                changed |= true;
                            }
                        });
                        ui.end_row();

                        //

                        ui.label("Vertical position")
                            .on_hover_text(tooltip_text("Vertical position of the flight controller OSD (pixels from the top of the video).").small());
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Slider::new(&mut self.osd_options.position.y, -200..=700).text("Pixels"))
                                .changed();

                            if ui.button("Center").clicked() {
                                if let (Some(video_info), Some(osd_file), Some(_)) =
                                    (&self.video_info, &self.osd_file, &self.font_file)
                                {
                                    #[allow(clippy::cast_precision_loss)]
                                    let is_4_3 = (video_info.width as f32 / video_info.height as f32) < 1.5;
                                    let effective_width = if self.render_settings.pad_4_3_to_16_9 && is_4_3 {
                                        video_info.height * 16 / 9
                                    } else {
                                        video_info.width
                                    };
                                    let base_char_size = get_character_size(effective_width, video_info.height);
                                    let scale_factor = self.osd_options.scale / 100.0;
                                    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                                    let scaled_char_height = (base_char_size.height() as f32 * scale_factor).round() as i32;

                                    let frame = osd_file
                                        .frames
                                        .get(self.osd_preview.preview_frame as usize - 1)
                                        .unwrap();
                                    if !frame.glyphs.is_empty() {
                                        #[allow(clippy::cast_possible_wrap)]
                                        let min_y = frame.glyphs.iter().map(|g| g.grid_position.y).min().unwrap() as i32;
                                        #[allow(clippy::cast_possible_wrap)]
                                        let max_y = frame.glyphs.iter().map(|g| g.grid_position.y).max().unwrap() as i32;
                                        let pixel_range = (max_y - min_y + 1) * scaled_char_height;
                                        #[allow(clippy::cast_possible_wrap)]
                                        let y_pos = (video_info.height as i32 - pixel_range) / 2 - min_y * scaled_char_height;
                                        self.osd_options.position.y = y_pos;
                                        changed |= true;
                                    }
                                }
                            }

                            if ui.button("Reset").clicked() {
                                self.osd_options.position.y = 0;
                                changed |= true;
                            }
                        });
                        ui.end_row();

                        ui.label("Mask")
                            .on_hover_text(tooltip_text("Click edit to select OSD elements on the preview that should not be rendered on the video. This can be useful to hide GPS coordinates, etc."));
                        ui.horizontal(|ui| {
                            let can_edit_mask = self.osd_loaded() && self.font_loaded();
                            let txt = if !self.osd_preview.mask_edit_mode_enabled || !can_edit_mask {"Edit"} else {"Save"};
                            if ui.add_enabled(can_edit_mask, Button::new(txt))
                                .on_disabled_hover_text(tooltip_text("First load the OSD and Font files")).clicked() {
                                self.osd_preview.mask_edit_mode_enabled = !self.osd_preview.mask_edit_mode_enabled;
                            }
                            if ui.button("Reset").clicked() {
                                self.osd_options.reset_mask();
                                self.config_changed = Instant::now().into();
                                self.update_osd_preview(ctx);
                            }
                            let masked_positions = self.osd_options.masked_grid_positions.len();
                            ui.label(format!("{masked_positions} positions masked"));
                        });
                        ui.end_row();

                        ui.label("OSD size")
                            .on_hover_text(tooltip_text("Scale of the OSD characters as a percentage. 100% is the default size for the video resolution."));
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Slider::new(&mut self.osd_options.scale, 50.0..=200.0).fixed_decimals(0).text("%"))
                                .changed();
                            if ui.button("Reset").clicked() {
                                self.osd_options.scale = 100.0;
                                changed |= true;
                            }
                        });
                        ui.end_row();

                        ui.label("Adjust playback speed")
                            .on_hover_text(tooltip_text("Attempt to correct for wrong OSD timestamps in <=32.37.10 firmwares that causes video and OSD to get out of sync."));
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Checkbox::without_text(&mut self.osd_options.adjust_playback_speed))
                                .changed();
                        });
                    });
            });

        if changed {
            self.update_osd_preview(ctx);
            self.config_changed = Some(Instant::now());
        }
    }

    fn hud_options(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut changed = false;
        let has_motion = self
            .osd_file
            .as_ref()
            .is_some_and(|f| f.frames.iter().any(|f| f.hud_motion != [0.0; 2]));
        let has_throttle = self
            .osd_file
            .as_ref()
            .is_some_and(|f| f.frames.iter().any(|f| f.throttle.is_some()));
        let has_speed = self
            .osd_file
            .as_ref()
            .is_some_and(|f| f.frames.iter().any(|f| f.speed.is_some()));
        let hud = &mut self.osd_options.hud;

        CollapsingHeader::new(RichText::new("fpvOS HUD Options").heading())
            .default_open(true)
            .show_unindented(ui, |ui| {
                Grid::new("hud_options")
                    .min_col_width(self.ui_dimensions.options_column1_width)
                    .show(ui, |ui| {
                        ui.label("HUD style")
                            .on_hover_text(tooltip_text("The fpvOS HUD. fpvOS recordings use what the goggles recorded, other videos get one built from the SRT readings."));
                        ui.horizontal(|ui| {
                            for style in HudStyle::ALL {
                                changed |= ui.selectable_value(&mut hud.style, style, style.to_string()).changed();
                            }
                        });
                        ui.end_row();

                        ui.label("Colour theme")
                            .on_hover_text(tooltip_text("Colours of the HUD, the same as in fpvOS."));
                        ui.horizontal(|ui| {
                            for (index, theme) in THEMES.iter().enumerate() {
                                changed |= ui.selectable_value(&mut hud.theme, index, theme.name).changed();
                            }
                        });
                        ui.end_row();

                        ui.label("Canopy voltage")
                            .on_hover_text(tooltip_text("Large voltage reading of the Canopy HUD. With SRT readings the cell count is guessed from the pack voltage."));
                        ui.horizontal(|ui| {
                            changed |= ui.selectable_value(&mut hud.per_cell, true, "Per cell").changed();
                            changed |= ui.selectable_value(&mut hud.per_cell, false, "Pack").changed();
                        });
                        ui.end_row();

                        ui.label("Dynamic HUD").on_hover_text(tooltip_text(
                            "Move the HUD with the camera. Recorded uses the movement the goggles saved, From video estimates it from the picture while rendering (the preview does not show it).",
                        ));
                        ui.horizontal(|ui| {
                            for source in MotionSource::ALL {
                                changed |= ui
                                    .selectable_value(&mut hud.motion_source, source, source.to_string())
                                    .changed();
                            }
                            if hud.motion_source == MotionSource::Recorded && !has_motion {
                                ui.label("No motion was recorded, try From video.");
                            }
                        });
                        ui.end_row();

                        ui.label("Movement").on_hover_text(tooltip_text(
                            "How far the HUD moves. 100% is fpvOS on Medium, 50% is Small and 300% is Extreme.",
                        ));
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(hud.motion_source != MotionSource::Off, |ui| {
                                changed |= ui
                                    .add(Slider::new(&mut hud.motion_percent, 0..=300).text("%"))
                                    .changed();
                                if ui.button("Reset").clicked() {
                                    hud.motion_percent = 100;
                                    changed = true;
                                }
                            });
                        });
                        ui.end_row();

                        ui.label("Warp lines").on_hover_text(tooltip_text(
                            "Streaks flying out from the middle of the picture. They speed up, lengthen and turn warmer with forward flight and turning, and are barely visible when cruising. Flight (video) measures both from the picture while rendering and shows the lines only when forward flight or turning picks up compared with the last few seconds, scaled to the strongest pick-up so far. The preview shows the manual level. Works with or without the HUD.",
                        ));
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut hud.warp, "Show").changed();
                            ui.add_enabled_ui(hud.warp, |ui| {
                                for source in WarpSource::ALL {
                                    changed |= ui
                                        .selectable_value(&mut hud.warp_source, source, source.to_string())
                                        .changed();
                                }
                            });
                            if hud.warp {
                                match hud.warp_source {
                                    WarpSource::Video => {
                                        ui.label("Shows on pick-ups, measured while rendering.");
                                    }
                                    WarpSource::Speed if !has_speed && has_throttle => {
                                        ui.label("No speed was recorded, using the current draw.");
                                    }
                                    WarpSource::Speed if !has_speed => {
                                        ui.label("No speed was recorded, using the manual level.");
                                    }
                                    WarpSource::Current if !has_throttle => {
                                        ui.label("No current was recorded, using the manual level.");
                                    }
                                    _ => {}
                                }
                            }
                        });
                        ui.end_row();

                        ui.label("Warp starts at").on_hover_text(tooltip_text(
                            "Below this share of the top of the range (the fastest the recording goes, or a hard dash for Flight (video)) the lines hardly show.",
                        ));
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(hud.warp, |ui| {
                                changed |= ui
                                    .add(Slider::new(&mut hud.warp_min_percent, 0..=95).text("%"))
                                    .changed();
                                if ui.button("Reset").clicked() {
                                    hud.warp_min_percent = 30;
                                    changed = true;
                                }
                            });
                        });
                        ui.end_row();

                        ui.label("Warp coupling").on_hover_text(tooltip_text(
                            "How strongly the lines react above the start. 100% reaches full strength at the top speed, more gets there sooner, less never gets there.",
                        ));
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(hud.warp, |ui| {
                                changed |= ui
                                    .add(Slider::new(&mut hud.warp_coupling_percent, 0..=300).text("%"))
                                    .changed();
                                if ui.button("Reset").clicked() {
                                    hud.warp_coupling_percent = 100;
                                    changed = true;
                                }
                            });
                        });
                        ui.end_row();

                        ui.label("Warp turning").on_hover_text(tooltip_text(
                            "How much turning counts next to forward flight for Flight (video). 0% makes the lines follow forward flight only.",
                        ));
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(hud.warp && hud.warp_source == WarpSource::Video, |ui| {
                                changed |= ui
                                    .add(Slider::new(&mut hud.warp_turn_percent, 0..=200).text("%"))
                                    .changed();
                                if ui.button("Reset").clicked() {
                                    hud.warp_turn_percent = 60;
                                    changed = true;
                                }
                            });
                        });
                        ui.end_row();

                        ui.label("Warp level").on_hover_text(tooltip_text(
                            "Level of the lines when they do not follow a recording, or when Manual is selected.",
                        ));
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(hud.warp, |ui| {
                                changed |= ui
                                    .add(Slider::new(&mut hud.warp_manual_percent, 0..=100).text("%"))
                                    .changed();
                            });
                        });
                        ui.end_row();

                        ui.label("Warp strength")
                            .on_hover_text(tooltip_text("How bright the lines are."));
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(hud.warp, |ui| {
                                changed |= ui
                                    .add(Slider::new(&mut hud.warp_strength, 0..=200).text("%"))
                                    .changed();
                                if ui.button("Reset").clicked() {
                                    hud.warp_strength = 100;
                                    changed = true;
                                }
                            });
                        });
                        ui.end_row();
                    });
            });

        if changed {
            self.update_osd_preview(ctx);
            self.config_changed = Some(Instant::now());
        }
    }

    #[allow(clippy::too_many_lines, clippy::similar_names)]
    fn srt_options(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut changed = false;

        CollapsingHeader::new(RichText::new("SRT Options").heading())
            .default_open(true)
            .show_unindented(ui, |ui| {
                Grid::new("srt_options")
                    .min_col_width(self.ui_dimensions.options_column1_width)
                    .show(ui, |ui| {
                        ui.label("Horizontal position").on_hover_text(tooltip_text(
                            "Horizontal position of the SRT data (% of the total video width from the left edge).",
                        ));
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Slider::new(&mut self.srt_options.position.x, 0.0..=100.0).fixed_decimals(1))
                                .changed();

                            if ui.button("Reset").clicked() {
                                self.srt_options.position.x = 1.5;
                                changed |= true;
                            }
                        });
                        ui.end_row();

                        ui.label("Vertical position").on_hover_text(tooltip_text(
                            "Vertical position of the SR data (% of video height from the top edge).",
                        ));
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Slider::new(&mut self.srt_options.position.y, 0.0..=100.0).fixed_decimals(1))
                                .changed();

                            if ui.button("Reset").clicked() {
                                self.srt_options.position.y = 95.0;
                                changed |= true;
                            }
                        });
                        ui.end_row();

                        ui.label("Size")
                            .on_hover_text(tooltip_text("Font size of the SRT data."));
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(Slider::new(&mut self.srt_options.scale, 10.0..=60.0).fixed_decimals(1))
                                .changed();

                            if ui.button("Reset").clicked() {
                                self.srt_options.scale = 34.0;
                                changed |= true;
                            }
                        });
                        ui.end_row();

                        ui.vertical(|ui| {
                            ui.label("SRT data").on_hover_text(tooltip_text(
                                "Select data from the SRT file to be rendered on the video.",
                            ));
                            if let Some(srt_file) = &self.srt_file {
                                ui.label(srt_file.srt_type.to_string());
                            }
                        });
                        let options = &mut self.srt_options;
                        let srt_file = self.srt_file.as_ref();
                        let has_time = srt_file.is_none_or(|s| s.has_flight_time);
                        let has_sbat = srt_file.is_none_or(|s| s.has_sky_bat);
                        let has_gbat = srt_file.is_none_or(|s| s.has_ground_bat);
                        let has_mcs = srt_file.is_some_and(|s| s.has_mcs);
                        let has_signal = srt_file.is_none_or(|s| s.has_signal && !s.has_mcs);
                        let has_latency = srt_file.is_none_or(|s| s.has_latency);
                        let has_bitrate = srt_file.is_none_or(|s| s.has_bitrate);
                        let has_distance = srt_file.is_none_or(|s| s.has_distance);
                        let has_channel = srt_file.is_none_or(|s| s.has_channel);
                        let has_hz = srt_file.is_some_and(|s| s.has_hz);
                        let has_sp = srt_file.is_some_and(|s| s.has_sp);
                        let has_gp = srt_file.is_some_and(|s| s.has_gp);
                        let has_air_temp = srt_file.is_some_and(|s| s.has_air_temp && !s.has_mcs);
                        let has_gnd_temp = srt_file.is_some_and(|s| s.has_gnd_temp && !s.has_mcs);
                        let has_ssnr = srt_file.is_some_and(|s| s.has_ssnr);
                        let has_gsnr = srt_file.is_some_and(|s| s.has_gsnr);
                        let has_stemp = srt_file.is_some_and(|s| s.has_stemp);
                        let has_gtemp = srt_file.is_some_and(|s| s.has_gtemp);
                        let has_gerr = srt_file.is_some_and(|s| s.has_gerr);
                        let has_serr = srt_file.is_some_and(|s| s.has_serr);
                        let has_sty_mode = srt_file.is_some_and(|s| s.has_sty_mode);

                        ui.horizontal_wrapped(|ui| {
                            if has_time {
                                changed |= ui.checkbox(&mut options.show_time, "FlightTime").changed();
                            }
                            if has_sbat {
                                changed |= ui.checkbox(&mut options.show_sbat, "SBat").changed();
                            }
                            if has_gbat {
                                changed |= ui.checkbox(&mut options.show_gbat, "GBat").changed();
                            }
                            if has_signal {
                                changed |= ui.checkbox(&mut options.show_signal, "Signal").changed();
                            }
                            if has_mcs {
                                changed |= ui.checkbox(&mut options.show_mcs, "MCS").changed();
                            }
                            if has_latency {
                                changed |= ui.checkbox(&mut options.show_latency, "Latency").changed();
                            }
                            if has_bitrate {
                                changed |= ui.checkbox(&mut options.show_bitrate, "Bitrate").changed();
                            }
                            if has_distance {
                                changed |= ui.checkbox(&mut options.show_distance, "Distance").changed();
                            }
                            if has_channel {
                                changed |= ui.checkbox(&mut options.show_channel, "CH").changed();
                            }
                            if has_hz {
                                changed |= ui.checkbox(&mut options.show_hz, "Hz").changed();
                            }
                            if has_sp {
                                changed |= ui.checkbox(&mut options.show_sp, "Sp").changed();
                            }
                            if has_gp {
                                changed |= ui.checkbox(&mut options.show_gp, "Gp").changed();
                            }
                            if has_air_temp {
                                changed |= ui.checkbox(&mut options.show_air_temp, "AirTemp").changed();
                            }
                            if has_gnd_temp {
                                changed |= ui.checkbox(&mut options.show_gnd_temp, "GndTemp").changed();
                            }
                            if has_ssnr {
                                changed |= ui.checkbox(&mut options.show_ssnr, "SSNR").changed();
                            }
                            if has_gsnr {
                                changed |= ui.checkbox(&mut options.show_gsnr, "GSNR").changed();
                            }
                            if has_stemp {
                                changed |= ui.checkbox(&mut options.show_stemp, "Stemp").changed();
                            }
                            if has_gtemp {
                                changed |= ui.checkbox(&mut options.show_gtemp, "Gtemp").changed();
                            }
                            if has_serr {
                                changed |= ui.checkbox(&mut options.show_serr, "Serr").changed();
                            }
                            if has_gerr {
                                changed |= ui.checkbox(&mut options.show_gerr, "Gerr").changed();
                            }
                            if has_sty_mode {
                                changed |= ui.checkbox(&mut options.show_sty_mode, "STYMode").changed();
                            }
                        });
                        ui.end_row();
                    });
            });

        if changed {
            if let Some(srt_file) = &self.srt_file {
                self.srt_profiles.insert(srt_file.srt_type, self.srt_options.clone());
            }
            self.update_osd_preview(ctx);
            self.config_changed = Some(Instant::now());
        }
    }

    fn osd_preview(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        CollapsingHeader::new(RichText::new("Preview").heading())
            .default_open(true)
            .show_unindented(ui, |ui| {
                if let (Some(handle), Some(video_info)) = (&self.osd_preview.texture_handle, &self.video_info) {
                    let padding = 20.0;
                    #[allow(clippy::cast_precision_loss)]
                    let aspect_ratio = video_info.width as f32 / video_info.height as f32;
                    // Keep the preview from taking over the panel: at most 40% of the window
                    // height, and never more than 420 points
                    let max_height = (ctx.content_rect().height() * 0.4).clamp(160.0, 420.0);
                    let preview_width = (ui.available_width() - padding).min(max_height * aspect_ratio);
                    let preview_height = preview_width / aspect_ratio;
                    let texture_handle = handle.clone();

                    ui.vertical_centered(|ui| {
                        let image =
                            Image::new(&texture_handle).fit_to_exact_size(Vec2::new(preview_width, preview_height));
                        let rect = ui.add(image.bg_fill(Color32::LIGHT_GRAY)).rect;

                        if self.osd_preview.mask_edit_mode_enabled {
                            self.draw_grid(ui, ctx, rect);
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Preview frame").on_hover_text(tooltip_text(
                            "The selected frame is also used for centering the OSD under OSD Options.",
                        ));
                        let preview_frame_slider = ui.add(
                            Slider::new(
                                &mut self.osd_preview.preview_frame,
                                1..=self.osd_file.as_ref().map_or_else(
                                    || self.srt_file.as_ref().map_or(1, |f| f.frames.len() as u32),
                                    |f| f.frame_count,
                                ),
                            )
                            .smart_aim(false),
                        );
                        if preview_frame_slider.changed() {
                            self.update_osd_preview(ctx);
                        }
                    });
                }
            });
    }

    #[allow(clippy::suboptimal_flops)]
    fn draw_grid(&mut self, ui: &mut Ui, ctx: &egui::Context, image_rect: Rect) {
        #[allow(clippy::cast_precision_loss)]
        let video_width = self.video_info.as_ref().unwrap().width as f32;
        #[allow(clippy::cast_precision_loss)]
        let video_height = self.video_info.as_ref().unwrap().height as f32;

        let top_left = image_rect.left_top();
        let preview_width = image_rect.width();
        let preview_height = image_rect.height();

        let grid_width = preview_width * 0.99375;
        let grid_height = preview_height;
        let cell_width = grid_width / 53.0;
        let cell_height = grid_height / 20.0;

        let painter = ui.painter_at(image_rect);

        #[allow(clippy::cast_precision_loss)]
        let horizontal_offset = self.osd_options.position.x as f32 / video_width * preview_width;
        #[allow(clippy::cast_precision_loss)]
        let vertical_offset = self.osd_options.position.y as f32 / video_height * preview_height;

        let response = ui
            .allocate_rect(image_rect, Sense::click())
            .on_hover_cursor(CursorIcon::Crosshair);

        for i in 0..53 {
            for j in 0..20 {
                #[allow(clippy::cast_precision_loss)]
                let rect = Rect::from_min_size(
                    top_left
                        + vec2(i as f32 * cell_width, j as f32 * cell_height)
                        + vec2(horizontal_offset, vertical_offset),
                    vec2(cell_width, cell_height),
                );

                let grid_position = Coordinates::new(i, j);
                let masked = self.osd_options.get_mask(&grid_position);
                if masked {
                    painter.rect_filled(rect, 0.0, Color32::RED.gamma_multiply(0.5));
                }

                if let Some(hover_pos) = ctx.pointer_hover_pos() {
                    if rect.contains(hover_pos) {
                        painter.rect_filled(rect, 0.0, Color32::RED.gamma_multiply(0.2));
                    }
                }

                if response.clicked() {
                    if let Some(click_pos) = ctx.pointer_interact_pos() {
                        if rect.contains(click_pos) {
                            self.osd_options.toggle_mask(grid_position);
                            self.update_osd_preview(ctx);
                            self.config_changed = Instant::now().into();
                        }
                    }
                }
            }
        }

        let line_stroke = Stroke::new(1.0_f32, Color32::GRAY.gamma_multiply(0.5));

        for i in 0..=53 {
            #[allow(clippy::cast_precision_loss)]
            let x = top_left.x + i as f32 * cell_width + horizontal_offset;
            let y_min = image_rect.y_range().min + vertical_offset;
            let y_max = image_rect.y_range().max + vertical_offset;
            painter.vline(x, y_min..=y_max, line_stroke);
        }
        for i in 0..=20 {
            let x_min = image_rect.x_range().min + horizontal_offset;
            let x_max = image_rect.x_range().max + horizontal_offset;
            #[allow(clippy::cast_precision_loss)]
            let y = top_left.y + i as f32 * cell_height + vertical_offset;
            painter.hline(x_min..=x_max, y, line_stroke);
        }
    }

    fn rendering_options(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut changed = false;
        let mut pad_toggled = false;
        CollapsingHeader::new(RichText::new("Rendering Options").heading())
            .default_open(true)
            .show_unindented(ui, |ui| {
                let selectable_encoders = self
                    .encoders
                    .iter()
                    .filter(|e| self.render_settings.show_undetected_encoders || e.detected)
                    .collect::<Vec<_>>();

                Grid::new("render_options")
                    .min_col_width(self.ui_dimensions.options_column1_width)
                    .show(ui, |ui| {
                        ui.label("Encoder")
                            .on_hover_text(tooltip_text("Encoder used for rendering. In some cases not all available encoders are detected. Check the box to also show these."));
                        ui.horizontal(|ui| {
                            let selection = egui::ComboBox::from_id_salt("encoder").width(350.0).show_index(
                                ui,
                                &mut self.render_settings.selected_encoder_idx,
                                selectable_encoders.len(),
                                |i| {
                                    selectable_encoders
                                        .get(i)
                                        .map_or_else(|| "None".to_string(), std::string::ToString::to_string)
                                },
                            );
                            if selection.changed() {
                                if let Some(encoder) = selectable_encoders.get(self.render_settings.selected_encoder_idx) {
                                    self.render_settings.encoder = (*encoder).clone();
                                    changed |= true;
                                }
                            }

                            if ui
                                .add(Checkbox::without_text(&mut self.render_settings.show_undetected_encoders))
                                .changed() {
                                    self.render_settings.selected_encoder_idx = 0;
                                    if let Some(encoder) = selectable_encoders.first() {
                                        self.render_settings.encoder = (*encoder).clone();
                                    }
                                    changed |= true;
                            }
                        });
                        ui.end_row();

                        ui.label("Encoding bitrate").on_hover_text(tooltip_text("Target bitrate of the rendered video."));
                        changed |= ui.add(Slider::new(&mut self.render_settings.bitrate_mbps, 0..=160).text("Mbps")).changed();
                        ui.end_row();

                        ui.label("Upscale").on_hover_text(tooltip_text("Upscale the output video to get better quality after uploading to YouTube."));
                        let upscale_targets = [
                            backend::ffmpeg::UpscaleTarget::None,
                            backend::ffmpeg::UpscaleTarget::P1440,
                            backend::ffmpeg::UpscaleTarget::P2160,
                        ];
                        let mut selected_upscale_idx = match self.render_settings.upscale {
                            backend::ffmpeg::UpscaleTarget::None => 0,
                            backend::ffmpeg::UpscaleTarget::P1440 => 1,
                            backend::ffmpeg::UpscaleTarget::P2160 => 2,
                        };
                        let upscale_selection = egui::ComboBox::from_id_salt("upscale")
                            .width(100.0)
                            .show_index(
                                ui,
                                &mut selected_upscale_idx,
                                upscale_targets.len(),
                                |i| upscale_targets[i].to_string(),
                            );
                        if upscale_selection.changed() {
                            self.render_settings.upscale = upscale_targets[selected_upscale_idx];
                            changed |= true;
                        }
                        ui.end_row();

                        #[allow(clippy::cast_precision_loss)]
                        let is_4_3 = self.video_info.as_ref().is_some_and(|v| (v.width as f32 / v.height as f32) < 1.5);
                        if is_4_3 {
                            ui.label("Pad 4:3 to 16:9").on_hover_text(tooltip_text("Add black bars on the sides to transform 4:3 video into 16:9."));
                            let pad_changed = ui.add(Checkbox::without_text(&mut self.render_settings.pad_4_3_to_16_9)).changed();
                            if pad_changed {
                                pad_toggled = true;
                                changed |= true;
                            }
                            ui.end_row();
                        }

                        ui.label("Chroma key").on_hover_text(tooltip_text("Render the video with a chroma key instead of the input video so the OSD can be overlay in video editing software."));
                        ui.horizontal(|ui| {
                            changed |= ui.add(Checkbox::without_text(&mut self.render_settings.use_chroma_key)).changed();
                            changed |= ui.color_edit_button_rgb(&mut self.render_settings.chroma_key).changed();
                        });
                        ui.end_row();

                        ui.label("Audio").on_hover_text(tooltip_text("Include the audio track from the original video in the output video."));
                        if ui
                            .add(Checkbox::without_text(&mut self.render_settings.include_audio))
                            .changed()
                        {
                            if !self.render_settings.include_audio {
                                self.audio_preview.stop();
                            }
                            changed |= true;
                        }
                        ui.end_row();

                        if self.render_settings.include_audio {
                            ui.label("Audio cleanup").on_hover_text(tooltip_text(
                                "Repair 16-bit wraparound crackles, remove low-frequency wind rumble, attenuate loudness, and limit clipping peaks.",
                            ));
                            ui.horizontal(|ui| {
                                if ui
                                    .add(Checkbox::without_text(&mut self.render_settings.audio_cleanup))
                                    .changed()
                                {
                                    changed |= true;
                                    self.audio_preview.restart_if_playing(&self.render_settings);
                                }
                                if self.render_settings.audio_cleanup {
                                    ui.label("Fix crackles, wind & clipping");
                                } else {
                                    ui.label("Stream copy (original audio)");
                                }
                            });
                            ui.end_row();

                            if self.render_settings.audio_cleanup {
                                ui.label("Filter strength").on_hover_text(tooltip_text(
                                    "Controls wind high-pass cutoff and high-frequency harshness smoothing.",
                                ));
                                ui.horizontal(|ui| {
                                    let filter_slider = ui.add(
                                        Slider::new(&mut self.render_settings.audio_filter_strength, 0..=100).text("%"),
                                    );
                                    if filter_slider.changed() {
                                        changed |= true;
                                    }
                                    if filter_slider.drag_stopped() {
                                        self.audio_preview.restart_if_playing(&self.render_settings);
                                    }

                                    let sample_rate = self
                                        .video_info
                                        .as_ref()
                                        .and_then(|v| v.audio_sample_rate)
                                        .unwrap_or(8000);
                                    let (hpf_hz, lpf_hz) = backend::ffmpeg::filter_cutoffs(
                                        sample_rate,
                                        self.render_settings.audio_filter_strength,
                                    );
                                    if let Some(lpf) = lpf_hz {
                                        ui.label(format!("(HPF {hpf_hz:.0} Hz, LPF {lpf:.0} Hz)"));
                                    } else {
                                        ui.label(format!("(HPF {hpf_hz:.0} Hz)"));
                                    }
                                });
                                ui.end_row();

                                ui.label("Audio gain").on_hover_text(tooltip_text(
                                    "Output volume adjustment before the soft limiter (-4 dB is recommended with the 3-band wind filter).",
                                ));
                                ui.horizontal(|ui| {
                                    let gain_slider = ui.add(
                                        Slider::new(&mut self.render_settings.audio_gain_db, -24..=0).text("dB"),
                                    );
                                    if gain_slider.changed() {
                                        changed |= true;
                                    }
                                    if gain_slider.drag_stopped() {
                                        self.audio_preview.restart_if_playing(&self.render_settings);
                                    }
                                    if ui.button("Reset").clicked() {
                                        self.render_settings.audio_filter_strength = 60;
                                        self.render_settings.audio_gain_db = -4;
                                        changed |= true;
                                        self.audio_preview.restart_if_playing(&self.render_settings);
                                    }
                                });
                                ui.end_row();
                            }

                            ui.label("Audio preview").on_hover_text(tooltip_text(
                                "Play a 5-second audio sample starting at the current Preview frame.",
                            ));
                            ui.horizontal(|ui| {
                                let has_audio = self.video_info.as_ref().is_some_and(|v| v.has_audio);
                                let can_preview = self.video_file.is_some()
                                    && has_audio
                                    && self.dependencies.dependencies_satisfied;

                                let is_loading = self.audio_preview.is_loading();
                                let is_playing = self.audio_preview.is_playing();

                                let button_label = if is_loading {
                                    "Cancel".to_string()
                                } else if is_playing {
                                    "Stop".to_string()
                                } else if let Some(video_info) = &self.video_info {
                                    let start = crate::audio_preview::AudioPreviewState::preview_start_secs(
                                        self.osd_preview.preview_frame,
                                        video_info,
                                    );
                                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                    let total_secs = start.round() as u64;
                                    let mins = total_secs / 60;
                                    let secs = total_secs % 60;
                                    format!("Preview 5s ({mins}:{secs:02})")
                                } else {
                                    "Preview 5s".to_string()
                                };

                                let preview_btn = ui
                                    .add_enabled(can_preview, Button::new(button_label))
                                    .on_disabled_hover_text(tooltip_text(if self.video_file.is_none() {
                                        "Load a video file first"
                                    } else if !has_audio {
                                        "The loaded video has no audio track"
                                    } else {
                                        "ffmpeg is required for audio preview"
                                    }));

                                if preview_btn.clicked() {
                                    if let (Some(video_path), Some(video_info)) = (&self.video_file, &self.video_info) {
                                        self.audio_preview.toggle(
                                            &self.dependencies.ffmpeg_path,
                                            video_path,
                                            video_info,
                                            self.osd_preview.preview_frame,
                                            &self.render_settings,
                                        );
                                    }
                                }

                                if self.render_settings.audio_cleanup {
                                    if ui
                                        .selectable_label(!self.audio_preview.play_original, "Filtered")
                                        .clicked()
                                        && self.audio_preview.play_original
                                    {
                                        self.audio_preview.play_original = false;
                                        self.audio_preview.restart_if_playing(&self.render_settings);
                                    }
                                    if ui
                                        .selectable_label(self.audio_preview.play_original, "Original")
                                        .clicked()
                                        && !self.audio_preview.play_original
                                    {
                                        self.audio_preview.play_original = true;
                                        self.audio_preview.restart_if_playing(&self.render_settings);
                                    }
                                }

                                if is_loading {
                                    ui.spinner();
                                    ui.label("Extracting...");
                                } else if let Some(elapsed) = self.audio_preview.elapsed_secs() {
                                    ui.label(format!(
                                        "{elapsed:.1}s / {:.1}s",
                                        self.audio_preview.duration_secs()
                                    ));
                                } else if let Some(err) = &self.audio_preview.last_error {
                                    ui.label(RichText::new(err).color(Color32::RED));
                                }
                            });
                            ui.end_row();
                        }
                    });
            });

        if pad_toggled {
            self.auto_center_horizontal();
        }
        if changed {
            self.update_osd_preview(ctx);
            self.config_changed = Some(Instant::now());
        }
    }
    pub fn auto_center_horizontal(&mut self) {
        if let (Some(video_info), Some(osd_file), Some(_)) = (&self.video_info, &self.osd_file, &self.font_file) {
            #[allow(clippy::cast_precision_loss)]
            let is_4_3 = (video_info.width as f32 / video_info.height as f32) < 1.5;
            let effective_width = if self.render_settings.pad_4_3_to_16_9 && is_4_3 {
                video_info.height * 16 / 9
            } else {
                video_info.width
            };
            let base_char_size = get_character_size(effective_width, video_info.height);
            let scale_factor = self.osd_options.scale / 100.0;
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let scaled_char_width = (base_char_size.width() as f32 * scale_factor).round() as i32;

            let frame = osd_file
                .frames
                .get(self.osd_preview.preview_frame as usize - 1)
                .or_else(|| osd_file.frames.first());

            if let Some(frame) = frame {
                if !frame.glyphs.is_empty() {
                    #[allow(clippy::cast_possible_wrap)]
                    let min_x = frame.glyphs.iter().map(|g| g.grid_position.x).min().unwrap() as i32;
                    #[allow(clippy::cast_possible_wrap)]
                    let max_x = frame.glyphs.iter().map(|g| g.grid_position.x).max().unwrap() as i32;
                    let pixel_range = (max_x - min_x + 1) * scaled_char_width;
                    #[allow(clippy::cast_possible_wrap)]
                    let x_pos = (video_info.width as i32 - pixel_range) / 2 - min_x * scaled_char_width;
                    self.osd_options.position.x = x_pos;
                }
            }
        }
    }
}
