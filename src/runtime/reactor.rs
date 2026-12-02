use std::{
    collections::HashMap,
    panic::{self, AssertUnwindSafe},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

use crate::{
    compiler::weaves::Weave,
    runtime::host_value::HostValue,
    values::{
        Value,
        promise::{PromiseRef, new_promise},
    },
};

type WorkResult = (u64, Result<HostValue, String>);

struct PendingWork {
    promise: PromiseRef,
    weave: Weave,
}

/// A finished piece of work, waiting to be converted into the weave its promise expects.
pub struct FinishedWork {
    pub promise: PromiseRef,
    pub result: Result<HostValue, String>,
    pub weave: Weave,
}

/// Runs native work on worker threads and hands the results back to the VM.
pub struct Reactor {
    sender: Sender<WorkResult>,
    receiver: Receiver<WorkResult>,
    pending: HashMap<u64, PendingWork>,
    next_id: u64,
}

impl Reactor {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Reactor {
            sender,
            receiver,
            pending: HashMap::new(),
            next_id: 0,
        }
    }

    /// Starts `work` on a worker thread and returns a promise for its result,
    /// which will be converted to `weave` when it arrives.
    pub fn spawn<F>(&mut self, weave: Weave, work: F) -> Value
    where
        F: FnOnce() -> Result<HostValue, String> + Send + 'static,
    {
        let id = self.next_id;
        self.next_id += 1;

        let promise = new_promise();
        self.pending.insert(
            id,
            PendingWork {
                promise: promise.clone(),
                weave,
            },
        );

        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(work))
                .unwrap_or_else(|_| Err("The native spell panicked.".to_string()));
            let _ = sender.send((id, result));
        });

        Value::Promise(promise)
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Blocks until a piece of work finishes.
    pub fn wait(&mut self) -> Option<FinishedWork> {
        let (id, result) = self.receiver.recv().ok()?;
        let pending = self.pending.remove(&id)?;
        Some(FinishedWork {
            promise: pending.promise,
            result,
            weave: pending.weave,
        })
    }

    pub fn clear(&mut self) {
        self.pending.clear();
    }
}
