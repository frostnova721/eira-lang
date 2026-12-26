use std::io;

use serde_json::{Value, json};

use crate::tooling::lsp::transport::{read_message, write_message};

#[derive(Default, Clone, Copy, Debug)]
pub enum ServerState {
    #[default]
    Uninitialized,
    Running,
    ShutDown,
}

pub struct LspServer {
    state: ServerState,
}

impl LspServer {
    pub fn new() -> Self {
        LspServer {
            state: ServerState::Uninitialized,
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
        _params: Option<&Value>,
    ) -> Option<Value> {
        let id = id?;
        let error = |code: i32, message: &str| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
        let result = match (self.state, method) {
            (ServerState::Uninitialized, "initialize") => self.initialize(),
            (ServerState::Uninitialized, _) => {
                return Some(error(-32002, "Server not initialized"));
            }
            (ServerState::ShutDown, _) => return Some(error(-32600, "Server has shut down")),
            (ServerState::Running, "initialize") => {
                return Some(error(-32600, "Server already initialized"));
            }
            (ServerState::Running, "shutdown") => self.shutdown(),
            (ServerState::Running, _) => return Some(error(-32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn initialize(&mut self) -> Value {
        self.state = ServerState::Running;
        json!({
            "capabilities": { "textDocumentSync": 0 },
            "serverInfo": { "name": "Eira", "version": env!("CARGO_PKG_VERSION") }
        })
    }

    fn shutdown(&mut self) -> Value {
        self.state = ServerState::ShutDown;
        Value::Null
    }
}
