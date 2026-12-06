use std::ffi::{c_char, c_int, c_long};
use std::{mem::MaybeUninit, ptr};

use crate::jalali::Date;

#[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
compile_error!("The local-time binding requires a 64-bit Linux target.");

// The 64-bit Linux libc definitions use long for time_t and struct tm's GMT offset.
#[repr(C)]
struct Tm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: c_long,
    tm_zone: *const c_char,
}

unsafe extern "C" {
    fn time(timer: *mut c_long) -> c_long;
    fn localtime_r(timer: *const c_long, result: *mut Tm) -> *mut Tm;
}

pub(crate) fn today() -> Option<Date> {
    let mut local = MaybeUninit::<Tm>::uninit();
    // SAFETY: time accepts a null pointer. localtime_r writes to the provided Tm
    // buffer and returns a non-null pointer on success.
    let local = unsafe {
        let seconds = time(ptr::null_mut());
        if localtime_r(&seconds, local.as_mut_ptr()).is_null() {
            return None;
        }
        local.assume_init()
    };

    Some(Date::from_gregorian(
        i64::from(local.tm_year) + 1900,
        i64::from(local.tm_mon) + 1,
        i64::from(local.tm_mday),
    ))
}
