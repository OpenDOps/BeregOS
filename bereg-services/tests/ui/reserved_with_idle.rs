use bereg_services::{Idle, Mode, Pin};

const _: Pin = Pin::new(
    "held",
    &[Mode::Reserved],
    None,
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
);

fn main() {}
