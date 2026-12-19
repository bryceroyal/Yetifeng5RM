#![no_std]
#![no_main]

use bf5rh_abi::{Api, AppEvent, AppResult};

mod logic;

static mut API_PTR: *const Api = core::ptr::null();

#[no_mangle]
pub extern "C" fn app_entry(api: &Api, ev: AppEvent) -> AppResult {
    unsafe {
        API_PTR = api as *const Api;
    }
    logic::entry(api, ev)
}

/// Small memory routines in place of the library's large ones.
#[path = "../../../tinymem.rs"]
mod tinymem;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe {
        let ptr = API_PTR;
        if !ptr.is_null() {
            ((*ptr).app_fault)(0);
        }
    }
    loop {}
}
