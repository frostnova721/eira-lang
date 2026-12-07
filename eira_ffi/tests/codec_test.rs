use eira::runtime::host_value::HostValue;
use eira_ffi::codec::{decode, encode};

fn bytes_of(value: &HostValue) -> Vec<u8> {
    let mut out = vec![];
    encode(value, &mut out);
    out
}

fn round_trip(value: HostValue) {
    let bytes = bytes_of(&value);
    assert_eq!(decode(&bytes), Ok(value));
}

fn text(value: &str) -> HostValue {
    HostValue::Text(value.to_string())
}

/// `levels` lists wrapped around an Empty, so the Empty sits at depth `levels`.
fn nested(levels: usize) -> HostValue {
    let mut value = HostValue::Empty;
    for _ in 0..levels {
        value = HostValue::List(vec![value]);
    }
    value
}

// ---------- round trips ----------

#[test]
fn simple_values_round_trip() {
    round_trip(HostValue::Empty);
    round_trip(HostValue::Num(7.0));
    round_trip(HostValue::Num(-0.5));
    round_trip(HostValue::Num(f64::MAX));
    round_trip(HostValue::Truth(true));
    round_trip(HostValue::Truth(false));
    round_trip(text(""));
    round_trip(text("hello"));
    round_trip(text("ナルト 🍥"));
}

#[test]
fn lists_and_maps_round_trip() {
    round_trip(HostValue::List(vec![]));
    round_trip(HostValue::Map(vec![]));
    round_trip(HostValue::List(vec![text("a"), HostValue::Num(1.0), HostValue::Empty]));
    round_trip(HostValue::Map(vec![
        (text("status"), HostValue::Num(200.0)),
        (HostValue::Num(1.0), HostValue::Truth(true)),
    ]));
}

#[test]
fn a_search_result_round_trips() {
    let show = |title: &str, episodes: f64| {
        HostValue::Map(vec![
            (text("title"), text(title)),
            (text("episodes"), HostValue::Num(episodes)),
            (text("tags"), HostValue::List(vec![text("action"), text("shounen")])),
        ])
    };
    round_trip(HostValue::List(vec![show("Naruto", 220.0), show("Bleach", 366.0)]));
}

#[test]
fn the_layout_matches_the_format() {
    let bytes = bytes_of(&HostValue::List(vec![text("hi"), HostValue::Num(7.0)]));
    let expected = [
        4, 2, 0, 0, 0, // List, count 2
        2, 2, 0, 0, 0, b'h', b'i', // Text, length 2, "hi"
        1, 0, 0, 0, 0, 0, 0, 0x1C, 0x40, // Num 7.0
    ];
    assert_eq!(bytes, expected);
}

// ---------- bad input never panics ----------

fn decode_error(bytes: &[u8]) -> String {
    match decode(bytes) {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(message) => message,
    }
}

#[test]
fn empty_input_is_an_error() {
    decode_error(&[]);
}

#[test]
fn an_unknown_tag_is_an_error() {
    decode_error(&[9]);
}

#[test]
fn a_truth_that_is_not_0_or_1_is_an_error() {
    decode_error(&[3, 2]);
}

#[test]
fn text_that_is_not_utf8_is_an_error() {
    decode_error(&[2, 1, 0, 0, 0, 0xFF]);
}

#[test]
fn every_cut_short_value_is_an_error() {
    let bytes = bytes_of(&HostValue::Map(vec![
        (text("title"), text("Naruto")),
        (text("tags"), HostValue::List(vec![HostValue::Num(1.0), HostValue::Truth(true)])),
    ]));
    for end in 0..bytes.len() {
        decode_error(&bytes[..end]);
    }
}

#[test]
fn bytes_left_over_after_the_value_are_an_error() {
    let mut bytes = bytes_of(&HostValue::Num(1.0));
    bytes.push(0);
    decode_error(&bytes);
}

#[test]
fn a_huge_count_fails_without_allocating() {
    // Claims 4 billion items, but has none.
    decode_error(&[4, 0xFF, 0xFF, 0xFF, 0xFF]);
    decode_error(&[5, 0xFF, 0xFF, 0xFF, 0xFF]);
    decode_error(&[2, 0xFF, 0xFF, 0xFF, 0xFF]);
}

#[test]
fn nesting_up_to_the_limit_is_fine() {
    round_trip(nested(256));
}

#[test]
fn nesting_past_the_limit_is_an_error() {
    let message = decode_error(&bytes_of(&nested(257)));
    assert!(message.contains("depth"), "{message}");
}

#[test]
fn very_deep_nesting_does_not_overflow_the_stack() {
    // 200,000 list headers, 1 MB of input: without the limit this would crash.
    let mut bytes = vec![];
    for _ in 0..200_000 {
        bytes.extend_from_slice(&[4, 1, 0, 0, 0]);
    }
    decode_error(&bytes);
}
