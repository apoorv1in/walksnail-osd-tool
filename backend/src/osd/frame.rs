use std::{fmt::Debug, sync::Arc};

use super::{
    error::OsdFileError,
    glyph::{Glyph, GridPosition},
    osd_file,
};

const TIMESTAMP_BYTES: usize = 4;
const BYTES_PER_GLYPH: usize = 2;
const GRID_WIDTH: usize = 53;
const _GRID_HEIGHT: usize = 20;

#[derive(Debug, Clone)]
pub struct Frame {
    pub time_millis: u32,
    pub glyphs: Vec<Glyph>,
    /// The fpvOS HUD at this time, absent for other systems.
    pub hud: Option<Arc<crate::hud::Hud>>,
    /// How far the HUD has moved with the aircraft, right and up (fpvOS "Dynamic HUD").
    pub hud_motion: [f32; 2],
    /// Throttle between 0 and 1, worked out from the current drawn (fpvOS only).
    pub throttle: Option<f32>,
    /// Speed between 0 and the recording's peak, when the flight controller reported one.
    pub speed: Option<f32>,
}

impl TryFrom<&[u8]> for Frame {
    type Error = OsdFileError;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        let time_millis = u32::from_le_bytes(value[..TIMESTAMP_BYTES].try_into().unwrap());
        let indices = value[TIMESTAMP_BYTES..]
            .chunks(BYTES_PER_GLYPH)
            .map(|glyph_bytes| u16::from_le_bytes([glyph_bytes[0], glyph_bytes[1]]));
        Ok(Self::from_grid(time_millis, indices))
    }
}

impl Frame {
    /// Build a frame from glyph indices listed row by row. Blank cells are skipped.
    pub fn from_grid(time_millis: u32, indices: impl Iterator<Item = u16>) -> Self {
        let glyphs = indices
            .enumerate()
            .filter(|&(_, index)| index != 0x00 && index != 0x20)
            .map(|(idx, index)| Glyph {
                index,
                grid_position: GridPosition {
                    #[allow(clippy::cast_possible_truncation)]
                    x: (idx % GRID_WIDTH) as u32,
                    #[allow(clippy::cast_possible_truncation)]
                    y: (idx / GRID_WIDTH) as u32,
                },
            })
            .collect();
        Self {
            time_millis,
            glyphs,
            hud: None,
            hud_motion: [0.0; 2],
            throttle: None,
            speed: None,
        }
    }

    /// HUD motion at `secs`, between this frame and the next. As the fpvOS player does,
    /// only samples at most 100 ms apart are blended.
    #[allow(clippy::cast_precision_loss)]
    pub fn motion_towards(&self, next: &Self, secs: f32) -> [f32; 2] {
        let span = next.time_millis.saturating_sub(self.time_millis);
        if span == 0 || span > 100 || next.hud.is_none() {
            return self.hud_motion;
        }
        let a = ((secs * 1000.0 - self.time_millis as f32) / span as f32).clamp(0.0, 1.0);
        [0, 1].map(|i| self.hud_motion[i] + (next.hud_motion[i] - self.hud_motion[i]) * a)
    }

    pub fn as_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(osd_file::FRAME_BYTES);
        bytes.extend_from_slice(&self.time_millis.to_le_bytes());

        let mut grid = vec![0u16; GRID_WIDTH * _GRID_HEIGHT];
        for glyph in &self.glyphs {
            let idx = (glyph.grid_position.y as usize * GRID_WIDTH) + glyph.grid_position.x as usize;
            if idx < grid.len() {
                grid[idx] = glyph.index;
            }
        }

        for index in grid {
            bytes.extend_from_slice(&index.to_le_bytes());
        }

        bytes
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::hud::{Hud, HudData};

    fn frame(time_millis: u32, x: f32) -> Frame {
        Frame {
            hud: Some(Arc::new(Hud {
                data: HudData::default(),
                cell_v: None,
                pack_v: None,
            })),
            hud_motion: [x, -x],
            ..Frame::from_grid(time_millis, std::iter::empty())
        }
    }

    #[test]
    fn motion_is_blended_between_close_samples_only() {
        let start = frame(1000, 0.0);
        assert!((start.motion_towards(&frame(1100, 0.2), 1.05)[0] - 0.1).abs() < 1e-3);
        assert!((start.motion_towards(&frame(1100, 0.2), 1.05)[1] + 0.1).abs() < 1e-3);
        assert!(start.motion_towards(&frame(1500, 0.2), 1.25)[0].abs() < 1e-6);
    }
}
