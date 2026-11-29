#[test]
fn table_refuses_a_bad_pin() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/reserved_with_gpio.rs");
    t.compile_fail("tests/ui/reserved_with_idle.rs");
    t.compile_fail("tests/ui/gpio_without_idle.rs");
    t.compile_fail("tests/ui/timer_without_periods.rs");
    t.compile_fail("tests/ui/pwm_unknown_timer.rs");
    t.compile_fail("tests/ui/data_without_clock.rs");
    t.compile_fail("tests/ui/data_unknown_clock.rs");
    t.compile_fail("tests/ui/window_without_period.rs");
    t.compile_fail("tests/ui/window_on_clock.rs");
}
