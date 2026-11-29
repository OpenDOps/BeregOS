//! Step 3 substep 9. The port latches one sample and `try_send`s it. The image is not polled.

use std::sync::atomic::Ordering;

use bereg_abi::PollStatus;
use bereg_kernel::Loader;

fn word(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(Ordering::Relaxed)
    }
}

fn bytes(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> [u8; 4] {
    word(loader, id, symbol).to_le_bytes()
}

#[test]
fn kernel_event_wakes_the_waiter() {
    let mut loader = Loader::new();
    let image = loader.load(env!("FIXTURE_KEVENT")).expect("image");
    let sample = [0xA1, 0xB2, 0xC3, 0xD4];
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert!(!loader.queue().contains(&image));
    assert_eq!(loader.polls(image), Some(1));
    let calls = loader.entry_calls();
    assert_eq!(loader.append_sample("sensor.temp", &sample), 4);
    assert_eq!(loader.entry_calls(), calls);
    assert_eq!(loader.polls(image), Some(1));
    assert_eq!(loader.queue().first().copied(), Some(image));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, image, c"OS_APP_LEN"), 4);
    assert_eq!(bytes(&loader, image, c"OS_APP_RX"), sample);
}
