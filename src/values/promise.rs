use std::{cell::RefCell, rc::Rc};

use crate::values::Value;

pub type TaskId = usize;
pub type PromiseRef = Rc<RefCell<PromiseState>>;

/// A task biding on a promise, and the stack slot its result goes into.
#[derive(Debug, Clone)]
pub struct Waiter {
    pub task: TaskId,
    pub dest: usize,
}

#[derive(Debug)]
pub enum PromiseState {
    Pending { waiters: Vec<Waiter> },
    Fulfilled(Value),
    Broken(String),
}

pub fn new_promise() -> PromiseRef {
    Rc::new(RefCell::new(PromiseState::Pending { waiters: vec![] }))
}
