use bereg_abi::{AppCtx, Vtable};

fn pad_address(vtable: &Vtable) {
    let _ = vtable.pad;
}

fn catalog_id(vtable: &Vtable) {
    let _ = vtable.catalog_id;
}

fn config_row(vtable: &Vtable, ctx: *mut AppCtx) {
    (vtable.config_row)(ctx);
}

fn main() {}
