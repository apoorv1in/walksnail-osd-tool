//! A HUD for videos that have SRT telemetry instead of fpvOS's own recorded HUD. The panels
//! and readings are laid out like fpvOS does, with what an SRT file has to put in them.

use super::data::{metric as id, Hud, HudData, Metric, Panel};
use crate::srt::SrtFrameData;

/// Highest voltage of a cell, used to guess the number of cells from the pack voltage.
const CELL_MAX_V: f32 = 4.3;
const CELL_EMPTY_V: f32 = 3.3;
const CELL_FULL_V: f32 = 4.2;
const SIGNAL_MAX: f32 = 4.0;
const BITRATE_FULL_MBPS: f32 = 25.0;

/// Number of cells in a pack that reads `volts`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn cells(volts: f32) -> f32 {
    f32::from(((volts / CELL_MAX_V).ceil() as u8).clamp(1, 8))
}

fn cell_level(cell_volts: f32) -> f32 {
    ((cell_volts - CELL_EMPTY_V) / (CELL_FULL_V - CELL_EMPTY_V)).clamp(0.0, 1.0)
}

fn or_dashes(value: Option<String>) -> String {
    value.unwrap_or_else(|| "--".into())
}

fn metric(id: u16, label: &str, value: Option<String>, unit: &str) -> Metric {
    Metric {
        id,
        valid: value.is_some(),
        label: label.into(),
        value: or_dashes(value),
        unit: unit.into(),
        ..Metric::default()
    }
}

fn panel(state_opacity: f32) -> Panel {
    Panel {
        visible: true,
        fresh: true,
        armed: true,
        shade: 1.0,
        rule: 1.0,
        block: 1.0,
        dim: 1.0,
        rail_dim: 1.0,
        state_opacity,
        ..Panel::default()
    }
}

impl Hud {
    /// Build the HUD from the readings of an SRT file. The cell count is a guess from the
    /// pack voltage, an SRT file does not say.
    pub fn from_srt(srt: &SrtFrameData) -> Self {
        let pack_v = srt.sky_bat.filter(|v| *v > 0.5);
        let cell_v = pack_v.map(|v| v / cells(v));
        let ground_level = srt
            .ground_bat
            .filter(|v| *v > 0.5)
            .map_or(0.0, |v| cell_level(v / cells(v)));
        let signal_level = srt.signal.map_or(0.0, |s| (f32::from(s) / SIGNAL_MAX).clamp(0.0, 1.0));
        let bitrate = srt.bitrate_mbps.filter(|v| *v > 0.0);
        let air_temp = or_dashes(srt.air_temp.map(|t| t.to_string()));
        let ground_temp = or_dashes(srt.gnd_temp.map(|t| t.to_string()));
        let distance = srt.distance.unwrap_or(0);

        let mut left = panel(1.0);
        left.primary = or_dashes(pack_v.map(|v| format!("{v:.2}")));
        left.primary_unit = if pack_v.is_some() { "V".into() } else { String::new() };
        left.state = srt
            .flight_time
            .map(|t| format!("{}'{:02}\"", t / 60, t % 60))
            .unwrap_or_default();
        left.upper_label = "CELL".into();
        left.upper_level = cell_v.map_or(0.0, cell_level);
        left.lower_label = "VRX".into();
        left.lower_level = ground_level;
        left.detail1 = format!("\u{e000}   AIR {air_temp}C  \u{2022} \u{e002} {distance}m");
        left.detail2 = format!("\u{e001}   VRX {ground_temp}C");

        let mut right = panel(0.0);
        right.primary = distance.to_string();
        right.primary_unit = "m".into();
        if let Some(mbps) = bitrate {
            right.secondary = format!("{mbps:.0}");
            right.secondary_unit = "Mbps".into();
        }
        right.upper_label = "SIGNAL".into();
        right.upper_level = signal_level;
        right.lower_label = "VIDEO".into();
        right.lower_level = bitrate.map_or(0.0, |v| (v / BITRATE_FULL_MBPS).min(1.0));
        right.detail1 = format!("VTX CH {} \u{2022} ", srt.channel.as_deref().unwrap_or("--"));
        right.detail1_tail = format!("{air_temp}C   \u{e000}");
        // Only what the SRT file has
        let readings: Vec<String> = [
            bitrate.map(|v| format!("{v:.1}Mbps")),
            srt.latency.map(|v| format!("{v}ms")),
        ]
        .into_iter()
        .flatten()
        .collect();
        right.detail2 = format!("{}   \u{e001}", readings.join(" \u{2022} "));

        let mut metrics = vec![
            metric(id::CURRENT, "CURRENT", None, "A"),
            metric(id::MCS, "VIDEO MCS", None, ""),
            metric(
                id::FREQUENCY,
                "CHANNEL",
                srt.channel.as_ref().map(|c| format!("CH {c}")),
                "",
            ),
            metric(
                id::RECEIVER_VOLTAGE,
                "RX SUPPLY",
                srt.ground_bat.map(|v| format!("{v:.2}")),
                "V",
            ),
            metric(
                id::CPU_TEMPERATURE,
                "VRX TEMP",
                srt.gnd_temp.map(|t| t.to_string()),
                "C",
            ),
            metric(id::RF_TEMPERATURE, "VTX TEMP", srt.air_temp.map(|t| t.to_string()), "C"),
            metric(id::FLIGHT_STATE, "FC STATE", None, ""),
            metric(
                id::FLIGHT_TIMER,
                "FLIGHT TIMER",
                srt.flight_time.map(|t| t.to_string()),
                "s",
            ),
            metric(id::RF_STATE, "RECEIVER LINK", Some("CONNECTED".into()), ""),
            metric(id::QUALITY, "BITRATE", bitrate.map(|v| format!("{v:.1}")), "Mbps"),
        ];
        metrics.push(Metric {
            metered: pack_v.is_some(),
            level: pack_v.map_or(0.0, |v| (v / 30.0).min(1.0)),
            scale: ["0", "10", "20", "30"].map(String::from).to_vec(),
            ..metric(id::VOLTAGE, "PACK", pack_v.map(|v| format!("{v:.2}")), "V")
        });
        metrics.push(Metric {
            metered: srt.signal.is_some(),
            level: signal_level,
            scale: ["0", "25", "50", "75", "100"].map(String::from).to_vec(),
            ..metric(
                id::RC,
                "LINK QUALITY",
                srt.signal.map(|s| format!("{}", u32::from(s) * 25)),
                "%",
            )
        });

        Self {
            data: HudData {
                enabled: true,
                details: true,
                panels: [left, right],
                metrics,
                text_scale: 10,
                ..HudData::default()
            },
            cell_v,
            pack_v,
        }
    }
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;

    use super::*;
    use crate::hud::{overlay_hud, HudOptions, HudStyle};

    fn sample() -> SrtFrameData {
        "Signal:4 CH: 7 FlightTime:  31 SBat: 8.27 GBat: 7.79 Bitrate:21Mbps Distance:     3m STYMode:0 AirTemp: 66 GndTemp: 71"
            .parse()
            .unwrap()
    }

    #[test]
    fn readings_are_laid_out_in_the_panels() {
        let hud = Hud::from_srt(&sample());
        let left = &hud.data.panels[0];
        assert_eq!(left.primary, "8.27");
        assert_eq!(left.state, "0'31\"");
        // 8.27 V is two cells
        assert!((hud.cell_v.unwrap() - 4.135).abs() < 1e-3);
        assert_eq!(hud.data.panels[1].primary, "3");
        assert!(hud.data.panels[1].detail2.starts_with("21.0Mbps"));
    }

    #[test]
    fn every_style_draws_something() {
        let hud = Hud::from_srt(&sample());
        for style in [HudStyle::Canopy, HudStyle::CanopyWarnings, HudStyle::Vector] {
            let mut image = RgbaImage::new(1280, 720);
            let options = HudOptions {
                style,
                ..HudOptions::default()
            };
            overlay_hud(&mut image, &hud, &options, [0.0; 2], 0);
            assert!(image.pixels().any(|p| p[3] > 0), "{style}");
        }
    }
}
