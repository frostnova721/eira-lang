use serde::Serialize;

use crate::{
    compiler::diagnostics::Diagnostic,
    tooling::lsp::{
        position::{Range, span_to_range},
    },
};

#[derive(Debug, Clone, Serialize)]
pub struct LspDiagnostic {
    pub range: Range,
    pub severity: u8,
    pub source: &'static str,
    pub message: String,
}

impl LspDiagnostic {
    pub fn from_diagnostic(source_text: &str, diagnostic: &Diagnostic) -> Option<Self> {
        let range = span_to_range(source_text, diagnostic.location.span.clone()?)?;
        Some(LspDiagnostic {
            range,
            severity: match diagnostic.severity {
                crate::compiler::diagnostics::Severity::Error => 1,
                crate::compiler::diagnostics::Severity::Warning => 2,
                crate::compiler::diagnostics::Severity::Info => 3,
            },
            source: "Eira",
            message: diagnostic.message.clone(),
        })
    }
}
