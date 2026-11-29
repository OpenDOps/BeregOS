//! Per-app memory for step 1.
//!
//! A [`Grant`] is one app's fixed region. [`Grant::alloc`] and [`Grant::alloc_slice`]
//! hand out size-class blocks. [`Grant::scope`] hands out scratch that [`Scope::reset`]
//! reclaims all at once. Nothing here is a process-wide heap.

#![no_std]

use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::mem::{self, align_of, size_of};
use core::ptr::{self, NonNull};
use core::slice;

/// Usable payload sizes. A request rounds up to the smallest class that fits.
pub const CLASSES: [usize; 5] = [32, 64, 128, 256, 1500];

const HEADER: usize = 8;
const ALIGN: usize = 8;

/// Why a grant or a scope refused a request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AllocError {
    /// This grant has no block of that class left.
    Exhausted,
    /// The slice is larger than 1500 bytes, or the region is above `grant_cap`.
    TooBig,
    /// The type is larger than 1500 bytes or aligned past 8.
    BadLayout,
    /// `slab_bytes` plus `window_bytes` plus `stack_bytes` does not fit in the region.
    BadSplit,
    /// A scope guard is already open on this grant.
    ScopeOpen,
    /// A scope buffer was used after `reset`, or a block header had a class
    /// this crate does not have. The executor reclaims the grant.
    Killed,
}

/// One app's region: a slab in front, a scope tail, and a stack at the top.
///
/// The loader calls [`Grant::new`] once. The app calls [`Grant::alloc`] and
/// [`Grant::scope`]. The freelist lives in this region, so two grants cannot
/// satisfy each other's requests.
pub struct Grant {
    inner: UnsafeCell<Inner>,
}

struct Inner {
    /// Start of the slice passed to [`Grant::new`], including any alignment prefix.
    origin: *mut u8,
    origin_len: usize,
    base: *mut u8,
    region_len: usize,
    slab_bytes: usize,
    stack_bytes: usize,
    /// Bytes reserved between the scope and the stack. Zero leaves no window.
    window_bytes: usize,
    /// Length of the span while a lend is in progress. Zero otherwise.
    lent_bytes: u32,
    /// Next unused offset in the slab, measured from `base`.
    cursor: usize,
    free: [*mut u8; CLASSES.len()],
    /// Next unused offset in the tail, measured from the tail start.
    bump: usize,
    generation: u32,
    /// `GrantBox` values whose `Drop` has not run. `mem::forget` leaves this raised.
    live: usize,
    scope_open: bool,
    /// Set when a scope buffer is used after `reset`. Allocations then fail.
    killed: bool,
    /// Live blocks per class. A drop moves one count into `free_count`.
    used_count: [u16; CLASSES.len()],
    /// Carved blocks waiting on the freelist, per class.
    free_count: [u16; CLASSES.len()],
}

/// Counts for one grant. Every field is a number of bytes or blocks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GrantStats {
    /// Length of the slice passed to [`Grant::new`], prefix included.
    pub region_bytes: u32,
    /// Reserved at the top of the grant for the image stack.
    /// Zero means the step 1 layout. It is not part of the slab or the scope.
    pub stack_bytes: u32,
    /// Slab length passed to [`Grant::new`].
    pub slab_bytes: u32,
    /// Live blocks. Each block is its stride: the 8-byte header, the class, and the pad before the next block.
    pub slab_used_bytes: u32,
    /// `slab_bytes - slab_used_bytes`. Freelist blocks plus [`GrantStats::uncarved_bytes`].
    pub slab_free_bytes: u32,
    /// Tail after the slab, aligned up to 8. The scope bump lives here.
    pub scope_bytes: u32,
    /// Bytes the bump has advanced. [`Scope::reset`] returns this to 0.
    pub scope_used_bytes: u32,
    /// Span between the scope and the stack. Zero when the header lends nothing.
    pub window_bytes: u32,
    /// That span while a lend is in progress, otherwise 0.
    pub lent_bytes: u32,
    /// Live boxes, one count per class.
    pub used_blocks: [u16; 5],
    /// Carved blocks waiting on the freelist, one count per class.
    pub freelist_blocks: [u16; 5],
    /// Slab bytes not yet made into a block. The classes share this prefix.
    pub uncarved_bytes: u32,
}

/// The board's grant pool. Totals only: no per-image field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceMemory {
    /// Pool size from the board descriptor.
    pub ram_bytes: u32,
    /// Sum of regions [`RamPool::reserve`] is holding.
    pub reserved_bytes: u32,
    /// `ram_bytes - reserved_bytes`.
    pub unreserved_bytes: u32,
    /// Packet pool size. Zero until sockets exist.
    pub packet_bytes: u32,
    /// Bytes checked out of the packet pool. Zero until sockets exist.
    pub packet_used_bytes: u32,
    /// Bytes still in the packet pool. Zero until sockets exist.
    pub packet_free_bytes: u32,
}

/// One image's grant, as the inventory prints it. No name and no other image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImageMemory {
    pub grant_bytes: u32,
    pub slab_used_bytes: u32,
    pub scope_used_bytes: u32,
}

/// Grant RAM the loader can still hand out.
///
/// [`RamPool::reserve`] runs before [`Grant::new`]. [`RamPool::release`] runs
/// after [`Grant::reclaim`] or [`Grant::into_region`]. Dropping a [`GrantBox`]
/// does not change the reserved total.
pub struct RamPool {
    ram_bytes: u32,
    grant_cap: u32,
    reserved_bytes: u32,
}

/// One successful [`RamPool::reserve`]. [`RamPool::release`] consumes it.
/// Dropping it without `release` leaves those bytes reserved.
#[derive(Debug)]
pub struct Reservation {
    bytes: u32,
}

/// Class value on a [`GrantBox`] that owns no slab block.
const UNOWNED: u8 = 0xff;

/// Exclusive owner of one slab block. Drop returns the block to its class freelist.
///
/// ```compile_fail
/// let region: &'static mut [u8] = Box::leak(vec![0_u8; 256].into_boxed_slice());
/// let grant = bereg_alloc::Grant::new(region, 128, 0, 0).unwrap();
/// let owned = grant.alloc(1_u32).unwrap();
/// let _moved = owned;
/// let _still = owned;
/// ```
pub struct GrantBox<'a, T: ?Sized> {
    grant: &'a Grant,
    /// Header address when this box owns a block. Aligned payload address when it does not.
    block: NonNull<u8>,
    /// Size class saved at alloc time, or [`UNOWNED`] when the box holds no block.
    class: u8,
    len: usize,
    drop_value: unsafe fn(*mut u8),
    _type: PhantomData<T>,
}

/// Scratch tail of a grant. Drop rewinds the tail, the same as [`Scope::reset`].
///
/// `reset` takes `&mut self`, so a live buffer cannot sit across it.
///
/// ```compile_fail
/// let region: &'static mut [u8] = Box::leak(vec![0_u8; 256].into_boxed_slice());
/// let grant = bereg_alloc::Grant::new(region, 64, 0, 0).unwrap();
/// let mut scope = grant.scope().unwrap();
/// let buf = scope.alloc_slice(4).unwrap();
/// scope.reset();
/// drop(buf);
/// ```
pub struct Scope<'a> {
    grant: &'a Grant,
}

/// A view into the scope tail. Drop does not rewind the tail.
pub struct ScopeBuf<'a, T: ?Sized> {
    scope: &'a Scope<'a>,
    ptr: NonNull<u8>,
    len: usize,
    generation: u32,
    drop_value: unsafe fn(*mut u8),
    _type: PhantomData<T>,
}

impl Grant {
    /// Split `region` into a stack of `stack_bytes` at the top, a transport window
    /// of `window_bytes` under that stack, a slab of `slab_bytes` at the bottom of
    /// what remains, and a scope tail between the slab and the window.
    ///
    /// `stack_bytes = 0` leaves no reserved top. `window_bytes = 0` leaves the step 2
    /// layout: slab, scope, stack. The loader uses this when an app slot becomes
    /// active. No block is allocated yet. On `BadSplit` the same slice is returned
    /// so the loader can retry. The pool is not touched.
    ///
    /// `region` must be the only mutable alias of those bytes. A second
    /// [`Grant::new`] on an alias of the same slice shares the slab, so one
    /// grant can hand out a block the other still owns. The loader keeps one
    /// slice per slot and does not call this twice on it.
    pub fn new(
        region: &'static mut [u8],
        slab_bytes: usize,
        stack_bytes: usize,
        window_bytes: usize,
    ) -> Result<Self, (AllocError, &'static mut [u8])> {
        let origin_len = region.len();
        let start = region.as_ptr() as usize;
        let aligned = align_up(start, ALIGN);
        let skip = aligned - start;
        let Some(after_stack) = origin_len.checked_sub(stack_bytes) else {
            return Err((AllocError::BadSplit, region));
        };
        let Some(after_window) = after_stack.checked_sub(window_bytes) else {
            return Err((AllocError::BadSplit, region));
        };
        let Some(usable) = after_window.checked_sub(skip) else {
            return Err((AllocError::BadSplit, region));
        };
        if slab_bytes > usable || skip + align_up(slab_bytes, ALIGN) > after_window {
            return Err((AllocError::BadSplit, region));
        }
        // Clear through the reference, then take the pointer. Using the
        // reference again after `as_mut_ptr` would invalidate that pointer.
        clear_install(region, skip, slab_bytes, stack_bytes, window_bytes);
        let origin = region.as_mut_ptr();
        let base = origin.wrapping_add(skip);
        Ok(Self {
            inner: UnsafeCell::new(Inner {
                origin,
                origin_len,
                base,
                region_len: usable,
                slab_bytes,
                stack_bytes,
                window_bytes,
                lent_bytes: 0,
                cursor: 0,
                free: [ptr::null_mut(); CLASSES.len()],
                bump: 0,
                generation: 0,
                live: 0,
                scope_open: false,
                killed: false,
                used_count: [0; CLASSES.len()],
                free_count: [0; CLASSES.len()],
            }),
        })
    }

    /// Counts for this grant. The result has no pointer and no other grant's blocks.
    pub fn stats(&self) -> GrantStats {
        let inner = unsafe { &*self.inner.get() };
        let mut slab_used_bytes = 0u32;
        let mut freelist_bytes = 0u32;
        for (class, size) in CLASSES.iter().enumerate() {
            let stride = stride_of(*size) as u32;
            slab_used_bytes += u32::from(inner.used_count[class]) * stride;
            freelist_bytes += u32::from(inner.free_count[class]) * stride;
        }
        let slab_bytes = fit_u32(inner.slab_bytes);
        let tail_offset = align_up(inner.slab_bytes, ALIGN);
        let uncarved = slab_bytes.saturating_sub(fit_u32(inner.cursor));
        let min_stride = stride_of(CLASSES[0]) as u32;
        let usable_uncarved = if uncarved >= min_stride { uncarved } else { 0 };
        GrantStats {
            region_bytes: fit_u32(
                inner
                    .region_len
                    .saturating_add(inner.window_bytes)
                    .saturating_add(inner.stack_bytes),
            ),
            stack_bytes: fit_u32(inner.stack_bytes),
            slab_bytes,
            slab_used_bytes,
            slab_free_bytes: freelist_bytes + usable_uncarved,
            scope_bytes: fit_u32(inner.region_len.saturating_sub(tail_offset)),
            scope_used_bytes: fit_u32(inner.bump),
            window_bytes: fit_u32(inner.window_bytes),
            lent_bytes: inner.lent_bytes,
            used_blocks: inner.used_count,
            freelist_blocks: inner.free_count,
            uncarved_bytes: uncarved,
        }
    }

    /// True after a stale scope buffer was touched. The executor then reclaims.
    pub fn is_killed(&self) -> bool {
        unsafe { &*self.inner.get() }.killed
    }

    /// True when `addr` points inside this grant's region, stack included.
    pub fn contains(&self, addr: usize) -> bool {
        if addr == 0 {
            return false;
        }
        let inner = unsafe { &*self.inner.get() };
        let start = inner.origin as usize;
        let end = start + inner.origin_len;
        addr >= start && addr < end
    }

    /// Record the span length while a lend is in progress. Zero clears it.
    pub fn set_lent(&self, bytes: u32) {
        self.inner_mut().lent_bytes = bytes;
    }

    /// Start of the transport window, and its reserved length.
    ///
    /// The pointer is the byte under the stack reservation. `len` is `window_bytes`.
    pub fn window(&self) -> (*mut u8, usize) {
        let inner = unsafe { &*self.inner.get() };
        let start = inner.origin as usize + inner.origin_len - inner.stack_bytes - inner.window_bytes;
        (start as *mut u8, inner.window_bytes)
    }

    /// The byte after the transport window. A lend past the span does not touch it.
    pub fn canary_mut(&self) -> *mut u8 {
        let (start, len) = self.window();
        unsafe { start.add(len) }
    }

    /// Inclusive start and exclusive end of the stack reservation.
    pub fn stack_range(&self) -> (usize, usize) {
        let inner = unsafe { &*self.inner.get() };
        let end = inner.origin as usize + inner.origin_len;
        (end - inner.stack_bytes, end)
    }

    /// Initial stack pointer: the exclusive end, aligned down to 16.
    ///
    /// The stack grows down from here into [`Grant::stack_range`].
    pub fn initial_stack_pointer(&self) -> *mut u8 {
        let (_start, end) = self.stack_range();
        (end & !15) as *mut u8
    }

    /// True when every byte of the original region is zero. A reclaimed grant is.
    pub fn is_zeroed(&self) -> bool {
        let inner = unsafe { &*self.inner.get() };
        let bytes = unsafe { slice::from_raw_parts(inner.origin, inner.origin_len) };
        bytes.iter().all(|byte| *byte == 0)
    }

    /// Payload of a size-class block, or null on `Exhausted`, `TooBig`, `BadLayout`, or `Killed`.
    ///
    /// `size == 0` still takes a 32-byte class block. `align` above 8 is `BadLayout`.
    pub fn alloc_bytes(&self, size: u32, align: u32) -> *mut u8 {
        let align = align as usize;
        if align == 0 || !align.is_power_of_two() || align > ALIGN {
            return ptr::null_mut();
        }
        if size as usize > CLASSES[CLASSES.len() - 1] {
            return ptr::null_mut();
        }
        let Ok((block, fresh)) = self.take_block(size as usize) else {
            return ptr::null_mut();
        };
        let payload = unsafe { block.add(HEADER) };
        if !fresh {
            let class = class_index(block).expect("header was just written");
            unsafe { ptr::write_bytes(payload, 0, CLASSES[class]) };
        }
        self.inner_mut().live += 1;
        payload
    }

    /// `0` for null and for a live payload of this grant. `-1` leaves the freelist unchanged.
    pub fn free_bytes(&self, payload: *mut u8) -> i32 {
        if payload.is_null() {
            return 0;
        }
        let addr = payload as usize;
        if addr < HEADER {
            return -1;
        }
        let block = unsafe { payload.sub(HEADER) };
        let Some(class) = self.carved_class(block) else {
            return -1;
        };
        if self.on_freelist(class, block) {
            return -1;
        }
        self.recycle(unsafe { NonNull::new_unchecked(block) }, class);
        0
    }

    fn carved_class(&self, block: *mut u8) -> Option<usize> {
        let inner = unsafe { &*self.inner.get() };
        let base = inner.base as usize;
        let addr = block as usize;
        if addr < base {
            return None;
        }
        let mut at = 0usize;
        while at < inner.cursor {
            let start = align_up(at, ALIGN);
            if start >= inner.cursor {
                break;
            }
            let header = unsafe { inner.base.add(start) };
            let class = class_index(header)?;
            if base + start == addr {
                return Some(class);
            }
            at = start + stride_of(CLASSES[class]);
        }
        None
    }

    fn on_freelist(&self, class: usize, block: *mut u8) -> bool {
        let inner = unsafe { &*self.inner.get() };
        let mut next = inner.free[class];
        for _ in 0..64 {
            if next.is_null() {
                return false;
            }
            if next == block {
                return true;
            }
            next = unsafe { next.add(HEADER).cast::<*mut u8>().read() };
        }
        true
    }

    /// Return the original slice when every box has been dropped and no scope is open.
    ///
    /// A forgotten box or a forgotten scope keeps the grant. Use [`Grant::reclaim`] to
    /// take the bytes back anyway.
    // The error is the grant itself, so a refused return does not drop the region.
    #[allow(clippy::result_large_err)]
    pub fn into_region(self) -> Result<&'static mut [u8], Self> {
        let blocked = {
            let inner = unsafe { &*self.inner.get() };
            inner.live != 0 || inner.scope_open || inner.killed
        };
        if blocked {
            return Err(self);
        }
        Ok(self.release(false))
    }

    /// Kill this grant. Zero the original slice and return it.
    ///
    /// Destructors of outstanding boxes are not run. The bytes are cleared so
    /// the next image does not see them.
    ///
    /// # Safety
    ///
    /// No [`GrantBox`], [`Scope`], [`ScopeBuf`], reference, or raw pointer
    /// derived from this grant may be used after this returns, including
    /// `Drop`. The caller has abandoned every stack frame that held one (the
    /// kill path) or has forgotten them and will not observe them again.
    /// [`Grant::into_region`] is the safe path when every box has been dropped
    /// and no scope is open.
    pub unsafe fn reclaim(self) -> &'static mut [u8] {
        self.release(true)
    }

    fn release(self, zero: bool) -> &'static mut [u8] {
        let grant = mem::ManuallyDrop::new(self);
        let inner = unsafe { &*grant.inner.get() };
        let origin = inner.origin;
        let len = inner.origin_len;
        unsafe {
            if zero {
                ptr::write_bytes(origin, 0, len);
            }
            slice::from_raw_parts_mut(origin, len)
        }
    }

    /// Move `value` into a fresh or recycled block of this grant.
    pub fn alloc<'a, T>(&'a self, value: T) -> Result<GrantBox<'a, T>, AllocError> {
        let size = layout_size::<T>()?;
        if size == 0 {
            if self.inner_mut().killed {
                return Err(AllocError::Killed);
            }
            mem::forget(value);
            return Ok(self.unowned(NonNull::<T>::dangling().cast(), drop_typed::<T>));
        }
        let (block, _fresh) = self.take_block(size)?;
        let payload = unsafe { block.add(HEADER) };
        unsafe { payload.cast::<T>().write(value) };
        self.inner_mut().live += 1;
        Ok(self.owned(block, size, drop_typed::<T>))
    }

    /// Zero a byte buffer in the smallest class that can hold `len`.
    pub fn alloc_slice<'a>(&'a self, len: usize) -> Result<GrantBox<'a, [u8]>, AllocError> {
        if len > CLASSES[CLASSES.len() - 1] {
            return Err(AllocError::TooBig);
        }
        if len == 0 {
            if self.inner_mut().killed {
                return Err(AllocError::Killed);
            }
            return Ok(self.unowned(NonNull::<u8>::dangling(), drop_nothing));
        }
        let (block, fresh) = self.take_block(len)?;
        let payload = unsafe { block.add(HEADER) };
        // A carved block was cleared in `take_block`. A recycled one still holds
        // the previous occupant's bytes past `len`, which the caller cannot read.
        if !fresh {
            unsafe { ptr::write_bytes(payload, 0, len) };
        }
        self.inner_mut().live += 1;
        Ok(self.owned(block, len, drop_nothing))
    }

    fn owned<T: ?Sized>(
        &self,
        block: *mut u8,
        len: usize,
        drop_value: unsafe fn(*mut u8),
    ) -> GrantBox<'_, T> {
        let class = class_index(block).expect("header was just written") as u8;
        GrantBox {
            grant: self,
            block: unsafe { NonNull::new_unchecked(block) },
            class,
            len,
            drop_value,
            _type: PhantomData,
        }
    }

    fn unowned<T: ?Sized>(
        &self,
        payload: NonNull<u8>,
        drop_value: unsafe fn(*mut u8),
    ) -> GrantBox<'_, T> {
        GrantBox {
            grant: self,
            block: payload,
            class: UNOWNED,
            len: 0,
            drop_value,
            _type: PhantomData,
        }
    }

    /// Borrow the scratch tail. Dropping the returned guard rewinds that tail.
    ///
    /// Fails when a guard is already open, including one that was forgotten.
    pub fn scope(&self) -> Result<Scope<'_>, AllocError> {
        let inner = self.inner_mut();
        if inner.killed {
            return Err(AllocError::Killed);
        }
        if inner.scope_open {
            return Err(AllocError::ScopeOpen);
        }
        inner.scope_open = true;
        Ok(Scope { grant: self })
    }

    /// The bool is true when the block was just carved and its payload is already zero.
    fn take_block(&self, payload_len: usize) -> Result<(*mut u8, bool), AllocError> {
        let class = class_for(payload_len).ok_or(AllocError::TooBig)?;
        let inner = self.inner_mut();
        if inner.killed {
            return Err(AllocError::Killed);
        }
        if let Some(block) = pop_free(&mut inner.free[class]) {
            inner.free_count[class] = inner.free_count[class].saturating_sub(1);
            inner.used_count[class] = inner.used_count[class].saturating_add(1);
            write_header(block, class);
            return Ok((block, false));
        }
        let stride = stride_of(CLASSES[class]);
        let at = align_up(inner.cursor, ALIGN);
        let end = at.checked_add(stride).ok_or(AllocError::Exhausted)?;
        if end > inner.slab_bytes {
            return Err(AllocError::Exhausted);
        }
        inner.cursor = end;
        inner.used_count[class] = inner.used_count[class].saturating_add(1);
        let block = unsafe { inner.base.add(at) };
        unsafe { ptr::write_bytes(block, 0, stride) };
        write_header(block, class);
        Ok((block, true))
    }

    fn recycle(&self, block: NonNull<u8>, class: usize) {
        let inner = self.inner_mut();
        inner.used_count[class] = inner.used_count[class].saturating_sub(1);
        inner.free_count[class] = inner.free_count[class].saturating_add(1);
        inner.live = inner.live.saturating_sub(1);
        push_free(&mut inner.free[class], block.as_ptr());
    }

    /// Interior mutability for the freelist. The grant is single-threaded.
    #[allow(clippy::mut_from_ref)]
    fn inner_mut(&self) -> &mut Inner {
        unsafe { &mut *self.inner.get() }
    }
}

impl<'a, T> GrantBox<'a, T> {
    /// Borrow the value stored in this block.
    pub fn get(&self) -> &T {
        unsafe { &*self.payload().cast::<T>() }
    }

    /// Borrow the value exclusively.
    pub fn get_mut(&mut self) -> &mut T {
        unsafe { &mut *self.payload().cast::<T>() }
    }
}

impl<'a> GrantBox<'a, [u8]> {
    /// Bytes the caller asked for. Padding in the size class is not included.
    pub fn len(&self) -> usize {
        self.len
    }

    /// True when the caller asked for zero bytes.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Size-class payload. Larger than [`Self::len`] when the request rounded up.
    pub fn capacity(&self) -> usize {
        class_index(self.block.as_ptr())
            .map(|class| CLASSES[class])
            .unwrap_or(0)
    }

    /// The visible bytes, `len` long.
    pub fn as_bytes(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.payload(), self.len) }
    }

    /// The visible bytes, exclusively.
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.payload(), self.len) }
    }
}

impl<T: ?Sized> GrantBox<'_, T> {
    fn payload(&self) -> *mut u8 {
        if self.class == UNOWNED {
            self.block.as_ptr()
        } else {
            unsafe { self.block.as_ptr().add(HEADER) }
        }
    }
}

impl<T: ?Sized> Drop for GrantBox<'_, T> {
    fn drop(&mut self) {
        let payload = self.payload();
        if self.class == UNOWNED {
            unsafe { (self.drop_value)(payload) };
            return;
        }
        // Return the block even when the value destructor panics. The
        // destructor runs first, while its bytes are still intact.
        struct ReturnBlock<'a> {
            grant: &'a Grant,
            block: NonNull<u8>,
            class: usize,
        }
        impl Drop for ReturnBlock<'_> {
            fn drop(&mut self) {
                self.grant.recycle(self.block, self.class);
            }
        }
        let _guard = ReturnBlock {
            grant: self.grant,
            block: self.block,
            class: self.class as usize,
        };
        unsafe { (self.drop_value)(payload) };
    }
}

impl<'a> Scope<'a> {
    /// Place `value` at the bump pointer and advance it.
    pub fn alloc<T>(&self, value: T) -> Result<ScopeBuf<'_, T>, AllocError> {
        let size = layout_size::<T>()?;
        if size == 0 {
            if self.grant.inner_mut().killed {
                return Err(AllocError::Killed);
            }
            mem::forget(value);
            let ptr = NonNull::<T>::dangling().as_ptr().cast::<u8>();
            return Ok(ScopeBuf {
                scope: self,
                ptr: unsafe { NonNull::new_unchecked(ptr) },
                len: 0,
                generation: self.generation(),
                drop_value: drop_typed::<T>,
                _type: PhantomData,
            });
        }
        let ptr = self.bump(size)?;
        unsafe { ptr.cast::<T>().write(value) };
        Ok(ScopeBuf {
            scope: self,
            ptr: unsafe { NonNull::new_unchecked(ptr) },
            len: size,
            generation: self.generation(),
            drop_value: drop_typed::<T>,
            _type: PhantomData,
        })
    }

    /// Place `len` zeroed bytes at the bump pointer and advance it.
    pub fn alloc_slice(&self, len: usize) -> Result<ScopeBuf<'_, [u8]>, AllocError> {
        if len > CLASSES[CLASSES.len() - 1] {
            return Err(AllocError::TooBig);
        }
        let ptr = self.bump(len)?;
        // The tail was zeroed by `Grant::new` and is zeroed again by `reset`.
        Ok(ScopeBuf {
            scope: self,
            ptr: unsafe { NonNull::new_unchecked(ptr) },
            len,
            generation: self.generation(),
            drop_value: drop_nothing,
            _type: PhantomData,
        })
    }

    /// Move the bump pointer back to the start of the tail.
    ///
    /// Scratch allocated before this call is reusable. A [`ScopeBuf`] still
    /// borrowing this scope keeps `reset` from compiling.
    pub fn reset(&mut self) {
        let inner = self.grant.inner_mut();
        let tail_offset = align_up(inner.slab_bytes, ALIGN);
        let used = inner.bump;
        if used > 0 && tail_offset + used <= inner.region_len {
            unsafe { ptr::write_bytes(inner.base.add(tail_offset), 0, used) };
        }
        inner.bump = 0;
        if inner.generation == u32::MAX {
            inner.killed = true;
        } else {
            inner.generation += 1;
        }
    }

    fn bump(&self, len: usize) -> Result<*mut u8, AllocError> {
        let inner = self.grant.inner_mut();
        if inner.killed {
            return Err(AllocError::Killed);
        }
        if len == 0 {
            return Ok(NonNull::<u8>::dangling().as_ptr());
        }
        let tail_offset = align_up(inner.slab_bytes, ALIGN);
        let tail_len = inner.region_len.saturating_sub(tail_offset);
        let at = align_up(inner.bump, ALIGN);
        let end = at
            .checked_add(align_up(len, ALIGN))
            .ok_or(AllocError::Exhausted)?;
        if end > tail_len {
            return Err(AllocError::Exhausted);
        }
        inner.bump = end;
        Ok(unsafe { inner.base.add(tail_offset).add(at) })
    }

    fn generation(&self) -> u32 {
        self.grant.inner_mut().generation
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        self.reset();
        self.grant.inner_mut().scope_open = false;
    }
}

impl<'a, T> ScopeBuf<'a, T> {
    /// Borrow the scratch value.
    pub fn get(&self) -> Result<&T, AllocError> {
        self.ensure_current()?;
        Ok(unsafe { self.ptr.cast::<T>().as_ref() })
    }

    /// Borrow the scratch value exclusively.
    pub fn get_mut(&mut self) -> Result<&mut T, AllocError> {
        self.ensure_current()?;
        Ok(unsafe { self.ptr.cast::<T>().as_mut() })
    }
}

impl<'a> ScopeBuf<'a, [u8]> {
    /// The bytes this scratch allocation asked for.
    pub fn get(&self) -> Result<&[u8], AllocError> {
        self.ensure_current()?;
        Ok(unsafe { core::slice::from_raw_parts(self.ptr.as_ptr(), self.len) })
    }

    /// The bytes this scratch allocation asked for, exclusively.
    pub fn get_mut(&mut self) -> Result<&mut [u8], AllocError> {
        self.ensure_current()?;
        Ok(unsafe { core::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) })
    }
}

impl<T: ?Sized> ScopeBuf<'_, T> {
    fn ensure_current(&self) -> Result<(), AllocError> {
        if self.generation != self.scope.generation() {
            self.scope.grant.inner_mut().killed = true;
            return Err(AllocError::Killed);
        }
        Ok(())
    }
}

impl<T: ?Sized> Drop for ScopeBuf<'_, T> {
    fn drop(&mut self) {
        // The bump pointer stays where it is. Only `Scope::reset` rewinds it.
        if self.generation == self.scope.generation() {
            unsafe { (self.drop_value)(self.ptr.as_ptr()) };
        }
    }
}

unsafe fn drop_typed<T>(ptr: *mut u8) {
    ptr::drop_in_place(ptr.cast::<T>());
}

unsafe fn drop_nothing(_ptr: *mut u8) {}

fn layout_size<T>() -> Result<usize, AllocError> {
    if align_of::<T>() > ALIGN || size_of::<T>() > CLASSES[CLASSES.len() - 1] {
        return Err(AllocError::BadLayout);
    }
    Ok(size_of::<T>())
}

fn class_for(len: usize) -> Option<usize> {
    CLASSES.iter().position(|class| len <= *class)
}

fn stride_of(class: usize) -> usize {
    align_up(HEADER + class, ALIGN)
}

fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}

fn fit_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl RamPool {
    /// `ram_bytes` is the descriptor's grant pool. `grant_cap` is the largest
    /// region one image may reserve.
    pub fn new(ram_bytes: u32, grant_cap: u32) -> Self {
        Self {
            ram_bytes,
            grant_cap,
            reserved_bytes: 0,
        }
    }

    /// Hold `region_bytes` for a grant that is about to be created.
    ///
    /// `TooBig` means the region is above `grant_cap`. `Exhausted` means the
    /// pool does not have that many unreserved bytes. Either failure leaves
    /// the pool as it was.
    pub fn reserve(&mut self, region_bytes: u32) -> Result<Reservation, AllocError> {
        if region_bytes > self.grant_cap {
            return Err(AllocError::TooBig);
        }
        let unreserved = self.ram_bytes.saturating_sub(self.reserved_bytes);
        if region_bytes > unreserved {
            return Err(AllocError::Exhausted);
        }
        self.reserved_bytes += region_bytes;
        Ok(Reservation {
            bytes: region_bytes,
        })
    }

    /// Return a reservation to the pool. A second call does not compile: the token is gone.
    pub fn release(&mut self, reservation: Reservation) {
        self.reserved_bytes = self.reserved_bytes.saturating_sub(reservation.bytes);
    }

    /// Pool totals. The packet fields are zero until sockets exist.
    pub fn device_memory(&self) -> DeviceMemory {
        DeviceMemory {
            ram_bytes: self.ram_bytes,
            reserved_bytes: self.reserved_bytes,
            unreserved_bytes: self.ram_bytes.saturating_sub(self.reserved_bytes),
            packet_bytes: 0,
            packet_used_bytes: 0,
            packet_free_bytes: 0,
        }
    }

    /// Grant size and bytes in use for one image. The inventory is the caller.
    pub fn image_memory(grant: &Grant) -> ImageMemory {
        let stats = grant.stats();
        ImageMemory {
            grant_bytes: stats.region_bytes,
            slab_used_bytes: stats.slab_used_bytes,
            scope_used_bytes: stats.scope_used_bytes,
        }
    }
}

/// Zero the alignment prefix, the gap up to the aligned tail, and the scope tail.
/// The slab and the stack stay untouched.
fn clear_install(
    region: &mut [u8],
    skip: usize,
    slab_bytes: usize,
    stack_bytes: usize,
    window_bytes: usize,
) {
    region[..skip].fill(0);
    let slab_end = skip + slab_bytes;
    let tail_at = skip + align_up(slab_bytes, ALIGN);
    let window_at = region.len() - stack_bytes - window_bytes;
    if tail_at > slab_end {
        region[slab_end..tail_at].fill(0);
    }
    if tail_at < window_at {
        region[tail_at..window_at].fill(0);
    }
}

fn write_header(block: *mut u8, class: usize) {
    unsafe {
        block.cast::<u32>().write(class as u32);
    }
}

fn class_index(block: *const u8) -> Option<usize> {
    let class = unsafe { block.cast::<u32>().read() } as usize;
    if class < CLASSES.len() {
        Some(class)
    } else {
        None
    }
}

fn pop_free(head: &mut *mut u8) -> Option<*mut u8> {
    if head.is_null() {
        return None;
    }
    let block = *head;
    let next = unsafe { block.add(HEADER).cast::<*mut u8>().read() };
    *head = next;
    Some(block)
}

fn push_free(head: &mut *mut u8, block: *mut u8) {
    unsafe { block.add(HEADER).cast::<*mut u8>().write(*head) };
    *head = block;
}

#[cfg(test)]
mod fault_tests {
    use super::*;
    extern crate std;

    fn region(bytes: usize) -> &'static mut [u8] {
        let layout = std::alloc::Layout::from_size_align(bytes, ALIGN).unwrap();
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null());
        unsafe { std::slice::from_raw_parts_mut(ptr, bytes) }
    }

    #[test]
    fn stale_scope_kills_the_grant_without_panicking() {
        let grant = Grant::new(region(128), 64, 0, 0).unwrap();
        let other = Grant::new(region(128), 64, 0, 0).unwrap();
        let kept = other.alloc(7_u8).unwrap();
        let scope = grant.scope().unwrap();
        let buf = scope.alloc_slice(4).unwrap();

        grant.inner_mut().generation = grant.inner_mut().generation.wrapping_add(1);

        assert!(matches!(buf.get(), Err(AllocError::Killed)));
        assert!(grant.is_killed());
        assert!(matches!(grant.alloc_slice(1), Err(AllocError::Killed)));
        assert!(!other.is_killed());
        assert_eq!(*kept.get(), 7);

        std::mem::forget(buf);
        std::mem::forget(scope);
        let Err(grant) = grant.into_region() else {
            panic!("into_region returned a killed grant");
        };
        let memory = unsafe { grant.reclaim() };
        assert!(memory.iter().all(|byte| *byte == 0));
        assert_eq!(*kept.get(), 7);
    }

    #[test]
    fn corrupt_header_does_not_retarget_the_freelist() {
        let grant = Grant::new(region(256), 160, 0, 0).unwrap();
        let boxed = grant.alloc_slice(4).unwrap();
        let addr = boxed.as_bytes().as_ptr() as usize;
        unsafe { boxed.block.as_ptr().cast::<u32>().write(4) };
        assert_eq!(boxed.capacity(), 1500);
        drop(boxed);
        assert!(!grant.is_killed());
        assert!(matches!(
            grant.alloc_slice(1500),
            Err(AllocError::Exhausted)
        ));
        let again = grant.alloc_slice(4).unwrap();
        assert_eq!(again.as_bytes().as_ptr() as usize, addr);
    }

    #[test]
    fn generation_saturates_and_kills() {
        let grant = Grant::new(region(128), 64, 0, 0).unwrap();
        let mut scope = grant.scope().unwrap();
        grant.inner_mut().generation = u32::MAX;
        scope.reset();
        assert!(grant.is_killed());
        assert!(matches!(scope.alloc_slice(1), Err(AllocError::Killed)));
    }

    #[test]
    fn empty_scope_alloc_on_a_killed_grant_is_refused() {
        let grant = Grant::new(region(128), 64, 0, 0).unwrap();
        let scope = grant.scope().unwrap();
        grant.inner_mut().killed = true;
        assert!(matches!(scope.alloc_slice(0), Err(AllocError::Killed)));
        assert!(matches!(scope.alloc_slice(1), Err(AllocError::Killed)));
    }
}
