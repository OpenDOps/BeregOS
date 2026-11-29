//! Compile one cdylib per loader gate into OUT_DIR.
//!
//! The fixtures are not workspace members. `rustc` links them against the
//! `bereg-abi` rlib cargo already built for this package.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rustc = env::var("RUSTC").unwrap();
    let deps = out_dir.join("../../../deps");
    let abi = newest_rlib(&deps, "libbereg_abi-");
    let api = newest_rlib(&deps, "libbereg_api-");
    build_switch(&out_dir);

    let fixtures = [
        ("good.rs", "fixture_good", "FIXTURE_GOOD", true, false),
        (
            "wrong_abi.rs",
            "fixture_wrong_abi",
            "FIXTURE_WRONG_ABI",
            true,
            false,
        ),
        (
            "bad_magic.rs",
            "fixture_bad_magic",
            "FIXTURE_BAD_MAGIC",
            true,
            false,
        ),
        (
            "missing_header.rs",
            "fixture_missing_header",
            "FIXTURE_MISSING_HEADER",
            false,
            false,
        ),
        (
            "oversize.rs",
            "fixture_oversize",
            "FIXTURE_OVERSIZE",
            true,
            false,
        ),
        (
            "sleep_pending.rs",
            "fixture_sleep_pending",
            "FIXTURE_SLEEP_PENDING",
            true,
            true,
        ),
        (
            "sleep_pending.rs",
            "fixture_kernel_stack",
            "FIXTURE_KERNEL_STACK",
            true,
            true,
        ),
        (
            "timer_wake.rs",
            "fixture_timer_wake",
            "FIXTURE_TIMER_WAKE",
            true,
            true,
        ),
        (
            "sleep_zero.rs",
            "fixture_sleep_zero",
            "FIXTURE_SLEEP_ZERO",
            true,
            true,
        ),
        ("rearm.rs", "fixture_rearm", "FIXTURE_REARM", true, true),
        (
            "run_ready.rs",
            "fixture_run_ready",
            "FIXTURE_RUN_READY",
            true,
            true,
        ),
        (
            "abi_version.rs",
            "fixture_abi_version",
            "FIXTURE_ABI_VERSION",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_wake_a",
            "FIXTURE_WAKE_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_wake_b",
            "FIXTURE_WAKE_B",
            true,
            true,
        ),
        ("sleep_for.rs", "fixture_eq_a", "FIXTURE_EQ_A", true, true),
        ("sleep_for.rs", "fixture_eq_b", "FIXTURE_EQ_B", true, true),
        (
            "sleep_for.rs",
            "fixture_idle_a",
            "FIXTURE_IDLE_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_idle_b",
            "FIXTURE_IDLE_B",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_ex_sleep",
            "FIXTURE_EX_SLEEP",
            true,
            true,
        ),
        (
            "sleep_parked.rs",
            "fixture_sleep_parked",
            "FIXTURE_SLEEP_PARKED",
            true,
            true,
        ),
        (
            "alloc_hold.rs",
            "fixture_alloc_hold",
            "FIXTURE_ALLOC_HOLD",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_drop",
            "FIXTURE_ALLOC_DROP",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_zero",
            "FIXTURE_ALLOC_ZERO",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_align",
            "FIXTURE_ALLOC_ALIGN",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_stack",
            "FIXTURE_ALLOC_STACK",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_fill",
            "FIXTURE_ALLOC_FILL",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_big",
            "FIXTURE_ALLOC_BIG",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_double",
            "FIXTURE_ALLOC_DOUBLE",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_foreign",
            "FIXTURE_ALLOC_FOREIGN",
            true,
            true,
        ),
        (
            "alloc_case.rs",
            "fixture_alloc_null",
            "FIXTURE_ALLOC_NULL",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_tick_spin",
            "FIXTURE_TICK_SPIN",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_tick_sleep",
            "FIXTURE_TICK_SLEEP",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_budget_spin",
            "FIXTURE_BUDGET_SPIN",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_budget_sleep",
            "FIXTURE_BUDGET_SLEEP",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_live_spin",
            "FIXTURE_LIVE_SPIN",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_live_sleep",
            "FIXTURE_LIVE_SLEEP",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_parked_sleep",
            "FIXTURE_PARKED_SLEEP",
            true,
            true,
        ),
        (
            "spin_until.rs",
            "fixture_parked_spin",
            "FIXTURE_PARKED_SPIN",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_during_sleep",
            "FIXTURE_DURING_SLEEP",
            true,
            true,
        ),
        (
            "spin_until.rs",
            "fixture_during_spin",
            "FIXTURE_DURING_SPIN",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_handler_spin",
            "FIXTURE_HANDLER_SPIN",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_abandon_spin",
            "FIXTURE_ABANDON_SPIN",
            true,
            true,
        ),
        (
            "good.rs",
            "fixture_stale_old",
            "FIXTURE_STALE_OLD",
            true,
            false,
        ),
        (
            "alloc_once.rs",
            "fixture_stale_new",
            "FIXTURE_STALE_NEW",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_higher_a",
            "FIXTURE_HIGHER_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_higher_b",
            "FIXTURE_HIGHER_B",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_same_a",
            "FIXTURE_SAME_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_same_b",
            "FIXTURE_SAME_B",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_behind_a",
            "FIXTURE_BEHIND_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_behind_b",
            "FIXTURE_BEHIND_B",
            true,
            true,
        ),
        (
            "yield_flag.rs",
            "fixture_await_a",
            "FIXTURE_AWAIT_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_await_b",
            "FIXTURE_AWAIT_B",
            true,
            true,
        ),
        (
            "spin_word.rs",
            "fixture_preempt_a",
            "FIXTURE_PREEMPT_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_preempt_b",
            "FIXTURE_PREEMPT_B",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_zero_a",
            "FIXTURE_ZERO_A",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_zero_b",
            "FIXTURE_ZERO_B",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_level_spin",
            "FIXTURE_LEVEL_SPIN",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_level_sleep",
            "FIXTURE_LEVEL_SLEEP",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_lower_spin",
            "FIXTURE_LOWER_SPIN",
            true,
            true,
        ),
        (
            "sleep_for.rs",
            "fixture_lower_sleep",
            "FIXTURE_LOWER_SLEEP",
            true,
            true,
        ),
        ("spin_word.rs", "fixture_alone", "FIXTURE_ALONE", true, true),
        ("spin_box.rs", "fixture_gap_a", "FIXTURE_GAP_A", true, true),
        (
            "sleep_spin.rs",
            "fixture_gap_b",
            "FIXTURE_GAP_B",
            true,
            true,
        ),
        (
            "spin_box.rs",
            "fixture_resume_a",
            "FIXTURE_RESUME_A",
            true,
            true,
        ),
        (
            "sleep_spin.rs",
            "fixture_resume_b",
            "FIXTURE_RESUME_B",
            true,
            true,
        ),
        (
            "open_socket.rs",
            "fixture_open_a",
            "FIXTURE_OPEN_A",
            true,
            true,
        ),
        (
            "open_socket.rs",
            "fixture_open_b",
            "FIXTURE_OPEN_B",
            true,
            true,
        ),
        (
            "open_socket.rs",
            "fixture_open_depth",
            "FIXTURE_OPEN_DEPTH",
            true,
            true,
        ),
        (
            "abi_one.rs",
            "fixture_abi_one",
            "FIXTURE_ABI_ONE",
            true,
            false,
        ),
        (
            "datagram.rs",
            "fixture_park_a",
            "FIXTURE_PARK_A",
            true,
            true,
        ),
        (
            "datagram.rs",
            "fixture_park_b",
            "FIXTURE_PARK_B",
            true,
            true,
        ),
        (
            "datagram.rs",
            "fixture_ping_a",
            "FIXTURE_PING_A",
            true,
            true,
        ),
        (
            "datagram.rs",
            "fixture_ping_b",
            "FIXTURE_PING_B",
            true,
            true,
        ),
        (
            "grant_copy.rs",
            "fixture_copy_a",
            "FIXTURE_COPY_A",
            true,
            true,
        ),
        (
            "grant_copy.rs",
            "fixture_copy_b",
            "FIXTURE_COPY_B",
            true,
            true,
        ),
        (
            "wait_order.rs",
            "fixture_order_a",
            "FIXTURE_ORDER_A",
            true,
            true,
        ),
        (
            "wait_order.rs",
            "fixture_order_b",
            "FIXTURE_ORDER_B",
            true,
            true,
        ),
        (
            "wait_order.rs",
            "fixture_order_c",
            "FIXTURE_ORDER_C",
            true,
            true,
        ),
        (
            "wait_order.rs",
            "fixture_level_wait_a",
            "FIXTURE_LEVEL_WAIT_A",
            true,
            true,
        ),
        (
            "wait_order.rs",
            "fixture_level_wait_b",
            "FIXTURE_LEVEL_WAIT_B",
            true,
            true,
        ),
        (
            "wait_order.rs",
            "fixture_level_wait_c",
            "FIXTURE_LEVEL_WAIT_C",
            true,
            true,
        ),
        ("sender_id.rs", "fixture_sid_a", "FIXTURE_SID_A", true, true),
        ("sender_id.rs", "fixture_sid_b", "FIXTURE_SID_B", true, true),
        (
            "sender_id.rs",
            "fixture_reply_a",
            "FIXTURE_REPLY_A",
            true,
            true,
        ),
        (
            "sender_id.rs",
            "fixture_reply_b",
            "FIXTURE_REPLY_B",
            true,
            true,
        ),
        (
            "sender_id.rs",
            "fixture_reply_c",
            "FIXTURE_REPLY_C",
            true,
            true,
        ),
        ("sender_id.rs", "fixture_try_a", "FIXTURE_TRY_A", true, true),
        ("sender_id.rs", "fixture_try_b", "FIXTURE_TRY_B", true, true),
        (
            "depth.rs",
            "fixture_depth_full",
            "FIXTURE_DEPTH_FULL",
            true,
            true,
        ),
        (
            "depth.rs",
            "fixture_depth_cap",
            "FIXTURE_DEPTH_CAP",
            true,
            true,
        ),
        ("close.rs", "fixture_close_a", "FIXTURE_CLOSE_A", true, true),
        ("close.rs", "fixture_close_b", "FIXTURE_CLOSE_B", true, true),
        (
            "stream.rs",
            "fixture_stream_a",
            "FIXTURE_STREAM_A",
            true,
            true,
        ),
        (
            "stream.rs",
            "fixture_stream_b",
            "FIXTURE_STREAM_B",
            true,
            true,
        ),
        (
            "kernel_event.rs",
            "fixture_kevent",
            "FIXTURE_KEVENT",
            true,
            true,
        ),
        (
            "ignore_live.rs",
            "fixture_live_ignore",
            "FIXTURE_LIVE_IGNORE",
            true,
            false,
        ),
        (
            "sleep_for.rs",
            "fixture_live_sleep",
            "FIXTURE_LIVE_SLEEP",
            true,
            true,
        ),
        (
            "writer_kill.rs",
            "fixture_keep_a",
            "FIXTURE_KEEP_A",
            true,
            true,
        ),
        (
            "writer_kill.rs",
            "fixture_keep_b",
            "FIXTURE_KEEP_B",
            true,
            true,
        ),
        (
            "writer_kill.rs",
            "fixture_timeout_a",
            "FIXTURE_TIMEOUT_A",
            true,
            true,
        ),
        (
            "writer_kill.rs",
            "fixture_timeout_b",
            "FIXTURE_TIMEOUT_B",
            true,
            true,
        ),
        (
            "call_stack.rs",
            "fixture_call_a",
            "FIXTURE_CALL_A",
            true,
            true,
        ),
        (
            "call_stack.rs",
            "fixture_call_b",
            "FIXTURE_CALL_B",
            true,
            true,
        ),
        (
            "call_stack.rs",
            "fixture_call_c",
            "FIXTURE_CALL_C",
            true,
            true,
        ),
        (
            "call_stack.rs",
            "fixture_call_d",
            "FIXTURE_CALL_D",
            true,
            true,
        ),
        (
            "deadline.rs",
            "fixture_deadline_a",
            "FIXTURE_DEADLINE_A",
            true,
            true,
        ),
        (
            "deadline.rs",
            "fixture_deadline_b",
            "FIXTURE_DEADLINE_B",
            true,
            true,
        ),
        (
            "deadline.rs",
            "fixture_deadline_c",
            "FIXTURE_DEADLINE_C",
            true,
            true,
        ),
        (
            "nopush.rs",
            "fixture_nopush_a",
            "FIXTURE_NOPUSH_A",
            true,
            true,
        ),
        (
            "nopush.rs",
            "fixture_nopush_b",
            "FIXTURE_NOPUSH_B",
            true,
            true,
        ),
        (
            "nopush.rs",
            "fixture_nopush_c",
            "FIXTURE_NOPUSH_C",
            true,
            true,
        ),
        (
            "nopush.rs",
            "fixture_nopush_d",
            "FIXTURE_NOPUSH_D",
            true,
            true,
        ),
        ("abi_two.rs", "fixture_abi_two", "FIXTURE_ABI_TWO", true, false),
        (
            "window_fit.rs",
            "fixture_window_fit",
            "FIXTURE_WINDOW_FIT",
            true,
            false,
        ),
        ("lend.rs", "fixture_lend_a", "FIXTURE_LEND_A", true, true),
        ("lend.rs", "fixture_lend_b", "FIXTURE_LEND_B", true, true),
        ("lend.rs", "fixture_lend_c", "FIXTURE_LEND_C", true, true),
        ("chain.rs", "fixture_chain_a", "FIXTURE_CHAIN_A", true, true),
        ("chain.rs", "fixture_chain_b", "FIXTURE_CHAIN_B", true, true),
        ("chain.rs", "fixture_chain_d", "FIXTURE_CHAIN_D", true, true),
        ("cap.rs", "fixture_cap_a", "FIXTURE_CAP_A", true, true),
        ("cap.rs", "fixture_cap_b", "FIXTURE_CAP_B", true, true),
        (
            "abi_three.rs",
            "fixture_abi_three",
            "FIXTURE_ABI_THREE",
            true,
            false,
        ),
        (
            "pin_empty.rs",
            "fixture_pin_empty",
            "FIXTURE_PIN_EMPTY",
            true,
            true,
        ),
        (
            "pin_inside.rs",
            "fixture_pin_inside",
            "FIXTURE_PIN_INSIDE",
            true,
            false,
        ),
        (
            "pin_outside.rs",
            "fixture_pin_outside",
            "FIXTURE_PIN_OUTSIDE",
            true,
            false,
        ),
        (
            "pin_mode_zero.rs",
            "fixture_pin_mode_zero",
            "FIXTURE_PIN_MODE_ZERO",
            true,
            false,
        ),
        (
            "pin_mode_or.rs",
            "fixture_pin_mode_or",
            "FIXTURE_PIN_MODE_OR",
            true,
            false,
        ),
        (
            "pin_mode_unknown.rs",
            "fixture_pin_mode_unknown",
            "FIXTURE_PIN_MODE_UNKNOWN",
            true,
            false,
        ),
    ];

    let ext = if cfg!(target_os = "macos") {
        "dylib"
    } else if cfg!(target_os = "windows") {
        "dll"
    } else {
        "so"
    };
    let prefix = if cfg!(target_os = "windows") {
        ""
    } else {
        "lib"
    };

    for (src_name, crate_name, env_key, needs_abi, needs_api) in fixtures {
        let src = manifest_dir.join("tests/fixtures").join(src_name);
        let out = out_dir.join(format!("{prefix}{crate_name}.{ext}"));
        compile(
            &rustc,
            &deps,
            abi.as_deref(),
            api.as_deref(),
            needs_abi,
            needs_api,
            &src,
            crate_name,
            &out,
        );
        println!("cargo:rustc-env={env_key}={}", out.display());
        println!("cargo:rerun-if-changed={}", src.display());
    }
}

fn newest_rlib(deps: &Path, prefix: &str) -> Option<PathBuf> {
    let mut found = Vec::new();
    let entries = fs::read_dir(deps).unwrap_or_else(|_| panic!("deps dir {}", deps.display()));
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.starts_with(prefix) && name.ends_with(".rlib") {
            found.push(path);
        }
    }
    found.sort_by_key(|path| path.metadata().and_then(|meta| meta.modified()).ok());
    found.pop()
}

fn build_switch(out_dir: &Path) {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("src/call_on_stack.S");
    let obj = out_dir.join("call_on_stack.o");
    let status = Command::new("clang")
        .arg("-c")
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .status()
        .expect("clang");
    assert!(status.success(), "call_on_stack.S failed to assemble");
    println!("cargo:rustc-link-arg={}", obj.display());
    println!("cargo:rerun-if-changed={}", src.display());
}

fn compile(
    rustc: &str,
    deps: &Path,
    abi: Option<&Path>,
    api: Option<&Path>,
    needs_abi: bool,
    needs_api: bool,
    src: &Path,
    crate_name: &str,
    out: &Path,
) {
    let mut cmd = Command::new(rustc);
    cmd.arg("--crate-type")
        .arg("cdylib")
        .arg("--edition")
        .arg("2021")
        .arg("--crate-name")
        .arg(crate_name)
        .arg("-L")
        .arg(format!("dependency={}", deps.display()))
        .arg("-o")
        .arg(out)
        .arg(src);
    if needs_abi {
        let rlib = abi.unwrap_or_else(|| panic!("bereg-abi rlib not in {}", deps.display()));
        cmd.arg("--extern")
            .arg(format!("bereg_abi={}", rlib.display()));
    }
    if needs_api {
        let rlib = api.unwrap_or_else(|| panic!("bereg-api rlib not in {}", deps.display()));
        cmd.arg("--extern")
            .arg(format!("bereg_api={}", rlib.display()));
    }
    let status = cmd.status().expect("run rustc");
    assert!(
        status.success(),
        "fixture {} failed to build",
        src.display()
    );
}
