use bereg_abi::{AppCtx, Vtable};

fn fourth_field(vtable: &Vtable) {
    let _ = vtable.raw_address;
}

fn raw_address_argument(vtable: &Vtable, ctx: *mut AppCtx, addr: *mut u8) {
    (vtable.alloc)(ctx, 4, 4, addr);
}

fn socket_call(vtable: &Vtable) {
    let _ = vtable.socket;
}

fn pin_call(vtable: &Vtable) {
    let _ = vtable.pin_alloc;
}

fn main() {}
