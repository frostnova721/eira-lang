use std::collections::HashMap;

use crate::{
    compiler::{compiler::CompileState, qualified_name::QualifiedName, symbol_table::Symbol},
    project::config::Project,
    values::sign::SignInfo,
};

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

    // Every sign in the program, by its qualified name
    pub signs: HashMap<QualifiedName, SignInfo>,

    // The spells attuned to each sign: sign -> spell name -> spell
    pub attunements: HashMap<QualifiedName, HashMap<String, Symbol>>,

    pub modules: HashMap<String, String>, // map of module name to source code
}

impl WeaveAnalyzerContext {
    pub fn new(source_path: String, project: Option<Project>, import_mode: bool) -> Self {
        WeaveAnalyzerContext {
            source_path,
            project,
            import_mode,
            tethered_scrolls: HashMap::new(),
            attunements: HashMap::new(),
            signs: HashMap::new(),
            modules: HashMap::new(),
        }
    }
}
