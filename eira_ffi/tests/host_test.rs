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
