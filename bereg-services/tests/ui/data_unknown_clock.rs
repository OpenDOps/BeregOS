use bereg_services::{Board, Flash, Idle, Layout, Mode, Pin};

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
    &[],
    &[Pin::new(
        "mic.d1",
        &[Mode::Pdm],
        None,
        Some(Idle::Float),
        None,
        None,
        None,
        None,
        None,
        None,
        &[1, 2],
        None,
        Some("missing"),
        None,
        None,
    )],
);

fn main() {}
