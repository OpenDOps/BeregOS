#[test]
fn vtable_has_no_raw_memory_entry() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/vtable_has_no_raw_memory_entry.rs");
}
