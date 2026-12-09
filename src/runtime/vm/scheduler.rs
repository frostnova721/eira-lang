use std::rc::Rc;

use crate::ClosureObject;
use crate::runtime::RuntimeError;
use crate::runtime::host_value::from_host;
use crate::runtime::reactor::FinishedWork;
use crate::runtime::vm::ReturnTarget;
use crate::values::promise::{PromiseRef, PromiseState, new_promise};
use crate::{
    EiraVM, Value,
    runtime::{vm::call_frame::CallFrame, vm::InterpretResult},
    values::promise::TaskId,
};

/// A task that is not running right now.
pub(super) struct Task {
    id: TaskId,
    frames: Vec<CallFrame>,
    stack: Vec<Value>,
    /// Set when the promise this task was biding on got broken.
    broken: Option<String>,
}

impl EiraVM {
    /// Continues after the host has completed tickets.
    pub fn resume(&mut self) -> InterpretResult {
        self.run_tasks(None)
    }

    /// The event loop. Takes the outcome of the running task, if there is one, then keeps
    /// switching to ready tasks until nothing is left, or only the host can make progress.
    pub fn run_tasks(&mut self, first: Option<InterpretResult>) -> InterpretResult {
        let mut next = first;
        let mut host_value = None;
        loop {
            if let Some(outcome) = next.take() {
                match outcome {
                    InterpretResult::Suspended => self.park_current_task(),
                    InterpretResult::InterpretOk => {
                        self.frames.clear();
                        self.stack.clear();
                    }
                    InterpretResult::Returned(value) => {
                        host_value = Some(value);
                        self.frames.clear();
                        self.stack.clear();
                    }
                    InterpretResult::RuntimeError(error) => {
                        let target = self.frames.first().map(|f| &f.return_target);

                        if let Some(ReturnTarget::CastPromise(promise)) = target {
                            let promise = Rc::clone(promise);
                            self.settle_promise(&promise, Err(error.to_string()));
                            self.frames.clear();
                            self.stack.clear();
                        } else {
                        self.abandon_tasks();
                        return InterpretResult::RuntimeError(error);
                        }
                    }
                    InterpretResult::CompileError => return InterpretResult::CompileError,
                    // only the event loop itself returns this
                    InterpretResult::Waiting => {}
                }
            }

            while let Some(finished) = self.reactor.try_finished() {
                self.settle_finished(finished);
            }

            while self.ready.is_empty() && self.reactor.has_thread_work() {
                let Some(finished) = self.reactor.wait() else {
                    break;
                };
                self.settle_finished(finished);
            }

            let Some(task) = self.ready.pop_front() else {
                // only the host can complete what is left
                if self.reactor.has_pending() {
                    return InterpretResult::Waiting;
                }
                if self.parked.is_empty() {
                    return match host_value {
                        Some(value) => InterpretResult::Returned(value),
                        None => InterpretResult::InterpretOk,
                    };
                }
                let error = RuntimeError::new(format!(
                    "{} task(s) are biding on promises that will never be fulfilled.",
                    self.parked.len()
                ));
                self.abandon_tasks();
                return InterpretResult::RuntimeError(error);
            };

            self.current_task = task.id;
            self.frames = task.frames;
            self.stack = task.stack;

            next = match task.broken {
                Some(msg) => Some(InterpretResult::RuntimeError(
                    self.error_here(format!("A promise was broken.\n{}", msg)),
                )),
                None => Some(self.execute()),
            };
        }
    }

    fn settle_finished(&mut self, finished: FinishedWork) {
        let result = match finished.result {
            Ok(value) => from_host(value, &finished.weave, &self.host_signs, "result"),
            Err(message) => Err(message),
        };
        self.settle_promise(&finished.promise, result);
    }

    pub fn park_current_task(&mut self) {
        let task = Task {
            id: self.current_task,
            frames: std::mem::take(&mut self.frames),
            stack: std::mem::take(&mut self.stack),
            broken: None,
        };
        self.parked.insert(task.id, task);
    }

    pub fn abandon_tasks(&mut self) {
        self.ready.clear();
        self.parked.clear();
        self.reactor.clear();
    }

    /// Queues a new task that runs `spell` and returns the promise it will fulfil.
    pub fn spawn_long_task(&mut self, spell: Rc<ClosureObject>, arg_start: usize, host_cast: bool) -> PromiseRef {
        let mut stack = Vec::new();
        for upvalue in &spell.upvalues {
            stack.push(upvalue.closed.borrow().clone());
        }
        for i in 0..spell.spell.arity as usize {
            stack.push(self.stack[arg_start + i].clone());
        }

        let promise = new_promise();
        let frame = CallFrame {
            ip: 0,
            closure: spell,
            return_target: if host_cast {
                ReturnTarget::CastPromise(promise.clone())
            } else  { ReturnTarget::Promise(promise.clone()) },
            reg_base: 0,
            upvalue_mappings: vec![],
        };

        let id = self.next_task_id;
        self.next_task_id += 1;
        self.ready.push_back(Task {
            id,
            frames: vec![frame],
            stack,
            broken: None,
        });

        promise
    }

    /// Fulfils or breaks a promise and wakes every task biding on it.
    pub fn settle_promise(&mut self, promise: &PromiseRef, result: Result<Value, String>) {
        let settled = match &result {
            Ok(value) => PromiseState::Fulfilled(value.clone()),
            Err(msg) => PromiseState::Broken(msg.clone()),
        };
        let PromiseState::Pending { waiters } = promise.replace(settled) else {
            return;
        };

        for waiter in waiters {
            let Some(mut task) = self.parked.remove(&waiter.task) else {
                continue;
            };
            match &result {
                Ok(value) => {
                    if waiter.dest >= task.stack.len() {
                        task.stack.resize(waiter.dest + 1, Value::Emptiness);
                    }
                    task.stack[waiter.dest] = value.clone();
                }
                Err(msg) => task.broken = Some(msg.clone()),
            }
            self.ready.push_back(task);
        }
    }
}
