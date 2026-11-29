//! Step 5 descriptor gates. The three board files compile into one table type.
//! The fixture header lists modes and no catalog id.

use core::mem::size_of;

use bereg_abi::{AppCtx, AppHeader, PinNeed, PollStatus, ABI_VERSION, MAGIC, PIN_GPIO, PIN_PWM};
use bereg_services::{Idle, Layout, Mode, Pin, Timer, ESP32, H723, HOST};

const HOST_SRC: &str = include_str!("../../docs/step5/host.board.toml");
const H723_SRC: &str = include_str!("../../docs/step5/stm32h723.board.toml");
const ESP32_SRC: &str = include_str!("../../docs/step5/esp32.board.toml");

static NEEDS: [PinNeed; 3] = [
    PinNeed { mode: PIN_PWM },
    PinNeed { mode: PIN_PWM },
    PinNeed { mode: PIN_GPIO },
];

extern "C" fn unused(_ctx: *mut AppCtx) -> PollStatus {
    PollStatus::Ready
}

static HEADER: AppHeader = AppHeader {
    magic: MAGIC,
    abi: ABI_VERSION,
    grant_bytes: 4096,
    window_bytes: 0,
    entry: unused,
    pin_count: 3,
    pins: NEEDS.as_ptr(),
};

#[test]
fn catalog_is_the_file() {
    assert_eq!(HOST.ram_bytes, 16384);
    assert_eq!(HOST.grant_cap, 8192);
    assert_eq!(HOST.pins.len(), 4);
    expect_timer(&HOST.timers[0], "tim1", &[20000, 5000]);
    expect_timer(&HOST.timers[1], "tim4", &[20000, 5000]);
    expect_timer(&HOST.timers[2], "tim3", &[20000]);
    expect(&HOST.pins[0], "tim1.ch1", "tim1");
    expect(&HOST.pins[1], "tim4.ch4", "tim4");
    expect(&HOST.pins[2], "tim4.ch3", "tim4");
    expect(&HOST.pins[3], "tim3.ch1", "tim3");
    names_no_image(HOST_SRC);
}

#[test]
fn board_files_match_the_modes() {
    for board in [&H723, &ESP32] {
        let mut pwm = 0;
        for pin in board.pins {
            if !pin.modes.contains(&Mode::Pwm) {
                continue;
            }
            pwm += 1;
            assert!(pin.modes.contains(&Mode::Pwm), "{}", pin.id);
            assert_eq!(pin.idle, Some(Idle::Low), "{}", pin.id);
            assert!(pin.pad.is_some(), "{}", pin.id);
            let timer = board.timer(pin.timer.unwrap()).unwrap();
            if pin.id == "tim1.ch1" || pin.id == "ledc0" {
                assert_eq!(timer.periods_us, &[20000, 5000], "{}", pin.id);
            } else {
                assert_eq!(timer.periods_us, &[20000], "{}", pin.id);
            }
        }
        assert_eq!(pwm, 4);
    }
    for pin in H723.pins {
        if pin.modes.contains(&Mode::Reserved) {
            continue;
        }
        let idle = match pin.id {
            "ld1" | "ld2" | "ld3" => Idle::Low,
            "b1" | "usb.dm" | "usb.dp" | "mic.clk" | "mic.d1" | "mic.d2" | "mic.d3"
            | "mic.d4" | "mic.d5" => Idle::Float,
            _ => Idle::Low,
        };
        assert_eq!(pin.idle, Some(idle), "{}", pin.id);
        if pin.id == "mic.clk" {
            assert_eq!(pin.role, Some("clock"), "{}", pin.id);
            assert!(pin.clock.is_none(), "{}", pin.id);
        } else if pin.id.starts_with("mic.d") {
            assert!(pin.role.is_none(), "{}", pin.id);
            assert_eq!(pin.clock, Some("mic.clk"), "{}", pin.id);
        }
    }
    assert!(HOST.pins.iter().all(|pin| pin.pad.is_none()));
    for src in [HOST_SRC, H723_SRC, ESP32_SRC] {
        names_no_image(src);
    }
}

#[test]
fn layout_follows_the_erase() {
    assert_eq!(HOST.flash.erase_bytes, 4096);
    assert_eq!(HOST.flash.layout, Layout::PerImage);
    assert_eq!(ESP32.flash.erase_bytes, 4096);
    assert_eq!(ESP32.flash.layout, Layout::PerImage);
    assert_eq!(H723.flash.erase_bytes, 131072);
    assert_eq!(H723.flash.layout, Layout::Compact);
    assert_eq!(H723.flash.qspi, Some(false));
}

#[test]
fn reserved_pin_lists_only_reserved() {
    for board in [&H723, &ESP32] {
        let reserved: Vec<&Pin> = board
            .pins
            .iter()
            .filter(|pin| pin.modes.contains(&Mode::Reserved))
            .collect();
        assert!(!reserved.is_empty());
        for pin in reserved {
            assert_eq!(pin.modes, &[Mode::Reserved], "{}", pin.id);
            assert!(pin.timer.is_none(), "{}", pin.id);
            assert!(pin.idle.is_none(), "{}", pin.id);
        }
    }
}

#[test]
fn image_lists_modes_only() {
    assert_eq!(size_of::<PinNeed>(), 4);
    assert_eq!(HEADER.pin_count, 3);
    let modes = unsafe { core::slice::from_raw_parts(HEADER.pins, HEADER.pin_count as usize) };
    assert_eq!(modes[0].mode, PIN_PWM);
    assert_eq!(modes[1].mode, PIN_PWM);
    assert_eq!(modes[2].mode, PIN_GPIO);
}

fn expect(pin: &Pin, id: &str, timer: &str) {
    assert_eq!(pin.id, id);
    assert_eq!(pin.modes, &[Mode::Pwm, Mode::Gpio]);
    assert_eq!(pin.timer, Some(timer));
    assert_eq!(pin.idle, Some(Idle::Low));
    assert_eq!(HOST.timer(timer).unwrap().id, timer);
}

fn expect_timer(timer: &Timer, id: &str, periods: &[u32]) {
    assert_eq!(timer.id, id);
    assert_eq!(timer.periods_us, periods);
}

/// A board file names pins and modes. The assignment lives in the kernel's row.
fn names_no_image(src: &str) {
    for line in src.lines() {
        let code = line.split('#').next().unwrap().trim();
        assert!(!code.contains("[[assign]]"), "{line}");
        assert!(!code.contains("[[binding]]"), "{line}");
        assert!(!code.contains("bindings"), "{line}");
        assert!(!code.contains("image ="), "{line}");
        if code.contains("role =") {
            assert!(code.contains("role = \"clock\""), "{line}");
        }
    }
}
