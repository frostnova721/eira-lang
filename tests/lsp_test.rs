use std::process::{Command, Stdio};

use eira::tooling::lsp::transport::{read_message, write_message};
use serde_json::{Value, json};

fn session(messages: &[Value], success: bool) -> Vec<Value> {
    let mut server = Command::new(env!("CARGO_BIN_EXE_eira"))
        .arg("--lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for message in messages {
        write_message(server.stdin.as_mut().unwrap(), message).unwrap();
    }
    let output = server.wait_with_output().unwrap();
    assert_eq!(output.status.success(), success, "{output:?}");
    let mut reader = output.stdout.as_slice();
    let mut replies = Vec::new();
    while let Some(reply) = read_message(&mut reader).unwrap() {
        replies.push(reply);
    }
    replies
}

#[test]
fn lifecycle_preserves_ids_and_only_replies_to_requests() {
    let replies = session(
        &[
            json!({"jsonrpc":"2.0","id":0,"method":"shutdown"}),
            json!({"jsonrpc":"2.0","id":"init","method":"initialize","params":{"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"initialize"}),
            json!({"jsonrpc":"2.0","id":3,"method":"unknown"}),
            json!({"jsonrpc":"2.0","id":4,"method":"shutdown"}),
            json!({"jsonrpc":"2.0","id":5,"method":"unknown"}),
            json!({"jsonrpc":"2.0","method":"exit"}),
        ],
        true,
    );
    assert_eq!(replies.len(), 6);
    assert_eq!(replies[0]["error"]["code"], -32002);
    assert_eq!(replies[1]["id"], "init");
    assert!(replies[1]["result"]["capabilities"].is_object());
    assert_eq!(replies[2]["error"]["code"], -32600);
    assert_eq!(replies[3]["error"]["code"], -32601);
    assert_eq!(replies[4], json!({"jsonrpc":"2.0","id":4,"result":null}));
    assert_eq!(replies[5]["error"]["code"], -32600);
}

#[test]
fn exit_without_shutdown_fails_without_replying() {
    assert!(session(&[json!({"jsonrpc":"2.0","method":"exit"})], false).is_empty());
}
