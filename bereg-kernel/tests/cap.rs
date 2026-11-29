//! The cap is chosen at open. A datagram counts packets. A stream counts bytes.

use std::sync::{Mutex, MutexGuard};

use bereg_abi::{PollStatus, BYTE_CAP, PACKET_BYTES, SOCK_BAD_CAP, SOCK_FULL, SOCK_TOO_BIG};
use bereg_kernel::Loader;

/// The fixtures share statics. Tests in this file take the lock so those writes do not cross.
static FIXTURE: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    FIXTURE.lock().unwrap_or_else(|err| err.into_inner())
}

fn open_code(loader: &Loader, id: u32) -> i32 {
    loader.read(id, c"OS_APP_OPEN").expect("open result")
}

fn word(loader: &Loader, id: u32, symbol: &std::ffi::CStr) -> u32 {
    unsafe {
        loader
            .atomic_u32(id, symbol)
            .expect(symbol.to_str().unwrap_or("symbol"))
            .as_ref()
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// `kind`: 0 datagram, 1 stream, 2 kernel event. `cap_kind`: 0 packets, 1 bytes.
fn open_at(loader: &mut Loader, kind: u32, cap_kind: u32, limit: u32) -> u32 {
    let id = loader.load(env!("FIXTURE_CAP_A")).expect("image");
    assert!(loader.write(id, c"OS_APP_MODE", 0u32));
    assert!(loader.write(id, c"OS_APP_KIND", kind));
    assert!(loader.write(id, c"OS_APP_CAP_KIND", cap_kind));
    assert!(loader.write(id, c"OS_APP_CAP", limit));
    id
}

#[test]
fn wrong_cap_is_refused() {
    let _guard = lock();
    let cases = [
        (0, 1, 100u32),
        (1, 0, 4),
        (2, 1, 64),
        (0, 0, 0),
        (0, 0, 9),
        (1, 1, 0),
        (1, 1, BYTE_CAP + 1),
    ];
    for (kind, cap_kind, limit) in cases {
        let mut loader = Loader::new();
        let id = open_at(&mut loader, kind, cap_kind, limit);
        assert_eq!(loader.turn(), Some(PollStatus::Ready));
        assert_eq!(open_code(&loader, id), SOCK_BAD_CAP);
        assert_eq!(loader.socket_count(), 0);
        assert_eq!(loader.packet_free_count(), 8);
    }
}

#[test]
fn second_open_must_match_the_cap() {
    let _guard = lock();
    let mut loader = Loader::new();
    let first = open_at(&mut loader, 0, 0, 4);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert!(open_code(&loader, first) >= 0);
    assert_eq!(loader.socket_depth("motion.command"), Some(4));
    assert_eq!(loader.socket_cap_limit("motion.command"), Some(4));
    assert_eq!(loader.socket_counts_bytes("motion.command"), Some(false));

    let second = loader.load(env!("FIXTURE_CAP_B")).expect("second");
    assert!(loader.write(second, c"OS_APP_MODE", 0u32));
    assert!(loader.write(second, c"OS_APP_KIND", 0u32));
    assert!(loader.write(second, c"OS_APP_CAP_KIND", 1u32));
    assert!(loader.write(second, c"OS_APP_CAP", 100u32));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(open_code(&loader, second), SOCK_BAD_CAP);
    assert_eq!(loader.socket_count(), 1);
    assert_eq!(loader.socket_depth("motion.command"), Some(4));
    assert_eq!(loader.socket_held_bytes("motion.command"), Some(0));
    assert_eq!(loader.packet_free_count(), 8);
}

#[test]
fn stream_open_stores_the_byte_cap() {
    let _guard = lock();
    let mut loader = Loader::new();
    let id = open_at(&mut loader, 1, 1, BYTE_CAP);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert!(open_code(&loader, id) >= 0);
    assert_eq!(loader.socket_counts_bytes("camera.log"), Some(true));
    assert_eq!(loader.socket_cap_limit("camera.log"), Some(BYTE_CAP));
    assert_eq!(loader.socket_depth("camera.log"), None);
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(0));
    assert_eq!(loader.packet_free_count(), 8);
}

#[test]
fn stream_byte_cap_copies_until_the_cap() {
    let _guard = lock();
    let mut loader = Loader::new();
    let sender = open_at(&mut loader, 1, 1, BYTE_CAP);
    assert!(loader.write(sender, c"OS_APP_MODE", 1u32));
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(word(&loader, sender, c"OS_APP_SENT"), 1000);
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(BYTE_CAP));
    assert_eq!(loader.packet_free_count(), 5);
    assert_eq!(loader.socket_drops("camera.log"), Some(0));
    assert!(loader.queue().is_empty());

    assert_eq!(loader.try_send("camera.log", &[0x7F]), SOCK_FULL);
    assert_eq!(loader.socket_drops("camera.log"), Some(1));
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(BYTE_CAP));
    assert_eq!(loader.packet_free_count(), 5);
    assert!(loader.queue().is_empty());

    let reader = loader.load(env!("FIXTURE_CAP_B")).expect("reader");
    assert!(loader.write(reader, c"OS_APP_MODE", 2u32));
    assert!(loader.write(reader, c"OS_APP_KIND", 1u32));
    assert!(loader.write(reader, c"OS_APP_CAP_KIND", 1u32));
    assert!(loader.write(reader, c"OS_APP_CAP", BYTE_CAP));
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(word(&loader, reader, c"OS_APP_LEN"), 256);
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(BYTE_CAP - 256));
    assert_eq!(loader.queue().first().copied(), Some(sender));

    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(BYTE_CAP));
    assert_eq!(loader.packet_free_count(), 5);
    assert!(loader.queue().is_empty());
}

#[test]
fn byte_try_send_drops_when_the_chunk_does_not_fit() {
    let _guard = lock();
    let mut loader = Loader::new();
    let id = open_at(&mut loader, 1, 1, BYTE_CAP);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert!(open_code(&loader, id) >= 0);

    let too_wide = vec![0u8; BYTE_CAP as usize + 1];
    assert_eq!(loader.try_send("camera.log", &too_wide), SOCK_FULL);
    assert_eq!(loader.socket_drops("camera.log"), Some(1));
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(0));
    assert_eq!(loader.packet_free_count(), 8);

    assert_eq!(loader.try_send("camera.log", &[0x11; 1000]), 1000);
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(1000));
    assert_eq!(loader.packet_free_count(), 7);

    assert_eq!(loader.try_send("camera.log", &[0x22; 4000]), SOCK_FULL);
    assert_eq!(loader.socket_drops("camera.log"), Some(2));
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(1000));
    assert_eq!(loader.packet_free_count(), 7);

    assert_eq!(loader.try_send("camera.log", &[0x33; 3096]), 3096);
    assert_eq!(loader.socket_held_bytes("camera.log"), Some(BYTE_CAP));
    assert_eq!(loader.packet_free_count(), 5);
    assert_eq!(loader.socket_drops("camera.log"), Some(2));
}

#[test]
fn datagram_longer_than_a_packet_is_too_big() {
    let _guard = lock();
    let mut loader = Loader::new();
    let id = open_at(&mut loader, 0, 0, 4);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert!(open_code(&loader, id) >= 0);
    let big = vec![0u8; PACKET_BYTES + 1];
    assert_eq!(loader.try_send("motion.command", &big), SOCK_TOO_BIG);
    assert_eq!(loader.socket_drops("motion.command"), Some(0));
    assert_eq!(loader.socket_held_bytes("motion.command"), Some(0));
    assert_eq!(loader.packet_free_count(), 8);
    assert_eq!(loader.socket_count(), 1);
}
