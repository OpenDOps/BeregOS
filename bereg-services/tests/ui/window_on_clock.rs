use bereg_services::{Idle, Mode, Pin};

const _: Pin = Pin::new(
    "mic.clk",
    &[Mode::Pdm],
    None,
    Some(Idle::Float),
    None,
    None,
    None,
    None,
    None,
    None,
    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    Some("clock"),
    None,
    Some("window"),
    Some(20000),
);

fn main() {}
