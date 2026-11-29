# Platform API and ABI

An image is a separate binary. It reaches the kernel only through `bereg-api`, the Rust wrappers linked into that image. Under those wrappers, `bereg-abi` is the header, the version, and the C vtable. The vtable entries are function pointers. The compiler does not inline them into the app. There is no entry that takes a raw address, and there is no way for one image to take the address of a function in another.

`app_poll` is the entry the loader calls. [Process management](process.md) switches to the image stack and calls it. `Host` methods on the vtable are alloc, free, sleep, socket open, send, recv, close, lend, and the pin calls in [board management](board.md#signature). The finished signature is eleven pin entries at `ABI_VERSION` 4. The vtable fills the prefix this tree has compiled, through `pin_set_pulse`. Those pin calls are filled for every loaded image, including `pin_count` 0. An entry introduced above that image's `abi` stays null. A hardware deadline does not use the vtable. It is an interrupt handler in the kernel.

The header carries `abi`, the number the image was built for. The loader polls `MIN_ABI..=ABI_VERSION`. The running image reads the kernel's number with `abi_version` on the vtable. `bereg-api` exposes that as `host.abi_version()`. The `ABI_VERSION` constant linked into the image is the built-for number, so an app that wants the kernel's number uses the call. The kernel release string on the inventory is for the operator. An app does not check that string. Appending a vtable entry does not raise the number. The number rises for a test that needs an older image to see a null new entry, or for a change that is not an appended entry.

Step 2 of the [implementation plan](../implementation-plan.md) freezes the first slice of this table: the header, alloc, free, sleep, and `abi_version`. The image calls `abi_version` in [step 5](../step2/plan.md#step-5-one-image). The socket entries are the [step 3 plan](../step3/plan.md). The lend slice is the [step 4 plan](../step4/plan.md). The pin entries are the [step 5 plan](../step5/plan.md). The memory counters are step 9. The same version number is what the server checks before it signs.

## Related

- [App header](../architecture.md#slots)
- [Host methods and the vtable](../architecture.md#async-design)
- [How an app uses a socket](../sockets.md#how-an-app-uses-one)
- [Audit before a signature exists](../app-lifecycle.md#audit-before-a-signature-exists)
- [Kernel update and ABI change](../app-lifecycle.md#kernel-update-and-abi-change)
- [Step 2 plan](../step2/plan.md)
- [Step 3 plan](../step3/plan.md)
- [Step 4 plan](../step4/plan.md)
- [Step 5 plan](../step5/plan.md)
- [Import table](proposals/import-table.md)
