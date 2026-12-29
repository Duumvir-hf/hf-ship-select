//! Guarded reads and writes of game memory.

use std::mem::{size_of, MaybeUninit};

use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS,
};

pub(crate) fn readable(address: usize, size: usize) -> bool {
    if address < 0x1_0000 {
        return false;
    }

    let mut information = MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
    // SAFETY: VirtualQuery only inspects an address; the buffer is sized and aligned for the struct.
    let queried = unsafe {
        VirtualQuery(
            address as *const _,
            information.as_mut_ptr(),
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };

    if queried != size_of::<MEMORY_BASIC_INFORMATION>() {
        return false;
    }

    // SAFETY: VirtualQuery returned a complete structure.
    let information = unsafe { information.assume_init() };
    if information.State != MEM_COMMIT
        || information.Protect == PAGE_NOACCESS
        || information.Protect & PAGE_GUARD != 0
    {
        return false;
    }

    let region_offset = address.saturating_sub(information.BaseAddress as usize);
    size <= information.RegionSize.saturating_sub(region_offset)
}

/// Reads an unaligned `T` from `address`.
///
/// # Safety
///
/// `address` must be readable for `size_of::<T>()` bytes.
pub(crate) unsafe fn read<T: Copy>(address: usize) -> T {
    // SAFETY: the caller guarantees readability.
    unsafe { std::ptr::read_unaligned(address as *const T) }
}

/// Writes an unaligned `T` to `address`.
///
/// # Safety
///
/// `address` must be writable for `size_of::<T>()` bytes.
pub(crate) unsafe fn write<T: Copy>(address: usize, value: T) {
    // SAFETY: the caller guarantees writability.
    unsafe { std::ptr::write_unaligned(address as *mut T, value) }
}

/// Reads a pointer-sized value at `address`.
pub(crate) fn pointer(address: usize) -> usize {
    if !readable(address, size_of::<usize>()) {
        return 0;
    }
    // SAFETY: just proved readable.
    unsafe { read::<usize>(address) }
}

pub(crate) fn f32_or(address: usize, fallback: f32) -> f32 {
    if !readable(address, size_of::<f32>()) {
        return fallback;
    }
    // SAFETY: just proved readable.
    unsafe { read::<f32>(address) }
}

pub(crate) fn u64_or(address: usize, fallback: u64) -> u64 {
    if !readable(address, size_of::<u64>()) {
        return fallback;
    }
    // SAFETY: just proved readable.
    unsafe { read::<u64>(address) }
}

pub(crate) fn i32_or(address: usize, fallback: i32) -> i32 {
    if !readable(address, size_of::<i32>()) {
        return fallback;
    }
    // SAFETY: just proved readable.
    unsafe { read::<i32>(address) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unmapped_address_is_not_readable() {
        assert!(!readable(0, 1));
        assert!(!readable(0x10, 1));
    }
}
