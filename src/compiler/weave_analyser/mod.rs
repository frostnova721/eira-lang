use std::collections::HashMap;

use crate::{compiler::{compiler::CompileState, symbol_table::Symbol}, project::config::Project, values::sign::SignInfo};

pub mod decl;
pub mod expr;
pub mod stmt;
pub mod weave_analyser;
pub mod control_flow;
mod const_folder;

pub struct WeaveAnalyzerContext {
    // The path of the source file being analyzed
    pub source_path: String,

    // Project config
    pub project: Option<Project>,

    // Map of all compiled imported scrolls
    pub tethered_scrolls: HashMap<String, CompileState>,

    // This flag indicates whether the analyzer is running in import mode or not.
    pub import_mode: bool,

    // Every sign in the program, mapped by an id like "eira.math.Coordinate"
    pub signs: HashMap<String, SignInfo>,

    // Every attuned spells, by the qualified name of the spell, like "eira.math.Coordinate:add"
    pub methods: HashMap<String, Symbol>,
}

impl WeaveAnalyzerContext {
    pub fn new(source_path: String, project: Option<Project>, import_mode: bool) -> Self {
        WeaveAnalyzerContext {
            source_path,
            project,
            import_mode,
            tethered_scrolls: HashMap::new(),
            methods: HashMap::new(),
            signs: HashMap::new(),
        }
    }
}
