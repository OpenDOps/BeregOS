//! Step 2 substep 5. One image, polled by the executor. The test drives the clock.

use bereg_abi::{PollStatus, ABI_VERSION};
use bereg_kernel::{AppReport, Loader};

fn stack_pointer() -> usize {
    let sp: usize;
    unsafe {
        #[cfg(target_arch = "aarch64")]
        core::arch::asm!("mov {}, sp", out(reg) sp, options(nostack, preserves_flags));
        #[cfg(target_arch = "x86_64")]
        core::arch::asm!("mov {}, rsp", out(reg) sp, options(nostack, preserves_flags));
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
        {
            sp = 0;
        }
    }
    sp
}

fn report(loader: &Loader, id: u32) -> AppReport {
    loader.read(id, c"OS_APP_REPORT").expect("report")
}

#[test]
fn poll_returns_on_sleep() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_SLEEP_PENDING")).expect("image");
    let before = stack_pointer();
    let status = loader.turn();
    let after = stack_pointer();
    assert_eq!(status, Some(PollStatus::Pending));
    assert!(loader.queue().is_empty());
    assert_eq!(before, after);
    assert_eq!(loader.polls(id), Some(1));
    assert_eq!(loader.poll_budget(), None);
    let (lo, hi) = loader.stack_range(id).expect("stack");
    let sp = report(&loader, id).sp as usize;
    assert!(
        sp >= lo && sp < hi,
        "image sp {sp:#x} not in {lo:#x}..{hi:#x}"
    );
    assert_ne!(sp, before);
}

#[test]
fn kernel_stack_survives_pending() {
    let mut loader = Loader::new();
    loader.load(env!("FIXTURE_KERNEL_STACK")).expect("image");
    let mut word = 0x0123_4567_89AB_CDEF_u64;
    let ptr = &mut word as *mut u64;
    std::hint::black_box(ptr);
    let status = loader.turn();
    assert_eq!(status, Some(PollStatus::Pending));
    assert_eq!(unsafe { ptr.read_volatile() }, 0x0123_4567_89AB_CDEF);
}

#[test]
fn timer_wakes_sleep() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_TIMER_WAKE")).expect("image");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.polls(id), Some(1));
    loader.advance(9_000);
    assert!(loader.queue().is_empty());
    assert_eq!(loader.turn(), None);
    assert_eq!(loader.polls(id), Some(1));
    loader.advance(1_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[id]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(id), Some(2));
    let report = report(&loader, id);
    assert_eq!(report.before, 0xA5A5_A5A5);
    assert_eq!(report.after, report.before);
    assert_ne!(report.addr, 0);
    assert_eq!(report.resumed, 1);
}

#[test]
fn sleep_zero_returns_in_the_same_poll() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_SLEEP_ZERO")).expect("image");
    let now = loader.now();
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert!(loader.queue().is_empty());
    assert_eq!(loader.now(), now);
    assert_eq!(loader.polls(id), Some(1));
    assert_eq!(loader.deadline(id), None);
}

#[test]
fn schedule_rearms_after_it_returns() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_REARM")).expect("image");
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.deadline(id), Some(10_000));
    loader.advance(10_000);
    loader.timer_handler();
    assert_eq!(loader.turn(), Some(PollStatus::Pending));
    assert_eq!(loader.deadline(id), Some(60_000));
    assert_eq!(loader.polls(id), Some(2));
    loader.advance(10_000);
    loader.timer_handler();
    assert!(loader.queue().is_empty());
    assert_eq!(loader.turn(), None);
    assert_eq!(loader.polls(id), Some(2));
    loader.advance(40_000);
    loader.timer_handler();
    assert_eq!(loader.queue(), &[id]);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.polls(id), Some(3));
}

#[test]
fn run_ready_is_not_killed() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_RUN_READY")).expect("image");
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    loader.timer_handler();
    assert!(loader.queue().is_empty());
    assert_eq!(loader.turn(), None);
    assert_eq!(loader.polls(id), Some(1));
    assert_eq!(loader.device_memory().reserved_bytes, 4096);
    assert_eq!(loader.grant_is_zero(id), Some(false));
    assert_eq!(report(&loader, id).resumed, 1);
}

#[test]
fn image_reads_the_kernel_abi() {
    let mut loader = Loader::new();
    let id = loader.load(env!("FIXTURE_ABI_VERSION")).expect("image");
    assert_eq!(loader.now(), 0);
    assert_eq!(loader.turn(), Some(PollStatus::Ready));
    assert_eq!(loader.now(), 0);
    assert_eq!(report(&loader, id).abi, ABI_VERSION);
    assert_eq!(ABI_VERSION, 4);
    assert_eq!(loader.header_abi(id), Some(ABI_VERSION));
    assert_eq!(loader.deadline(id), None);
    assert_eq!(loader.grant_stats(id).expect("grant").slab_used_bytes, 0);
}
