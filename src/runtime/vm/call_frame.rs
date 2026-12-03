use std::rc::Rc;

use crate::{ClosureObject, Value, runtime::{RuntimeLocation, vm::ReturnTarget}};

#[derive(Debug)]
pub(super) struct CallFrame {
    pub(super) ip: usize,
    pub(super) closure: Rc<ClosureObject>,
    // slot_start: usize,
    pub(super) return_target: ReturnTarget,
    pub(super) reg_base: usize,
    // caller_reg_base: usize,

    // Track which registers in this frame are upvalues and where they point in parent
    pub(super) upvalue_mappings: Vec<(usize, usize)>, // (local_reg, parent_stack_idx)
}

// Operand reads trust the bytecode layout produced by the compiler. The dispatch
// loop checks that each instruction starts inside the bytecode.
impl CallFrame {
    #[inline(always)]
    pub(super) fn read_byte(&mut self) -> u8 {
        let b = self.closure.spell.bytecode[self.ip];
        self.ip += 1;
        b
    }

    #[inline(always)]
    pub(super) fn read_three_bytes(&mut self) -> (u8, u8, u8) {
        let ip = self.ip;
        let b1 = self.closure.spell.bytecode[ip];
        let b2 = self.closure.spell.bytecode[ip + 1];
        let b3 = self.closure.spell.bytecode[ip + 2];
        self.ip += 3;
        (b1, b2, b3)
    }

    #[inline(always)]
    pub(super) fn read_u16(&mut self) -> u16 {
        let a = self.closure.spell.bytecode[self.ip];
        let b = self.closure.spell.bytecode[self.ip + 1];
        self.ip += 2;
        u16::from_le_bytes([a, b])
    }

    #[inline(always)]
    pub(super) fn read_constant(&mut self) -> &Value {
        let ind = self.read_u16();
        &self.closure.spell.constants[ind as usize]
    }

    /// Source location of the instruction this frame is executing (or, for a caller
    /// frame, the cast it is waiting on). `ip` is always past the opcode byte.
    pub(super) fn location(&self) -> Option<RuntimeLocation> {
        self.closure
            .spell
            .lines
            .lookup(self.ip.saturating_sub(1))
            .map(|entry| RuntimeLocation {
                file: entry.file.to_string(),
                line: entry.line,
                column: entry.column,
            })
    }
}