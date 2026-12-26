use std::collections::HashMap;

use crate::{compiler::{ast::decl::WovenDecl, qualified_name::QualifiedName}, values::sign::SignInfo};

pub struct AnalysisResult {
    pub woven_ast: Vec<WovenDecl>,
    pub signs: HashMap<QualifiedName, SignInfo>,
}