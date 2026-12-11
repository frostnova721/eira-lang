use std::ffi::{CStr, c_char};

use eira_ffi::{
    EiraModule, eira_free, eira_free_error, eira_get_error, eira_load, eira_new, eira_resume,
    eira_start,
};

const DONE: i32 = 0;
const ERROR: i32 = 2;

fn error_text(runtime: *mut eira_ffi::EiraRuntime) -> String {
    let text = unsafe { CStr::from_ptr(eira_get_error(runtime)) };
    text.to_str().unwrap().to_string()
}

#[test]
fn a_program_runs_to_the_end() {
    let runtime = eira_new(c"bind x = 1 + 2; chant x;".as_ptr());
    assert!(!runtime.is_null());

    assert_eq!(eira_start(runtime), DONE);
    assert_eq!(error_text(runtime), "");

    eira_free(runtime);
}

#[test]
fn a_runtime_error_is_reported_with_its_message() {
    let runtime = eira_new(c"bind xs: Deck<Num> = [1, 2]; chant xs[5];".as_ptr());
    assert!(!runtime.is_null());

    assert_eq!(eira_start(runtime), ERROR);
    let message = error_text(runtime);
    assert!(message.contains("Index out of bounds"), "{message}");

    eira_free(runtime);
}

#[test]
fn resuming_a_finished_program_stays_done() {
    let runtime = eira_new(c"chant 1;".as_ptr());

    assert_eq!(eira_start(runtime), DONE);
    assert_eq!(eira_resume(runtime), DONE);

    eira_free(runtime);
}

#[test]
fn source_that_does_not_compile_gives_null() {
    let runtime = eira_new(c"bind x: Num = \"text\";".as_ptr());
    assert!(runtime.is_null());
}

#[test]
fn a_null_source_gives_null() {
    let runtime = eira_new(std::ptr::null());
    assert!(runtime.is_null());
}

#[test]
fn source_that_is_not_utf8_gives_null() {
    let bytes: &[u8] = b"chant \xff;\0";
    let runtime = eira_new(bytes.as_ptr() as *const c_char);
    assert!(runtime.is_null());
}

#[test]
fn freeing_null_does_nothing() {
    eira_free(std::ptr::null_mut());
}

#[test]
fn invalid_plugin_returns_a_compiler_diagnostic() {
    let mut error = std::ptr::null_mut();
    let runtime = unsafe {
        eira_load(
            c"bind x: Num = \"text\";".as_ptr(),
            std::ptr::null(),
            0,
            &mut error,
        )
    };

    assert!(runtime.is_null());
    assert!(!error.is_null());

    let message = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();
    unsafe { eira_free_error(error) };

    assert!(message.contains("Num"), "{message}");
}

#[test]
fn valid_plugin_clears_the_error_slot() {
    // Start with a non-null pointer so the test proves Rust clears the slot.
    let mut error = std::ptr::dangling_mut::<c_char>();
    let runtime = unsafe { eira_load(c"chant 1;".as_ptr(), std::ptr::null(), 0, &mut error) };

    assert!(!runtime.is_null());
    assert!(error.is_null());
    eira_free(runtime);
}

#[test]
fn duplicate_sdk_module_names_return_a_diagnostic() {
    let modules = [
        EiraModule {
            name: c"provins.network".as_ptr(),
            source: c"".as_ptr(),
        },
        EiraModule {
            name: c"provins.network".as_ptr(),
            source: c"".as_ptr(),
        },
    ];
    let mut error = std::ptr::null_mut();
    let runtime = unsafe {
        eira_load(
            c"chant 1;".as_ptr(),
            modules.as_ptr(),
            modules.len(),
            &mut error,
        )
    };
    assert!(runtime.is_null());
    assert!(!error.is_null());
    let message = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();
    unsafe { eira_free_error(error) };
    assert!(
        message.contains("provins.network") && message.contains("more than once"),
        "{message}"
    );
}
