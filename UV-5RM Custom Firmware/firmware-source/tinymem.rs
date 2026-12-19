//! Byte-at-a-time memory routines, shared by the firmware and every app.
//!
//! The library's fast versions take 0.2 to 1.6 KB per build (up to a sixth of
//! an app's 8 KB arena) and are built for large blocks; nothing here copies
//! more than a few KB, and flash and screen work wait on the hardware anyway.
//! Ours are strong symbols, so they replace the library's weak ones.
//!
//! Volatile accesses stop the compiler turning these loops back into calls to
//! themselves. Every entry point calls only `copy`, `fill` or `copy_back`:
//! calling `memset` or `memcpy` by name here would be read as the built-in and
//! compiled into a call back to `__aeabi_memclr` and friends, forever.
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::ptr::{read_volatile, write_volatile};

#[inline(never)]
unsafe fn copy(d: *mut u8, s: *const u8, n: usize) {
    let mut i = 0;
    while i < n {
        write_volatile(d.add(i), read_volatile(s.add(i)));
        i += 1;
    }
}

/// Copies from the end, for an overlapping move to a higher address.
#[inline(never)]
unsafe fn copy_back(d: *mut u8, s: *const u8, n: usize) {
    let mut i = n;
    while i > 0 {
        i -= 1;
        write_volatile(d.add(i), read_volatile(s.add(i)));
    }
}

#[inline(never)]
unsafe fn fill(d: *mut u8, c: u8, n: usize) {
    let mut i = 0;
    while i < n {
        write_volatile(d.add(i), c);
        i += 1;
    }
}

unsafe fn moved(d: *mut u8, s: *const u8, n: usize) {
    if (d as usize) <= (s as usize) || (d as usize) >= (s as usize) + n {
        copy(d, s, n);
    } else {
        copy_back(d, s, n);
    }
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    copy(dst as *mut u8, src as *const u8, n);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    moved(dst as *mut u8, src as *const u8, n);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, c: i32, n: usize) -> *mut c_void {
    fill(dst as *mut u8, c as u8, n);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a as *const u8, b as *const u8);
    let mut i = 0;
    while i < n {
        let (x, y) = (read_volatile(a.add(i)), read_volatile(b.add(i)));
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    memcmp(a, b, n)
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memcpy(dst: *mut c_void, src: *const c_void, n: usize) {
    copy(dst as *mut u8, src as *const u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memcpy4(dst: *mut c_void, src: *const c_void, n: usize) {
    copy(dst as *mut u8, src as *const u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memcpy8(dst: *mut c_void, src: *const c_void, n: usize) {
    copy(dst as *mut u8, src as *const u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memmove(dst: *mut c_void, src: *const c_void, n: usize) {
    moved(dst as *mut u8, src as *const u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memmove4(dst: *mut c_void, src: *const c_void, n: usize) {
    moved(dst as *mut u8, src as *const u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memmove8(dst: *mut c_void, src: *const c_void, n: usize) {
    moved(dst as *mut u8, src as *const u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memset(dst: *mut c_void, n: usize, c: i32) {
    fill(dst as *mut u8, c as u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memset4(dst: *mut c_void, n: usize, c: i32) {
    fill(dst as *mut u8, c as u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memset8(dst: *mut c_void, n: usize, c: i32) {
    fill(dst as *mut u8, c as u8, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memclr(dst: *mut c_void, n: usize) {
    fill(dst as *mut u8, 0, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memclr4(dst: *mut c_void, n: usize) {
    fill(dst as *mut u8, 0, n);
}

#[no_mangle]
pub unsafe extern "C" fn __aeabi_memclr8(dst: *mut c_void, n: usize) {
    fill(dst as *mut u8, 0, n);
}
