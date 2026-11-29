# Import table

This is a proposal. `bereg-api` stays linked into each image until this replaces that. The compacted pair is [apps](../apps.md). It does not depend on this.

The vtable is already the dynamic link. `alloc`, `free`, `send`, `recv`, `lend`, and the pin calls are function pointers in the kernel. The compiler does not inline them into the app. There is no entry that takes a raw address. A shared object is not required for those calls.

## What is still copied

Each image is linked alone at its address. The linker pulls in the Rust around the vtable calls, and the `core` the compiler emits for that image's future. That is the waker, the `Send` and `Recv` futures, `memcpy`, `memset`, and panic.

The future is the app. It stays in the image. The kernel does not contain the app's future type. Rust monomorphizes generic code into the crate that uses it, so a shared `bereg-api` binary would not turn those futures into a header. An ELF `.so`, a GOT, and a relocating loader would leave that code where it is.

The loader does not relocate. The entry is an absolute address inside the image's range. Thumb-2 position-independent code plus a dynamic linker would be a new loader. This proposal does not add one.

## The table

The import table is a fixed list of kernel addresses, one list per ABI version. The app calls those addresses. It does not carry the function bodies.

```rust
#[repr(C)]
pub struct Imports {
    pub memcpy: extern "C" fn(*mut u8, *const u8, usize) -> *mut u8,
    pub memset: extern "C" fn(*mut u8, i32, usize) -> *mut u8,
    pub memmove: extern "C" fn(*mut u8, *const u8, usize) -> *mut u8,
    pub panic: extern "C" fn(*const u8, u32) -> !,
}
```

The linker script for that ABI assigns `memcpy`, `memset`, `memmove`, and the panic symbol to the addresses published with the kernel. The image's references resolve there. There is no GOT and no relocation pass at load.

The waker stays in the image. It resumes that image's future, and the kernel must not name that type. The `Future` implementations for `Send` and `Recv` stay in the image for the same reason. What moves is the non-generic runtime: the memory functions and panic.

`bereg-api` wrappers stay source compiled into the app, as they are now. A wrapper that only loads a vtable pointer and branches is already a header over the kernel. The import table is for the bodies the linker copies today because nothing else provides them.

A kernel that moves one of these addresses increments the ABI. The server builds a new kernel and a new copy of every image. The loader already refuses an image whose ABI does not match. An old signature stays valid and is still refused.

## Measure first

Build one camera image and one driver for the H723 and for the ESP32, and list the bytes of `memcpy`, `memset`, `memmove`, panic, and compiler-rt in each. The import table is worth doing when those copies are the bulk of the duplicate. It is not worth doing when the bulk is the future, which stays in the image either way.

## What this does not do

This does not make one `bereg-api` shared object mapped into every image. This does not relocate at load. This does not deduplicate generic monomorphizations across images. Two apps that both use a generic helper each keep their own copy.
