use bereg_services::{Idle, Mode, Pin};

const _: Pin = Pin::new(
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
    None,
    None,
    None,
);

fn main() {}
