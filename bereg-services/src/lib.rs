//! Board catalog compiled from the step 5 board files.
//!
//! The host table, the H723 table, and the ESP32 table are one type. The executor
//! links [`HOST`]. A pin lists modes. It does not name an image, a role, or a binding.

#![no_std]

/// A mode a catalog pin can take.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Pwm,
    Gpio,
    Pdm,
    Reserved,
}

/// Electrical rest of a leasable pin. `Float` is a high-impedance input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Idle {
    Low,
    High,
    Float,
}

/// How image slots sit in flash. `compact` when the erase block is above 16 KB.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layout {
    PerImage,
    Compact,
}

/// One hardware counter. Its channels share `periods_us`.
///
/// Construct it with [`Timer::new`]. A timer with no periods does not compile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Timer {
    pub id: &'static str,
    pub periods_us: &'static [u32],
}

impl Timer {
    /// Refuse a timer the catalog does not allow.
    pub const fn new(id: &'static str, periods_us: &'static [u32]) -> Self {
        if periods_us.is_empty() {
            panic!("a timer lists periods");
        }
        Self { id, periods_us }
    }
}

/// One catalog pin.
///
/// Construct it with [`Pin::new`]. A struct literal outside this crate cannot
/// skip that check. `reserved` is the only mode on that pin, with no timer and no idle.
/// Every leasable pin has an idle level. A `pwm` pin also names a timer. The periods live on that timer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Pin {
    pub id: &'static str,
    pub modes: &'static [Mode],
    pub timer: Option<&'static str>,
    pub idle: Option<Idle>,
    pub pad: Option<&'static str>,
    pub header: Option<&'static str>,
    pub af: Option<u32>,
    pub channel: Option<u32>,
    pub speed: Option<&'static str>,
    pub function: Option<&'static str>,
    pub mics: &'static [u32],
    /// `"clock"` on the pin that drives the PDM clock. A data pin leaves this empty.
    pub role: Option<&'static str>,
    /// The clock pin a data pin uses.
    pub clock: Option<&'static str>,
    /// `"window"` when the pin keeps a sliding input history.
    pub input: Option<&'static str>,
    /// The period, in microseconds, that a window pin keeps.
    pub window_us: Option<u32>,
}

impl Pin {
    /// Refuse a row the catalog does not allow. The panic is a compile error
    /// when the call is in a const.
    pub const fn new(
        id: &'static str,
        modes: &'static [Mode],
        timer: Option<&'static str>,
        idle: Option<Idle>,
        pad: Option<&'static str>,
        header: Option<&'static str>,
        af: Option<u32>,
        channel: Option<u32>,
        speed: Option<&'static str>,
        function: Option<&'static str>,
        mics: &'static [u32],
        role: Option<&'static str>,
        clock: Option<&'static str>,
        input: Option<&'static str>,
        window_us: Option<u32>,
    ) -> Self {
        let pin = Self {
            id,
            modes,
            timer,
            idle,
            pad,
            header,
            af,
            channel,
            speed,
            function,
            mics,
            role,
            clock,
            input,
            window_us,
        };
        pin.check();
        pin
    }

    const fn is_pwm(&self) -> bool {
        let mut index = 0;
        while index < self.modes.len() {
            if matches!(self.modes[index], Mode::Pwm) {
                return true;
            }
            index += 1;
        }
        false
    }

    const fn check(&self) {
        if self.modes.is_empty() {
            panic!("a pin lists no mode");
        }
        let mut index = 0;
        let mut reserved = false;
        let mut pwm = false;
        let mut pdm = false;
        let mut gpio = false;
        while index < self.modes.len() {
            match self.modes[index] {
                Mode::Reserved => reserved = true,
                Mode::Pwm => pwm = true,
                Mode::Pdm => pdm = true,
                Mode::Gpio => gpio = true,
            }
            index += 1;
        }
        if reserved && (self.modes.len() != 1 || self.timer.is_some() || self.idle.is_some()) {
            panic!("reserved is the only mode, with no timer and no idle");
        }
        if !reserved && self.idle.is_none() {
            panic!("a leasable pin has idle");
        }
        if pwm && self.timer.is_none() {
            panic!("a pwm pin has a timer");
        }
        let clock_role = match self.role {
            Some(role) => {
                if !same(role, "clock") {
                    panic!("role is clock");
                }
                true
            }
            None => false,
        };
        if !pdm && (clock_role || self.clock.is_some()) {
            panic!("role and clock belong on a pdm pin");
        }
        if pdm && clock_role && self.clock.is_some() {
            panic!("a clock pin names no clock");
        }
        if pdm && !clock_role && self.clock.is_none() {
            panic!("a data pin names a clock");
        }
        let window = match self.input {
            Some(input) => {
                if !same(input, "window") {
                    panic!("input is window");
                }
                true
            }
            None => false,
        };
        if window {
            let period = match self.window_us {
                Some(period) => period,
                None => panic!("a window names its period"),
            };
            if period == 0 {
                panic!("a window names its period");
            }
        } else if self.window_us.is_some() {
            panic!("window_us belongs on a window");
        }
        if window && (reserved || clock_role || !(gpio || pdm)) {
            panic!("a window belongs on an input pin");
        }
    }
}

/// Flash the board file describes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Flash {
    pub device: &'static str,
    pub erase_bytes: u32,
    pub layout: Layout,
    pub bytes: Option<u32>,
    pub boot: Option<&'static str>,
    pub qspi: Option<bool>,
}

/// One compiled board file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Board {
    pub name: Option<&'static str>,
    pub mcu: Option<&'static str>,
    pub ram_bytes: u32,
    pub grant_cap: u32,
    pub flash: Flash,
    pub timers: &'static [Timer],
    pub pins: &'static [Pin],
}

impl Board {
    /// Refuse a pwm pin whose timer is not declared, and a repeated timer id.
    pub const fn new(
        name: Option<&'static str>,
        mcu: Option<&'static str>,
        ram_bytes: u32,
        grant_cap: u32,
        flash: Flash,
        timers: &'static [Timer],
        pins: &'static [Pin],
    ) -> Self {
        let mut index = 0;
        while index < timers.len() {
            let mut later = index + 1;
            while later < timers.len() {
                if same(timers[index].id, timers[later].id) {
                    panic!("a timer id is repeated");
                }
                later += 1;
            }
            index += 1;
        }
        let mut pin_index = 0;
        while pin_index < pins.len() {
            let pin = &pins[pin_index];
            if let Some(name) = pin.timer {
                if !timer_declared(timers, name) {
                    panic!("a pin names a timer that is not declared");
                }
            } else if pin.is_pwm() {
                panic!("a pwm pin names a timer");
            }
            if let Some(clock) = pin.clock {
                if !clock_declared(pins, clock) {
                    panic!("a data pin names a clock that is not declared");
                }
            }
            pin_index += 1;
        }
        Self {
            name,
            mcu,
            ram_bytes,
            grant_cap,
            flash,
            timers,
            pins,
        }
    }

    /// The timer with this id, when the catalog declares it.
    pub fn timer(&self, id: &str) -> Option<&Timer> {
        self.timers.iter().find(|timer| timer.id == id)
    }
}

const fn same(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

const fn clock_declared(pins: &[Pin], name: &str) -> bool {
    let mut index = 0;
    while index < pins.len() {
        if same(pins[index].id, name) {
            return match pins[index].role {
                Some(role) => same(role, "clock"),
                None => false,
            };
        }
        index += 1;
    }
    false
}

const fn timer_declared(timers: &[Timer], name: &str) -> bool {
    let mut index = 0;
    while index < timers.len() {
        if same(timers[index].id, name) {
            return true;
        }
        index += 1;
    }
    false
}

include!(concat!(env!("OUT_DIR"), "/boards.rs"));
