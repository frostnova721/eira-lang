use std::cell::Cell;
use std::ffi::CStr;

use eira::runtime::host_value::HostValue;
use eira_ffi::codec::{decode, encode};
use eira_ffi::*;

const DONE: i32 = 0;
const WAITING: i32 = 1;
const ERROR: i32 = 2;
const SYNC: &CStr = c"ethereal spell double(n: Num):: Num;
    ethereal spell observe(n: Num):: Num;
    chant observe(double(21));";
const DEFERRED: &CStr = c"ethereal spell double(n: Num):: Promise<Num>;
    ethereal spell observe(n: Num):: Num;
    bind answer: Num = bide double(21);
    chant observe(answer);";

thread_local! {
    static PENDING: Cell<Option<(u64, u64, Vec<u8>)>> = const { Cell::new(None) };
    static OBSERVED: Cell<Option<f64>> = const { Cell::new(None) };
}

extern "C" fn record_ticket(tag: u64, ticket: u64, args: *const u8, len: usize) {
    let bytes = unsafe { std::slice::from_raw_parts(args, len) };
    PENDING.set(Some((tag, ticket, bytes.to_vec())));
}

fn encoded_number(n: f64) -> Vec<u8> {
    let mut bytes = Vec::new();
    encode(&HostValue::Num(n), &mut bytes);
    bytes
}

fn cast(rt: *mut EiraRuntime, name: &CStr, args: Vec<HostValue>) -> (i32, u64) {
    let mut bytes = Vec::new();
    encode(&HostValue::List(args), &mut bytes);
    let mut id = 0;
    let status = unsafe { eira_cast(rt, name.as_ptr(), bytes.as_ptr(), bytes.len(), &mut id) };
    (status, id)
}

fn poll(rt: *mut EiraRuntime, id: u64) -> (i32, Option<HostValue>) {
    let mut bytes = std::ptr::null();
    let mut len = 0;
    let status = unsafe { eira_result(rt, id, &mut bytes, &mut len) };
    let value = if status == DONE {
        Some(decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap())
    } else {
        assert!(bytes.is_null());
        assert_eq!(len, 0);
        None
    };
    (status, value)
}

#[test]
fn host_cast_checks_arguments_and_returns_encoded_result_once() {
    let rt = new_runtime(c"spell double(n: Num):: Num { release n * 2; }");
    assert_eq!(eira_start(rt), DONE);
    assert_eq!(
        cast(rt, c"double", vec![HostValue::Truth(true)]),
        (ERROR, 0)
    );
    check_error(rt, "expected Num");
    let (status, id) = cast(rt, c"double", vec![HostValue::Num(21.0)]);
    assert_eq!(status, DONE);
    assert_ne!(id, 0);
    assert_eq!(poll(rt, id), (WAITING, None));
    assert_eq!(eira_resume(rt), DONE);
    assert_eq!(poll(rt, id), (DONE, Some(HostValue::Num(42.0))));
    assert_eq!(poll(rt, id), (ERROR, None));
    check_error(rt, "Unknown cast handle");
    eira_free(rt);
}

#[test]
fn cast_accepts_a_sign_defined_only_by_the_plugin() {
    let rt = new_runtime(
        c"forge sign Item { n: Num }
        spell echo(item: Item):: Item { release item; }",
    );
    assert_eq!(eira_start(rt), DONE);
    let item = HostValue::Map(vec![(HostValue::Text("n".into()), HostValue::Num(5.0))]);
    let (status, id) = cast(rt, c"echo", vec![item.clone()]);
    assert_eq!(status, DONE);
    assert_eq!(eira_resume(rt), DONE);
    assert_eq!(poll(rt, id), (DONE, Some(item)));
    eira_free(rt);
}

#[test]
fn pending_cast_survives_another_cast_failing() {
    let rt = new_runtime(
        c"ethereal spell fetch():: Promise<Num>;
        long spell page():: Num { release bide fetch(); }",
    );
    assert_eq!(
        eira_register_deferred(rt, c"fetch".as_ptr(), 0, record_ticket),
        DONE
    );
    assert_eq!(eira_start(rt), DONE);
    let (status, first) = cast(rt, c"page", vec![]);
    assert_eq!(status, DONE);
    assert_eq!(eira_resume(rt), WAITING);
    let (_, ticket_a, _) = PENDING.take().unwrap();
    let (status, second) = cast(rt, c"page", vec![]);
    assert_eq!(status, DONE);
    assert_ne!(first, second);
    assert_eq!(eira_resume(rt), WAITING);
    let (_, ticket_b, _) = PENDING.take().unwrap();
    let error = b"offline";
    eira_complete(rt, ticket_b, false, error.as_ptr(), error.len());
    assert_eq!(eira_resume(rt), WAITING);
    assert_eq!(poll(rt, second), (ERROR, None));
    check_error(rt, "offline");
    assert_eq!(poll(rt, first), (WAITING, None));
    let value = encoded_number(9.0);
    eira_complete(rt, ticket_a, true, value.as_ptr(), value.len());
    assert_eq!(eira_resume(rt), DONE);
    assert_eq!(poll(rt, first), (DONE, Some(HostValue::Num(9.0))));
    eira_free(rt);
}

extern "C" fn number_callback(tag: u64, reply: *mut EiraReply, args: *const u8, len: usize) {
    let bytes = unsafe { std::slice::from_raw_parts(args, len) };
    if let Ok(HostValue::List(args)) = decode(bytes) {
        if let [HostValue::Num(n)] = args.as_slice() {
            let answer = match tag {
                1 => n * 2.0,
                2 => {
                    OBSERVED.set(Some(*n));
                    *n
                }
                _ => return,
            };
            let payload = encoded_number(answer);
            eira_reply(reply, true, payload.as_ptr(), payload.len());
        }
    }
}

fn new_runtime(source: &CStr) -> *mut EiraRuntime {
    let rt = eira_new(source.as_ptr());
    assert!(!rt.is_null());
    OBSERVED.set(None);
    assert_eq!(
        eira_register_sync(rt, c"observe".as_ptr(), 2, number_callback),
        DONE
    );
    rt
}

fn start_deferred() -> (*mut EiraRuntime, u64) {
    let rt = new_runtime(DEFERRED);
    PENDING.set(None);
    assert_eq!(
        eira_register_deferred(rt, c"double".as_ptr(), 1, record_ticket),
        DONE
    );
    assert_eq!(eira_start(rt), WAITING);
    let (tag, ticket, args) = PENDING.take().expect("deferred callback should run");
    assert_eq!(tag, 1);
    assert_eq!(
        decode(&args).unwrap(),
        HostValue::List(vec![HostValue::Num(21.0)])
    );
    (rt, ticket)
}

#[test]
fn plugin_cast_uses_a_host_spell_from_a_supplied_module() {
    let modules = [EiraModule {
        name: c"provins.math".as_ptr(),
        source: c"forge ethereal spell double(n: Num):: Num;".as_ptr(),
    }];
    let mut error = std::ptr::null_mut();
    let rt = unsafe {
        eira_load(
            c"tether provins.math; spell answer():: Num { release double(21); }".as_ptr(),
            modules.as_ptr(),
            modules.len(),
            &mut error,
        )
    };
    if !error.is_null() {
        let message = unsafe { CStr::from_ptr(error) }
            .to_string_lossy()
            .into_owned();
        unsafe { eira_free_error(error) };
        panic!("{message}");
    }
    assert!(!rt.is_null());
    assert_eq!(
        eira_register_sync(rt, c"provins.math.double".as_ptr(), 1, number_callback),
        DONE
    );
    assert_eq!(eira_start(rt), DONE);
    let (status, handle) = cast(rt, c"answer", vec![]);
    assert_eq!(status, DONE);
    assert_eq!(eira_resume(rt), DONE);
    assert_eq!(poll(rt, handle), (DONE, Some(HostValue::Num(42.0))));
    eira_free(rt);
}

#[test]
fn sync_spell_returns_its_answer_to_eira() {
    let rt = new_runtime(SYNC);
    assert_eq!(
        eira_register_sync(rt, c"double".as_ptr(), 1, number_callback),
        DONE
    );
    assert_eq!(eira_start(rt), DONE);
    assert_eq!(OBSERVED.take(), Some(42.0));
    eira_free(rt);
}

#[test]
fn deferred_spell_waits_until_its_ticket_is_completed() {
    let (rt, ticket) = start_deferred();
    assert_eq!(eira_resume(rt), WAITING);
    let answer = encoded_number(42.0);
    eira_complete(rt, ticket, true, answer.as_ptr(), answer.len());
    assert_eq!(OBSERVED.take(), None);
    assert_eq!(eira_resume(rt), DONE);
    assert_eq!(OBSERVED.take(), Some(42.0));
    eira_free(rt);
}

fn check_error(rt: *mut EiraRuntime, expected: &str) {
    let message = unsafe { CStr::from_ptr(eira_get_error(rt)) }.to_string_lossy();
    assert!(message.contains(expected), "{message}");
}

#[test]
fn deferred_errors_surface_on_resume() {
    for (ok, payload, expected) in [
        (false, b"host failed".as_slice(), "host failed"),
        (true, &[255], "Unknown type tag"),
    ] {
        let (rt, ticket) = start_deferred();
        eira_complete(rt, ticket, ok, payload.as_ptr(), payload.len());
        assert_eq!(eira_resume(rt), ERROR);
        check_error(rt, expected);
        eira_free(rt);
    }
}

extern "C" fn unsuccessful_reply(tag: u64, reply: *mut EiraReply, _: *const u8, _: usize) {
    match tag {
        1 => eira_reply(reply, false, b"host failed".as_ptr(), 11),
        2 => eira_reply(reply, true, [255].as_ptr(), 1),
        _ => {}
    }
}

#[test]
fn sync_errors_surface_during_start() {
    for (tag, expected) in [
        (1, "host failed"),
        (2, "Unknown type tag"),
        (3, "did not reply"),
    ] {
        let rt = new_runtime(SYNC);
        assert_eq!(
            eira_register_sync(rt, c"double".as_ptr(), tag, unsuccessful_reply),
            DONE
        );
        assert_eq!(eira_start(rt), ERROR);
        check_error(rt, expected);
        eira_free(rt);
    }
}

#[test]
fn registration_rejects_null_spell_names() {
    let rt = new_runtime(SYNC);
    assert_eq!(
        eira_register_sync(rt, std::ptr::null(), 1, number_callback),
        ERROR
    );
    assert_eq!(
        eira_register_deferred(rt, std::ptr::null(), 1, record_ticket),
        ERROR
    );
    eira_free(rt);
}
