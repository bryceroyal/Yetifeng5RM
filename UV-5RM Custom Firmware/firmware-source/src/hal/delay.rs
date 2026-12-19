use cortex_m::peripheral::syst::SystClkSource;
use cortex_m::peripheral::SYST;

pub const SYSCLK_HZ: u32 = super::clock::SCLK_HZ;

pub fn ms(syst: &mut SYST, ms: u32) {
    let reload = SYSCLK_HZ / 1000 - 1;
    syst.set_clock_source(SystClkSource::Core);
    syst.set_reload(reload);
    for _ in 0..ms {
        syst.clear_current();
        syst.enable_counter();
        while !syst.has_wrapped() {}
        syst.disable_counter();
    }
}

/// Waits `ms` with the core asleep: SysTick wakes it when the time is up.
/// Other interrupts (the CPS serial port) may wake it early; it goes back to
/// sleep until the full time has passed. Peripherals, timers and the
/// backlight PWM keep running, so nothing else notices. Saves the current a
/// busy-wait at 120 MHz would burn.
pub fn sleep_ms(syst: &mut SYST, ms: u32) {
    let reload = (SYSCLK_HZ / 1000).saturating_mul(ms).clamp(1, 0x00FF_FFFF) - 1;
    syst.set_clock_source(SystClkSource::Core);
    syst.set_reload(reload);
    syst.clear_current();
    let _ = syst.has_wrapped(); // clear a stale COUNTFLAG
    syst.enable_interrupt();
    syst.enable_counter();
    loop {
        // Masked, so SysTick can't fire between the check and the sleep:
        // a pending interrupt still ends WFI, then runs once unmasked.
        cortex_m::interrupt::disable();
        if syst.has_wrapped() {
            unsafe { cortex_m::interrupt::enable() };
            break;
        }
        cortex_m::asm::wfi();
        unsafe { cortex_m::interrupt::enable() };
    }
    syst.disable_interrupt();
    syst.disable_counter();
}

pub fn us(syst: &mut SYST, us: u32) {
    let cycles_per_us = SYSCLK_HZ / 1_000_000;
    let reload = cycles_per_us.saturating_mul(us).max(1) - 1;
    syst.set_clock_source(SystClkSource::Core);
    syst.set_reload(reload);
    syst.clear_current();
    syst.enable_counter();
    while !syst.has_wrapped() {}
    syst.disable_counter();
}
