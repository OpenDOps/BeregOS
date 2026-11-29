//! Kernel packet pool. Eight packets, separate from every image grant.

use bereg_alloc::AllocError;

/// Bytes one packet can carry. A longer checkout is [`AllocError::TooBig`].
pub const PACKET_BYTES: usize = bereg_abi::PACKET_BYTES;

/// Packets in the Mac test pool.
pub const PACKET_CAP: usize = bereg_abi::PACKET_CAP as usize;

/// Packet cap for a datagram or kernel event. Open above this checks out nothing.
pub const DEPTH_CAP: u32 = bereg_abi::PACKET_CAP;

/// Byte cap for a stream. Open above this checks out nothing.
pub use bereg_abi::BYTE_CAP;

/// Fixed packet storage. Checkout returns a pointer into this pool.
pub struct PacketPool {
    packets: [[u8; PACKET_BYTES]; PACKET_CAP],
    free: [u8; PACKET_CAP],
    free_len: usize,
}

impl PacketPool {
    pub const fn new() -> Self {
        Self {
            packets: [[0; PACKET_BYTES]; PACKET_CAP],
            free: [0, 1, 2, 3, 4, 5, 6, 7],
            free_len: PACKET_CAP,
        }
    }

    pub fn free_count(&self) -> usize {
        self.free_len
    }

    /// Take one packet for a datagram of `len` bytes. `len` above 1500 checks out nothing.
    pub fn checkout(&mut self, len: usize) -> Result<*mut u8, AllocError> {
        if len > PACKET_BYTES {
            return Err(AllocError::TooBig);
        }
        if self.free_len == 0 {
            return Err(AllocError::Exhausted);
        }
        self.free_len -= 1;
        let index = self.free[self.free_len] as usize;
        self.packets[index].fill(0);
        Ok(self.packets[index].as_mut_ptr())
    }

    /// Put a packet from [`PacketPool::checkout`] back. A foreign pointer is refused.
    pub fn release(&mut self, ptr: *mut u8) -> bool {
        let Some(index) = self.index_of(ptr) else {
            return false;
        };
        if self.free[..self.free_len].contains(&(index as u8)) {
            return false;
        }
        self.free[self.free_len] = index as u8;
        self.free_len += 1;
        true
    }

    pub fn contains(&self, ptr: *const u8) -> bool {
        self.index_of(ptr).is_some()
    }

    fn index_of(&self, ptr: *const u8) -> Option<usize> {
        if ptr.is_null() {
            return None;
        }
        let base = self.packets.as_ptr() as usize;
        let addr = ptr as usize;
        if addr < base {
            return None;
        }
        let offset = addr - base;
        if offset % PACKET_BYTES != 0 {
            return None;
        }
        let index = offset / PACKET_BYTES;
        if index < PACKET_CAP {
            Some(index)
        } else {
            None
        }
    }
}
