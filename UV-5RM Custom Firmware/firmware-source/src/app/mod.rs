mod convert;
mod input;
mod keyfn;
mod keys;
mod launcher;
mod modes;
pub(crate) mod overlay;
mod scan;
mod settings;
mod side;
mod side_ops;
mod tx;

use convert::*;
use input::*;

use crate::device::flashlight::Flashlight;
use crate::device::fm_radio::FmRadio;
use crate::device::keypad::Keypad;
use crate::device::radio::{
    BandLock, ChannelConfig, Modulation, Power, Radio, RogerTone, SubAudio,
};
use crate::device::storage::Storage;
use crate::flash_map::{self, addr};
use cortex_m::peripheral::SYST;

pub const FIRMWARE_VERSION: &str = env!("GIT_VERSION");

const STEP_LIST_DECI_HZ: [u32; 9] =
    [250, 500, 625, 1000, 1250, 2000, 2500, 5000, 10000];
const DEFAULT_STEP_INDEX: u8 = 3;

const MAX_CHANNEL_NUM: u16 = 999;

const VFO_INPUT_DIGITS: usize = 6;
const CHANNEL_INPUT_DIGITS: usize = 3;

const DUAL_STANDBY_HOLD_TICKS: u16 = 10;
const TICKS_PER_SECOND: u16 = 100;

const NO_CHANNELS_HOLD_TICKS: u16 = 200;

/// RX indicator blink: on and off for this long each, in 100 us clock ticks (0.5 s).
const RX_BLINK_HALF_TICKS: u32 = 5_000;

const DTMF_DIAL_MAX_DIGITS: usize = 16;

const POWER_SAVE_IDLE_TICKS: u16 = 1000;
const POWER_SAVE_AWAKE_TICKS: u16 = 10;
/// Battery readings: once a second idle, every 20 ms while transmitting, and
/// a half-second pause after a transmission for the cells to recover.
const BATTERY_IDLE_TICKS: u8 = 100;
const BATTERY_TX_TICKS: u8 = 2;
const BATTERY_RECOVER_TICKS: u8 = 50;
/// Idle, the shown voltage changes only when the average moves this much.
const BATTERY_HYST_CV: u16 = 2;
/// Each wake first takes a quick look: if the signal level is clearly below
/// the squelch after this long, it goes straight back to sleep instead of
/// staying up the full `POWER_SAVE_AWAKE_TICKS`.
const POWER_SAVE_QUICK_TICKS: u16 = 3;
/// How far below the squelch's close threshold still counts as "maybe a
/// signal" for the quick look; generous, since a miss costs a whole sleep.
const POWER_SAVE_QUICK_MARGIN: u16 = 10;
/// Longest sleep per SAVE level, in 10 ms ticks: 100 ms to 1.6 s.
const POWER_SAVE_SLEEP_TICKS: [u16; 7] = [0, 10, 20, 30, 40, 80, 160];
/// With the backlight always on, the sleep reaches its longest after this.
const POWER_SAVE_RAMP_DEFAULT_TICKS: u16 = 3000;

/// ABR: seconds the backlight stays on after the last activity, by setting
/// (0 = always on).
const BACKLIGHT_SECS: [u8; 9] = [0, 5, 10, 15, 20, 30, 60, 90, 120];

fn backlight_ticks(setting: u8) -> u16 {
    BACKLIGHT_SECS[(setting as usize).min(BACKLIGHT_SECS.len() - 1)] as u16 * 100
}

/// TODO: calibrate per band
const RSSI_DBM_BASE: i16 = 160 + 10;

pub fn rssi_raw_to_dbm(raw: u16) -> i32 {
    raw as i32 - RSSI_DBM_BASE as i32
}

pub use crate::ui::rx_meter::{
    level_of as s_meter_level_of, over_s9_of as s_meter_over_s9_of,
    s_number_of as s_meter_s_number_of,
};

pub const BATTERY_CAL_REFERENCE_CV: u16 = 760;

const VOX_THRESHOLD_TABLE: [u8; 11] =
    [127, 52, 62, 72, 84, 95, 106, 117, 125, 132, 140];
const VOX_TX_HYSTERESIS: u8 = 8;
const VOX_HOLD_AFTER_RX_TICKS: u8 = 150;
const VOX_HOLD_AFTER_KEY_TICKS: u8 = 40;
const VOX_HOLD_AFTER_TX_FAIL_TICKS: u8 = 120;
const VOX_HOLD_AFTER_PTT_TICKS: u8 = 100;

const RTONE_HZ_DIV_10: [u16; 4] = [100, 145, 175, 210];

// Mode
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Standby,
    AppMenu,
    Scan,
    ModeMenu,
    RangeInput,
    /// running external app from spi flash
    External(u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChVfoMode {
    Vfo,
    Channel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChannelDisplayMode {
    Frequency,
    Name,
    NameFreq,
}

pub struct App<'a> {
    pub radio: Radio<'a>,
    chip_id: u16,
    keypad: Keypad<'a>,
    storage: Storage<'a>,
    flashlight: Flashlight<'a>,
    mode: Mode,
    sides: [side::Side; 2],
    settings: flash_map::Settings,
    launcher_index: usize,
    chan_mode: u8,
    /// Name and short name of the selected band, read once when it's chosen.
    band_label: [u8; modes::BAND_LABEL],
    mode_menu_index: usize,
    range_lo_hz: u32,
    range_hi_hz: u32,
    range_stage: u8,
    range_err: bool,

    master: usize,
    watching: usize,
    last_signal_side: Option<usize>,

    last_signal_peak: Option<(u8, u8)>,
    signal_held: bool,

    /// Digits typed on the main screen (frequency or channel number) or in
    /// the custom range: the same entry apps use.
    input: bf5rh_abi::FreqEntry,
    key_lock: bool,
    transmitting: bool,
    tx_prohibited: bool,
    dual_standby: bool,
    dual_hold_ticks: u16,
    tot_ticks: u16,
    /// 10 ms ticks the audio has been open, for the RX timer.
    rx_ticks: u32,

    key_idle_ticks: u16,
    vox_det_dly: u8,
    vox_work_dly: u8,
    vox_active: bool,
    rtone_sounding: bool,
    rtone_self_keyed: bool,

    /// Ticks remaining to show the "NO CHANNELS" overlay after a VFO/Channel
    /// toggle finds nothing programmed. 0 = not showing.
    no_channels_ticks: u16,
    /// Runtime "current call target" override:
    /// sticky across PTTs, set by a 3-digit manual DTMF dial, cleared
    /// whenever the active channel changes. Falls back to the side's own
    /// `ani_target` (a contact-table index) when `None`.
    ani_target_override: Option<[u8; 3]>,
    /// `Some` while the standby DTMF dial input box (`*` key) is open;
    /// `None` the rest of the time (normal standby display).
    dtmf_dial: Option<DigitInput<DTMF_DIAL_MAX_DIGITS>>,

    battery_cal: [u8; addr::DEV_BATT_LEN],
    battery_bars: u8,
    battery_samples: [u16; 8],
    battery_sample_idx: usize,
    /// The reading on screen, after averaging and the dead band.
    battery_shown: u16,
    /// The latest average, before the dead band.
    battery_avg: u16,
    /// 10 ms ticks until the next reading.
    battery_tick: u8,
    /// 0: the next reading restarts the average.
    battery_fill: u8,
    /// Whether the readings are the fast transmit ones.
    battery_tx: bool,

    rssi_raw: u8,
    mic_level: u8,

    channel_display_mode: ChannelDisplayMode,

    power_save: bool,
    ps_asleep: bool,
    /// The current wake is still the quick look.
    ps_quick: bool,
    /// Ticks since the last key press or signal, for the sleep ramp.
    ps_quiet_ticks: u16,
    ps_idle_ticks: u16,
    ps_cycle_ticks: u16,

    bl_idle_ticks: u16,

    scan: scan::ScanState,

    /// fm radio chip drvier
    /// keep for overlay::api_fm_*
    fm_radio: FmRadio<'a>,

    /// UTC seconds since 2000-01-01T00:00:00Z, `abi::UTC_NOT_SET` until
    /// somebody sets it
    utc_secs: u32,
    /// 10ms ticks not yet carried into `utc_secs`.
    utc_frac: u16,
}

impl<'a> App<'a> {
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    pub fn new(
        mut radio: Radio<'a>,
        chip_id: u16,
        keypad: Keypad<'a>,
        mut storage: Storage<'a>,
        flashlight: Flashlight<'a>,
        fm_radio: FmRadio<'a>,
        default_cfg: ChannelConfig,
        syst: &mut SYST,
    ) -> Self {
        let vfo_payload = storage.load_vfo_raw();
        let settings = storage
            .load_settings()
            .unwrap_or(flash_map::Settings::DEFAULT);
        let battery_cal = storage.read_battery_calibration();

        let mut sides = [
            side::Side {
                vfo_chan: ChVfoMode::Vfo,
                channel_num: 0,
                freq_step: DEFAULT_STEP_INDEX,
                rx_freq_hz: default_cfg.freq_hz,
                tx_freq_hz: default_cfg.tx_freq_hz,
                freq_dir: 0,
                offset_hz: 0,
                reversed: false,
                rx_only: false,
                ani_target: None,
                scramble: 0,
                busy_lock: false,
                cfg: default_cfg,
                name: [0; 12],
                vfo_backup: side::VfoBackup {
                    rx_freq_hz: default_cfg.freq_hz,
                    freq_dir: 0,
                    offset_hz: 0,
                    wide_band: default_cfg.wide_band,
                    power: default_cfg.power,
                    subaudio_tx: default_cfg.subaudio_tx,
                    subaudio_rx: default_cfg.subaudio_rx,
                    ani_target: None,
                    scramble: 0,
                    busy_lock: false,
                },
            },
            side::Side {
                vfo_chan: ChVfoMode::Vfo,
                channel_num: 0,
                freq_step: DEFAULT_STEP_INDEX,
                rx_freq_hz: default_cfg.freq_hz,
                tx_freq_hz: default_cfg.tx_freq_hz,
                freq_dir: 0,
                offset_hz: 0,
                reversed: false,
                rx_only: false,
                ani_target: None,
                scramble: 0,
                busy_lock: false,
                cfg: default_cfg,
                name: [0; 12],
                vfo_backup: side::VfoBackup {
                    rx_freq_hz: default_cfg.freq_hz,
                    freq_dir: 0,
                    offset_hz: 0,
                    wide_band: default_cfg.wide_band,
                    power: default_cfg.power,
                    subaudio_tx: default_cfg.subaudio_tx,
                    subaudio_rx: default_cfg.subaudio_rx,
                    ani_target: None,
                    scramble: 0,
                    busy_lock: false,
                },
            },
        ];

        if let Some(buf) = vfo_payload {
            for (half, s) in sides.iter_mut().enumerate() {
                let bytes: [u8; addr::VFO_SIZE as usize] = buf[half
                    * addr::VFO_SIZE as usize
                    ..(half + 1) * addr::VFO_SIZE as usize]
                    .try_into()
                    .unwrap();
                let vfo = flash_map::VfoMode::from_bytes(&bytes);
                if vfo.freq_deci_hz() != 0 {
                    s.load_vfo(&vfo);
                }
            }
        }

        // Restore each side's last active mode (VFO vs Channel) + modulation
        if let Some(state) = storage.load_channel_state() {
            for (half, s) in sides.iter_mut().enumerate() {
                let is_channel = state[half * 3] != 0;
                let num = u16::from_le_bytes([
                    state[half * 3 + 1],
                    state[half * 3 + 2],
                ])
                .min(MAX_CHANNEL_NUM);
                if is_channel && !storage.is_channel_empty(num) {
                    let ch = storage.read_channel(num);
                    s.load_channel(num, &ch);
                }
                // Channels take their modulation from their band.
                if s.vfo_chan == ChVfoMode::Vfo {
                    s.cfg.modulation = modulation_from_raw(state[6 + half]);
                }
            }
        }

        // First power-on: open on channel 1 rather than a bare VFO.
        if storage.load_channel_state().is_none()
            && !storage.is_channel_empty(0)
        {
            let ch = storage.read_channel(0);
            for s in sides.iter_mut() {
                s.load_channel(0, &ch);
            }
        }

        let (chan_mode, range_lo_hz, range_hi_hz) = modes::restore(&settings, &mut storage);
        let band_label = modes::band_label(&mut storage, chan_mode).unwrap_or([0; modes::BAND_LABEL]);

        radio.set_frequency(sides[0].cfg.freq_hz);
        radio.set_tx_frequency(sides[0].cfg.tx_freq_hz);
        radio.set_power(sides[0].cfg.power);
        radio.set_subaudio_tx(sides[0].cfg.subaudio_tx);
        radio.set_subaudio_rx(sides[0].cfg.subaudio_rx);
        radio.set_modulation(sides[0].cfg.modulation);
        radio.set_scramble_value(sides[0].scramble);

        let mut app = App {
            radio,
            chip_id,
            keypad,
            storage,
            mode: Mode::Standby,
            sides,
            settings,
            launcher_index: 0,
            chan_mode,
            band_label,
            mode_menu_index: 0,
            range_lo_hz,
            range_hi_hz,
            range_stage: 0,
            range_err: false,
            master: 0,
            watching: 0,
            last_signal_side: None,
            last_signal_peak: None,
            signal_held: false,
            input: bf5rh_abi::FreqEntry::new(VFO_INPUT_DIGITS as u8, 3),
            key_lock: false,
            transmitting: false,
            tx_prohibited: false,
            flashlight,
            dual_standby: settings.dual_standby,
            dual_hold_ticks: DUAL_STANDBY_HOLD_TICKS,
            tot_ticks: 0,
            rx_ticks: 0,
            key_idle_ticks: 0,
            vox_det_dly: 0,
            vox_work_dly: 0,
            vox_active: false,
            rtone_sounding: false,
            rtone_self_keyed: false,
            no_channels_ticks: 0,
            ani_target_override: None,
            dtmf_dial: None,
            battery_cal,
            battery_bars: 4,
            battery_samples: [0; 8],
            battery_sample_idx: 0,
            battery_shown: 0,
            battery_avg: 0,
            battery_tick: 0,
            battery_fill: 0,
            battery_tx: false,
            rssi_raw: 0,
            mic_level: 0,
            channel_display_mode: channel_display_mode_from_u8(
                settings.channel_display_mode,
            ),
            power_save: false,
            ps_asleep: false,
            ps_quick: false,
            ps_quiet_ticks: 0,
            ps_idle_ticks: POWER_SAVE_IDLE_TICKS,
            ps_cycle_ticks: 0,
            bl_idle_ticks: backlight_ticks(settings.backlight_time),
            scan: scan::ScanState::new(),
            fm_radio,
            utc_secs: bf5rh_abi::UTC_NOT_SET,
            utc_frac: 0,
        };
        scan::clear_floors();
        app.apply_settings_to_hw(syst);
        app
    }

    pub(crate) fn apply_settings_to_hw(&mut self, syst: &mut SYST) {
        let s = self.settings;
        self.radio.set_sql_level(syst, s.sql_level);
        self.radio.set_tail_elimination(s.tail_elimination);
        self.radio.set_rptrl(s.rptrl);
        self.radio.set_beeps_enabled(s.beeps_switch);
        self.radio.set_mic_gain_setting(s.boot_text_line2[10]);
        // Settings byte 67: 1 turns RX de-emphasis off; anything else leaves it on.
        self.radio.set_rx_deemph(s.boot_text_line2[11] != 1);
        // Byte 69: BRIGHT 1..=8 (else full). Byte 70: CONTRAST 1..=4, darkest
        // to lightest: the panel's gamma curves 1, 2, 3, then 0 (its default,
        // also used for any other value). Sent from the main loop.
        crate::board::set_lcd_brightness(s.boot_text_line2[13]);
        let c = s.boot_text_line2[14];
        let curve = if (1..=3).contains(&c) { c } else { 0 };
        unsafe { crate::drivers::st7735::GAMMA_REQ = curve + 1 };
        self.radio.set_roger_tone(RogerTone::from_u8(s.roger_tone));
        self.radio.set_rit_offset(s.rit_offset as i32 * 10);
        self.radio
            .set_tx_allowed(BandLock::from_u8(s.band_lock).tx_ranges());
        self.set_dual_standby(syst, s.dual_standby);
        self.set_channel_display_mode(channel_display_mode_from_u8(
            s.channel_display_mode,
        ));
    }

    // UTC wall clock
    pub fn utc_secs(&self) -> u32 {
        self.utc_secs
    }

    pub fn set_utc_secs(&mut self, secs: u32) {
        self.utc_secs = secs;
        self.utc_frac = 0;
    }

    /// `ticks` is 10ms units, same cadence as `poll_tot`. An unset clock stays
    /// unset rather than counting up from the epoch.
    pub fn poll_clock(&mut self, ticks: u16) {
        if self.utc_secs == bf5rh_abi::UTC_NOT_SET {
            return;
        }
        self.utc_frac += ticks;
        while self.utc_frac >= 100 {
            self.utc_frac -= 100;
            self.utc_secs = self.utc_secs.wrapping_add(1);
        }
    }

    // dual standby
    pub fn set_dual_standby(&mut self, syst: &mut SYST, enabled: bool) {
        self.dual_standby = enabled;
        self.dual_hold_ticks = DUAL_STANDBY_HOLD_TICKS;

        // force radio to watch current master side
        if !enabled && self.watching != self.master {
            self.watching = self.master;
            self.apply_watching_to_radio(syst);
        }
    }

    pub fn poll_dual_standby(&mut self, syst: &mut SYST, signal_present: bool) {
        if signal_present {
            self.last_signal_side = Some(self.watching);
        }
        if signal_present
            && !self.radio.is_monitor()
            && !matches!(self.mode, Mode::External(_))
        {
            let peak = match self.last_signal_peak {
                Some((_, peak)) if self.signal_held => peak.max(self.rssi_raw),
                _ => self.rssi_raw,
            };
            self.last_signal_peak = Some((self.watching as u8, peak));
            self.signal_held = true;
        } else {
            self.signal_held = false;
        }
        if !self.dual_standby || self.mode != Mode::Standby || self.transmitting
        {
            return;
        }
        if self.power_save {
            return;
        }
        if self.radio.is_monitor() {
            if self.watching != self.master {
                self.watching = self.master;
                self.apply_watching_to_radio(syst);
            }
            self.dual_hold_ticks = DUAL_STANDBY_HOLD_TICKS;
            return;
        }
        if signal_present {
            self.dual_hold_ticks = DUAL_STANDBY_HOLD_TICKS;
            return;
        }
        if self.dual_hold_ticks > 0 {
            self.dual_hold_ticks -= 1;
            return;
        }
        self.dual_hold_ticks = DUAL_STANDBY_HOLD_TICKS;
        self.watching = 1 - self.watching;
        self.apply_watching_to_radio(syst);
    }

    /// Tunes the receiver to the master side. `new` only loads the config, so
    /// without this the chip stays untuned after power-on until something else
    /// (a key, a menu, a power-save wake) happens to call `enter_rx`.
    pub fn start_receiving(&mut self, syst: &mut SYST) {
        self.sync_watching_to_master(syst);
    }

    fn note_power_save_activity(&mut self, syst: &mut SYST) {
        if self.ps_asleep {
            self.radio.enter_rx(syst);
            self.ps_asleep = false;
        }
        self.power_save = false;
        self.ps_idle_ticks = POWER_SAVE_IDLE_TICKS;
        self.ps_cycle_ticks = 0;
        self.ps_quiet_ticks = 0;
    }

    /// This sleep's length: it ramps from the shortest (100 ms) when power
    /// save starts to the SAVE level's longest by the time the backlight
    /// goes out, so a busy channel stays responsive and a quiet one sips.
    fn power_save_sleep_ticks(&self) -> u16 {
        let level = (self.settings.save_level as usize).min(POWER_SAVE_SLEEP_TICKS.len() - 1);
        let max = POWER_SAVE_SLEEP_TICKS[level] as u32;
        let min = (POWER_SAVE_SLEEP_TICKS[1] as u32).min(max);
        let end = match backlight_ticks(self.settings.backlight_time) as u32 {
            0 => POWER_SAVE_RAMP_DEFAULT_TICKS as u32,
            t => t,
        };
        let start = POWER_SAVE_IDLE_TICKS as u32;
        let q = self.ps_quiet_ticks as u32;
        if end <= start || q >= end {
            return max as u16;
        }
        (min + (max - min) * q.saturating_sub(start) / (end - start)) as u16
    }

    fn reset_power_save(&mut self, syst: &mut SYST) {
        self.note_power_save_activity(syst);
    }

    pub fn power_save_is_asleep(&self) -> bool {
        self.ps_asleep
    }

    pub fn poll_power_save(&mut self, syst: &mut SYST) {
        if self.settings.save_level == 0
            || self.mode != Mode::Standby
            || self.transmitting
        {
            if self.ps_idle_ticks != POWER_SAVE_IDLE_TICKS || self.ps_asleep {
                self.note_power_save_activity(syst);
            }
            return;
        }

        if !self.ps_asleep
            && (self.radio.rssi_open() || self.radio.audio_is_open())
        {
            self.power_save = false;
            self.ps_idle_ticks = POWER_SAVE_IDLE_TICKS;
            self.ps_cycle_ticks = 0;
            self.ps_quiet_ticks = 0;
            return;
        }

        self.ps_quiet_ticks = self.ps_quiet_ticks.saturating_add(1);
        if self.ps_idle_ticks > 0 {
            self.ps_idle_ticks -= 1;
            return;
        }

        self.power_save = true;
        if self.ps_cycle_ticks > 0 {
            self.ps_cycle_ticks -= 1;
            return;
        }

        if self.ps_asleep {
            self.radio.enter_rx(syst);
            self.ps_asleep = false;
            self.ps_quick = true;
            self.ps_cycle_ticks = POWER_SAVE_QUICK_TICKS;
        } else if self.ps_quick
            && self.radio.rssi_maybe_signal(syst, POWER_SAVE_QUICK_MARGIN)
        {
            // Something near the squelch: stay up the full window so the
            // debounced squelch can open on it.
            self.ps_quick = false;
            self.ps_cycle_ticks = POWER_SAVE_AWAKE_TICKS - POWER_SAVE_QUICK_TICKS;
        } else {
            // About to sleep: if dual-standby is on, hand the *next* wake
            // to the other side. Only the cached config is pushed here,
            // the side we just woke up on already got its fair squelch
            // check during the awake window that's ending now.
            if self.dual_standby {
                self.watching = 1 - self.watching;
                self.push_watching_config();
            }
            self.radio.rf_sleep(syst);
            self.ps_asleep = true;
            self.ps_cycle_ticks = self.power_save_sleep_ticks();
        }
    }

    // backlight
    fn note_backlight_activity(&mut self) {
        self.bl_idle_ticks = backlight_ticks(self.settings.backlight_time);
    }

    pub fn poll_backlight(&mut self) {
        if self.radio.audio_is_open() {
            self.note_backlight_activity();
            self.rx_ticks = self.rx_ticks.saturating_add(1);
        } else {
            self.rx_ticks = 0;
        }
        if self.bl_idle_ticks > 0 {
            self.bl_idle_ticks -= 1;
        }
    }

    /// Ticks into the switch-off effect, during the backlight's last
    /// `ui::crt::TICKS`; never while transmitting or with the light always on.
    pub fn backlight_fade(&self) -> Option<u16> {
        let t = crate::ui::crt::TICKS;
        (!self.transmitting
            && self.settings.backlight_time != 0
            && self.bl_idle_ticks > 0
            && self.bl_idle_ticks <= t)
            .then(|| t - self.bl_idle_ticks)
    }

    pub fn backlight_should_be_on(&self) -> bool {
        self.transmitting
            || self.settings.backlight_time == 0
            || self.bl_idle_ticks > 0
    }

    // persistence
    /// Saves each side in VFO mode. A side showing a channel keeps its
    /// stored VFO (its own frequency isn't a VFO one) and only its step.
    fn save_vfo(&mut self) {
        let old = self.storage.load_vfo_raw();
        let mut buf = old.unwrap_or([0u8; 64]);
        for (half, s) in self.sides.iter().enumerate() {
            let rec = &mut buf[half * 32..(half + 1) * 32];
            if matches!(s.vfo_chan, ChVfoMode::Vfo) || old.is_none() {
                rec.copy_from_slice(&s.to_vfo_bytes());
            } else {
                rec[19] = s.freq_step;
            }
        }
        if old != Some(buf) {
            self.storage.save_vfo_raw(&buf);
        }
    }

    fn save_settings(&mut self) {
        self.storage.save_settings(&self.settings);
    }

    pub fn save_channel_state(&mut self) {
        let mut buf = [0u8; 8];
        for (half, s) in self.sides.iter().enumerate() {
            buf[half * 3] = matches!(s.vfo_chan, ChVfoMode::Channel) as u8;
            let bytes = s.channel_num.to_le_bytes();
            buf[half * 3 + 1] = bytes[0];
            buf[half * 3 + 2] = bytes[1];
            buf[6 + half] = modulation_to_raw(s.cfg.modulation);
        }
        self.storage.save_channel_state(&buf);
    }

    pub(super) fn refresh_channel_display(&mut self, num: u16) {
        side_ops::refresh_channel_display(self, num);
    }

    fn load_channel_num(&mut self, num: u16) {
        side_ops::load_channel_num(self, num);
    }

    fn sync_watching_to_master(&mut self, syst: &mut SYST) {
        side_ops::sync_watching_to_master(self, syst);
    }

    // radio sync
    fn push_watching_config(&mut self) {
        side_ops::push_watching_config(self);
    }

    fn apply_watching_to_radio(&mut self, syst: &mut SYST) {
        side_ops::apply_watching_to_radio(self, syst);
    }

    // frequency / channel stepping
    fn step(&mut self, syst: &mut SYST, up: bool) {
        side_ops::step(self, syst, up);
    }

    fn commit_input(&mut self, syst: &mut SYST) {
        side_ops::commit_input(self, syst);
    }

    fn toggle_vfo_channel(&mut self, syst: &mut SYST) {
        side_ops::toggle_vfo_channel(self, syst);
    }

    fn switch_side(&mut self, syst: &mut SYST) {
        side_ops::switch_side(self, syst);
    }

    fn toggle_reverse(&mut self, syst: &mut SYST) {
        side_ops::toggle_reverse(self, syst);
    }

    fn toggle_power(&mut self, syst: &mut SYST) {
        side_ops::toggle_power(self, syst);
    }

    fn toggle_wide_narrow(&mut self, syst: &mut SYST) {
        side_ops::toggle_wide_narrow(self, syst);
    }

    fn toggle_modulation(&mut self, syst: &mut SYST) {
        side_ops::toggle_modulation(self, syst);
    }

    fn commit_side_change(&mut self, syst: &mut SYST) {
        side_ops::commit_side_change(self, syst);
    }

    // auto-lock
    fn reset_key_idle(&mut self) {
        self.key_idle_ticks = self.settings.key_auto_lock as u16 * 50;
    }

    pub fn poll_auto_lock(&mut self, syst: &mut SYST, rx_active: bool) {
        if self.settings.key_auto_lock == 0
            || self.key_lock
            || self.mode != Mode::Standby
            || self.transmitting
            || rx_active
        {
            return;
        }
        if self.key_idle_ticks > 0 {
            self.key_idle_ticks -= 1;
            if self.key_idle_ticks == 0 {
                self.key_lock = true;
                self.radio.play_beep(syst);
            }
        }
    }

    // VOX
    pub fn poll_vox(
        &mut self,
        syst: &mut SYST,
        mic_level: u8,
        rx_active: bool,
    ) {
        if self.vox_det_dly > 0 {
            self.vox_det_dly -= 1;
        }
        if self.vox_work_dly > 0 {
            self.vox_work_dly -= 1;
        }
        if !self.settings.vox_switch {
            return;
        }
        if self.mode != Mode::Standby || (!self.transmitting && rx_active) {
            self.vox_det_dly = VOX_HOLD_AFTER_RX_TICKS;
            return;
        }
        if self.vox_det_dly != 0 {
            return;
        }

        let level = self.settings.vox_level.clamp(1, 9) as usize;
        let mut threshold = VOX_THRESHOLD_TABLE[level];
        if self.transmitting {
            threshold = threshold.saturating_sub(VOX_TX_HYSTERESIS);
        }

        if mic_level > threshold {
            self.vox_work_dly = 50 + self.settings.vox_delay.min(15) * 10;
            if !self.transmitting {
                self.set_ptt(syst, true);
                if self.transmitting {
                    self.vox_active = true;
                } else {
                    self.vox_det_dly = VOX_HOLD_AFTER_TX_FAIL_TICKS;
                    self.vox_work_dly = 0;
                }
            }
        }
        if self.vox_active && self.vox_work_dly == 0 {
            self.vox_active = false;
            self.set_ptt(syst, false);
        }
    }

    // battery
    /// Called every 10 ms. Idle, the battery is read once a second and shown
    /// as the average of the last 8 readings, changing only when it moves by
    /// `BATTERY_HYST_CV`: a steady display. While transmitting it's read every
    /// 20 ms and shown as the average of the last 4, so the voltage sag under
    /// load shows live. Switching between the two starts the average afresh.
    pub fn poll_battery(&mut self) {
        let tx = self.transmitting;
        if tx != self.battery_tx {
            self.battery_tx = tx;
            self.battery_fill = 0;
            // After a transmission, let the cells recover briefly first.
            self.battery_tick = if tx { 0 } else { BATTERY_RECOVER_TICKS };
        }
        if self.battery_tick > 0 {
            self.battery_tick -= 1;
            return;
        }
        self.battery_tick = if tx { BATTERY_TX_TICKS } else { BATTERY_IDLE_TICKS };
        let raw12 = self.radio.read_battery_raw();
        if self.battery_fill == 0 {
            self.battery_samples = [raw12; 8];
        } else {
            self.battery_samples[self.battery_sample_idx] = raw12;
        }
        self.battery_sample_idx = (self.battery_sample_idx + 1) & 7;
        let n = if tx { 4 } else { 8 };
        let mut sum = 0u32;
        for k in 1..=n {
            sum += self.battery_samples[(self.battery_sample_idx + 8 - k) & 7] as u32;
        }
        let avg = (sum / n as u32) as u16;
        self.battery_avg = avg;
        let moved = self.raw_to_cv(avg).abs_diff(self.raw_to_cv(self.battery_shown));
        if tx || self.battery_fill == 0 || moved >= BATTERY_HYST_CV {
            self.set_battery_shown(avg);
        }
        self.battery_fill = 1;
    }

    pub fn init_battery_samples(&mut self) {
        let raw12 = self.radio.read_battery_raw();
        self.battery_samples = [raw12; 8];
        self.battery_sample_idx = 0;
        self.battery_fill = 1;
        self.battery_tick = BATTERY_IDLE_TICKS;
        self.battery_avg = raw12;
        self.set_battery_shown(raw12);
    }

    fn set_battery_shown(&mut self, raw12: u16) {
        self.battery_shown = raw12;
        let raw = (raw12 >> 4) as u8;
        let t = &self.battery_cal;
        self.battery_bars = if raw > t[5] {
            4
        } else if raw > t[4] {
            3
        } else if raw > t[3] {
            2
        } else if raw > t[2] {
            1
        } else {
            0
        };
    }

    fn raw_to_cv(&self, raw12: u16) -> u16 {
        (raw12 as u32 * BATTERY_CAL_REFERENCE_CV as u32
            / self.settings.battery_cal_raw.max(1) as u32) as u16
    }

    /// The averaged battery reading, raw 12-bit, without the display's dead
    /// band (SETTINGS calibrates against it).
    pub fn battery_raw12_avg(&self) -> u16 {
        self.battery_avg
    }

    pub fn battery_bars(&self) -> u8 {
        self.battery_bars
    }

    pub fn battery_voltage_cv(&self) -> u16 {
        self.raw_to_cv(self.battery_shown)
    }

    pub fn set_rssi_raw(&mut self, val: u8) {
        self.rssi_raw = val;
    }

    /// The squelch for the meter, in dBm (0 = none): where it opens, and
    /// AUTO's noise floor.
    pub fn squelch_marks_dbm(&self) -> (i16, i16) {
        let (open, floor) = self.radio.squelch_marks();
        let dbm = |r: u8| if r == 0 { 0 } else { r as i16 - RSSI_DBM_BASE };
        (dbm(open), dbm(floor))
    }

    pub fn rssi_dbm(&self) -> i32 {
        rssi_raw_to_dbm(self.rssi_raw as u16)
    }

    pub fn last_signal_peak(&self) -> Option<(usize, i32)> {
        self.last_signal_peak
            .map(|(side, raw)| (side as usize, rssi_raw_to_dbm(raw as u16)))
    }

    pub fn s_meter_level(&self) -> u8 {
        s_meter_level_of(self.rssi_dbm())
    }

    pub fn s_meter_s_number(&self) -> u8 {
        s_meter_s_number_of(self.rssi_dbm())
    }

    pub fn s_meter_over_s9_dbm(&self) -> i32 {
        s_meter_over_s9_of(self.rssi_dbm())
    }

    pub fn mic_level(&self) -> u8 {
        self.mic_level
    }

    pub fn set_mic_level(&mut self, level: u8) {
        self.mic_level = level;
    }

    pub fn poll_no_channels_notice(&mut self, ticks: u16) {
        self.no_channels_ticks = self.no_channels_ticks.saturating_sub(ticks);
    }

    pub fn no_channels_notice(&self) -> bool {
        self.no_channels_ticks > 0
    }


    pub fn rx_blink_on(&self) -> bool {
        (crate::hal::uptime::now32() / RX_BLINK_HALF_TICKS).is_multiple_of(2)
    }

    // key dispatch
    pub fn poll_keys(&mut self, syst: &mut SYST) {
        self.keypad.poll(syst);
        while let Some(ev) = self.keypad.pop_event() {
            keys::dispatch(self, syst, ev);
        }
    }

    pub fn launcher_index(&self) -> usize {
        self.launcher_index
    }

    pub fn launcher_item_count(&self) -> usize {
        launcher::total_item_count()
    }

    pub fn launcher_label_at(
        &mut self,
        index: usize,
        w: &mut dyn crate::ui::Sink,
    ) {
        launcher::label_at(self, index, w);
    }

    pub fn launcher_available_at(&mut self, index: usize) -> bool {
        launcher::is_available_at(self, index)
    }

    pub fn chip_id(&self) -> u16 {
        self.chip_id
    }

    // PTT
    pub fn set_ptt(&mut self, syst: &mut SYST, pressed: bool) {
        tx::set_ptt(self, syst, pressed);
    }

    pub fn poll_tot(&mut self, syst: &mut SYST, ticks: u16) {
        tx::poll_tot(self, syst, ticks);
    }

    // getters
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn is_transmitting(&self) -> bool {
        self.transmitting
    }
    pub fn tx_prohibited(&self) -> bool {
        self.tx_prohibited
    }

    pub fn is_key_locked(&self) -> bool {
        self.key_lock
    }
    pub fn vox_enabled(&self) -> bool {
        self.settings.vox_switch
    }
    pub fn master_index(&self) -> usize {
        self.master
    }
    pub fn master_freq_hz(&self) -> u32 {
        self.sides[self.master].cfg.freq_hz
    }
    pub fn watching_freq_hz(&self) -> u32 {
        self.sides[self.watching].cfg.freq_hz
    }
    pub fn watching_channel_num(&self) -> u16 {
        self.sides[self.watching].channel_num
    }
    pub fn watching_is_channel_mode(&self) -> bool {
        self.sides[self.watching].vfo_chan == ChVfoMode::Channel
    }
    pub fn side_freq_hz(&self, index: usize) -> u32 {
        self.sides[index].cfg.freq_hz
    }
    pub fn side_tx_freq_hz(&self, index: usize) -> u32 {
        self.sides[index].cfg.tx_freq_hz
    }
    pub fn side_is_channel_mode(&self, index: usize) -> bool {
        self.sides[index].vfo_chan == ChVfoMode::Channel
    }
    pub fn side_channel_num(&self, index: usize) -> u16 {
        self.sides[index].channel_num
    }
    pub fn side_subaudio_rx(&self, index: usize) -> SubAudio {
        self.sides[index].cfg.subaudio_rx
    }
    pub fn side_subaudio_tx(&self, index: usize) -> SubAudio {
        self.sides[index].cfg.subaudio_tx
    }
    pub fn side_power(&self, index: usize) -> Power {
        self.sides[index].cfg.power
    }
    pub fn side_modulation(&self, index: usize) -> Modulation {
        self.sides[index].cfg.modulation
    }
    pub fn side_wide_band(&self, index: usize) -> bool {
        self.sides[index].cfg.wide_band
    }
    pub fn side_reversed(&self, index: usize) -> bool {
        self.sides[index].reversed
    }
    /// Repeater shift direction: 0 = off/simplex, 1 = `+`, 2 = `-`.
    pub fn side_freq_dir(&self, index: usize) -> u8 {
        self.sides[index].shift_dir_offset().0
    }
    pub fn side_step_deci_hz(&self, index: usize) -> u32 {
        self.sides[index].step_deci_hz()
    }
    pub fn side_offset_hz(&self, index: usize) -> u32 {
        self.sides[index].shift_dir_offset().1
    }
    /// Trimmed channel name, `""` in VFO mode or for an unnamed channel.
    pub fn side_name_str(&self, index: usize) -> &str {
        channel_name_str(&self.sides[index].name)
    }
    pub fn watching_index(&self) -> usize {
        self.watching
    }
    pub fn last_signal_side(&self) -> Option<usize> {
        self.last_signal_side
    }
    pub fn radio_mut(&mut self) -> &mut Radio<'a> {
        &mut self.radio
    }
    pub fn storage_mut(&mut self) -> &mut Storage<'a> {
        &mut self.storage
    }
    pub fn settings(&self) -> &flash_map::Settings {
        &self.settings
    }
    pub fn fm_radio_mut(&mut self) -> &mut FmRadio<'a> {
        &mut self.fm_radio
    }
    pub fn poll_squelch(&mut self, syst: &mut SYST, db: u8) {
        self.radio.poll_squelch(syst, db);
    }

    pub fn poll_scan(&mut self, syst: &mut SYST) {
        scan::poll(self, syst);
    }
    pub fn scan_fast(&self) -> bool {
        scan::fast(self)
    }
    pub fn scan_speed_name(&self) -> &'static str {
        scan::speed_name(self)
    }
    pub fn scan_rate10(&self) -> u16 {
        scan::rate10(self)
    }
    pub fn scan_direction_up(&self) -> bool {
        scan::direction_up(self)
    }
    pub fn rssi_open(&self) -> bool {
        self.radio.rssi_open()
    }
    pub fn audio_open(&self) -> bool {
        self.radio.audio_is_open()
    }
    pub fn is_monitor(&self) -> bool {
        self.radio.is_monitor()
    }
    pub fn dual_standby_enabled(&self) -> bool {
        self.dual_standby
    }
    pub fn power_save_active(&self) -> bool {
        self.power_save
    }
    /// The status corner's timer: how long the current transmission (true)
    /// or reception (false) has lasted, in seconds; None when neither.
    pub fn talk_timer(&self) -> Option<(bool, u32)> {
        if self.transmitting {
            Some((true, self.tx_elapsed_seconds()))
        } else if self.rx_ticks > 0 {
            Some((false, self.rx_ticks / 100))
        } else {
            None
        }
    }

    pub fn tx_elapsed_seconds(&self) -> u32 {
        self.tot_ticks as u32 / TICKS_PER_SECOND as u32
    }
    pub fn channel_display_mode(&self) -> ChannelDisplayMode {
        self.channel_display_mode
    }
    pub fn set_channel_display_mode(&mut self, mode: ChannelDisplayMode) {
        self.channel_display_mode = mode;
    }

    pub fn freq_input_len(&self) -> usize {
        if matches!(self.sides[self.master].vfo_chan, ChVfoMode::Vfo) {
            self.input.len as usize
        } else {
            0
        }
    }

    pub fn freq_input_digit(&self, idx: usize) -> u8 {
        self.input.digits[idx]
    }

    pub fn channel_input_len(&self) -> usize {
        if matches!(self.sides[self.master].vfo_chan, ChVfoMode::Channel) {
            self.input.len as usize
        } else {
            0
        }
    }

    pub fn dtmf_dial_active(&self) -> bool {
        self.dtmf_dial.is_some()
    }

    pub fn dtmf_dial_len(&self) -> usize {
        self.dtmf_dial.as_ref().map_or(0, |d| d.len)
    }

    pub fn dtmf_dial_digit(&self, idx: usize) -> u8 {
        self.dtmf_dial.as_ref().map_or(0, |d| d.digits[idx])
    }

    pub fn dtmf_dial_capacity(&self) -> usize {
        DTMF_DIAL_MAX_DIGITS
    }
}

pub(crate) use modes::{band_count, band_label, label_str, menu_row, BAND_NAME};
