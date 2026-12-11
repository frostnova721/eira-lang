mod cast;
pub mod codec;
mod reader;
pub use cast::{eira_cast, eira_is_long, eira_result};

use std::collections::HashMap;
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
    casts: HashMap<u64, eira::values::promise::PromiseRef>,
    last_cast: u64,
    result_bytes: Vec<u8>,
    poisoned: bool,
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

    fn run(&mut self, step: impl FnOnce(&mut EiraVM) -> InterpretResult) -> c_int {
        if self.poisoned {
            return ERROR;
        }

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| step(&mut self.vm)));

        match result {
            Ok(outcome) => self.status(outcome),
            Err(_) => {
                self.poisoned = true;
                self.error = c"Internal error during plugin execution.".to_owned();
                ERROR
            }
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

fn guard_load<T>(
    load: impl FnOnce() -> Result<T, String> + std::panic::UnwindSafe,
) -> Result<T, String> {
    match std::panic::catch_unwind(load) {
        Ok(result) => result,
        Err(_) => Err("Internal error while loading plugin.".to_owned()),
    }
}

fn compile_runtime(source: &str, modules: HashMap<String, String>) -> Result<EiraRuntime, String> {
    let compiler_options = CompilerOptions {
        no_warnings: true,
        ..Default::default()
    };

    let mut compiler = Compiler::new("plugin".to_owned(), compiler_options, None);
    compiler.modules = modules;

    let compiled_code = compiler
        .compile_to_bytecode_from_string(source)
        .map_err(|e| e.msg)?;

    Ok(EiraRuntime {
        vm: EiraVM::init(compiled_code),
        error: CString::default(),
        casts: HashMap::new(),
        last_cast: 0,
        result_bytes: Vec::new(),
        poisoned: false,
    })
}

/// A named SDK scroll supplied by the host for a single compilation.
#[repr(C)]
pub struct EiraModule {
    pub name: *const c_char,
    pub source: *const c_char,
}

/// Creates a new Eira Runtime
#[unsafe(no_mangle)]
pub extern "C" fn eira_new(source: *const c_char) -> *mut EiraRuntime {
    unsafe { eira_load(source, std::ptr::null(), 0, std::ptr::null_mut()) }
}

/// Compiles a plugin with host-supplied scrolls, keyed by their full tether names.
///
/// # Safety
/// Non-null strings must be readable, NUL-terminated, and valid for this call.
/// With a nonzero count, `modules` must point to that many initialized entries
/// in one contiguous allocation. A non-null `out_error` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn eira_load(
    source: *const c_char,
    modules: *const EiraModule,
    module_count: usize,
    out_error: *mut *mut c_char,
) -> *mut EiraRuntime {
    if !out_error.is_null() {
        unsafe { *out_error = std::ptr::null_mut() };
    }

    let result = if source.is_null() {
        Err("Plugin source was recieved as null.".to_string())
    } else {
        unsafe { CStr::from_ptr(source) }
            .to_str()
            .map_err(|_| "Plugin source must be valid UTF-8.".to_owned())
            .and_then(|source| {
                guard_load(|| {
                    let modules = unsafe { read_modules(modules, module_count) }?;
                    compile_runtime(source, modules)
                })
            })
    };

    match result {
        Ok(runtime) => Box::into_raw(Box::new(runtime)),
        Err(msg) => {
            if !out_error.is_null() {
                unsafe { *out_error = CString::new(msg.replace("\0", "\\0")).unwrap().into_raw() };
            }
            std::ptr::null_mut()
        }
    }
}

unsafe fn read_modules(
    modules: *const EiraModule,
    count: usize,
) -> Result<HashMap<String, String>, String> {
    let mut sources = HashMap::new();
    if count == 0 {
        return Ok(sources);
    }
    if modules.is_null() || count > isize::MAX as usize / std::mem::size_of::<EiraModule>() {
        return Err("Invalid SDK module array.".into());
    }

    for (index, module) in unsafe { std::slice::from_raw_parts(modules, count) }
        .iter()
        .enumerate()
    {
        if module.name.is_null() || module.source.is_null() {
            return Err(format!(
                "SDK module at index {index} requires a name and source."
            ));
        }
        let name = unsafe { CStr::from_ptr(module.name) }
            .to_str()
            .map_err(|_| format!("SDK module name at index {index} must be valid UTF-8."))?;
        if name.is_empty() {
            return Err(format!("SDK module at index {index} has an empty name."));
        }
        let source = unsafe { CStr::from_ptr(module.source) }
            .to_str()
            .map_err(|_| format!("Source for SDK module '{name}' must be valid UTF-8."))?;
        if sources.insert(name.to_owned(), source.to_owned()).is_some() {
            return Err(format!("SDK module '{name}' was supplied more than once."));
        }
    }
    Ok(sources)
}

/// Frees the memory allocated for the EiraRuntime.
#[unsafe(no_mangle)]
pub extern "C" fn eira_free(runtime: *mut EiraRuntime) {
    if runtime.is_null() {
        return;
    }

    drop(unsafe { Box::from_raw(runtime) });
}

/// Frees a diagnostic returned by `eira_load`.
///
/// # Safety
/// Pass null or the original pointer returned through `out_error`, exactly once.
/// The caller must leave the string and its terminating NUL intact.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn eira_free_error(error: *mut c_char) {
    if !error.is_null() {
        unsafe { drop(CString::from_raw(error)) };
    }
}

/// Run the program. Returns DONE, WAITING or ERROR.
#[unsafe(no_mangle)]
pub extern "C" fn eira_start(runtime: *mut EiraRuntime) -> c_int {
    let Some(runtime) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };
    runtime.run(EiraVM::start)
}

/// Continues the execution after a ticket completion. Retruns DONE, WAITING or ERROR.
#[unsafe(no_mangle)]
pub extern "C" fn eira_resume(runtime: *mut EiraRuntime) -> c_int {
    let Some(runtime) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };
    runtime.run(EiraVM::resume)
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
    let Some(runtime) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };

    if runtime.poisoned || name.is_null() {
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

    let Some(runtime) = (unsafe { runtime.as_mut() }) else {
        return ERROR;
    };

    if runtime.poisoned {
        return ERROR;
    }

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

    if runtime.poisoned {
        return;
    }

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

//////////
// TESTS
//////////
///
#[cfg(test)]
mod load_tests {
    use super::guard_load;

    #[test]
    fn compiler_panic_becomes_a_load_error() {
        let result = guard_load(|| -> Result<(), String> {
            panic!("simulated compiler panic");
        });

        assert_eq!(result.unwrap_err(), "Internal error while loading plugin.");
    }
    #[test]
    fn execution_panic_prevents_another_resume() {
        let mut runtime = super::compile_runtime("chant 1;", Default::default()).unwrap();

        let status = runtime.run(|_| panic!("simulated VM panic"));

        assert_eq!(status, super::ERROR);
        assert_eq!(
            runtime.error.as_c_str(),
            c"Internal error during plugin execution."
        );
        assert_eq!(super::eira_resume(&mut runtime), super::ERROR);
    }

    #[test]
    fn poisoned_runtime_rejects_pending_and_new_casts() {
        use super::*;

        let mut runtime =
            compile_runtime("spell answer():: Num { release 42; }", Default::default()).unwrap();
        assert_eq!(eira_start(&mut runtime), DONE);
        let mut args = Vec::new();
        encode(&HostValue::List(vec![]), &mut args);
        let cast = |rt: &mut EiraRuntime, handle: &mut u64| unsafe {
            eira_cast(rt, c"answer".as_ptr(), args.as_ptr(), args.len(), handle)
        };

        let mut pending = 0;
        assert_eq!(cast(&mut runtime, &mut pending), DONE);
        assert_ne!(pending, 0);
        assert_eq!(runtime.run(|_| panic!("simulated VM panic")), ERROR);

        let mut bytes = std::ptr::dangling::<u8>();
        let mut len = 99;
        assert_eq!(
            unsafe { eira_result(&mut runtime, pending, &mut bytes, &mut len) },
            ERROR
        );
        assert!(bytes.is_null());
        assert_eq!(len, 0);

        let mut new_handle = 99;
        assert_eq!(cast(&mut runtime, &mut new_handle), ERROR);
        assert_eq!(new_handle, 0);
        let diagnostic = unsafe { CStr::from_ptr(eira_get_error(&mut runtime)) };
        assert_eq!(diagnostic, c"Internal error during plugin execution.");
    }

    #[test]
    fn poisoned_runtime_rejects_registration_and_ignores_late_completion() {
        use super::*;
        use std::cell::Cell;

        thread_local! { static TICKET: Cell<Option<u64>> = const { Cell::new(None) }; }
        extern "C" fn record(_: u64, ticket: u64, _: *const u8, _: usize) {
            TICKET.set(Some(ticket));
        }
        extern "C" fn sync(_: u64, _: *mut EiraReply, _: *const u8, _: usize) {}

        let mut rt = compile_runtime(
            "ethereal spell fetch():: Promise<Num>; chant bide fetch();",
            Default::default(),
        )
        .unwrap();
        assert_eq!(
            eira_register_deferred(&mut rt, c"fetch".as_ptr(), 0, record),
            DONE
        );
        assert_eq!(eira_start(&mut rt), WAITING);
        let ticket = TICKET.take().unwrap();
        assert_eq!(rt.run(|_| panic!("simulated VM panic")), ERROR);

        assert_eq!(
            eira_register_sync(&mut rt, c"other".as_ptr(), 0, sync),
            ERROR
        );
        assert_eq!(
            eira_register_deferred(&mut rt, c"other".as_ptr(), 0, record),
            ERROR
        );
        let mut bytes = Vec::new();
        encode(&HostValue::Num(42.0), &mut bytes);
        eira_complete(&mut rt, ticket, true, bytes.as_ptr(), bytes.len());
        assert!(rt.vm.reactor.try_finished().is_none());
        assert!(rt.vm.reactor.has_pending());
        let diagnostic = unsafe { CStr::from_ptr(eira_get_error(&mut rt)) };
        assert_eq!(diagnostic, c"Internal error during plugin execution.");
    }
}
