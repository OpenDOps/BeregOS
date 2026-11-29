use bereg_services::{Idle, Mode, Pin};

const _: Pin = Pin::new(
    "b1",
    &[Mode::Gpio],
    None,
    Some(Idle::Float),
    None,
    None,
    None,
    None,
    None,
    None,
    &[],
    None,
    None,
    Some("window"),
    None,
);

fn main() {}
