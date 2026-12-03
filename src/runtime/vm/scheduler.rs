use std::rc::Rc;

use crate::ClosureObject;
use crate::runtime::RuntimeError;
use crate::runtime::host_value::from_host;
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
    /// The event loop. Takes the outcome of the running task, then keeps switching
    /// to ready tasks (waiting on native work when none are) until nothing is left.
    pub fn run_tasks(&mut self, first: InterpretResult) -> InterpretResult {
        let mut outcome = first;
        let mut host_value = None;
        loop {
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
                    self.abandon_tasks();
                    return InterpretResult::RuntimeError(error);
                }
                InterpretResult::CompileError => return InterpretResult::CompileError,
            }

            while self.ready.is_empty() && self.reactor.has_pending() {
                let Some(finished) = self.reactor.wait() else {
                    break;
                };
                let result = match finished.result {
                    Ok(value) => from_host(value, &finished.weave, &self.host_signs, "result"),
                    Err(message) => Err(message),
                };
                self.settle_promise(&finished.promise, result);
            }

            let Some(task) = self.ready.pop_front() else {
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

            outcome = match task.broken {
                Some(msg) => InterpretResult::RuntimeError(
                    self.error_here(format!("A promise was broken.\n{}", msg)),
                ),
                None => self.execute(),
            };
        }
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
    pub fn spawn_long_task(&mut self, spell: Rc<ClosureObject>, arg_start: usize) -> PromiseRef {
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
            return_target: ReturnTarget::Promise(promise.clone()),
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
