#![no_std]
#![no_main]

mod app;
/// Small memory routines in place of the library's large ones.
#[path = "../tinymem.rs"]
mod tinymem;
mod board;
mod cps;
mod device;
mod drivers;
mod flash_map;
mod settings_map;
mod hal;
mod ui;

use at32f421_pac as pac;
use core::fmt::Write;
use cortex_m_rt::{entry, exception};
use panic_halt as _;

use device::radio::{
    AniConfig, ChannelConfig, Modulation, Power, Radio, SubAudio,
};
use drivers::fd6818b::Fd6818;
use drivers::norflash::NorFlash;
use hal::clock::{self, SCLK_HZ};

#[cfg_attr(not(debug_assertions), allow(dead_code))]
const BAUD: u32 = 115_200;
const CYCLES_PER_MS: u32 = SCLK_HZ / 1_000;

const TEST_FREQ_HZ: u32 = 439_500_000;
const WIDE_BAND: bool = true;

/// Only wakes the core from `hal::delay::sleep_ms`; the waiting is done there.
#[exception]
fn SysTick() {}

fn delay_ms(ms: u32) {
    cortex_m::asm::delay(ms.saturating_mul(CYCLES_PER_MS));
}

/// Serial diagnostics only ever run in a debug (`cargo build`, no
/// `--release`) image -- this board's 60K flash budget (`memory.x`) has no
/// room to spare for `core::fmt` formatting machinery in the shipped
/// release binary. Every call site uses this instead of `writeln!` directly
/// so the argument expressions (and any `{..}` formatting they pull in)
/// vanish entirely under `--release` rather than merely going silent.
macro_rules! dbg_println {
    ($serial:expr, $($arg:tt)*) => {{
        #[cfg(debug_assertions)]
        {
            writeln!($serial, $($arg)*).ok();
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = &$serial;
        }
    }};
}

struct Serial {
    usart1: pac::Usart1,
}

impl Serial {
    fn write_byte(&mut self, b: u8) {
        while self.usart1.sts().read().tdbe().bit_is_clear() {}
        self.usart1.dt().write(|w| unsafe { w.dt().bits(b as u16) });
    }
}

impl Write for Serial {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &b in s.as_bytes() {
            if b == b'\n' {
                self.write_byte(b'\r');
            }
            self.write_byte(b);
        }
        Ok(())
    }
}

impl Serial {
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    fn flush(&mut self) {
        while self.usart1.sts().read().tdc().bit_is_clear() {}
    }
}

fn check_power_off(
    gpiob: &pac::Gpiob,
    gpiof: &pac::Gpiof,
    serial: &mut Serial,
    app: &mut app::App<'_>,
    syst: &mut cortex_m::peripheral::SYST,
) {
    if !board::read_power_key(gpiob) {
        return;
    }
    delay_ms(50);
    if !board::read_power_key(gpiob) {
        return;
    }
    dbg_println!(serial, "power key: shutdown detected, dropping PF6 latch");
    #[cfg(debug_assertions)]
    serial.flush();
    app.radio_mut().rf_off(syst);
    app.save_channel_state();
    board::set_power_latch(gpiof, false);
    loop {
        cortex_m::asm::wfi();
    }
}

#[inline(never)]
/// Draws logo bands `from..to`, each `LOGO_CHUNK_ROWS` tall.
fn draw_boot_logo(
    display: &mut device::display::Display<'_>,
    app: &mut app::App<'_>,
    from: u16,
    to: u16,
) {
    let width = flash_map::BOOT_LOGO_WIDTH as u32;
    for band in from..to {
        let y0 = band * ui::boot::LOGO_CHUNK_ROWS;
        let mut chunk = [0u8; ui::boot::LOGO_CHUNK_BYTES];
        app.storage_mut().read_raw(
            flash_map::addr::BOOT_LOGO_ADDR + y0 as u32 * width * 2,
            &mut chunk,
        );
        ui::boot::draw_logo_chunk(display.as_draw_target(), y0, &chunk);
    }
}

/// Repaints the logo under a snowflake from the copy in flash.
fn restore_logo(
    display: &mut device::display::Display<'_>,
    app: &mut app::App<'_>,
    flake: &ui::boot::Flake,
) {
    let size = flake.size();
    let mut row = [0u8; 4];
    let bytes = &mut row[..size as usize * 2];
    for dy in 0..size {
        let y = flake.y() + dy;
        app.storage_mut().read_raw(
            flash_map::addr::BOOT_LOGO_ADDR
                + (y as u32 * flash_map::BOOT_LOGO_WIDTH as u32 + flake.x as u32) * 2,
            bytes,
        );
        ui::boot::draw_logo_rect(display.as_draw_target(), flake.x, y, size, 1, bytes);
    }
}

#[entry]
fn main() -> ! {
    ui::theme::reset();
    let dp = unsafe { pac::Peripherals::steal() };
    let mut cp = cortex_m::Peripherals::take().unwrap();

    cp.SYST.disable_interrupt();
    cp.SYST.disable_counter();
    let nvic = unsafe { &*cortex_m::peripheral::NVIC::PTR };
    for reg in nvic.icer.iter() {
        unsafe { reg.write(0xFFFF_FFFF) };
    }
    for reg in nvic.icpr.iter() {
        unsafe { reg.write(0xFFFF_FFFF) };
    }

    unsafe { cp.SCB.vtor.write(0x0800_1000) };

    // GPIOF clock for PF6 (power self-latch)
    dp.crm.ahben().modify(|_, w| w.gpiofen().set_bit());
    let _ = dp.crm.ahben().read();

    // PF6 = power self-latch, driven high
    board::init_power_latch_pin(&dp.gpiof);
    board::set_power_latch(&dp.gpiof, true);

    clock::configure_system_clock(&dp.crm, &dp.flash);

    // Remaining clocks: GPIOA/B/C + USART1 + SPI1 (calibration flash)
    dp.crm.ahben().modify(|_, w| {
        w.gpioaen()
            .set_bit()
            .gpioben()
            .set_bit()
            .gpiocen()
            .set_bit()
    });
    dp.crm.apb2en().modify(|_, w| {
        w.usart1en().set_bit().spi1en().set_bit().adcen().set_bit()
    });
    dp.crm
        .apb1en()
        .modify(|_, w| w.spi2en().set_bit().tmr14en().set_bit().tmr6en().set_bit());
    let _ = dp.crm.ahben().read();

    // PA0/PA1 analog mode for the VOX mic level / battery voltage ADC
    dp.gpioa
        .cfgr()
        .modify(|_, w| unsafe { w.iomc0().bits(0b11).iomc1().bits(0b11) });
    dp.gpioa
        .pull()
        .modify(|_, w| unsafe { w.pull0().bits(0b00).pull1().bits(0b00) });

    // TMR14 free-running 100us tick, backing `device::keypad::Keypad`'s
    // debounce/long-press/repeat timing (`hal/uptime.rs`).
    hal::uptime::init();

    // PB0 = power key / detect input
    board::init_power_key_pin(&dp.gpiob);

    // PA9 = USART1_TX (AF mux 1).
    board::init_debug_uart_tx_pin(&dp.gpioa);

    // PA10 = PTT, input with pull-up.
    board::init_ptt_rxd_pin(&dp.gpioa);

    // PA13/PA14 = TX/RX indicator LEDs
    board::init_tx_rx_led_pins(&dp.gpioa);
    board::set_tx_led(&dp.gpioa, false);
    board::set_rx_led(&dp.gpioa, false);

    // PB7 = audio amp enable, push-pull output, driven high (amp on) to start.
    board::init_speaker_switch_pin(&dp.gpiob);
    board::set_speaker_switch(&dp.gpiob, true);

    // RFIC bus pins.
    board::init_fd6818_pins(&dp.gpioa, &dp.gpioc);

    // Calibration flash: SPI1 master, mode 0, software CS, 8-bit frames,
    // ~3.4 MHz (SCLK_HZ / 32) -- plenty slow/safe for a JEDEC SPI-NOR read.
    board::init_norflash_pins(&dp.gpioa);
    dp.spi1.ctrl2().write(|w| w.mdiv3().clear_bit());
    dp.spi1.ctrl1().write(|w| unsafe {
        w.msten()
            .set_bit()
            .clkpha()
            .clear_bit()
            .clkpol()
            .clear_bit()
            .mdiv2_0()
            .bits(0b100)
            .ltf()
            .clear_bit()
            .swcsen()
            .set_bit()
            .swcsil()
            .set_bit()
            .fbn()
            .clear_bit()
            .spien()
            .set_bit()
    });

    board::init_lcd_control_pins(&dp.gpiob);
    board::init_lcd_backlight_pin(&dp.gpioa);
    dp.spi2.ctrl1().write(|w| unsafe {
        w.msten()
            .set_bit()
            .mdiv2_0()
            .bits(2)
            .swcsen()
            .set_bit()
            .swcsil()
            .set_bit()
    });
    dp.spi2.ctrl1().modify(|_, w| w.spien().set_bit());

    // Keypad matrix
    board::init_keypad_pins(&dp.gpiob);
    board::init_side_key2_pin(&dp.gpioa);

    // uart
    let div: u16 = 1042;
    dp.usart1.baudr().write(|w| unsafe { w.div().bits(div) });
    dp.usart1.ctrl1().write(|w| {
        w.uen()
            .set_bit()
            .rdbfien()
            .set_bit()
            .ten()
            .set_bit()
            .ren()
            .set_bit()
    });

    unsafe { cortex_m::peripheral::NVIC::unmask(pac::Interrupt::USART1) };
    unsafe { cortex_m::interrupt::enable() };

    let mut serial = Serial { usart1: dp.usart1 };
    dbg_println!(
        serial,
        "sclk={SCLK_HZ}Hz (HEXT+PLL, 16MHz crystal) baud={BAUD} div={div}"
    );

    let mut display = device::display::Display::new(&dp.gpiob, &dp.spi2);
    display.init(&mut cp.SYST);
    ui::boot::clear(display.as_draw_target());
    let backlight = device::display::Backlight::new(&dp.gpioa);
    dbg_println!(serial, "lcd: init done");

    let mut rfic = Fd6818::new(&dp.gpioa, &dp.gpioc);
    let chip_id = rfic.chip_id(&mut cp.SYST);
    dbg_println!(serial, "fd6818 chip id = {chip_id:#06x} (expect 0x4829)");

    rfic.init(&mut cp.SYST);
    dbg_println!(serial, "fd6818 init done");

    let norflash = NorFlash::new(&dp.gpioa, &dp.spi1);
    let mut storage = device::storage::Storage::new(norflash);
    if !storage.is_first_boot_done() {
        storage.first_boot_format();
        storage.mark_first_boot_done();
    }
    let mut flag_byte = [0u8; 1];
    storage.read_raw(flash_map::addr::PA_TABLE_BASE_HIGH, &mut flag_byte);
    let cal = storage.read_calibration();
    if flag_byte[0] != 0xFF {
        rfic.set_xtal_adjust(cal[6]);
        rfic.set_audio_calibration(cal[0], cal[1], cal[2], cal[3], cal[4]);
        rfic.set_squelch_cal(storage.read_squelch_cal());
    }
    dbg_println!(
        serial,
        "calibration {}",
        if flag_byte[0] != 0xFF {
            "applied"
        } else {
            "blank, using defaults"
        }
    );

    // AF response filter coefficients (REG 0x44/45/54/55/74/75): the 5RH's
    // calibration block has no AF-response entries, so this pushes the
    // driver's own default/"flat" table entry (db=0) instead of leaving
    // these at chip power-on-reset state.
    rfic.apply_af_calibration(&mut cp.SYST, 0, 0, 0, 0);

    let cfg = ChannelConfig {
        freq_hz: TEST_FREQ_HZ,
        tx_freq_hz: TEST_FREQ_HZ,
        wide_band: WIDE_BAND,
        power: Power::Low,
        subaudio_tx: SubAudio::None,
        subaudio_rx: SubAudio::None,
        modulation: Modulation::Fm,
    };

    // The ID itself comes from the settings (`flash_map::ani_id`), applied
    // with the rest of them in `App::new`.
    let ani = AniConfig::from_raw([0, 0, 0], 0);
    let radio = Radio::new(rfic, &dp.gpioa, &dp.gpiob, &dp.adc, cfg, ani);

    board::init_rda5807_scl_pin(&dp.gpioc);
    let fm_radio = device::fm_radio::FmRadio::new(&dp.gpioa, &dp.gpioc);

    let flashlight = device::flashlight::Flashlight::new(&dp.gpiof);
    let keypad = device::keypad::Keypad::new(&dp.gpioa, &dp.gpiob);
    dbg_println!(serial, "app: starting");

    let mut app = app::App::new(
        radio,
        chip_id,
        keypad,
        storage,
        flashlight,
        fm_radio,
        cfg,
        &mut cp.SYST,
    );
    app.init_battery_samples();
    app::overlay::load_theme(&mut app);

    // The diagnostic firmware: no boot logo, no UI, its own loop.
    #[cfg(feature = "diag")]
    {
        backlight.on();
        let (gpiob, gpiof) = (&dp.gpiob, &dp.gpiof);
        app::diag::run(
            &mut app,
            &mut cp.SYST,
            display.as_draw_target(),
            &|| {
                board::read_power_key(gpiob) && {
                    delay_ms(50);
                    board::read_power_key(gpiob)
                }
            },
            &|| board::set_power_latch(gpiof, false),
        );
    }

    // Logo boot: the logo, with snow falling over it through the hold below.
    const BANDS: u16 = flash_map::BOOT_LOGO_HEIGHT / ui::boot::LOGO_CHUNK_ROWS;
    let mut seed = hal::uptime::now32() | 1;
    // The hold is timed on the clock from here, logo drawing included:
    // each snow frame's flash reads and redraws take longer than its delay.
    let boot_start = hal::uptime::now32();
    backlight.on();
    draw_boot_logo(&mut display, &mut app, 0, BANDS);

    {
        let mut flakes = [ui::boot::Flake::spawn(&mut seed, true); ui::boot::FLAKES];
        for f in flakes.iter_mut() {
            *f = ui::boot::Flake::spawn(&mut seed, true);
        }
        // 1.5 s in 100 us ticks.
        while hal::uptime::now32().wrapping_sub(boot_start) < 15_000 {
            let frame_start = hal::uptime::now32();
            check_power_off(
                &dp.gpiob,
                &dp.gpiof,
                &mut serial,
                &mut app,
                &mut cp.SYST,
            );
            // Every flake's old spot first, so none paints over one already moved.
            for f in flakes.iter() {
                restore_logo(&mut display, &mut app, f);
            }
            for f in flakes.iter_mut() {
                f.fall(&mut seed);
                f.draw(display.as_draw_target());
            }
            // At most one frame per 30 ms, so flakes keep their speed.
            while hal::uptime::now32().wrapping_sub(frame_start) < 300 {}
        }
        for f in flakes.iter() {
            restore_logo(&mut display, &mut app, f);
        }
    }

    app.start_receiving(&mut cp.SYST);

    let mut ui_state = ui::UiState::new();
    // The panel sleeps while the backlight is out on the radio's own screens;
    // nothing is drawn then, and it wakes with a full redraw.
    let mut panel_asleep = false;
    // The switch-off effect in the backlight's last second; a key press or a
    // signal cancels it with a full redraw.
    let mut crt = ui::crt::Crt::new();
    let mut crt_on = false;

    let mut cps_handshake = cps::HandshakeDetector::new();

    // The 10 ms tasks (and every third of them, the 30 ms ones) run on the
    // clock, not on loop passes: their timers count calls, so they keep time
    // however long the loop sleeps.
    let mut block10_last = hal::uptime::now();
    let mut block10_count: u8 = 0;
    let mut real_tick10_last = hal::uptime::now();
    let mut overlay_tick_last = real_tick10_last;
    loop {
        check_power_off(
            &dp.gpiob,
            &dp.gpiof,
            &mut serial,
            &mut app,
            &mut cp.SYST,
        );
        app.poll_keys(&mut cp.SYST);

        if cps_handshake.poll() {
            cps::run_session(&mut app, &mut cp.SYST, &mut display);
        }

        if let Some(level) = app.radio_mut().poll_ptt() {
            app.set_ptt(&mut cp.SYST, level);
        }

        let _ = hal::uptime::now32();

        let elapsed10 = hal::uptime::now().wrapping_sub(real_tick10_last);
        if elapsed10 >= 100 {
            let n10 = elapsed10 / 100;
            real_tick10_last =
                real_tick10_last.wrapping_add(n10.wrapping_mul(100));
            app.poll_tot(&mut cp.SYST, n10);
            app.poll_clock(n10);
            app.poll_no_channels_notice(n10);
        }

        let running_app = matches!(app.mode(), app::Mode::External(_));

        let since10 = hal::uptime::now().wrapping_sub(block10_last);
        let due10 = since10 >= 100;
        if due10 {
            // On time: the next is due 10 ms after this one was. Over a
            // pass late (a long redraw): start again from now.
            block10_last = if since10 >= 200 {
                hal::uptime::now()
            } else {
                block10_last.wrapping_add(100)
            };
            block10_count = if block10_count >= 2 { 0 } else { block10_count + 1 };
        }
        let due30 = due10 && block10_count == 0;

        if !app.is_transmitting() && (!running_app || app::overlay::app_holds_rx()) {
            app.radio_mut().poll_tail_cut(&mut cp.SYST);
        }

        // Scanning: read the squelch and step on every pass, not only on the
        // 10 ms ones.
        if !due10 && app.scan_fast() {
            app.poll_squelch(&mut cp.SYST, 2);
            app.poll_scan(&mut cp.SYST);
        }

        if due10 {
            let rx_active = app.signal_busy();
            if !app.is_transmitting()
                && (!running_app || app::overlay::app_holds_rx())
            {
                app.poll_squelch(&mut cp.SYST, 2);
            }
            app.radio_mut().poll_auto_squelch(&mut cp.SYST);
            app.poll_dual_standby(&mut cp.SYST, rx_active);
            app.poll_priority(&mut cp.SYST, rx_active);
            app.poll_power_save(&mut cp.SYST);
            app.poll_auto_lock(&mut cp.SYST, rx_active);
            app.poll_backlight();
            app.poll_scan(&mut cp.SYST);

            if !app.power_save_active() {
                let mic = app.radio_mut().read_mic_level(&mut cp.SYST);
                app.set_mic_level(mic);
                app.poll_vox(&mut cp.SYST, mic, rx_active);
            }
            app.poll_battery();

            let now10 = hal::uptime::now();
            let dt10 = now10.wrapping_sub(overlay_tick_last);
            overlay_tick_last = now10;
            if matches!(app.mode(), app::Mode::External(_)) {
                app::overlay::tick(&mut app, &mut cp.SYST, dt10 as u32);
            }

            board::set_rx_led(&dp.gpioa, app.rx_heard() && !app.is_transmitting());
            board::set_tx_led(&dp.gpioa, app.is_transmitting());
            let light =
                app.backlight_should_be_on() || app::overlay::backlight_hold();
            let running_app = matches!(app.mode(), app::Mode::External(_));
            if panel_asleep && (light || running_app) {
                // Wake and redraw before the light comes on, so the old
                // picture never shows.
                display.as_draw_target().set_sleep(false);
                hal::delay::sleep_ms(&mut cp.SYST, 5);
                panel_asleep = false;
                ui_state = ui::UiState::new();
                ui::draw(&mut display, &mut app, &mut ui_state, &mut cp.SYST);
            } else if !panel_asleep && !light && !running_app {
                display.as_draw_target().set_sleep(true);
                panel_asleep = true;
            }
            let fade = if running_app || app::overlay::backlight_hold() {
                None
            } else {
                app.backlight_fade()
            };
            if crt_on && fade.is_none() {
                crt_on = false;
                crt = ui::crt::Crt::new();
                if light {
                    ui_state = ui::UiState::new();
                }
            }
            match fade {
                Some(e) => {
                    crt_on = true;
                    board::set_lcd_backlight_scaled(ui::crt::backlight(e));
                }
                None => backlight_set(&dp.gpioa, light),
            }
        }

        if due30 {
            if !app.is_transmitting()
                && !app.power_save_is_asleep()
                && !running_app
                && !app.scan_fast()
            {
                let rssi = app.radio_mut().rssi(&mut cp.SYST);
                app.set_rssi_raw(rssi as u8);
            }
            let g = unsafe { core::mem::take(&mut drivers::st7735::GAMMA_REQ) };
            if g != 0 {
                display.as_draw_target().set_gamma_curve(g - 1);
            }
            if crt_on {
                if let Some(e) = app.backlight_fade() {
                    ui::crt::frame(display.as_draw_target(), e, &mut crt);
                }
            } else if !panel_asleep {
                ui::draw(&mut display, &mut app, &mut ui_state, &mut cp.SYST);
            }
        }

        if app.scan_fast() {
            // Scanning: spend the pause checking the scan, so a hop happens
            // the moment it is due rather than up to 2 ms later.
            let t0 = hal::uptime::now32();
            while app.scan_fast() && hal::uptime::now32().wrapping_sub(t0) < 20 {
                app.poll_scan(&mut cp.SYST);
            }
        } else if panel_asleep
            && !running_app
            && !app.is_transmitting()
            && !app.rssi_open()
            && !app.audio_open()
        {
            // Idle with the screen dark: sleep until the next 10 ms tasks
            // instead of waking every 2 ms (5x fewer wake-ups). Keys, PTT
            // and the serial cable answer within 10 ms; serial input is
            // buffered by its interrupt meanwhile.
            let left = 100u16.saturating_sub(hal::uptime::now().wrapping_sub(block10_last));
            hal::delay::sleep_ms(&mut cp.SYST, ((left as u32 + 9) / 10).max(1));
        } else {
            hal::delay::sleep_ms(&mut cp.SYST, 2);
        }
    }
}

fn backlight_set(gpioa: &pac::Gpioa, on: bool) {
    board::set_lcd_backlight(gpioa, on);
}
