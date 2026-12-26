use std::{collections::HashMap, path::PathBuf, rc::Rc, str, u8, vec};

use crate::{
    assembler::Assembler,
    compiler::{
        WovenExpr, WovenStmt,
        ast::decl::WovenDecl,
        diagnostics::SourceLocation,
        mark::{WovenEtchedMark, WovenMark},
        reagents::WovenReagent,
        scanner::Token,
        symbol_table::Symbol,
        token_type::TokenType,
        weaves::Weave,
    },
    print_byte_code, print_instructions,
    runtime::{Instruction, host_value::HostImport},
    values::{
        Value,
        native_spell::NativeSpell,
        spell::{ClosureObject, LineEntry, LineTable, SpellInfo, SpellObject},
    },
};

/// (file, line, column) of the source currently being generated.
type Loc = (Rc<str>, usize, usize);

#[derive(Debug)]
pub struct GenError {
    pub msg: String,
    /// Where generation was when the error happened, if known.
    pub location: Option<SourceLocation>,
}

type GenResult<T> = Result<T, GenError>;

struct LoopBlock {
    severs: Vec<usize>,
    flows: Vec<usize>,
}

pub struct CodeGen {
    pub print_instructions: bool,
    pub print_bytecode: bool,

    woven_ast: Vec<WovenDecl>,
    instructions: Vec<Instruction>,

    register_index: u8,

    constants: Vec<Vec<Value>>,
    constants_idx_map: Vec<HashMap<Value, u16>>, // Stack of maps, one per constant pool

    loop_blocks: Vec<LoopBlock>,

    in_spell: bool, // track if context is within a spell
    curr_upval_count: usize,
    upval_map: HashMap<(usize, usize), usize>, // map of (depth, slot_idx) to register index

    /// Registers of the locals declared so far in the current spell (or the module),
    /// keyed by the symbol's (depth, slot_idx). The analyzer's slot indices are not
    /// unique registers (top-level scopes reuse them), so registers are assigned here.
    locals: HashMap<(usize, usize), u8>,

    // Source location tracking for runtime errors
    current_file: Rc<str>,
    current_loc: Option<Loc>,
    /// (instruction index, location) pairs for the instructions being generated.
    loc_marks: Vec<(usize, Loc)>,
    module_lines: LineTable,

    /// Ethereal spells cast by the program, in the order first cast.
    host_imports: Vec<HostImport>,
}

impl CodeGen {
    pub fn new(w_ast: Vec<WovenDecl>, print_instructions: bool, print_bytecode: bool) -> Self {
        CodeGen {
            woven_ast: w_ast,
            instructions: vec![],
            register_index: 0,
            constants: vec![vec![]],
            constants_idx_map: vec![HashMap::new()], // Initialize with one map for main pool
            loop_blocks: vec![],
            in_spell: false,
            curr_upval_count: 0,
            upval_map: HashMap::new(),
            locals: HashMap::new(),
            current_file: Rc::from("<scroll>"),
            current_loc: None,
            loc_marks: vec![],
            module_lines: LineTable::default(),
            host_imports: vec![],
            print_instructions,
            print_bytecode,
        }
    }

    /// Sets the file name reported in runtime error locations.
    pub fn with_source_name(mut self, name: &str) -> Self {
        self.current_file = Rc::from(name);
        self
    }

    fn error<T>(&self, msg: &str) -> GenResult<T> {
        let location = self.current_loc.as_ref().map(|(file, line, column)| SourceLocation {
            file: PathBuf::from(file.as_ref()),
            line: *line,
            column: *column,
            span: None,
        });
        Err(GenError {
            msg: msg.to_owned(),
            location,
        })
    }

    //--------------- Source locations ---------------

    fn token_loc(&self, token: &Token) -> Option<Loc> {
        if token.line == 0 {
            None
        } else {
            Some((self.current_file.clone(), token.line, token.column))
        }
    }

    /// Makes `loc` the location of the instructions emitted from now on.
    /// `None` keeps the previously recorded location.
    fn set_loc(&mut self, loc: Option<Loc>) {
        self.current_loc = loc.clone();
        let Some(loc) = loc else { return };
        let at = self.instructions.len();
        match self.loc_marks.last_mut() {
            Some((_, last)) if *last == loc => {}
            Some((idx, last)) if *idx == at => *last = loc,
            _ => self.loc_marks.push((at, loc)),
        }
    }

    fn build_line_table(instructions: &[Instruction], marks: &[(usize, Loc)]) -> LineTable {
        let mut offsets = Vec::with_capacity(instructions.len() + 1);
        let mut offset = 0;
        for inst in instructions {
            offsets.push(offset);
            offset += inst.len();
        }
        offsets.push(offset);

        let entries = marks
            .iter()
            .filter(|(idx, _)| *idx < instructions.len())
            .map(|(idx, (file, line, column))| LineEntry {
                offset: offsets[*idx],
                file: file.clone(),
                line: *line,
                column: *column,
            })
            .collect();
        LineTable { entries }
    }

    pub fn get_line_table(&self) -> LineTable {
        self.module_lines.clone()
    }

    pub fn get_host_imports(&self) -> Vec<HostImport> {
        self.host_imports.clone()
    }

    //--------------- Interface/ Public fns ---------------

    // Create instructions
    pub fn summon_instructions(&mut self) -> GenResult<Vec<Instruction>> {
        let stmts = self.woven_ast.clone();

        let _ = self.gen_from_decls(stmts)?;

        self.instructions.push(Instruction::Halt {});
        self.module_lines = Self::build_line_table(&self.instructions, &self.loc_marks);

        if self.print_instructions {
            print_instructions(
                "<0: The Origin>",
                &self.instructions,
                &self.constants.last().unwrap(),
            );
        }

        Ok(self.instructions.clone())
    }

    //--------------- Helpers ---------------

    /// Returns the next free register
    fn get_next_register(&mut self) -> GenResult<u8> {
        if self.register_index == u8::MAX {
            return self.error("Maximum registers allocated! Register overflow?!");
        }
        self.register_index += 1;
        Ok(self.register_index - 1)
    }

    fn get_last_allocated_register(&self) -> u8 {
        if self.register_index == 0 {
            return 0;
        }
        self.register_index - 1
    }

    fn add_constant(&mut self, value: Value) -> GenResult<u16> {
        // Check if constant exists in current pool's map
        if let Some(val) = self.constants_idx_map.last().unwrap().get(&value) {
            return Ok(*val);
        }

        // else add the constant to table and return the index
        let ind = self.constants.last().unwrap().len() as u16;
        self.constants.last_mut().unwrap().push(value.clone());
        self.constants_idx_map
            .last_mut()
            .unwrap()
            .insert(value, ind);
        Ok(ind)
    }

    /// Writes a [Constant] instruction to the bytecode.
    /// Returns the register where the constant is stored.
    ///
    /// If the constant already exists, it reuses the existing one.
    fn write_constant(&mut self, value: Value) -> GenResult<u8> {
        let reg = self.get_next_register()?;
        let const_index = self.add_constant(value)?;
        self.instructions.push(Instruction::Constant {
            dest: reg,
            const_index: const_index,
        });
        Ok(reg)
    }

    fn write_jump(&mut self, inst: Instruction) -> usize {
        self.instructions.push(inst);
        self.instructions.len() - 1
    }

    fn patch_jump(&mut self, jump_idx: usize) -> GenResult<()> {
        let mut offset = 0;

        for i in (jump_idx + 1)..self.instructions.len() {
            offset += self.instructions[i].len();
        }

        if offset > u16::MAX as usize {
            return self.error("The magic is too complex(long) to jump over!");
        }

        match &mut self.instructions[jump_idx] {
            Instruction::JumpIfFalse { offset: o, .. } => *o = offset as u16,
            Instruction::Jump { offset: o } => *o = offset as u16,
            Instruction::JumpIfTrue { offset: o, .. } => *o = offset as u16,
            Instruction::IterNext { jump_offset: o, .. } => *o = offset as u16,
            _ => {
                return self.error(&format!(
                    "Hmmm... this error shouldnt be thrown! If you are encountering this, congrats! I see a good future in you.Error: Jump patch failed.\
                    \nExpected a 'JUMP' instruction, got {:?}",
                    self.instructions[jump_idx]
                ));
            }
        }

        Ok(())
    }

    fn write_loop(&mut self, start: usize) -> GenResult<usize> {
        let body_bytes_size: usize = self.instructions[start..]
            .iter()
            .map(|inst| inst.len())
            .sum();

        // 2 byte for u16's size, 1 for opcode (2+1=3 iydk)
        let total_offset = body_bytes_size + 3;

        if total_offset > u16::MAX as usize {
            return self.error("Loop Jump Offset exceeds the 2byte limit.");
        }

        self.instructions.push(Instruction::Loop {
            offset: total_offset as u16,
        });
        Ok(self.instructions.len() - 1)
    }

    fn patch_jump_to(&mut self, jump_idx: usize, target_idx: usize) -> GenResult<()> {
        if jump_idx >= self.instructions.len() || target_idx >= self.instructions.len() {
            return self.error("Invalid jump patch indices!");
        }

        // Compute byte distance from the instruction after the jump to the target instruction
        let mut offset = 0usize;
        for i in (jump_idx + 1)..target_idx {
            offset += self.instructions[i].len();
        }

        if offset > u16::MAX as usize {
            return self.error("Jump offset exceeds 16-bit limit!");
        }

        match &mut self.instructions[jump_idx] {
            Instruction::Jump { offset: o } => *o = offset as u16,
            Instruction::JumpIfFalse { offset: o, .. } => *o = offset as u16,
            Instruction::JumpIfTrue { offset: o, .. } => *o = offset as u16,
            _ => {
                return self.error(&format!(
                    "Patch target at index {} is not a jump instruction: {:?}",
                    jump_idx, self.instructions[jump_idx]
                ));
            }
        }

        Ok(())
    }

    pub fn get_constants(&mut self) -> Vec<Value> {
        self.constants.last_mut().unwrap().clone()
    }

    //--------------- Actual Core parts ---------------

    /// A Helper like function to iterate through the statement list

    fn gen_from_decls(&mut self, decls: Vec<WovenDecl>) -> GenResult<u8> {
        for decl in decls {
            self.gen_decl(decl)?;
        }
        Ok(0)
    }

    /// Generates a declaration. Temporary registers used by it are released afterwards;
    /// a declared local keeps exactly one register (see [Self::declare_symbol]).
    fn gen_decl(&mut self, decl: WovenDecl) -> GenResult<u8> {
        let start = self.register_index;
        let prev_loc = self.current_loc.clone();

        let (token, declares_local) = match &decl {
            WovenDecl::VarDeclaration { name, symbol, .. } => (Some(name), symbol.depth > 0),
            WovenDecl::Spell { name, spell_symbol, .. } => (Some(name), spell_symbol.depth > 0),
            WovenDecl::Sign { name, sign_symbol, .. } => (Some(name), sign_symbol.depth > 0),
            WovenDecl::Statement { token, .. } => (Some(token), false),
            WovenDecl::Attune { sign, .. } => (Some(sign), false),
            _ => (None, false),
        };
        if let Some(loc) = token.and_then(|t| self.token_loc(t)) {
            self.set_loc(Some(loc));
        }

        let result = self.gen_decl_inner(decl)?;

        if !declares_local {
            self.register_index = start;
        }
        self.set_loc(prev_loc);
        Ok(result)
    }

    fn gen_decl_inner(&mut self, decl: WovenDecl) -> GenResult<u8> {
        match decl {
            WovenDecl::VarDeclaration {
                name: _,
                mutable: _,
                initializer,
                symbol,
            } => self.gen_var_decl_instruction(initializer, symbol),
            WovenDecl::Spell {
                name,
                reagents,
                body,
                spell_symbol,
            } => self.gen_spell_instructions(name, reagents, *body, spell_symbol),
            WovenDecl::Sign {
                name,
                marks,
                sign_symbol,
            } => self.gen_sign_instructions(name, marks, sign_symbol),
            WovenDecl::Attune { sign, spells } => self.gen_attune_instructions(sign, spells),
            WovenDecl::Tether {
                statements,
                bind_to: _,
                path,
            } => {
                // Tethered code is inlined, but its tokens come from the tethered scroll.
                let prev_file = std::mem::replace(&mut self.current_file, Rc::from(path.as_str()));
                let result = self.gen_tether_instructions(statements);
                self.current_file = prev_file;
                result
            }
            WovenDecl::Statement { stmt, token: _ } => self.gen_from_stmt(*stmt),
            WovenDecl::Cursed { .. } => todo!(),
        }
    }

    fn gen_from_stmts(&mut self, stmts: Vec<WovenStmt>) -> GenResult<u8> {
        for stmt in stmts {
            self.gen_from_stmt(stmt)?;
        }
        Ok(0) // dummy result, since statements doesnt care about values produced
    }

    /// Generates a statement and frees every register it allocated, except the
    /// register of a local it declares. Values never live across statements in
    /// temporaries, so this keeps register use bounded by the live locals.
    fn gen_from_stmt(&mut self, stmt: WovenStmt) -> GenResult<u8> {
        let start = self.register_index;
        let prev_loc = self.current_loc.clone();
        let is_decl = matches!(stmt, WovenStmt::Declaration(_));

        let token = match &stmt {
            WovenStmt::Release { token, .. }
            | WovenStmt::Sever { token }
            | WovenStmt::Flow { token } => self.token_loc(token),
            _ => None,
        };
        if token.is_some() {
            self.set_loc(token);
        }

        let result = self.gen_from_stmt_inner(stmt)?;

        if !is_decl {
            self.register_index = start;
        }
        self.set_loc(prev_loc);
        Ok(result)
    }

    /// Match the type of stmt and generate corresponding instruction
    fn gen_from_stmt_inner(&mut self, stmt: WovenStmt) -> GenResult<u8> {
        match stmt {
            WovenStmt::ExprStmt { expr } => self.gen_from_expr(expr),
            WovenStmt::Fate {
                condition,
                then_branch,
                else_branch,
            } => self.gen_fate_instructions(condition, *then_branch, else_branch),
            WovenStmt::While { condition, body } => self.gen_while_instructions(condition, *body),
            WovenStmt::Chant { expression } => self.gen_chant_stmt(expression),
            WovenStmt::Block { statements } => self.gen_from_stmts(statements),
            WovenStmt::Sever { token: _ } => self.gen_sever_instructions(),
            WovenStmt::Flow { token: _ } => self.gen_flow_instructions(),
            WovenStmt::Release { token: _, expr } => self.gen_release_instructions(expr),
            WovenStmt::Declaration(decl) => self.gen_decl(*decl),
            WovenStmt::Cursed { .. } => todo!(),
            WovenStmt::Cycle {
                variable,
                iterable,
                body,
            } => self.gen_cycle_instructions(variable, iterable, *body),
        }
    }

    /// Generates an expression, attributing its instructions to the expression's token.
    /// The previous location is restored afterwards, so a parent's instruction emitted
    /// after its operands (e.g. `Add`) reports the parent's location.
    fn gen_from_expr(&mut self, expr: WovenExpr) -> GenResult<u8> {
        let prev_loc = self.current_loc.clone();
        let loc = self.token_loc(&expr.token());
        if loc.is_some() {
            self.set_loc(loc);
        }
        let result = self.gen_from_expr_inner(expr);
        self.set_loc(prev_loc);
        result
    }

    /// Match the type of expr and generate corresponding instruction
    fn gen_from_expr_inner(&mut self, expr: WovenExpr) -> GenResult<u8> {
        match expr {
            WovenExpr::Binary {
                left,
                right,
                operator,
                weave,
            } => self.gen_binary_instruction(*left, *right, operator, weave),
            WovenExpr::Unary {
                operand,
                operator,
                weave: _,
            } => self.gen_unary_instruction(*operand, operator),
            WovenExpr::Literal {
                value,
                weave: _,
                token: _,
            } => {
                let val = self.write_constant(value)?;
                Ok(val)
            }
            WovenExpr::Variable {
                name: _,
                weave: _,
                symbol,
            } => self.gen_variable_instruction(&symbol),
            WovenExpr::Grouping {
                expression,
                weave: _,
            } => self.gen_from_expr(*expression),
            WovenExpr::Assignment {
                name: _,
                value,
                weave: _,
                symbol,
            } => self.gen_assignment_instruction(*value, symbol),
            WovenExpr::Cast {
                reagents,
                callee,
                weave,
                spell_symbol,
            } => self.gen_cast_instruction(reagents, callee, weave, spell_symbol),
            WovenExpr::Draw {
                marks,
                callee,
                weave,
                sign_symbol,
            } => self.gen_draw_instruction(marks, callee, weave, sign_symbol),
            WovenExpr::Access {
                material,
                property,
                field_name_idx,
                weave,
            } => self.gen_access_instruction(*material, property, field_name_idx, weave),
            WovenExpr::Vault { entries, weave, .. } => {
                let Weave::Vault(_, _, limit) = weave else { unreachable!() };
                let dest = self.get_next_register()?;
                let limit = self.add_constant(Value::Number(limit.map(|n| n as f64).unwrap_or(-1.0)))?;
                let Ok(hint) = u16::try_from(entries.len()) else { return self.error("Too many Vault literal entries."); };
                self.instructions.push(Instruction::NewVault { dest, limit, hint });
                for (key, value) in entries {
                    let temporary_start = self.register_index;
                    let key = self.gen_snapshot(key)?;
                    let value = self.gen_from_expr(value)?;
                    self.instructions.push(Instruction::VaultSet { vault: dest, key, value });
                    self.register_index = temporary_start;
                }
                Ok(dest)
            }
            WovenExpr::Deck { elements, weave } => self.gen_deck_instruction(elements, weave),
            WovenExpr::Index {
                collection,
                index,
                token,
                weave,
            } => self.gen_index_instruction(*collection, *index, token, weave),
            WovenExpr::IndexSet {
                collection,
                index,
                value,
                token,
                weave,
            } => self.gen_index_set_instruction(*collection, *index, *value, token, weave),
            WovenExpr::FieldSet {
                material,
                property,
                value,
                field_name_idx,
                weave,
            } => self.gen_field_set_instruction(*material, property, *value, field_name_idx, weave),
            WovenExpr::Manifests {
                value,
                token: _,
                weave: _,
            } => self.gen_manifest_instruction(*value),
            WovenExpr::SafeAccess {
                material,
                property,
                field_name_idx,
                weave,
            } => self.gen_safe_access_instruction(*material, property, field_name_idx, weave),
            WovenExpr::AssertSafe {
                operand,
                operator: _,
                weave,
            } => self.gen_assert_safe_instruction(*operand, weave),
            WovenExpr::NativeCast {
                reagents,
                callee,
                weave: _,
                native_spell,
            } => self.gen_native_cast_instruction(reagents, callee, native_spell),
            WovenExpr::BoundSpell {
                spell_symbol,
                material,
                ..
            } => self.gen_bound_spell_instruction(*material, spell_symbol),
            WovenExpr::SafeCast {
                reagents,
                callee,
                weave,
                spell_symbol,
            } => self.gen_safe_cast_instruction(reagents, callee, weave, spell_symbol),
            WovenExpr::Cursed { .. } => todo!(),
            WovenExpr::Range {
                start,
                end,
                token,
                weave,
            } => self.gen_range_instruction(start, end, token, weave),
            WovenExpr::Bide { promise, .. } => self.gen_bide_instruction(*promise),
        }
    }

    fn gen_bide_instruction(&mut self, promise: WovenExpr) -> GenResult<u8> {
        let promise_reg = self.gen_from_expr(promise)?;
        let dest = self.get_next_register()?;

        self.instructions.push(Instruction::Bide {
            dest,
            promise: promise_reg,
        });

        Ok(dest)
    }

    fn gen_cycle_instructions(
        &mut self,
        variable: Symbol,
        iterable: WovenExpr,
        body: WovenStmt,
    ) -> GenResult<u8> {
        // The iterator gets its own register: the iterable may be a local that must
        // not be overwritten, and the iterator has to survive the whole body.
        let iterable_reg = self.gen_from_expr(iterable)?;
        let iter_reg = self.get_next_register()?;
        self.instructions.push(Instruction::GetIterator {
            dest: iter_reg,
            iterable_reg,
        });

        let var_reg = self.get_next_register()?;
        self.locals
            .insert((variable.depth, variable.slot_idx), var_reg);

        let start = self.instructions.len();

        let exit = self.write_jump(Instruction::IterNext {
            dest: var_reg,
            iterator_reg: iter_reg,
            jump_offset: 0xFFFF,
        });

        self.gen_from_stmt(body)?;

        self.write_loop(start)?;

        self.patch_jump(exit)?;

        Ok(var_reg)
    }

    fn gen_range_instruction(
        &mut self,
        start: Box<WovenExpr>,
        end: Box<WovenExpr>,
        _token: Token,
        _weave: Weave,
    ) -> GenResult<u8> {
        let start_reg = self.gen_from_expr(*start)?;
        let end_reg = self.gen_from_expr(*end)?;

        let dest = self.get_next_register()?;

        self.instructions.push(Instruction::CreateRange {
            dest,
            start_reg,
            end_reg,
        });

        Ok(dest)
    }

    fn gen_bound_spell_instruction(
        &mut self,
        _material: WovenExpr,
        _spell_symbol: Symbol,
    ) -> GenResult<u8> {
        unreachable!("CURRENTLY ON MAINTANENCE, ATTUNED SPELLS ARE CURRENTLY CASTABLE ONLY!")
    }

    fn gen_safe_cast_instruction(
        &mut self,
        reagents: Vec<WovenExpr>,
        _callee: Token,
        _weave: Weave,
        spell_symbol: Symbol,
    ) -> GenResult<u8> {
        let check_reg = self.get_next_register()?;

        if reagents.is_empty() {
            return self.error("Safe cast requires at least one reagent to check for emptiness. This shouldnt occur, pls report.");
        }

        let ego_reg = self.gen_from_expr(reagents.first().unwrap().clone())?;

        self.instructions.push(Instruction::IsEmptiness {
            dest: check_reg,
            r1: ego_reg,
        });

        let final_dest = self.get_next_register()?;

        // we got the emptiness value. Set dest value as empty for no jump case.
        self.instructions.push(Instruction::Move {
            dest: final_dest,
            source: ego_reg as u16,
        });

        let jmp_idx = self.write_jump(Instruction::JumpIfTrue {
            condition_reg: check_reg,
            offset: 0xffff,
        });

        let spell_reg = self.gen_variable_instruction(&spell_symbol)?;

        let mut reagent_regs = vec![ego_reg];

        for reagent in reagents.iter().skip(1) {
            let r = self.gen_from_expr(reagent.clone())?;
            reagent_regs.push(r);
        }

        self.gen_cast_from_registers(final_dest, reagent_regs, spell_reg)?;

        self.patch_jump(jmp_idx)?;

        Ok(final_dest)
    }

    // Generates cast instruction from already evaluated reagent registers and a spell register.
    // Handles packing reagents into a contiguous block, for the **efficiency** ofcouse
    fn gen_cast_from_registers(
        &mut self,
        dest: u8,
        reagents: Vec<u8>,
        spell_reg: u8,
    ) -> GenResult<u8> {
        if reagents.len() > u8::MAX as usize {
            return self.error(
                "Too many reagents passed to cast! What are you scheming with all these reagents?!",
            );
        }

        let reg_start = if reagents.is_empty() {
            self.register_index
        } else if reagents.len() == 1 {
            reagents[0]
        } else {
            let mut contiguous = true;
            for w in reagents.windows(2) {
                if w[1] != w[0].saturating_add(1) {
                    contiguous = false;
                    break;
                }
            }

            if contiguous {
                reagents[0]
            } else {
                // Pack reagents into a fresh contiguous block
                let start = self.register_index; // first one goes here
                for (_, &src) in reagents.iter().enumerate() {
                    let dest = self.get_next_register()?;
                    // dest should be start + i
                    self.instructions.push(Instruction::Move {
                        dest: dest,
                        source: src as u16,
                    });
                }
                start
            }
        };

        self.instructions.push(Instruction::Cast {
            dest,
            spell_reg,
            reg_start,
        });

        Ok(dest)
    }

    fn gen_tether_instructions(&mut self, stmts: Vec<WovenDecl>) -> GenResult<u8> {
        for stmt in stmts {
            self.gen_decl(stmt)?;
        }
        Ok(self.get_last_allocated_register())
    }

    fn gen_attune_instructions(
        &mut self,
        _sign: Token,
        spells: Vec<Box<WovenStmt>>,
    ) -> GenResult<u8> {
        // let sign_reg = self.gen_from_expr(sign)?;

        for spell in spells {
            self.gen_from_stmt(*spell)?;
        }

        Ok(self.get_last_allocated_register())
    }

    fn gen_host_cast_instruction(
        &mut self,
        reagents: Vec<WovenExpr>,
        spell_info: SpellInfo,
    ) -> GenResult<u8> {
        let import = self.host_import_index(&spell_info)?;
        let dest = self.get_next_register()?;

        let mut reagent_regs: Vec<u8> = vec![];
        for reagent in reagents {
            reagent_regs.push(self.gen_from_expr(reagent)?);
        }
        let args_count = reagent_regs.len() as u8;
        let reg_start = self.reagents_in_a_row(reagent_regs)?;

        self.instructions.push(Instruction::HostCast {
            dest,
            import,
            reg_start,
            args_count,
        });
        Ok(dest)
    }

    /// The index of an ethereal spell in the host import table, adding it on first cast.
    fn host_import_index(&mut self, spell_info: &SpellInfo) -> GenResult<u16> {
        let Some(name) = &spell_info.host_name else {
            return self.error(&format!("'{}' is not an ethereal spell.", spell_info.name));
        };

        if let Some(index) = self.host_imports.iter().position(|import| &import.name == name) {
            return Ok(index as u16);
        }

        if self.host_imports.len() >= u16::MAX as usize {
            return self.error("Too many ethereal spells are cast in one program.");
        }

        self.host_imports.push(HostImport {
            name: name.clone(),
            reagents: spell_info.reagents.iter().map(|r| r.weave.clone()).collect(),
            release: spell_info.release_weave.clone(),
        });
        Ok((self.host_imports.len() - 1) as u16)
    }

    /// Returns the first of a run of consecutive registers holding `regs`,
    /// moving them into fresh registers when they are not already in a row.
    fn reagents_in_a_row(&mut self, regs: Vec<u8>) -> GenResult<u8> {
        if regs.is_empty() {
            return Ok(self.register_index);
        }

        let mut in_a_row = true;
        for pair in regs.windows(2) {
            if pair[1] != pair[0].saturating_add(1) {
                in_a_row = false;
                break;
            }
        }
        if in_a_row {
            return Ok(regs[0]);
        }

        let start = self.register_index;
        for src in regs {
            let dest = self.get_next_register()?;
            self.instructions.push(Instruction::Move {
                dest,
                source: src as u16,
            });
        }
        Ok(start)
    }

    fn gen_native_cast_instruction(
        &mut self,
        reagents: Vec<WovenExpr>,
        _callee: Token,
        native_spell: NativeSpell,
    ) -> GenResult<u8> {
        let dest = self.get_next_register()?;
        let spell_idx = self.add_constant(Value::NativeSpell(native_spell))?;

        let mut reagent_regs: Vec<u8> = vec![];

        for reagent in reagents.iter() {
            let r = self.gen_from_expr(reagent.clone())?;
            reagent_regs.push(r);
        }

        let reg_start = if reagent_regs.is_empty() {
            self.register_index
        } else if reagent_regs.len() == 1 {
            reagent_regs[0]
        } else {
            let mut contiguous = true;
            for w in reagent_regs.windows(2) {
                if w[1] != w[0].saturating_add(1) {
                    contiguous = false;
                    break;
                }
            }

            if contiguous {
                reagent_regs[0]
            } else {
                // Pack reagents into a fresh contiguous block
                let start = self.register_index; // first one goes here
                for (_, &src) in reagent_regs.iter().enumerate() {
                    let dest = self.get_next_register()?;
                    // dest should be start + i
                    self.instructions.push(Instruction::Move {
                        dest: dest,
                        source: src as u16,
                    });
                }
                start
            }
        };

        self.instructions.push(Instruction::NativeCast {
            dest,
            nat_spell: spell_idx,
            reg_start: reg_start,
            args_count: reagent_regs.len() as u8,
        });
        Ok(dest)
    }

    fn gen_assert_safe_instruction(&mut self, operand: WovenExpr, _weave: Weave) -> GenResult<u8> {
        let operand_reg = self.gen_from_expr(operand)?;

        self.instructions
            .push(Instruction::AssertSafe { r1: operand_reg });

        Ok(operand_reg)
    }

    fn gen_safe_access_instruction(
        &mut self,
        material: WovenExpr,
        _property: Token,
        field_name_idx: u16,
        _weave: Weave,
    ) -> GenResult<u8> {
        let mat_reg = self.gen_from_expr(material)?;

        let dest = self.get_next_register()?;

        self.instructions.push(Instruction::SafeGetField {
            dest,
            sign_reg: mat_reg,
            field_name: field_name_idx,
        });

        Ok(dest)
    }

    fn gen_manifest_instruction(&mut self, value: WovenExpr) -> GenResult<u8> {
        let val_reg = self.gen_from_expr(value)?;
        let dest = self.get_next_register()?;

        self.instructions.push(Instruction::IsEmptiness {
            dest: dest,
            r1: val_reg,
        });

        self.instructions.push(Instruction::Not { dest, r1: dest });

        Ok(dest)
    }

    fn gen_field_set_instruction(
        &mut self,
        material: WovenExpr,
        _property: Token,
        value: WovenExpr,
        field_name_idx: u16,
        _weave: Weave,
    ) -> GenResult<u8> {
        let material_reg = self.gen_from_expr(material)?;
        let value_reg = self.gen_from_expr(value)?;

        self.instructions.push(Instruction::SetField {
            sign_reg: material_reg,
            field_name: field_name_idx,
            val_reg: value_reg,
        });

        Ok(self.register_index)
    }

    /// Preserve a local/upvalue before evaluating later expressions with side effects.
    /// Fresh temporaries already own their value and need no extra Move.
    fn gen_snapshot(&mut self, expression: WovenExpr) -> GenResult<u8> {
        let temporary_start = self.register_index;
        let source = self.gen_from_expr(expression)?;
        if source >= temporary_start { return Ok(source); }
        let dest = self.get_next_register()?;
        self.instructions.push(Instruction::Move { dest, source: source as u16 });
        Ok(dest)
    }

    fn gen_index_set_instruction(
        &mut self,
        collection: WovenExpr,
        index: WovenExpr,
        value: WovenExpr,
        _token: Token,
        _weave: Weave,
    ) -> GenResult<u8> {
        let is_vault = matches!(collection.weave(), Weave::Vault(..));
        let collection_reg = if is_vault { self.gen_snapshot(collection)? } else { self.gen_from_expr(collection)? };
        let idx = if is_vault { self.gen_snapshot(index)? } else { self.gen_from_expr(index)? };
        let val = self.gen_from_expr(value)?;

        if is_vault {
            self.instructions.push(Instruction::VaultSet { vault: collection_reg, key: idx, value: val });
            return Ok(val);
        }
        self.instructions.push(Instruction::AddToDeck {
            deck: collection_reg,
            position: idx,
            value: val,
        });

        Ok(collection_reg)
    }

    fn gen_index_instruction(
        &mut self,
        collection: WovenExpr,
        index: WovenExpr,
        _token: Token,
        _weave: Weave,
    ) -> GenResult<u8> {
        let is_vault = matches!(collection.weave(), Weave::Vault(..));
        let collection_reg = if is_vault { self.gen_snapshot(collection)? } else { self.gen_from_expr(collection)? };
        let index_reg = self.gen_from_expr(index)?;

        let dest = self.get_next_register()?;

        if is_vault {
            self.instructions.push(Instruction::VaultGet { dest, vault: collection_reg, key: index_reg });
            return Ok(dest);
        }
        self.instructions.push(Instruction::ExtractFromDeck {
            dest,
            deck: collection_reg,
            index: index_reg,
        });

        Ok(dest)
    }

    fn gen_deck_instruction(&mut self, elements: Vec<WovenExpr>, weave: Weave) -> GenResult<u8> {
        // let start_reg = self.register_index;

        let mut elem_regs: Vec<u8> = Vec::with_capacity(elements.len());

        if elements.len() > u8::MAX as usize {
            return self.error("Deck size exceeds the maximum of 255 elements!");
        }

        for element in &elements {
            elem_regs.push(self.gen_from_expr(element.clone())?);
        }

        let deck_reg = self.get_next_register()?;

        let start_reg = if elem_regs.is_empty() {
            self.register_index
        } else if elem_regs.len() == 1 {
            elem_regs[0]
        } else {
            let mut contiguous = true;
            for w in elem_regs.windows(2) {
                if w[1] != w[0].saturating_add(1) {
                    contiguous = false;
                    break;
                }
            }

            if contiguous {
                elem_regs[0]
            } else {
                let start = self.register_index;
                for (_, &src) in elem_regs.iter().enumerate() {
                    let dest = self.get_next_register()?;
                    self.instructions.push(Instruction::Move {
                        dest,
                        source: src as u16,
                    });
                }
                start
            }
        };

        match weave {
            Weave::Deck(_, capacity) => {
                if let Some(c) = capacity {
                    self.instructions.push(Instruction::NewFixedDeck {
                                        dest: deck_reg,
                                        count: elements.len() as u8,
                                        start_reg: start_reg,
                                        capacity: c as u16,
                                    });
                } else {
                    self.instructions.push(Instruction::NewDeck {
                        dest: deck_reg,
                        count: elements.len() as u8,
                        start_reg: start_reg,
                    });
                }
            },
            _ => {
                return self.error("This shouldnt really be thrown... but yeah! wrong weave(not a deck) at the wrong place(needs to be deck).")
            },
        };
        Ok(deck_reg)
    }

    fn gen_access_instruction(
        &mut self,
        material: WovenExpr,
        _property: Token,
        field_name_idx: u16,
        _weave: Weave,
    ) -> GenResult<u8> {
        let s_reg = self.gen_from_expr(material)?;

        let dest = self.get_next_register()?;

        let inst = Instruction::GetField {
            dest,
            sign_reg: s_reg,
            field_name: field_name_idx,
        };

        self.instructions.push(inst);
        Ok(dest)
    }

    fn gen_draw_instruction(
        &mut self,
        marks: Vec<WovenEtchedMark>,
        _callee: Token,
        _weave: Weave,
        sign_symbol: Symbol,
    ) -> GenResult<u8> {
        let reg = self.gen_variable_instruction(&sign_symbol)?;
        let mut mark_regs: Vec<u8> = Vec::with_capacity(marks.len());

        let new_sign_reg = self.get_next_register()?;

        let inst = Instruction::NewSign {
            dest: new_sign_reg,
            schema_reg: reg,
        };

        self.instructions.push(inst);

        let sign_info = sign_symbol.kind.borrow().get_sign_info().unwrap();

        let schema = sign_info.schema;

        for mark in marks.iter() {
            let r = self.gen_from_expr(mark.expr.clone())?;
            mark_regs.push(r);

            let field_name_idx = schema.get_field_index(mark.name.lexeme.clone());

            if field_name_idx.is_none() {
                return self.error(&format!(
                    "Field '{}' not found in sign schema '{}'",
                    mark.name.lexeme, schema.name
                ));
            }

            let set_inst = Instruction::SetField {
                sign_reg: new_sign_reg,
                field_name: field_name_idx.unwrap() as u16,
                val_reg: r,
            };
            self.instructions.push(set_inst);
        }

        Ok(new_sign_reg)
    }

    fn gen_cast_instruction(
        &mut self,
        reagents: Vec<WovenExpr>,
        _callee: Token,
        _weave: Weave,
        spell_symbol: Symbol,
    ) -> GenResult<u8> {
        if let Some(spell_info) = ethereal_spell_info(&spell_symbol) {
            return self.gen_host_cast_instruction(reagents, spell_info);
        }

        let spell_reg = self.gen_variable_instruction(&spell_symbol)?;
        // Evaluate reagents and capture their result registers in order
        let mut reagent_regs: Vec<u8> = Vec::with_capacity(reagents.len());
        for reagent in reagents.iter() {
            let r = self.gen_from_expr(reagent.clone())?;
            reagent_regs.push(r);
        }

        // self.register_index = reg_idx;

        let dest = self.get_next_register()?;

        Ok(self.gen_cast_from_registers(dest, reagent_regs, spell_reg)?)
    }

    fn gen_release_instructions(&mut self, expr: Option<WovenExpr>) -> GenResult<u8> {
        // Generate release value (or Emptiness if none) and emit Release instruction
        let dest = if let Some(e) = expr {
            self.gen_from_expr(e)?
        } else {
            let d = self.get_next_register()?;
            self.instructions.push(Instruction::Emptiness { dest: d });
            d
        };

        self.instructions.push(Instruction::Release { dest });
        Ok(dest)
    }

    fn gen_sign_instructions(
        &mut self,
        _name: Token,
        _marks: Vec<WovenMark>,
        sign_symbol: Symbol,
    ) -> GenResult<u8> {
        let Some(sign_info) = sign_symbol.kind.borrow().get_sign_info() else {
            return self.error(&format!("'{}' is not a sign.", sign_symbol.name));
        };

        let start = self.register_index;
        let reg = self.write_constant(Value::SignSchema(Rc::new(sign_info.schema)))?;
        self.declare_symbol(&sign_symbol, reg, start)?;

        Ok(reg)
    }

    fn gen_spell_instructions(
        &mut self,
        name: Token,
        reagents: Vec<WovenReagent>,
        body: WovenStmt,
        spell_symbol: Symbol,
    ) -> GenResult<u8> {
        // An ethereal spell has no body to compile; casting it emits HostCast.
        if ethereal_spell_info(&spell_symbol).is_some() {
            return Ok(self.register_index);
        }

        // Save current state before entering spell compilation context
        let saved_reg_idx = self.register_index;
        let mut spell_instructions = Vec::new();
        let saved_curr_upval_count = self.curr_upval_count;
        let saved_inspell = self.in_spell;
        let saved_upval_map = self.upval_map.clone();
        let saved_locals = std::mem::take(&mut self.locals);
        let mut spell_marks = Vec::new();

        let Some(spell_info) = spell_symbol.kind.borrow().get_spell_info() else {
            return self.error(&format!("'{}' is not a spell.", spell_symbol.name));
        };

        // Temporarily swap instructions to compile spell body
        std::mem::swap(&mut self.instructions, &mut spell_instructions);
        std::mem::swap(&mut self.loc_marks, &mut spell_marks);
        // Start the spell's line table at the declaration
        let decl_loc = self.current_loc.clone();
        self.set_loc(decl_loc);

        // state modifications for upvalues management
        let upval_count = spell_info.upvalues.len();
        self.in_spell = true;
        self.curr_upval_count = upval_count;

        for (i, upv) in spell_info.upvalues.iter().enumerate() {
            // Use (depth, index) as key to avoid collisions between upvalues and locals
            self.upval_map.insert((upv.depth, upv.index), i);
        }

        // Push a new constant pool and index map for spell
        self.constants.push(vec![]);
        self.constants_idx_map.push(HashMap::new());
        self.register_index = (upval_count + reagents.len()) as u8; // Reserve registers for reagents

        // Compile the body
        self.gen_from_stmt(body)?;

        // Add implicit return if missing
        // let needs_return = !matches!(self.instructions.last(), Some(Instruction::Release { .. }));
        // if needs_return {

        // TODO: THIS IS A TEMPORARY FIX! add explicit return
        let ret_reg = self.get_next_register()?;
        self.instructions
            .push(Instruction::Emptiness { dest: ret_reg });
        self.instructions
            .push(Instruction::Release { dest: ret_reg });
        // }

        if self.print_instructions {
            print_instructions(
                &name.lexeme,
                &self.instructions,
                &self.constants.last().unwrap(),
            );
        }

        // Get the compiled results
        let spell_bytecode = Assembler::convert_to_byte_code(&self.instructions);
        let spell_lines = Self::build_line_table(&self.instructions, &self.loc_marks);

        if self.print_bytecode {
            println!("spell: {}", spell_info.name);
            print_byte_code(&spell_bytecode);
        }

        let spell_constants = self.constants.pop().unwrap();
        self.constants_idx_map.pop(); // Pop the spell's constant map

        let spell = SpellObject {
            name: Some(name.lexeme.clone()),
            arity: reagents.len() as u8,
            reagent_weaves: reagents.into_iter().map(|r| r.weave).collect(),
            upvalue_count: upval_count as i32,
            constants: spell_constants,
            bytecode: spell_bytecode,
            lines: spell_lines,
            is_long: spell_info.is_long,
        };

        // Restore the main instructions and register state
        std::mem::swap(&mut self.instructions, &mut spell_instructions);
        std::mem::swap(&mut self.loc_marks, &mut spell_marks);
        self.register_index = saved_reg_idx;
        self.in_spell = saved_inspell;
        self.curr_upval_count = saved_curr_upval_count;
        self.upval_map = saved_upval_map;
        self.locals = saved_locals;

        // The VM captures upvalue `index` relative to the enclosing frame, so point
        // each capture at the register the enclosing code actually keeps it in.
        let mut upvalues = spell_info.upvalues.clone();
        for upvalue in upvalues.iter_mut() {
            if upvalue.depth > 0 {
                upvalue.index = self.local_register(upvalue.depth, upvalue.index) as usize;
            }
        }

        let closure = ClosureObject {
            spell: Rc::new(spell),
            upvalues,
        };

        // Write the constant and set the value
        let start = self.register_index;
        let const_idx = self.write_constant(Value::Closure(Rc::new(closure)))?;
        self.declare_symbol(&spell_symbol, const_idx, start)?;

        Ok(const_idx)
    }

    fn gen_flow_instructions(&mut self) -> GenResult<u8> {
        if self.loop_blocks.is_empty() {
            return self.error("flow can only be performed inside a loop block!");
        }
        let ind = self.write_jump(Instruction::Jump { offset: 0xffff });
        self.loop_blocks.last_mut().unwrap().flows.push(ind);

        Ok(self.register_index) // dummy
    }

    fn gen_sever_instructions(&mut self) -> GenResult<u8> {
        if self.loop_blocks.is_empty() {
            return self.error("Only the loops can be severed.");
        }
        let ind = self.write_jump(Instruction::Jump { offset: 0xffff });
        self.loop_blocks.last_mut().unwrap().severs.push(ind);

        // dummy return
        Ok(self.register_index)
    }

    fn gen_while_instructions(&mut self, condition: WovenExpr, body: WovenStmt) -> GenResult<u8> {
        let start = self.instructions.len();

        // `while true` needs no condition check, only the jump back.
        let runs_forever = matches!(condition, WovenExpr::Literal { value: Value::Bool(true), .. });
        let mut exit = None;
        if !runs_forever {
            let cond_reg = self.gen_from_expr(condition)?;
            exit = Some(self.write_jump(Instruction::JumpIfFalse {
                condition_reg: cond_reg,
                offset: 0xffff,
            }));
        }

        // Add a loop block before the body to manipulate iteration incase of severs or flows
        self.loop_blocks.push(LoopBlock {
            severs: vec![],
            flows: vec![],
        });

        self.gen_from_stmt(body)?;

        // get the final index of the loop for the flow to jump
        let loop_idx = self.write_loop(start)?;

        if let Some(exit) = exit {
            self.patch_jump(exit)?;
        }

        let block = self.loop_blocks.pop().unwrap();
        let severs = block.severs;
        let flows = block.flows;

        for jump in severs {
            self.patch_jump(jump)?;
        }

        for jump in flows {
            self.patch_jump_to(jump, loop_idx)?;
        }

        Ok(self.register_index)
    }

    fn gen_fate_instructions(
        &mut self,
        condition: WovenExpr,
        then_branch: WovenStmt,
        else_branch: Option<Box<WovenStmt>>,
    ) -> GenResult<u8> {
        let w_cond = self.gen_from_expr(condition)?;

        let then = self.write_jump(Instruction::JumpIfFalse {
            condition_reg: w_cond,
            offset: 0xffff,
        });

        // generate then block code
        self.gen_from_stmt(then_branch)?;

        if let Some(else_) = else_branch {
            let else_idx = self.write_jump(Instruction::Jump { offset: 0xffff });

            // patch it up, since we got where it ends
            self.patch_jump(then)?;

            // generate else block code
            self.gen_from_stmt(*else_)?;

            self.patch_jump(else_idx)?;
        } else {
            self.patch_jump(then)?;
        }

        Ok(w_cond)
    }

    fn gen_assignment_instruction(&mut self, expr: WovenExpr, symbol: Symbol) -> GenResult<u8> {
        let reg = self.gen_from_expr(expr)?;
        self.set_value_instruction(symbol, reg)?;
        Ok(reg)
    }

    /// Checks the depth, sets as local if depth > 0 else as a global with a value if provided.
    fn gen_var_decl_instruction(
        &mut self,
        initializer: Option<WovenExpr>,
        symbol: Symbol,
    ) -> GenResult<u8> {
        let start = self.register_index;
        let src = match initializer {
            Some(init) => self.gen_from_expr(init)?,
            None => self.write_constant(Value::Emptiness)?,
        };

        self.declare_symbol(&symbol, src, start)?;

        Ok(src)
    }

    /// Binds a newly declared symbol to the value in `src_reg`.
    ///
    /// Locals take the register `start`, which was the first free register when the
    /// declaration began. Everything above it was a temporary of the initializer and is
    /// freed. Globals are stored by name.
    fn declare_symbol(&mut self, symbol: &Symbol, src_reg: u8, start: u8) -> GenResult<()> {
        if symbol.depth == 0 {
            let c_ind = self.add_constant(Value::String(symbol.global_name.clone().into()))?;
            self.instructions.push(Instruction::SetGlobal {
                src_reg,
                const_index: c_ind,
            });
            return Ok(());
        }

        if src_reg != start {
            self.instructions.push(Instruction::Move {
                dest: start,
                source: src_reg as u16,
            });
        }
        self.locals.insert((symbol.depth, symbol.slot_idx), start);
        let Some(next) = start.checked_add(1) else {
            return self.error("Maximum registers allocated! Too many marks alive in one realm.");
        };
        self.register_index = next;
        Ok(())
    }

    /// The register holding a local, parameter or upvalue in the current spell/module.
    fn local_register(&self, depth: usize, slot_idx: usize) -> u8 {
        if self.in_spell {
            if let Some(upv_reg) = self.upval_map.get(&(depth, slot_idx)) {
                return *upv_reg as u8;
            }
        }
        if let Some(reg) = self.locals.get(&(depth, slot_idx)) {
            return *reg;
        }
        // Parameters are not declared through `declare_symbol`. They sit right after
        // the upvalues, in slot order.
        if self.in_spell {
            (self.curr_upval_count + slot_idx) as u8
        } else {
            slot_idx as u8
        }
    }

    /// Assigns to an existing variable.
    fn set_value_instruction(&mut self, symbol: Symbol, src_reg: u8) -> GenResult<()> {
        if symbol.depth > 0 {
            let target_reg = self.local_register(symbol.depth, symbol.slot_idx);

            // If src_reg != target_reg, we need to move the value
            if src_reg != target_reg {
                self.instructions.push(Instruction::Move {
                    dest: target_reg,
                    source: src_reg as u16,
                });
            }
        } else {
            let c_ind = self.add_constant(Value::String(symbol.global_name.into()))?;
            self.instructions.push(Instruction::SetGlobal {
                src_reg,
                const_index: c_ind,
            });
        }
        Ok(())
    }

    fn gen_variable_instruction(&mut self, symbol: &Symbol) -> GenResult<u8> {
        if ethereal_spell_info(symbol).is_some() {
            return self.error(&format!(
                "The ethereal spell '{}' can only be cast, not used as a value.",
                symbol.name
            ));
        }

        if symbol.depth > 0 {
            Ok(self.local_register(symbol.depth, symbol.slot_idx))
        } else {
            let dest = self.get_next_register()?;
            let const_idx = self.add_constant(Value::String(symbol.global_name.clone().into()))?;
            self.instructions.push(Instruction::GetGlobal {
                dest: dest,
                const_index: const_idx,
            });
            Ok(dest)
        }
    }

    fn gen_unary_instruction(&mut self, operand: WovenExpr, op: Token) -> GenResult<u8> {
        let register = self.gen_from_expr(operand)?;
        let dest = self.get_next_register()?;

        match op.token_type {
            TokenType::Minus => {
                self.instructions.push(Instruction::Negate {
                    dest: dest,
                    r1: register,
                });
                Ok(dest)
            }
            TokenType::Bang => {
                self.instructions.push(Instruction::Not {
                    dest: dest,
                    r1: register,
                });
                Ok(dest)
            }
            _ => {
                // This error msg should be shown to the user, if it does, compiler is bugged
                return self.error(&format!(
                    "Strand for '{}' operation hasnt been entangled with Eira realms!.\nThis error shouldn't be thrown, Report it to devs!",
                    op.lexeme
                ));
            }
        }
    }

    fn gen_binary_instruction(
        &mut self,
        left: WovenExpr,
        right: WovenExpr,
        op: Token,
        weave: Weave,
    ) -> GenResult<u8> {
        // generate left
        let r1 = self.gen_from_expr(left.clone())?;

        //generate right
        let r2 = self.gen_from_expr(right.clone())?;

        let reg = match weave {
            num if num == Weave::Num => self.gen_num_op(r1, r2, op),
            truth if truth == Weave::Truth => self.gen_bin_truth_op(r1, r2, op),
            text if text == Weave::Text => self.gen_bin_text_op(r1, r2, op),
            _ => return self.error("Unknown weave brotha, check it."),
        }?;
        return Ok(reg);
    }

    fn gen_chant_stmt(&mut self, expr: WovenExpr) -> GenResult<u8> {
        let expression = self.gen_from_expr(expr)?;
        let inst = Instruction::Print { r1: expression };
        self.instructions.push(inst);
        Ok(expression)
    }

    // Quick helper function for all binary operation code!
    fn gen_bin_op<F>(&mut self, left: u8, right: u8, inst_builder: F) -> GenResult<u8>
    where
        F: FnOnce(u8, u8, u8) -> Instruction,
    {
        let dest_reg = self.get_next_register()?;
        let less = inst_builder(dest_reg, left, right);
        self.instructions.push(less);
        Ok(dest_reg)
    }

    fn gen_bin_text_op(&mut self, left: u8, right: u8, op: Token) -> GenResult<u8> {
        match op.token_type {
            TokenType::Plus => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Concat {
                    dest,
                    r1,
                    r2,
                })?;
            }
            _ => {
                // This error msg should be shown to the user, and... if it does, compiler is bugged
                return self.error(&format!(
                    "Strand for '{}' operation hasnt been entangled with Eira realms!.\nThis error shouldn't be thrown, Report it to devs!",
                    op.lexeme
                ));
            }
        }
        Ok(self.get_last_allocated_register())
    }

    fn gen_bin_truth_op(&mut self, left: u8, right: u8, op: Token) -> GenResult<u8> {
        match op.token_type {
            TokenType::Greater => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Greater {
                    dest,
                    r1,
                    r2,
                })?;
            }

            TokenType::Less => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Less {
                    dest,
                    r1,
                    r2,
                })?;
            }

            TokenType::LessEqual => {
                let reg = self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Greater {
                    dest,
                    r1,
                    r2,
                })?;
                self.instructions
                    .push(Instruction::Not { dest: reg, r1: reg });
            }

            TokenType::GreaterEqual => {
                let reg = self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Less {
                    dest,
                    r1,
                    r2,
                })?;
                self.instructions
                    .push(Instruction::Not { dest: reg, r1: reg });
            }

            TokenType::EqualEqual => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Equal {
                    dest,
                    r1,
                    r2,
                })?;
            }

            TokenType::BangEqual => {
                let reg = self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Equal {
                    dest,
                    r1,
                    r2,
                })?;
                self.instructions
                    .push(Instruction::Not { dest: reg, r1: reg });
            }
            _ => {
                // This error msg should be shown to the user, if it does, compiler is bugged
                return self.error(&format!(
                    "Strand for '{}' operation hasnt been entangled with Eira realms!.\nThis error shouldn't be thrown, Report it to devs!",
                    op.lexeme
                ));
            }
        }
        Ok(self.get_last_allocated_register())
    }

    fn gen_num_op(&mut self, left: u8, right: u8, op: Token) -> GenResult<u8> {
        match op.token_type {
            TokenType::Plus => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Add {
                    dest,
                    r1,
                    r2,
                })?;
            }
            TokenType::Minus => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Subtract {
                    dest,
                    r1,
                    r2,
                })?;
            }
            TokenType::Slash => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Divide {
                    dest,
                    r1,
                    r2,
                })?;
            }
            TokenType::Star => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Multiply {
                    dest,
                    r1,
                    r2,
                })?;
            }
            TokenType::Percent => {
                self.gen_bin_op(left, right, |dest, r1, r2| Instruction::Mod {
                    dest,
                    r1,
                    r2,
                })?;
            }
            _ => {
                // This error msg should be shown to the user, if it does, compiler is bugged
                return self.error(&format!(
                    "Strand for '{}' operation hasnt been entangled with Eira realms!.\nThis error shouldn't be thrown, Report it to devs!",
                    op.lexeme
                ));
            }
        }
        Ok(self.get_last_allocated_register())
    }
}

/// The spell info of `symbol` when it names an ethereal spell.
fn ethereal_spell_info(symbol: &Symbol) -> Option<SpellInfo> {
    let spell_info = symbol.kind.borrow().get_spell_info()?;
    if spell_info.host_name.is_some() {
        Some(spell_info)
    } else {
        None
    }
}
