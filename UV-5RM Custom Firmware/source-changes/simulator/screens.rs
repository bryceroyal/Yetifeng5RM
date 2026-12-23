//! Stand-ins for the firmware's radio state, so the real main-screen code
//! (`firmware-source/src/ui/standby.rs`) can draw on the PC. Only what the
//! main screen reads is here, fixed to one moment: side A transmitting.

pub mod app {
    pub use crate::device::radio::{Modulation, Power, SubAudio};

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum ChannelDisplayMode {
        Frequency,
        Name,
        NameFreq,
    }

    /// Signal for the squelch previews (`--sqpreview`); None for the usual.
    pub static mut PREVIEW_DBM: Option<i32> = None;

    /// The main screen's view of the radio.
    pub struct App {
        pub transmitting: bool,
        pub mic: u8,
        /// Every indicator the main screen can show switched on at once.
        pub busy: bool,
        /// Side B's channel has a name too long for the large font.
        pub long_name: bool,
        /// Side B (a named channel) is the selected side.
        pub b_selected: bool,
    }

    impl App {
        /// Receiving a signal: the scan screen's preview (`mic` 1, not transmitting).
        pub fn audio_open(&self) -> bool { !self.transmitting && self.mic == 1 }
        pub fn battery_bars(&self) -> u8 { 4 }
        pub fn battery_voltage_cv(&self) -> u16 { 790 }
        pub fn chan_mode_short(&self) -> &str { "ALL" }
        pub fn channel_display_mode(&self) -> ChannelDisplayMode { ChannelDisplayMode::NameFreq }
        pub fn channel_input_len(&self) -> usize { 0 }
        pub fn dtmf_dial_active(&self) -> bool { false }
        pub fn dtmf_dial_capacity(&self) -> usize { 0 }
        pub fn dtmf_dial_digit(&self, _idx: usize) -> u8 { 0 }
        pub fn dtmf_dial_len(&self) -> usize { 0 }
        pub fn dual_standby_enabled(&self) -> bool { true }
        pub fn watch_priority_on(&self) -> bool { true }
        pub fn freq_input_digit(&self, _idx: usize) -> u8 { 0 }
        pub fn freq_input_len(&self) -> usize { 0 }
        pub fn is_key_locked(&self) -> bool { self.busy }
        pub fn is_monitor(&self) -> bool { self.busy }
        pub fn is_transmitting(&self) -> bool { self.transmitting }
        pub fn last_signal_peak(&self) -> Option<(usize, i32)> { None }
        pub fn last_signal_side(&self) -> Option<usize> { self.busy.then_some(1) }
        pub fn master_index(&self) -> usize { self.b_selected as usize }
        pub fn mic_level(&self) -> u8 { self.mic }
        pub fn no_channels_notice(&self) -> bool { false }
        pub fn power_save_active(&self) -> bool { self.busy }
        pub fn rssi_dbm(&self) -> i32 {
            match unsafe { PREVIEW_DBM } {
                Some(d) => d,
                None => if self.audio_open() { -67 } else { -120 },
            }
        }
        pub fn rssi_open(&self) -> bool { false }
        pub fn rx_heard(&self) -> bool { false }
        /// AUTO squelch: noise at -122 dBm, opening 8 dB above it.
        pub fn squelch_marks_dbm(&self) -> (i16, i16) { (-114, -122) }
        pub fn rx_blink_on(&self) -> bool { false }
        pub fn side_channel_num(&self, _i: usize) -> u16 { 0 }
        pub fn side_freq_dir(&self, i: usize) -> u8 { if self.busy { [1, 2][i] } else { 0 } }
        pub fn side_freq_hz(&self, i: usize) -> u32 { [146_520_000, 162_550_000][i] }
        pub fn side_is_channel_mode(&self, i: usize) -> bool { i == 1 }
        pub fn side_modulation(&self, _i: usize) -> Modulation { Modulation::Fm }
        pub fn side_name_str(&self, i: usize) -> &str { ["", if self.long_name || self.busy { "POLICE DISP" } else { "WX1" }][i] }
        pub fn side_step_deci_hz(&self, i: usize) -> u32 { [25_000, 125_000][i] }
        pub fn side_offset_hz(&self, _i: usize) -> u32 { if self.busy { 600_000 } else { 0 } }
        pub fn side_power(&self, i: usize) -> Power { [Power::High, Power::Low][i] }
        pub fn side_reversed(&self, _i: usize) -> bool { self.busy }
        pub fn side_subaudio_rx(&self, _i: usize) -> SubAudio {
            if self.busy { SubAudio::Dcs { code: 0o754, inverted: true } } else { SubAudio::None }
        }
        pub fn side_subaudio_tx(&self, i: usize) -> SubAudio {
            if i == 0 || self.busy { SubAudio::Ctcss(1000) } else { SubAudio::None }
        }
        pub fn side_tx_freq_hz(&self, i: usize) -> u32 {
            let f = self.side_freq_hz(i);
            match self.side_freq_dir(i) { 1 => f + self.side_offset_hz(i), 2 => f - self.side_offset_hz(i), _ => f }
        }
        pub fn side_wide_band(&self, i: usize) -> bool { i == 0 }
        pub fn s_meter_level(&self) -> u8 { crate::ui::rx_meter::level_of(self.rssi_dbm()) }
        pub fn s_meter_over_s9_dbm(&self) -> i32 { crate::ui::rx_meter::over_s9_of(self.rssi_dbm()) }
        pub fn s_meter_s_number(&self) -> u8 { crate::ui::rx_meter::s_number_of(self.rssi_dbm()) }
        pub fn tx_elapsed_seconds(&self) -> u32 { 12 }
        pub fn talk_timer(&self) -> Option<(bool, u32)> { if self.is_transmitting() { Some((true, 12)) } else if self.audio_open() { Some((false, 75)) } else { None } }
        pub fn tx_prohibited(&self) -> bool { false }
        pub fn vox_enabled(&self) -> bool { self.busy }
        pub fn watching_index(&self) -> usize { self.b_selected as usize }
        // The scan screen, scanning up through channel 12 of WEATHER.
        pub fn scan_direction_up(&self) -> bool { true }
        pub fn watching_is_channel_mode(&self) -> bool { true }
        pub fn watching_channel_num(&self) -> u16 { 11 }
        pub fn watching_freq_hz(&self) -> u32 { 162_400_000 }
        pub fn chan_mode_name(&self) -> &str { "WEATHER" }
        pub fn scan_rate10(&self) -> u16 { 123 }
        pub fn scan_speed_name(&self) -> &'static str { "MED" }
        pub fn scan_fast(&self) -> bool { true }
    }
}

pub mod device {
    pub mod radio {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Power { Low, Mid, High, VeryLow }

        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Modulation { Fm, Am, Usb, Cw, Cwf }

        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum SubAudio {
            None,
            Ctcss(u16),
            Dcs { code: u16, inverted: bool },
        }
    }
}

// Role maps: which theme role each pixel of a screen is drawn in, so the
// theme previews (install_themes.py --preview and the channel editor) can
// colour the real screens with any theme.

use crate::ui;
use embedded_graphics::pixelcolor::IntoStorage;

/// Stand-in colours, one per role, all different, so every pixel can be traced
/// back to the role it was drawn with.
fn keys() -> Vec<u16> {
    (0..ui::theme::scheme::ROLES as u16).map(|i| 0x0841 * (i + 1) ^ 0x5000).collect()
}

/// Makes `roles` the current theme, the way the firmware loads one at power-on.
pub fn set_theme(roles: &[u16]) {
    use ui::theme::scheme::*;
    let mut flash = vec![0xFFu8; 0x2000];
    flash[..4].copy_from_slice(&MAGIC);
    flash[4] = 1;
    let at = (entry_addr(0) - THEMES_ADDR) as usize + NAME_BYTES;
    for (i, r) in roles.iter().enumerate() {
        flash[at + i * 2..at + i * 2 + 2].copy_from_slice(&r.to_le_bytes());
    }
    ui::theme::load(&mut |addr, buf| {
        let off = (addr - THEMES_ADDR) as usize;
        buf.copy_from_slice(&flash[off..off + buf.len()]);
    });
}

const BACKDROP_CODE: u8 = 29;

/// Draws a screen twice, with the backdrop tint equal to the background and
/// then different and the logo replaced by white: pixels that change are the
/// logo backdrop, the rest are the role whose stand-in colour they show.
fn role_map(draw: &dyn Fn(&[u8]), logo: &[u8], lits: &mut Vec<u16>) -> Vec<u8> {
    use ui::theme::scheme::*;
    let mut k = keys();
    k[ROLE_BACKDROP] = k[0];
    set_theme(&k);
    draw(logo);
    let a = crate::sim().fb.clone();
    k[ROLE_BACKDROP] = 0x7BEF;
    set_theme(&k);
    let white: Vec<u8> = [0xFE, 0xFF].repeat(logo.len() / 2);
    draw(&white);
    let b = crate::sim().fb.clone();
    a.iter()
        .zip(&b)
        .map(|(&p, &q)| {
            if p != q {
                BACKDROP_CODE
            } else if let Some(r) = k.iter().position(|&v| v == p).filter(|&r| r != ROLE_BACKDROP) {
                r as u8
            } else {
                let i = lits.iter().position(|&v| v == p).unwrap_or_else(|| {
                    lits.push(p);
                    lits.len() - 1
                });
                (BACKDROP_CODE as usize + 1 + i) as u8
            }
        })
        .collect()
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for j in 0..4 {
            s.push(if j <= c.len() { T[(n >> (18 - 6 * j) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// The two preview screens: the main screen while transmitting on A, and the
/// app menu over the logo. Writes `out` as JSON.
pub fn write_role_maps(out: &str, logo_path: &str) {
    let logo = std::fs::read(logo_path).unwrap();
    assert_eq!(logo.len(), 160 * 128 * 2);
    let mut lits = Vec::new();
    let main = role_map(
        &|_| {
            crate::reset(0);
            let a = app::App { transmitting: true, mic: 255, busy: false, long_name: false, b_selected: false };
            ui::draw_main(crate::sim(), &a);
        },
        &logo,
        &mut lits,
    );
    let menu = role_map(
        &|l| {
            crate::reset(0);
            let mut m = crate::Menu { rows: crate::APPS, logo: l.to_vec(), cursor: None };
            ui::list::draw_list(crate::sim(), "MENU", &mut m, 2, false, &mut ui::list::Cache::new());
        },
        &logo,
        &mut lits,
    );
    // The scan screen, receiving on a named channel.
    let scan = role_map(
        &|_| {
            crate::reset(0);
            let a = app::App { transmitting: false, mic: 1, busy: false, long_name: true, b_selected: true };
            ui::scan::draw_scan(crate::sim(), &a, &mut ui::scan::Cache::new());
        },
        &logo,
        &mut lits,
    );
    // The logo's brightness per pixel, as backdrop.rs works it out (0..93).
    let bright: Vec<u8> = logo
        .chunks_exact(2)
        .map(|b| {
            let raw = u16::from_le_bytes([b[0], b[1]]);
            if raw == 0xFFFF { 0 } else { ((raw >> 11) + ((raw >> 6) & 0x1F) + (raw & 0x1F)) as u8 }
        })
        .collect();
    let lits: Vec<String> = lits.iter().map(|v| format!("\"{v:04X}\"")).collect();
    let json = format!(
        "{{\n\"note\": \"Made by the simulator (--rolemap) from the firmware's own drawing code. Each pixel: 0-28 theme role, 29 logo backdrop, 30+ fixed colour from lit.\",\n\"w\": 160, \"h\": 128,\n\"lit\": [{}],\n\"main\": \"{}\",\n\"menu\": \"{}\",\n\"scan\": \"{}\",\n\"logo\": \"{}\"\n}}\n",
        lits.join(", "),
        b64(&main),
        b64(&menu),
        b64(&scan),
        b64(&bright)
    );
    std::fs::write(out, json).unwrap();
    let _ = ui::theme::BLACK().into_storage();
    println!("wrote {out}");
}
