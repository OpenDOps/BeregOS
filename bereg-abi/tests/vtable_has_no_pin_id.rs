#[test]
fn vtable_has_no_pin_id() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/vtable_has_no_pin_id.rs");
}
