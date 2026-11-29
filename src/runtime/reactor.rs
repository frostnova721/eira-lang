use std::{
    collections::HashMap,
    panic::{self, AssertUnwindSafe},
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

use crate::values::{
    Value,
    promise::{PromiseRef, new_promise},
};

/// Plain data a worker thread can send back. `Value` is not thread safe.
pub enum HostData {
    Num(f64),
    Text(String),
    Empty,
}

impl HostData {
    fn into_value(self) -> Value {
        match self {
            HostData::Num(n) => Value::Number(n),
            HostData::Text(s) => Value::String(Rc::new(s)),
            HostData::Empty => Value::Emptiness,
        }
    }
}

type WorkResult = (u64, Result<HostData, String>);

/// Runs native work on worker threads and hands the results back to the VM.
pub struct Reactor {
    sender: Sender<WorkResult>,
    receiver: Receiver<WorkResult>,
    pending: HashMap<u64, PromiseRef>,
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

    /// Starts `work` on a worker thread and returns a promise for its result.
    pub fn spawn<F>(&mut self, work: F) -> Value
    where
        F: FnOnce() -> Result<HostData, String> + Send + 'static,
    {
        let id = self.next_id;
        self.next_id += 1;

        let promise = new_promise();
        self.pending.insert(id, promise.clone());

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

    /// Blocks until a piece of work finishes, returning its promise and result.
    pub fn wait(&mut self) -> Option<(PromiseRef, Result<Value, String>)> {
        let (id, result) = self.receiver.recv().ok()?;
        let promise = self.pending.remove(&id)?;
        Some((promise, result.map(HostData::into_value)))
    }

    pub fn clear(&mut self) {
        self.pending.clear();
    }
}
