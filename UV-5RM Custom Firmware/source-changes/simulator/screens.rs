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

    fn map(v: i32, a: i32, b: i32, c: i32, d: i32) -> i32 {
        (v - a) * (d - c) / (b - a) + c
    }

    pub fn s_meter_level_of(dbm: i32) -> u8 {
        let pos = (-dbm).clamp(53, 141);
        if pos >= 93 {
            map(pos, 141, 93, 1, 9).clamp(1, 9) as u8
        } else {
            (9 + map(pos, 93, 53, 0, 4).clamp(0, 4)) as u8
        }
    }

    /// The main screen's view of the radio.
    pub struct App {
        pub transmitting: bool,
        pub mic: u8,
    }

    impl App {
        pub fn audio_open(&self) -> bool { false }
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
        pub fn freq_input_digit(&self, _idx: usize) -> u8 { 0 }
        pub fn freq_input_len(&self) -> usize { 0 }
        pub fn is_key_locked(&self) -> bool { false }
        pub fn is_monitor(&self) -> bool { false }
        pub fn is_transmitting(&self) -> bool { self.transmitting }
        pub fn last_signal_peak(&self) -> Option<(usize, i32)> { None }
        pub fn last_signal_side(&self) -> Option<usize> { None }
        pub fn master_index(&self) -> usize { 0 }
        pub fn mic_level(&self) -> u8 { self.mic }
        pub fn no_channels_notice(&self) -> bool { false }
        pub fn power_save_active(&self) -> bool { false }
        pub fn rssi_dbm(&self) -> i32 { -120 }
        pub fn rssi_open(&self) -> bool { false }
        pub fn rx_blink_on(&self) -> bool { false }
        pub fn side_channel_num(&self, _i: usize) -> u16 { 0 }
        pub fn side_freq_dir(&self, _i: usize) -> u8 { 0 }
        pub fn side_freq_hz(&self, i: usize) -> u32 { [146_520_000, 162_550_000][i] }
        pub fn side_is_channel_mode(&self, i: usize) -> bool { i == 1 }
        pub fn side_modulation(&self, _i: usize) -> Modulation { Modulation::Fm }
        pub fn side_name_str(&self, i: usize) -> &str { ["", "WX1"][i] }
        pub fn side_offset_hz(&self, _i: usize) -> u32 { 0 }
        pub fn side_power(&self, i: usize) -> Power { [Power::High, Power::Low][i] }
        pub fn side_reversed(&self, _i: usize) -> bool { false }
        pub fn side_subaudio_rx(&self, _i: usize) -> SubAudio { SubAudio::None }
        pub fn side_subaudio_tx(&self, i: usize) -> SubAudio {
            if i == 0 { SubAudio::Ctcss(1000) } else { SubAudio::None }
        }
        pub fn side_tx_freq_hz(&self, i: usize) -> u32 { self.side_freq_hz(i) }
        pub fn side_wide_band(&self, i: usize) -> bool { i == 0 }
        pub fn s_meter_level(&self) -> u8 { 0 }
        pub fn s_meter_over_s9_dbm(&self) -> i32 { 0 }
        pub fn s_meter_s_number(&self) -> u8 { 0 }
        pub fn tx_elapsed_seconds(&self) -> u32 { 12 }
        pub fn tx_prohibited(&self) -> bool { false }
        pub fn vox_enabled(&self) -> bool { false }
        pub fn watching_index(&self) -> usize { 0 }
    }
}

pub mod device {
    pub mod radio {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Power { Low, Mid, High }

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
            let a = app::App { transmitting: true, mic: 255 };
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
        "{{\n\"note\": \"Made by the simulator (--rolemap) from the firmware's own drawing code. Each pixel: 0-28 theme role, 29 logo backdrop, 30+ fixed colour from lit.\",\n\"w\": 160, \"h\": 128,\n\"lit\": [{}],\n\"main\": \"{}\",\n\"menu\": \"{}\",\n\"logo\": \"{}\"\n}}\n",
        lits.join(", "),
        b64(&main),
        b64(&menu),
        b64(&bright)
    );
    std::fs::write(out, json).unwrap();
    let _ = ui::theme::BLACK().into_storage();
    println!("wrote {out}");
}
