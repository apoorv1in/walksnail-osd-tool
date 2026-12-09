//! fpvOS telemetry sidecar (`<video>.mp4.telemetry.jsonl`).
//!
//! The first line is a header, every following line is a `snapshot` (full state) or an
//! `update` (changes only) stamped with the MP4 time in microseconds. The character grid
//! has the same layout as the OSD grid, the named values stand in for SRT telemetry.
//!
//! The format is defined by kestrel-gnd (`docs/ascent-recordings.md`,
//! `dvr/telemetry_track.cpp`). As its player does, stale data is hidden. The `hud_v1`
//! field holds fpvOS's own HUD, which [`crate::hud`] draws.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::{Map, Value};

use crate::{
    hud::{Hud, HudData},
    srt::SrtFrameData,
};

pub const EXTENSION: &str = "jsonl";
const SIDECAR_SUFFIX: &str = ".telemetry.jsonl";
const FORMAT: &str = "kestrel.telemetry";
const VERSION: u64 = 1;
const GRID_WIDTH: usize = 53;
const GRID_HEIGHT: usize = 20;
const GRID_CELLS: usize = GRID_WIDTH * GRID_HEIGHT;
/// fpvOS writes at least every two seconds, so after this long the telemetry has stopped.
const EXPIRY_MILLIS: u32 = 2500;

/// State of the OSD and telemetry from `time_millis` until the next record.
pub struct Record {
    pub time_millis: u32,
    pub grid: Vec<u16>,
    pub data: SrtFrameData,
    pub hud: Option<Arc<Hud>>,
    /// `motion.dx` and `motion.dy`, zero unless Dynamic HUD was on in the goggles.
    pub hud_motion: [f32; 2],
    /// Current drawn scaled between this recording's idle and its peak, as a stand-in for
    /// the throttle, which fpvOS does not record.
    pub throttle: Option<f32>,
    /// Speed scaled between 0 and this recording's peak, when it has one.
    pub speed: Option<f32>,
}

pub fn is_telemetry_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// The telemetry file belonging to a video, if there is one.
pub fn sidecar_for(video: &Path) -> Option<PathBuf> {
    let mut name = OsString::from(video.file_name()?);
    name.push(SIDECAR_SUFFIX);
    let path = video.with_file_name(name);
    path.is_file().then_some(path)
}

/// Read all records. Returns `None` if the file is not fpvOS telemetry.
pub fn read(path: &Path) -> std::io::Result<Option<Vec<Record>>> {
    Ok(parse(&fs::read_to_string(path)?))
}

fn parse(text: &str) -> Option<Vec<Record>> {
    let mut lines = text.lines();
    let header: Value = serde_json::from_str(lines.next()?).ok()?;
    if header["format"].as_str() != Some(FORMAT) || header["version"].as_u64() != Some(VERSION) {
        return None;
    }

    let mut grid = vec![0u16; GRID_CELLS];
    let mut values = Map::new();
    let mut records = Vec::new();
    let mut hud_data: Option<HudData> = None;
    let mut amps: Vec<Option<f32>> = Vec::new();
    let mut speeds: Vec<Option<f32>> = Vec::new();

    for line in lines {
        // A recording that was cut off can end in a partial line
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(t_us) = record["t_us"].as_u64() else {
            continue;
        };
        let data = &record["data"];

        if record["type"] == "snapshot" {
            grid.fill(0);
            values.clear();
        }

        if let Some(cells) = data["grid"].as_array() {
            if cells.len() == GRID_CELLS {
                for (cell, value) in grid.iter_mut().zip(cells) {
                    *cell = to_glyph_index(value);
                }
            }
        }

        if let Some(updates) = data["grid_updates"].as_array() {
            for update in updates {
                let position = update[0].as_u64().and_then(|p| usize::try_from(p).ok());
                if let Some(cell) = position.and_then(|p| grid.get_mut(p)) {
                    *cell = to_glyph_index(&update[1]);
                }
            }
        }

        if let Some(changed) = data["values"].as_object() {
            values.extend(changed.clone());
        }

        // An empty or unreadable HUD keeps the previous one on screen, as the player does
        if let Some(decoded) = data["hud_v1"].as_str().and_then(HudData::from_hex) {
            hud_data = Some(decoded);
        }
        let voltage = |key: &str, have: &str| {
            let present = values.get(have).and_then(Value::as_f64).is_some_and(|v| v > 0.0);
            #[allow(clippy::cast_possible_truncation)]
            values
                .get(key)
                .and_then(Value::as_f64)
                .filter(|_| present)
                .map(|v| v as f32)
        };
        let hud = hud_data.as_ref().map(|data| {
            Arc::new(Hud {
                data: data.clone(),
                cell_v: voltage("flight.cell_v", "flight.have_cell_v"),
                pack_v: voltage("flight.pack_v", "flight.have_pack_v"),
            })
        });

        let hud_motion = ["motion.dx", "motion.dy"].map(|key| {
            #[allow(clippy::cast_possible_truncation)]
            values
                .get(key)
                .and_then(Value::as_f64)
                .map_or(0.0, |v| v.clamp(-1.0, 1.0) as f32)
        });

        // `osd.fresh` is zero while the flight controller's screen is no longer arriving
        let osd_is_stale = values.get("osd.fresh").and_then(Value::as_f64) == Some(0.0);

        let have_amps = values
            .get("flight.have_amps")
            .and_then(Value::as_f64)
            .is_some_and(|v| v > 0.0);
        let flight_is_fresh = values.get("flight.fresh").and_then(Value::as_f64) != Some(0.0);
        #[allow(clippy::cast_possible_truncation)]
        amps.push(
            values
                .get("flight.amps")
                .and_then(Value::as_f64)
                .filter(|_| have_amps && flight_is_fresh)
                .map(|v| v as f32),
        );

        let have_speed = values
            .get("flight.have_speed")
            .and_then(Value::as_f64)
            .is_some_and(|v| v > 0.0);
        #[allow(clippy::cast_possible_truncation)]
        speeds.push(
            values
                .get("flight.speed_kmh")
                .and_then(Value::as_f64)
                .filter(|v| have_speed && flight_is_fresh && *v >= 0.0)
                .map(|v| v as f32),
        );

        records.push(Record {
            time_millis: u32::try_from(t_us / 1000).unwrap_or(u32::MAX),
            grid: if osd_is_stale {
                vec![0; GRID_CELLS]
            } else {
                grid.clone()
            },
            data: telemetry(&values),
            hud,
            hud_motion,
            throttle: None,
            speed: None,
        });
    }

    for (record, throttle) in records.iter_mut().zip(throttle_from_current(&amps)) {
        record.throttle = throttle;
    }
    for (record, speed) in records.iter_mut().zip(speed_to_peak(&speeds)) {
        record.speed = speed;
    }

    // Clear the overlay if the video carries on after the telemetry ends
    if let Some(last) = records.last() {
        records.push(Record {
            time_millis: last.time_millis.saturating_add(EXPIRY_MILLIS),
            grid: vec![0; GRID_CELLS],
            data: telemetry(&Map::new()),
            hud: None,
            hud_motion: [0.0; 2],
            throttle: None,
            speed: None,
        });
    }

    Some(records)
}

/// Scale the current between the quiet and the busy end of the recording (5th and 95th
/// percentile, so a single spike does not flatten the rest). A recording whose current
/// hardly changes has no usable throttle.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn throttle_from_current(amps: &[Option<f32>]) -> Vec<Option<f32>> {
    const MIN_SPAN_AMPS: f32 = 1.0;
    let mut sorted: Vec<f32> = amps.iter().flatten().copied().collect();
    sorted.sort_by(f32::total_cmp);
    if sorted.is_empty() {
        return vec![None; amps.len()];
    }
    let percentile = |p: f32| sorted[((sorted.len() - 1) as f32 * p).round() as usize];
    let (low, high) = (percentile(0.05), percentile(0.95));
    if high - low < MIN_SPAN_AMPS {
        return vec![None; amps.len()];
    }
    amps.iter()
        .map(|a| a.map(|a| ((a - low) / (high - low)).clamp(0.0, 1.0)))
        .collect()
}

/// Scale the speed between 0 and the recording's 95th percentile. Standing still all the
/// time (under 3 km/h) means there is no speed to use.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn speed_to_peak(speeds: &[Option<f32>]) -> Vec<Option<f32>> {
    let mut sorted: Vec<f32> = speeds.iter().flatten().copied().collect();
    sorted.sort_by(f32::total_cmp);
    let peak = sorted
        .get(((sorted.len().max(1) - 1) as f32 * 0.95).round() as usize)
        .copied();
    match peak {
        Some(peak) if peak >= 3.0 => speeds.iter().map(|s| s.map(|s| (s / peak).clamp(0.0, 1.0))).collect(),
        _ => vec![None; speeds.len()],
    }
}

fn to_glyph_index(value: &Value) -> u16 {
    value.as_u64().and_then(|v| u16::try_from(v).ok()).unwrap_or(0)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn telemetry(values: &Map<String, Value>) -> SrtFrameData {
    let get = |key: &str| values.get(key).and_then(Value::as_f64);
    let flag = |key: &str| get(key).is_some_and(|v| v > 0.0);
    // Zero and negative numbers are what fpvOS writes for readings it does not have
    let positive = |key: &str| get(key).filter(|v| *v > 0.0);
    let flight_is_fresh = get("flight.fresh") != Some(0.0);
    let video_is_fresh = get("video.fresh") != Some(0.0);

    SrtFrameData {
        signal: None,
        channel: positive("vrx.frequency_mhz").map(|v| format!("{v:.0}")),
        flight_time: get("flight.timer_s")
            .filter(|_| flight_is_fresh && flag("flight.have_timer"))
            .map(|v| v as u32),
        sky_bat: get("flight.pack_v")
            .filter(|_| flight_is_fresh && flag("flight.have_pack_v"))
            .map(|v| v as f32),
        ground_bat: positive("vrx.voltage_mv").map(|v| (v / 1000.0) as f32),
        latency: positive("video.latency_ms")
            .filter(|_| video_is_fresh)
            .map(|v| v.round() as u32),
        bitrate_mbps: positive("link.video_mbps").filter(|_| video_is_fresh).map(|v| v as f32),
        distance: positive("link.distance_m").map(|v| v.round() as u32),
        hz: None,
        sp: None,
        gp: None,
        air_temp: get("link.vtx_temperature_c")
            .filter(|_| flag("link.vtx_temperature_valid"))
            .map(|v| v.round() as u32),
        gnd_temp: positive("vrx.cpu_temperature_x100").map(|v| (v / 100.0).round() as u32),
        ssnr: None,
        gsnr: None,
        stemp: None,
        gtemp: None,
        gerr: None,
        serr: None,
        sty_mode: None,
        is_debug: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = r#"{"format":"kestrel.telemetry","version":1}"#;

    #[test]
    fn updates_are_applied_on_top_of_the_snapshot() {
        let mut grid = vec![0; GRID_CELLS];
        grid[1] = 65;
        let snapshot = serde_json::json!({
            "t_us": 0, "type": "snapshot",
            "data": {"grid": grid, "values": {"flight.pack_v": 7.4, "flight.have_pack_v": 1.0}}
        });
        let update = r#"{"t_us":1500000,"type":"update","data":{"grid_updates":[[2,66],[9999,1]]}}"#;

        let records = parse(&format!("{HEADER}\n{snapshot}\n{update}\n{{\"t_us\":")).unwrap();

        assert_eq!(records.len(), 3);
        assert_eq!(records[1].time_millis, 1500);
        assert_eq!(records[1].grid[1..3], [65, 66]);
        assert_eq!(records[1].data.sky_bat, Some(7.4));
        assert_eq!(records[1].data.distance, None);
        // The added record that clears the overlay
        assert_eq!(records[2].time_millis, 4000);
        assert_eq!(records[2].grid, vec![0; GRID_CELLS]);
        assert_eq!(records[2].data.sky_bat, None);
    }

    #[test]
    fn stale_data_is_hidden() {
        let snapshot = serde_json::json!({
            "t_us": 0, "type": "snapshot",
            "data": {
                "grid": vec![65; GRID_CELLS],
                "values": {
                    "osd.fresh": 0.0, "flight.fresh": 0.0, "video.fresh": 0.0,
                    "flight.pack_v": 7.4, "flight.have_pack_v": 1.0, "link.video_mbps": 9.0,
                    "vrx.frequency_mhz": 5839.0
                }
            }
        });

        let records = parse(&format!(
            "{HEADER}
{snapshot}
"
        ))
        .unwrap();

        assert_eq!(records[0].grid, vec![0; GRID_CELLS]);
        assert_eq!(records[0].data.sky_bat, None);
        assert_eq!(records[0].data.bitrate_mbps, None);
        assert_eq!(records[0].data.channel.as_deref(), Some("5839"));
    }

    #[test]
    fn throttle_is_the_current_between_idle_and_peak() {
        let amps: Vec<Option<f32>> = (0..=20).map(|i| Some(1.0 + i as f32)).chain([None]).collect();
        let throttle = throttle_from_current(&amps);
        assert!(throttle[0].unwrap() < 1e-6);
        assert!((throttle[10].unwrap() - 0.5).abs() < 0.06);
        assert!((throttle[20].unwrap() - 1.0).abs() < 1e-6);
        assert_eq!(throttle[21], None);
        assert!(throttle_from_current(&[Some(1.4), Some(1.5), None])
            .iter()
            .all(Option::is_none));
    }

    #[test]
    fn speed_is_scaled_to_the_peak() {
        let speeds: Vec<Option<f32>> = (0..=20).map(|i| Some(i as f32 * 2.0)).chain([None]).collect();
        let scaled = speed_to_peak(&speeds);
        assert!(scaled[0].unwrap() < 1e-6);
        assert!((scaled[20].unwrap() - 1.0).abs() < 1e-6);
        assert_eq!(scaled[21], None);
        assert!(speed_to_peak(&[Some(0.0), Some(1.0)]).iter().all(Option::is_none));
    }

    #[test]
    fn other_json_files_are_rejected() {
        assert!(parse(r#"{"format":"something else","version":1}"#).is_none());
    }
}
