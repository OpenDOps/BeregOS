use bereg_services::{Board, Flash, Idle, Layout, Mode, Pin, Timer};

const _: Board = Board::new(
    None,
    None,
    1024,
    512,
    Flash {
        device: "file",
        erase_bytes: 4096,
        layout: Layout::PerImage,
        bytes: None,
        boot: None,
        qspi: None,
    },
    &[Timer::new("tim1", &[20000])],
    &[Pin::new(
        "timx.ch1",
        &[Mode::Pwm],
        Some("missing"),
        Some(Idle::Low),
        None,
        None,
        None,
        None,
        None,
        None,
        &[],
        None,
        None,
        None,
        None,
    )],
);

fn main() {}
