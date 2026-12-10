use std::ffi::{CStr, CString, c_char, c_int};
use std::ptr;

use eira::runtime::host_value::{HostValue, to_host_with_depth};
use eira::values::promise::PromiseState;

use crate::codec::{decode, encode};
use crate::{DONE, ERROR, EiraRuntime, WAITING};

impl EiraRuntime {
    fn cast_error(&mut self, message: &str) -> c_int {
        self.error = CString::new(message.replace('\0', "\\0")).unwrap();
        ERROR
    }

    fn queue_cast(&mut self, name: &str, payload: &[u8]) -> Result<u64, String> {
        let HostValue::List(args) = decode(payload)? else {
            return Err("Cast arguments must be encoded as a list.".into());
        };
        let handle = self
            .last_cast
            .checked_add(1)
            .ok_or("Cast handles exhausted.")?;
        let promise = self
            .vm
            .begin_host_cast(name, args)
            .map_err(|e| e.to_string())?;
        self.casts.insert(handle, promise);
        self.last_cast = handle;
        Ok(handle)
    }
}

/// Reports whether a spell is long without queuing it.
///
/// # Safety
/// Use a live, exclusively accessed runtime, a NUL-terminated name and a
/// disjoint writable output slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn eira_is_long(
    runtime: *mut EiraRuntime,
    name: *const c_char,
    arg_count: usize,
    out: *mut bool,
) -> c_int {
    let Some(out) = (unsafe { out.as_mut() }) else {
        return ERROR;
    };
    *out = false;
    let Some(rt) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };
    if rt.poisoned {
        return ERROR;
    }
    if name.is_null() {
        return rt.cast_error("Missing spell name.");
    }
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return rt.cast_error("Spell name must be UTF-8.");
    };
    match rt.vm.resolve_spell(name, arg_count) {
        Ok(closure) => {
            *out = closure.spell.is_long;
            DONE
        }
        Err(error) => rt.cast_error(&error.to_string()),
    }
}

/// Queues a named cast. Returns DONE and a nonzero runtime-local handle on success.
/// Pass an encoded list, including an encoded empty list for a zero-argument spell.
/// Drive execution with eira_resume. Read diagnostics with eira_get_error.
///
/// # Safety
/// Use a live runtime with exclusive access. Non-null name must be NUL-terminated,
/// args must be readable for len bytes, and out_handle must be writable and disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn eira_cast(
    runtime: *mut EiraRuntime,
    name: *const c_char,
    args: *const u8,
    len: usize,
    out_handle: *mut u64,
) -> c_int {
    let Some(handle) = (unsafe { out_handle.as_mut() }) else {
        return ERROR;
    };
    *handle = 0;
    let Some(rt) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };

    if rt.poisoned {
        return ERROR;
    }

    if name.is_null() || args.is_null() || len > isize::MAX as usize {
        return rt.cast_error("Invalid spell name or argument buffer.");
    }
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return rt.cast_error("Spell name must be UTF-8.");
    };
    match rt.queue_cast(name, unsafe { std::slice::from_raw_parts(args, len) }) {
        Ok(id) => {
            *handle = id;
            DONE
        }
        Err(message) => rt.cast_error(&message),
    }
}

/// Polls without advancing execution. WAITING preserves the handle. Reading a
/// finished or broken cast consumes its handle. On ERROR use eira_get_error.
/// DONE returns encoded bytes owned by the runtime, valid until the next
/// successful result read or eira_free. Copy them before then.
///
/// # Safety
/// Use a live, exclusively accessed runtime and two disjoint writable output slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn eira_result(
    runtime: *mut EiraRuntime,
    handle: u64,
    out_bytes: *mut *const u8,
    out_len: *mut usize,
) -> c_int {
    if out_bytes.is_null() || out_len.is_null() {
        return ERROR;
    }
    unsafe {
        *out_bytes = ptr::null();
        *out_len = 0;
    }
    let Some(rt) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };

    if rt.poisoned {
        return ERROR;
    }

    let Some(promise) = rt.casts.get(&handle) else {
        return rt.cast_error("Unknown cast handle.");
    };
    let value = match &*promise.borrow() {
        PromiseState::Pending { .. } => return WAITING,
        PromiseState::Broken(message) => Err(message.clone()),
        PromiseState::Fulfilled(value) => to_host_with_depth(value, crate::codec::MAX_DEPTH),
    };
    rt.casts.remove(&handle);
    match value {
        Ok(value) => {
            rt.result_bytes.clear();
            encode(&value, &mut rt.result_bytes);
            unsafe {
                *out_bytes = rt.result_bytes.as_ptr();
                *out_len = rt.result_bytes.len();
            }
            DONE
        }
        Err(message) => rt.cast_error(&message),
    }
}
