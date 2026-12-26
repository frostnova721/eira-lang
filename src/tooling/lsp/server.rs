use std::io;

use serde_json::{Value, json};

use crate::{
    compiler::compiler::{Compiler, CompilerOptions},
    tooling::lsp::{
        diagnostic::LspDiagnostic,
        document::DocumentStore,
        transport::{read_message, write_message},
    },
};

#[derive(Default, Clone, Copy, Debug)]
pub enum ServerState {
    #[default]
    Uninitialized,
    Running,
    ShutDown,
}

pub struct LspServer {
    state: ServerState,
    documents: DocumentStore,
}

impl LspServer {
    pub fn new() -> Self {
        LspServer {
            state: ServerState::Uninitialized,
            documents: DocumentStore::new(),
        }
    }

    pub fn start(&mut self) -> io::Result<()> {
        let stdin = io::stdin();
        let stdout = io::stdout();

        let mut reader = stdin.lock();
        let mut writer = stdout.lock();

        while let Some(message) = read_message(&mut reader)? {
            let method = message.get("method").and_then(|v| v.as_str());
            let id = message.get("id");
            let params = message.get("params");

            if let Some(method) = method {
                if method == "exit" && id.is_none() {
                    return match self.state {
                        ServerState::ShutDown => Ok(()),
                        _ => Err(io::Error::other("LSP exit received before shutdown")),
                    };
                }
                if let Some(response) = self.dispatch(method, id, params) {
                    write_message(&mut writer, &response)?;
                }
            }
        }

        Ok(())
    }

    fn dispatch(
        &mut self,
        method: &str,
        id: Option<&Value>,
        params: Option<&Value>,
    ) -> Option<Value> {
        let error = |code: i32, message: &str| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});

        let Some(id) = id else {
            return match (self.state, method) {
                (ServerState::Running, "textDocument/didOpen") => self.did_open(params?),
                (ServerState::Running, "textDocument/didChange") => self.did_change(params?),
                (ServerState::Running, "textDocument/didClose") => self.did_close(params?),
                _ => None,
            };
        };

        let result = match (self.state, method) {
            (ServerState::Uninitialized, "initialize") => self.initialize(),
            (ServerState::Uninitialized, _) => {
                return Some(error(-32002, "Server not initialized"));
            }
            (ServerState::ShutDown, _) => return Some(error(-32600, "Server has shut down")),
            (ServerState::Running, "initialize") => {
                return Some(error(-32600, "Server already initialized"));
            }
            (ServerState::Running, method) => match method {
                "shutdown" => self.shutdown(),

                // Unknow method
                _ => return Some(error(-32601, "Method not found")),
            },
        };

        Some(self.send_response(id, result))
    }

    fn initialize(&mut self) -> Value {
        self.state = ServerState::Running;
        json!({
            "capabilities": { "textDocumentSync": 1 },
            "serverInfo": { "name": "Eira", "version": env!("CARGO_PKG_VERSION") }
        })
    }

    fn shutdown(&mut self) -> Value {
        self.state = ServerState::ShutDown;
        Value::Null
    }

    fn send_notification(&self, method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "method": method, "params": params})
    }

    fn send_response(&self, id: &Value, result: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }

    fn did_open(&mut self, params: &Value) -> Option<Value> {
        let text_document = params.get("textDocument")?;
        let uri = text_document.get("uri").and_then(|v| v.as_str())?;
        let version = text_document.get("version").and_then(|v| v.as_i64())?;

        let text = text_document.get("text").and_then(|v| v.as_str())?;

        self.documents.open_document(
            uri.to_owned(),
            i32::try_from(version).ok()?,
            text.to_owned(),
        );

        self.analyze_document(uri)
    }

    fn did_change(&mut self, params: &Value) -> Option<Value> {
        let text_document = params.get("textDocument")?;
        let uri = text_document.get("uri").and_then(|v| v.as_str())?;
        let version = text_document.get("version").and_then(|v| v.as_i64())?;

        let content_changes = params.get("contentChanges")?.as_array()?;

        let content = content_changes.last()?.get("text")?.as_str()?;

        self.documents
            .change_document(uri, i32::try_from(version).ok()?, content.to_owned());

        self.analyze_document(uri)
    }

    fn did_close(&mut self, params: &Value) -> Option<Value> {
        let text_document = params.get("textDocument")?;
        let uri = text_document.get("uri").and_then(|v| v.as_str())?;

        self.documents.remove_document(uri);

        Some(self.send_notification(
            "textDocument/publishDiagnostics",
            json!({
                "uri": uri,
                "version": 0,
                "diagnostics": [],
            }),
        ))
    }

    pub fn analyze_document(&self, uri: &str) -> Option<Value> {
        let document = self.documents.get_document(uri)?;
        let mut compiler = Compiler::new(uri.to_string(), CompilerOptions::default(), None);
        let _ = compiler.analyze(Some(&document.text));

        let diagnostics: Vec<LspDiagnostic> = compiler
            .augury
            .curses
            .iter()
            .chain(compiler.augury.omens.iter())
            .filter_map(|d| LspDiagnostic::from_diagnostic(&document.text, d))
            .collect();

        Some(self.send_notification(
            "textDocument/publishDiagnostics",
            json!({
                "uri": uri,
                "version": document.version,
                "diagnostics": diagnostics,
            }),
        ))
    }
}
