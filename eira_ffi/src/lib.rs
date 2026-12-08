pub mod codec;
mod reader;

use std::ffi::{CStr, CString, c_char, c_int};

use eira::{
    EiraVM,
    compiler::compiler::{Compiler, CompilerOptions},
    runtime::{host_value::HostValue, vm::InterpretResult},
};

use crate::codec::{decode, encode};

const DONE: c_int = 0;
const WAITING: c_int = 1;
const ERROR: c_int = 2;

pub struct EiraRuntime {
    vm: EiraVM,
    error: CString,
}

impl EiraRuntime {
    fn status(&mut self, res: InterpretResult) -> c_int {
        match res {
            InterpretResult::Waiting => WAITING,
            InterpretResult::RuntimeError(error) => {
                self.error = CString::new(error.to_string()).unwrap_or_default();
                ERROR
            }
            _ => DONE,
        }
    }
}

pub struct EiraReply {
    result: Option<Result<HostValue, String>>,
}

pub type SyncCallback =
    extern "C" fn(tag: u64, reply: *mut EiraReply, args: *const u8, args_len: usize);

pub type DeferredCallback = extern "C" fn(tag: u64, ticket: u64, args: *const u8, args_len: usize);

fn byte_slice<'a>(bytes: *const u8, len: usize) -> &'a [u8] {
    if bytes.is_null() || len == 0 {
        return &[];
    }

    unsafe { std::slice::from_raw_parts(bytes, len) }
}

/// Creates a new Eira Runtime
#[unsafe(no_mangle)]
pub extern "C" fn eira_new(source: *const c_char) -> *mut EiraRuntime {
    if source.is_null() {
        return std::ptr::null_mut();
    }

    let c_str = unsafe { CStr::from_ptr(source) };
    let Ok(source_str) = c_str.to_str() else {
        return std::ptr::null_mut();
    };

    let compiler_options = CompilerOptions {
        no_warnings: true,
        ..Default::default()
    };

    let mut compiler = Compiler::new("plugin".to_owned(), compiler_options, None);

    let Ok(code) = compiler.compile_to_bytecode_from_string(source_str) else {
        return std::ptr::null_mut();
    };

    let runtime = EiraRuntime {
        vm: EiraVM::init(code),
        error: CString::default(),
    };

    Box::into_raw(Box::new(runtime))
}

/// Frees the memory allocated for the EiraRuntime.
#[unsafe(no_mangle)]
pub extern "C" fn eira_free(runtime: *mut EiraRuntime) {
    if runtime.is_null() {
        return;
    }

    drop(unsafe { Box::from_raw(runtime) });
}

/// Run the program. Returns DONE, WAITING or ERROR.
#[unsafe(no_mangle)]
pub extern "C" fn eira_start(runtime: *mut EiraRuntime) -> c_int {
    let runtime = unsafe { &mut *runtime };
    let res = runtime.vm.start();
    runtime.status(res)
}

/// Continues the execution after a ticket completion. Retruns DONE, WAITING or ERROR.
#[unsafe(no_mangle)]
pub extern "C" fn eira_resume(runtime: *mut EiraRuntime) -> c_int {
    let runtime = unsafe { &mut *runtime };
    let res = runtime.vm.resume();
    runtime.status(res)
}

/// The message from the last occured error
#[unsafe(no_mangle)]
pub extern "C" fn eira_get_error(runtime: *mut EiraRuntime) -> *const c_char {
    let runtime = unsafe { &*runtime };
    runtime.error.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn eira_register_sync(
    runtime: *mut EiraRuntime,
    name: *const c_char,
    tag: u64,
    callback: SyncCallback,
) -> c_int {
    let runtime = unsafe { &mut *runtime };

    if name.is_null() {
        return ERROR;
    }

    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return ERROR;
    };

    let spell_name = name.to_string();

    runtime.vm.register_sync(name, move |args| {
        let mut bytes = vec![];
        encode(&HostValue::List(args), &mut bytes);

        let mut reply = EiraReply { result: None };
        callback(tag, &mut reply, bytes.as_ptr(), bytes.len());

        match reply.result {
            Some(res) => res,
            None => Err(format!("Host did not reply to '{}'", spell_name)),
        }
    });

    DONE
}

#[unsafe(no_mangle)]
pub extern "C" fn eira_register_deferred(
    runtime: *mut EiraRuntime,
    name: *const c_char,
    tag: u64,
    callback: DeferredCallback,
) -> c_int {
    if runtime.is_null() || name.is_null() {
        return ERROR;
    }

    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return ERROR;
    };

    let runtime = unsafe { &mut *runtime };
    runtime.vm.register_deferred(name, move |ticket, args| {
        let mut bytes = vec![];
        encode(&HostValue::List(args), &mut bytes);

        callback(tag, ticket, bytes.as_ptr(), bytes.len());
    });

    DONE
}

#[unsafe(no_mangle)]
pub extern "C" fn eira_reply(reply: *mut EiraReply, ok: bool, bytes: *const u8, len: usize) {
    let reply = unsafe { &mut *reply };
    let bytes = byte_slice(bytes, len);
    reply.result = if ok {
        Some(decode(bytes))
    } else {
        Some(Err(String::from_utf8_lossy(bytes).to_string()))
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn eira_complete(
    runtime: *mut EiraRuntime,
    ticket: u64,
    ok: bool,
    bytes: *const u8,
    len: usize,
) {
    let Some(runtime) = (unsafe { runtime.as_mut() }) else {
        return;
    };

    let res = if bytes.is_null() && len != 0 {
        Err("Missing buffer for deferred spell completion".to_string())
    } else {
        let payload = byte_slice(bytes, len);
        if ok {
            decode(payload)
        } else {
            Err(String::from_utf8_lossy(payload).to_string())
        }
    };
    runtime.vm.complete(ticket, res);
}
