use std::{path::PathBuf, time::Duration};

use derivative::Derivative;

use super::{
    error::SrtFileError,
    frame::{AscentSrtFrameData, SrtDebugFrameData, SrtFrame},
    SrtFrameData,
};
use crate::fpvos;

#[derive(Derivative)]
#[derivative(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub struct SrtFile {
    pub file_path: PathBuf,
    pub has_signal: bool,
    pub has_channel: bool,
    pub has_flight_time: bool,
    pub has_sky_bat: bool,
    pub has_ground_bat: bool,
    pub has_latency: bool,
    pub has_bitrate: bool,
    pub has_distance: bool,
    pub has_hz: bool,
    pub has_sp: bool,
    pub has_gp: bool,
    pub has_air_temp: bool,
    pub has_gnd_temp: bool,
    pub has_ssnr: bool,
    pub has_gsnr: bool,
    pub has_stemp: bool,
    pub has_gtemp: bool,
    pub has_gerr: bool,
    pub has_serr: bool,
    pub has_mcs: bool,
    pub has_sty_mode: bool,
    pub has_debug: bool,
    pub duration: Duration,
    pub srt_type: super::SrtType,
    #[derivative(Debug = "ignore")]
    pub frames: Vec<SrtFrame>,
}

impl SrtFile {
    #[tracing::instrument(ret, err)]
    pub fn open(path: PathBuf) -> Result<Self, SrtFileError> {
        if fpvos::is_telemetry_file(&path) {
            return Self::open_fpvos(path);
        }

        let mut has_signal = false;
        let mut has_channel = false;
        let mut has_flight_time = false;
        let mut has_sky_bat = false;
        let mut has_ground_bat = false;
        let mut has_latency = false;
        let mut has_bitrate = false;
        let mut has_distance = false;
        let mut has_hz = false;
        let mut has_sp = false;
        let mut has_gp = false;
        let mut has_air_temp = false;
        let mut has_gnd_temp = false;
        let mut has_ssnr = false;
        let mut has_gsnr = false;
        let mut has_stemp = false;
        let mut has_gtemp = false;
        let mut has_gerr = false;
        let mut has_serr = false;
        let mut has_mcs = false;
        let mut has_sty_mode = false;
        let mut has_debug = false;

        let srt_frames = srtparse::from_file(&path)?
            .iter()
            .map(|i| -> Result<SrtFrame, SrtFileError> {
                let debug_data = i.text.parse::<SrtDebugFrameData>().ok();
                let mut is_debug_ascent = false;
                let mut data = i.text.parse::<super::frame::AscentDebugSrtFrameData>().ok().map(|d| {
                    is_debug_ascent = true;
                    SrtFrameData::from(d)
                });

                if data.is_none() {
                    data = i.text.parse::<AscentSrtFrameData>().ok().map(SrtFrameData::from);
                }

                if data.is_none() {
                    data = i.text.parse::<SrtFrameData>().ok();
                }

                if debug_data.is_some() {
                    has_debug = true;
                }
                if let Some(data) = &data {
                    has_signal |= data.signal.is_some();
                    has_channel |= data.channel.is_some();
                    has_flight_time |= data.flight_time.is_some();
                    has_sky_bat |= data.sky_bat.is_some();
                    has_ground_bat |= data.ground_bat.is_some();
                    has_latency |= data.latency.is_some();
                    has_bitrate |= data.bitrate_mbps.is_some();
                    has_distance |= data.distance.is_some();
                    has_hz |= data.hz.is_some();
                    has_sp |= data.sp.is_some();
                    has_gp |= data.gp.is_some();
                    has_air_temp |= data.air_temp.is_some();
                    has_gnd_temp |= data.gnd_temp.is_some();
                    has_ssnr |= data.ssnr.is_some();
                    has_gsnr |= data.gsnr.is_some();
                    has_stemp |= data.stemp.is_some();
                    has_gtemp |= data.gtemp.is_some();
                    has_gerr |= data.gerr.is_some();
                    has_serr |= data.serr.is_some();
                    has_mcs |= is_debug_ascent;
                    has_sty_mode |= data.sty_mode.is_some();
                }

                Ok(SrtFrame {
                    start_time_secs: i.start_time.into_duration().as_secs_f32(),
                    end_time_secs: i.end_time.into_duration().as_secs_f32(),
                    data,
                    debug_data,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        if srt_frames.is_empty() {
            return Err(SrtFileError::NoFrames);
        }

        let duration = Duration::from_secs_f32(srt_frames.last().unwrap().end_time_secs);

        let srt_type = if has_mcs {
            super::SrtType::AscentDebug
        } else if has_hz {
            super::SrtType::Ascent
        } else if has_sty_mode || has_air_temp {
            super::SrtType::Artlynk
        } else {
            super::SrtType::Avatar
        };

        Ok(Self {
            file_path: path,
            has_signal,
            has_channel,
            has_flight_time,
            has_sky_bat,
            has_ground_bat,
            has_latency,
            has_bitrate,
            has_distance,
            has_hz,
            has_sp,
            has_gp,
            has_air_temp,
            has_gnd_temp,
            has_ssnr,
            has_gsnr,
            has_stemp,
            has_gtemp,
            has_gerr,
            has_serr,
            has_mcs,
            has_sty_mode,
            has_debug,
            duration,
            srt_type,
            frames: srt_frames,
        })
    }

    /// Load the link and battery readings from an fpvOS telemetry file.
    fn open_fpvos(path: PathBuf) -> Result<Self, SrtFileError> {
        let records = fpvos::read(&path)
            .map_err(|_| SrtFileError::InvalidTelemetry)?
            .ok_or(SrtFileError::InvalidTelemetry)?;

        let has = |present: fn(&SrtFrameData) -> bool| records.iter().any(|r| present(&r.data));

        let end_times = records.iter().skip(1).chain(records.last()).map(|r| r.time_millis);

        #[allow(clippy::cast_precision_loss)]
        let frames: Vec<SrtFrame> = records
            .iter()
            .zip(end_times)
            .map(|(record, end_millis)| SrtFrame {
                start_time_secs: record.time_millis as f32 / 1000.0,
                end_time_secs: end_millis as f32 / 1000.0,
                data: Some(record.data.clone()),
                debug_data: None,
            })
            .collect();

        let duration = Duration::from_secs_f32(frames.last().ok_or(SrtFileError::NoFrames)?.end_time_secs);

        Ok(Self {
            file_path: path,
            has_signal: false,
            has_channel: has(|d| d.channel.is_some()),
            has_flight_time: has(|d| d.flight_time.is_some()),
            has_sky_bat: has(|d| d.sky_bat.is_some()),
            has_ground_bat: has(|d| d.ground_bat.is_some()),
            has_latency: has(|d| d.latency.is_some()),
            has_bitrate: has(|d| d.bitrate_mbps.is_some()),
            has_distance: has(|d| d.distance.is_some()),
            has_hz: false,
            has_sp: false,
            has_gp: false,
            has_air_temp: has(|d| d.air_temp.is_some()),
            has_gnd_temp: has(|d| d.gnd_temp.is_some()),
            has_ssnr: false,
            has_gsnr: false,
            has_stemp: false,
            has_gtemp: false,
            has_gerr: false,
            has_serr: false,
            has_mcs: false,
            has_sty_mode: false,
            has_debug: false,
            duration,
            srt_type: super::SrtType::FpvOs,
            frames,
        })
    }
}
