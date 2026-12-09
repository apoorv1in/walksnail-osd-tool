pub use std::{iter::Peekable, vec::IntoIter};

use crossbeam_channel::{Receiver, Sender};
use ffmpeg_sidecar::{
    child::FfmpegChild,
    event::{FfmpegEvent, LogLevel, OutputVideoFrame},
    iter::FfmpegIterator,
};

use crate::{
    ffmpeg::{FromFfmpegMessage, ToFfmpegMessage},
    hud::{VideoMotion, Warp, WarpFrame, WarpInput},
    osd, srt,
};

#[allow(clippy::struct_field_names)]
pub struct FrameRenderData {
    pub video_frame: OutputVideoFrame,
    pub osd_frame: Option<osd::Frame>,
    pub srt_frame: Option<srt::SrtFrame>,
    /// HUD movement estimated from the video, when asked for.
    pub video_motion: [f32; 2],
    /// Warp lines for this frame, when switched on.
    pub warp: Option<WarpFrame>,
}

pub struct FrameOverlayIter {
    decoder_iter: FfmpegIterator,
    decoder_process: FfmpegChild,
    osd_frames_iter: Peekable<IntoIter<osd::Frame>>,
    srt_frames_iter: Peekable<IntoIter<srt::SrtFrame>>,
    osd_playback_speed_factor: f32,
    current_osd_frame: Option<osd::Frame>,
    current_srt_frame: Option<srt::SrtFrame>,
    video_motion: Option<VideoMotion>,
    warp: Option<Warp>,
    ffmpeg_sender: Sender<FromFfmpegMessage>,
    ffmpeg_receiver: Receiver<ToFfmpegMessage>,
}

impl FrameOverlayIter {
    #[tracing::instrument(skip(decoder_iter, decoder_process, osd_frames), level = "debug")]
    pub fn new(
        decoder_iter: FfmpegIterator,
        decoder_process: FfmpegChild,
        osd_frames: Vec<osd::Frame>,
        srt_frames: Vec<srt::SrtFrame>,
        osd_playback_speed_factor: f32,
        video_motion: Option<VideoMotion>,
        warp: Option<Warp>,
        ffmpeg_sender: Sender<FromFfmpegMessage>,
        ffmpeg_receiver: Receiver<ToFfmpegMessage>,
    ) -> Self {
        let mut osd_frames_iter = osd_frames.into_iter();
        let mut srt_frames_iter = srt_frames.into_iter();
        let first_osd_frame = osd_frames_iter.next();
        let first_srt_frame = srt_frames_iter.next();
        Self {
            decoder_iter,
            decoder_process,
            osd_frames_iter: osd_frames_iter.peekable(),
            srt_frames_iter: srt_frames_iter.peekable(),
            osd_playback_speed_factor,
            current_osd_frame: first_osd_frame,
            current_srt_frame: first_srt_frame,
            video_motion,
            warp,
            ffmpeg_sender,
            ffmpeg_receiver,
        }
    }
}

impl Iterator for FrameOverlayIter {
    type Item = FrameRenderData;

    fn next(&mut self) -> Option<Self::Item> {
        //  On every iteration check if the render should be stopped
        while matches!(self.ffmpeg_receiver.try_recv(), Ok(ToFfmpegMessage::AbortRender)) {
            self.decoder_process.quit().unwrap();
        }

        self.decoder_iter.find_map(|e| match e {
            FfmpegEvent::OutputFrame(video_frame) => {
                // For every video frame check if frame time is later than the next OSD frame time.
                // If so advance the iterator over the OSD frames so we use the correct OSD frame
                // for this video frame
                if let Some(next_osd_frame) = self.osd_frames_iter.peek() {
                    #[allow(clippy::cast_precision_loss)]
                    let next_osd_frame_secs = next_osd_frame.time_millis as f32 / 1000.0;
                    if video_frame.timestamp > next_osd_frame_secs * self.osd_playback_speed_factor {
                        self.current_osd_frame = self.osd_frames_iter.next();
                    }
                }

                if let Some(next_srt_frame) = self.srt_frames_iter.peek() {
                    let next_srt_start_time_secs = next_srt_frame.start_time_secs;
                    if video_frame.timestamp > next_srt_start_time_secs {
                        self.current_srt_frame = self.srt_frames_iter.next();
                    }
                }

                let mut osd_frame = self.current_osd_frame.clone();
                if let (Some(frame), Some(next)) = (&mut osd_frame, self.osd_frames_iter.peek()) {
                    frame.hud_motion = frame.motion_towards(next, video_frame.timestamp);
                }

                let video_motion = self.video_motion.as_mut().map_or([0.0; 2], |motion| {
                    motion.update(
                        &video_frame.data,
                        video_frame.width,
                        video_frame.height,
                        video_frame.timestamp,
                    )
                });

                let input = WarpInput {
                    speed: self.current_osd_frame.as_ref().and_then(|f| f.speed),
                    current: self.current_osd_frame.as_ref().and_then(|f| f.throttle),
                    video: self.video_motion.as_ref().map(|m| (m.forward_rate(), m.turn_dps())),
                };
                let warp = self
                    .warp
                    .as_mut()
                    .map(|warp| warp.update(&input, video_frame.timestamp));

                Some(FrameRenderData {
                    video_frame,
                    video_motion,
                    warp,
                    osd_frame,
                    srt_frame: self.current_srt_frame.clone(),
                })
            }
            other_event => {
                // We handle decoder events manually here to suppress Progress updates from the decoder.
                // Since we have a parallel pipeline, the decoder is ahead of the encoder.
                // We only want the UI to show the Encoder's progress (what is actually written).
                match other_event {
                    FfmpegEvent::Log(level, e) => {
                        // Do NOT parse progress from logs here
                        match level {
                            LogLevel::Fatal => {
                                tracing::error!("ffmpeg fatal error: {}", &e);
                                self.ffmpeg_sender
                                    .send(FromFfmpegMessage::DecoderFatalError(e))
                                    .unwrap();
                            }
                            LogLevel::Warning | LogLevel::Error => {
                                tracing::warn!("ffmpeg log: {}", e);
                            }
                            _ => {}
                        }
                    }
                    FfmpegEvent::Done | FfmpegEvent::LogEOF => {
                        self.ffmpeg_sender.send(FromFfmpegMessage::DecoderFinished).unwrap();
                    }
                    _ => {}
                }
                None
            }
        })
    }
}
