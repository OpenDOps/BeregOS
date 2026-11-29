.text
.align 4

#if defined(__APPLE__)
#define SYM(name) _##name
#else
#define SYM(name) name
#endif

// Signal entry. The image stack has almost no room left under the poll, so
// switch to SIGNAL_STACK_HI before any Rust frame. A nested tick takes the
// next 16 KiB slice down. x0 is the signal number and is discarded.
.global SYM(on_timer_switch)
SYM(on_timer_switch):
#if defined(__aarch64__) || defined(__arm64__)
    // `bl` overwrites lr. Keep the kernel trampoline so `ret` resumes the image.
    stp x29, x30, [sp, #-16]!
    adrp x10, SYM(HANDLER_DEPTH)@PAGE
    add x10, x10, SYM(HANDLER_DEPTH)@PAGEOFF
    mov w11, #1
    ldadd w11, w12, [x10]
    adrp x13, SYM(SIGNAL_STACK_HI)@PAGE
    add x13, x13, SYM(SIGNAL_STACK_HI)@PAGEOFF
    ldr x13, [x13]
    lsl x14, x12, #14
    sub x1, x13, x14
    adrp x2, SYM(timer_entry)@PAGE
    add x2, x2, SYM(timer_entry)@PAGEOFF
    mov x0, xzr
    bl SYM(call_on_stack)
    adrp x10, SYM(HANDLER_DEPTH)@PAGE
    add x10, x10, SYM(HANDLER_DEPTH)@PAGEOFF
    mov w11, #-1
    ldadd w11, w12, [x10]
    ldp x29, x30, [sp], #16
    ret
#elif defined(__x86_64__)
    pushq %rbp
    movq %rsp, %rbp
    movl $1, %eax
    lock xaddl %eax, SYM(HANDLER_DEPTH)(%rip)
    movq %rax, %rcx
    shlq $14, %rcx
    movq SYM(SIGNAL_STACK_HI)(%rip), %rsi
    subq %rcx, %rsi
    xorl %edi, %edi
    leaq SYM(timer_entry)(%rip), %rdx
    call SYM(call_on_stack)
    lock decl SYM(HANDLER_DEPTH)(%rip)
    popq %rbp
    ret
#else
#error unsupported architecture
#endif

.global SYM(call_on_stack)
SYM(call_on_stack):
#if defined(__aarch64__) || defined(__arm64__)
    // x0 = ctx, x1 = stack top, x2 = entry. x19 keeps the kernel stack.
    stp x19, x30, [sp, #-16]!
    mov x19, sp
    mov sp, x1
    blr x2
    mov sp, x19
    ldp x19, x30, [sp], #16
    ret
#elif defined(__x86_64__)
    // rdi = ctx, rsi = stack top, rdx = entry. rbp keeps the kernel stack.
    pushq %rbp
    movq %rsp, %rbp
    movq %rsi, %rsp
    callq *%rdx
    movq %rbp, %rsp
    popq %rbp
    ret
#else
#error unsupported architecture
#endif
