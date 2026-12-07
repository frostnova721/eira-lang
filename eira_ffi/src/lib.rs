pub mod codec;
mod reader;

use std::ffi::{CStr, CString, c_char, c_int};

use eira::{
    EiraVM,
    compiler::compiler::{Compiler, CompilerOptions},
    runtime::vm::InterpretResult,
};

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
