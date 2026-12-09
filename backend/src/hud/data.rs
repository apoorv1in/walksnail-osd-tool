//! Decoder for `hud_v1`, see kestrel-gnd `hud/lvgl/hud_protocol.cpp`.

#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Panel {
    pub visible: bool,
    pub picked: bool,
    pub fresh: bool,
    pub armed: bool,
    pub detail1_quiet: bool,
    pub primary_blink_dim: bool,
    pub shade: f32,
    pub rule: f32,
    pub block: f32,
    pub dim: f32,
    pub rail_dim: f32,
    pub upper_level: f32,
    pub lower_level: f32,
    pub state_opacity: f32,
    pub primary: String,
    pub primary_unit: String,
    pub secondary: String,
    pub secondary_unit: String,
    pub state: String,
    pub upper_label: String,
    pub lower_label: String,
    pub detail1: String,
    pub detail2: String,
    pub detail1_tail: String,
    pub detail2_tail: String,
    pub recording: String,
    pub detail1_alert: u8,
    pub detail2_alert: u8,
    pub lower_alert: u8,
    pub supply_alert: u8,
    pub primary_alert: u8,
    pub upper_alert: u8,
    pub state_alert: u8,
}

/// Identifiers of the readings used by the Vector HUD.
pub mod metric {
    pub const VOLTAGE: u16 = 1;
    pub const CURRENT: u16 = 2;
    pub const RC: u16 = 3;
    pub const MCS: u16 = 4;
    pub const FREQUENCY: u16 = 5;
    pub const RECEIVER_VOLTAGE: u16 = 6;
    pub const CPU_TEMPERATURE: u16 = 7;
    pub const RF_TEMPERATURE: u16 = 8;
    pub const FLIGHT_STATE: u16 = 9;
    pub const FLIGHT_MODE: u16 = 10;
    pub const FLIGHT_TIMER: u16 = 11;
    pub const FC_VARIANT: u16 = 14;
    pub const FC_FIRMWARE: u16 = 15;
    pub const MSP_FEED: u16 = 16;
    pub const RF_STATE: u16 = 17;
    pub const QUALITY: u16 = 18;
    pub const UI_CADENCE: u16 = 20;
}

#[derive(Debug, Clone, Default)]
pub struct Metric {
    pub id: u16,
    pub valid: bool,
    pub metered: bool,
    pub level: f32,
    pub label: String,
    pub value: String,
    pub unit: String,
    pub scale: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct HudData {
    pub enabled: bool,
    pub details: bool,
    pub status: String,
    pub panels: [Panel; 2],
    pub simulated: bool,
    pub metrics: Vec<Metric>,
    /// In tenths, 10 is normal size.
    pub text_scale: u8,
}

/// One moment of the recorded HUD, with the voltages needed to switch between cell and pack.
#[derive(Debug, Clone)]
pub struct Hud {
    pub data: HudData,
    pub cell_v: Option<f32>,
    pub pack_v: Option<f32>,
}

impl HudData {
    /// Decode the hexadecimal `hud_v1` field.
    ///
    /// kestrel-gnd added fields in December 2026 without changing the version number, so
    /// both layouts are tried. Only the right one consumes the data exactly.
    pub fn from_hex(hex_string: &str) -> Option<Self> {
        let bytes = hex::decode(hex_string).ok()?;
        decode(&bytes, true).or_else(|| decode(&bytes, false))
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let head = self.0.get(..n)?;
        self.0 = &self.0[n..];
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes(2)?.try_into().ok()?))
    }

    fn flag(&mut self) -> Option<bool> {
        self.u8().filter(|v| *v <= 1).map(|v| v == 1)
    }

    fn alert(&mut self) -> Option<u8> {
        self.u8().filter(|v| *v <= 2)
    }

    fn fraction(&mut self) -> Option<f32> {
        let value = f32::from_le_bytes(self.bytes(4)?.try_into().ok()?);
        (0.0..=1.0).contains(&value).then_some(value)
    }

    fn text(&mut self) -> Option<String> {
        let length = usize::from(self.u16()?);
        if length > 128 {
            return None;
        }
        String::from_utf8(self.bytes(length)?.to_vec()).ok()
    }
}

fn decode(bytes: &[u8], has_warnings: bool) -> Option<HudData> {
    let mut r = Reader(bytes);
    let mut data = HudData {
        enabled: r.flag()?,
        details: r.flag()?,
        ..HudData::default()
    };
    let _show_status = r.flag()?;
    let _theme = r.bytes(4)?;
    data.status = r.text()?;

    for p in &mut data.panels {
        p.visible = r.flag()?;
        p.picked = r.flag()?;
        p.fresh = r.flag()?;
        p.armed = r.flag()?;
        p.detail1_quiet = r.flag()?;
        if has_warnings {
            p.primary_blink_dim = r.flag()?;
        }
        for value in [
            &mut p.shade,
            &mut p.rule,
            &mut p.block,
            &mut p.dim,
            &mut p.rail_dim,
            &mut p.upper_level,
            &mut p.lower_level,
            &mut p.state_opacity,
        ] {
            *value = r.fraction()?;
        }
        for value in [
            &mut p.primary,
            &mut p.primary_unit,
            &mut p.secondary,
            &mut p.secondary_unit,
            &mut p.state,
            &mut p.upper_label,
            &mut p.lower_label,
            &mut p.detail1,
            &mut p.detail2,
        ] {
            *value = r.text()?;
        }
    }

    data.simulated = r.flag()?;
    let count = r.u16()?;
    if count > 24 {
        return None;
    }
    for _ in 0..count {
        let mut m = Metric {
            id: r.u16()?,
            valid: r.flag()?,
            metered: r.flag()?,
            level: r.fraction()?,
            label: r.text()?,
            value: r.text()?,
            unit: r.text()?,
            scale: Vec::new(),
        };
        for _ in 0..r.u8()? {
            m.scale.push(r.text()?);
        }
        data.metrics.push(m);
    }

    data.text_scale = r.u8().filter(|v| (5..=20).contains(v))?;

    for p in &mut data.panels {
        p.detail1_tail = r.text()?;
        p.detail2_tail = r.text()?;
        p.recording = r.text()?;
        p.detail1_alert = r.alert()?;
        p.detail2_alert = r.alert()?;
        p.lower_alert = r.alert()?;
        p.supply_alert = r.alert()?;
        if has_warnings {
            p.primary_alert = r.alert()?;
            p.upper_alert = r.alert()?;
            p.state_alert = r.alert()?;
        }
    }

    r.0.is_empty().then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An otherwise empty HUD in either layout, with one reading in the left panel.
    fn encoded(has_warnings: bool) -> String {
        let text = |out: &mut Vec<u8>, s: &str| {
            out.extend(u16::try_from(s.len()).unwrap().to_le_bytes());
            out.extend(s.as_bytes());
        };
        let mut out = vec![1, 1, 0, 0, 0, 0, 0];
        text(&mut out, "OK");
        for panel in 0..2 {
            out.extend(vec![0; if has_warnings { 6 } else { 5 }]);
            out.extend([0; 32]);
            text(&mut out, if panel == 0 { "3.70" } else { "" });
            for _ in 0..8 {
                text(&mut out, "");
            }
        }
        out.extend([0, 0, 0, 10]);
        for _ in 0..2 {
            for _ in 0..3 {
                text(&mut out, "");
            }
            out.extend(vec![0; if has_warnings { 7 } else { 4 }]);
        }
        hex::encode(out)
    }

    #[test]
    fn both_layouts_decode() {
        for has_warnings in [false, true] {
            let data = HudData::from_hex(&encoded(has_warnings)).unwrap();
            assert_eq!(data.panels[0].primary, "3.70");
            assert_eq!(data.status, "OK");
        }
    }

    #[test]
    fn truncated_data_is_rejected() {
        let full = encoded(true);
        assert!(HudData::from_hex(&full[..full.len() - 2]).is_none());
    }
}
