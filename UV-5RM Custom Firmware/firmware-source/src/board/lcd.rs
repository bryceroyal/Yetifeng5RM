use at32f421_pac as pac;

const CS_BIT: u32 = 1 << 2; // PB2
const RST_BIT: u32 = 1 << 12; // PB12
const DC_BIT: u32 = 1 << 14; // PB14

/// PB2/PB12/PB14 push-pull output, idle high (CS/RESET deasserted). PB13/
/// PB15 = SPI2_SCK/MOSI, AF0.
pub fn init_lcd_control_pins(gpiob: &pac::Gpiob) {
    gpiob.cfgr().modify(|_, w| unsafe {
        w.iomc2()
            .bits(0b01)
            .iomc12()
            .bits(0b01)
            .iomc13()
            .bits(0b10)
            .iomc14()
            .bits(0b01)
            .iomc15()
            .bits(0b10)
    });
    gpiob
        .muxh()
        .modify(|_, w| unsafe { w.muxh13().bits(0).muxh15().bits(0) });
    gpiob.scr().write(|w| unsafe { w.bits(CS_BIT | RST_BIT) });
}

pub fn set_lcd_cs(gpiob: &pac::Gpiob, high: bool) {
    if high {
        gpiob.scr().write(|w| unsafe { w.bits(CS_BIT) });
    } else {
        gpiob.clr().write(|w| unsafe { w.bits(CS_BIT) });
    }
}

pub fn set_lcd_dc(gpiob: &pac::Gpiob, data_mode: bool) {
    if data_mode {
        gpiob.scr().write(|w| unsafe { w.bits(DC_BIT) });
    } else {
        gpiob.clr().write(|w| unsafe { w.bits(DC_BIT) });
    }
}

pub fn set_lcd_reset(gpiob: &pac::Gpiob, high: bool) {
    if high {
        gpiob.scr().write(|w| unsafe { w.bits(RST_BIT) });
    } else {
        gpiob.clr().write(|w| unsafe { w.bits(RST_BIT) });
    }
}

// The backlight (PA4) is dimmed by PWM from TMR14 channel 1, which AT32F421
// AN0069 table 5 puts on PA4 as multiplexed function 4. 120 MHz / 60 = 2 MHz,
// / 100 = 20 kHz, above hearing. The duty is 0..=100; 100 is always on.
const BL_PERIOD: u16 = 100;
/// BRIGHT 1..=8, roughly even steps to the eye.
const BL_STEPS: [u8; 8] = [2, 4, 7, 12, 20, 32, 55, 100];
static mut BL_DUTY: u16 = BL_PERIOD;

fn tmr14() -> &'static pac::tmr14::RegisterBlock {
    unsafe { &*pac::Tmr14::ptr() }
}

pub fn init_lcd_backlight_pin(gpioa: &pac::Gpioa) {
    let t = tmr14();
    t.ctrl1().write(|w| w.tmren().clear_bit());
    t.div().write(|w| unsafe { w.div().bits(59) });
    t.pr().write(|w| unsafe { w.pr().bits(BL_PERIOD - 1) });
    t.c1dt().write(|w| unsafe { w.c1dt().bits(0) });
    // PWM mode A: high while the count is below C1DT.
    t.cm1_output().write(|w| unsafe { w.c1octrl().bits(6).c1oben().set_bit() });
    t.cctrl().write(|w| w.c1en().set_bit());
    t.swevt().write(|w| w.ovfswtr().set_bit());
    t.ctrl1().write(|w| w.prben().set_bit().tmren().set_bit());
    gpioa.muxl().modify(|_, w| unsafe { w.muxl4().bits(4) });
    gpioa.cfgr().modify(|_, w| unsafe { w.iomc4().bits(0b10) });
}

pub fn set_lcd_backlight(_gpioa: &pac::Gpioa, on: bool) {
    let d = if on { unsafe { BL_DUTY } } else { 0 };
    tmr14().c1dt().write(|w| unsafe { w.c1dt().bits(d) });
}

/// The backlight at `level`/256 of the BRIGHT setting, for fading it out.
pub fn set_lcd_backlight_scaled(level: u16) {
    let d = (unsafe { BL_DUTY } as u32 * level as u32 / 256) as u16;
    tmr14().c1dt().write(|w| unsafe { w.c1dt().bits(d) });
}

/// BRIGHT setting: 1..=8; anything else is full brightness. Takes effect
/// at once if the backlight is on.
pub fn set_lcd_brightness(level: u8) {
    let d = match level {
        1..=8 => BL_STEPS[level as usize - 1] as u16,
        _ => BL_PERIOD,
    };
    unsafe { BL_DUTY = d };
    let t = tmr14();
    if t.c1dt().read().c1dt().bits() != 0 {
        t.c1dt().write(|w| unsafe { w.c1dt().bits(d) });
    }
}
