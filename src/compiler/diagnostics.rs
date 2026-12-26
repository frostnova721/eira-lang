use super::scanner::Token;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub location: SourceLocation,
    pub phase: CompilationPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilationPhase {
    Scan,
    Parse,
    Weave,
    CodeGen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLocation {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub span: Option<std::ops::Range<usize>>,
}

impl SourceLocation {
    pub fn from_token(file: &str, token: &Token) -> Self {
        Self {
            file: file.into(),
            line: token.line,
            column: token.column,
            span: (token.line != 0).then(|| token.span.clone()),
        }
    }
}

//. Diagnostic collector that can accumulate errors (curses) and warnings (omens) during compilation phases.
// why not a bit of thematicity
pub struct Augury {
    pub curses: Vec<Diagnostic>,
    pub omens: Vec<Diagnostic>,
}

impl Augury {
    pub fn new() -> Self {
        Self {
            curses: Vec::new(),
            omens: Vec::new(),
        }
    }

    pub fn is_cursed(&self) -> bool {
        !self.curses.is_empty()
    }

    pub fn has_omens(&self) -> bool {
        !self.omens.is_empty()
    }

    pub fn forsee_curse(
        &mut self,
        source: SourceLocation,
        message: String,
        phase: CompilationPhase,
    ) {
        let diagnostic = Diagnostic {
            severity: Severity::Error,
            message,
            location: source,
            phase,
        };
        self.curses.push(diagnostic);
    }

    pub fn forsee_omen(
        &mut self,
        source: SourceLocation,
        message: String,
        phase: CompilationPhase,
    ) {
        let diagnostic = Diagnostic {
            severity: Severity::Warning,
            message,
            location: source,
            phase,
        };
        self.omens.push(diagnostic);
    }

    pub fn list_curses(&self) -> Vec<String> {
        self.curses
            .iter()
            .map(|c| {
                format!(
                    "curse: {}\nat [\x1b[4m{}:{}:{}\x1b[0m]\n",
                    c.message,
                    c.location.file.display(),
                    c.location.line,
                    c.location.column,
                )
            })
            .collect()
    }

    pub fn list_omens(&self) -> Vec<String> {
        self.omens
            .iter()
            .map(|c| {
                format!(
                    "OMEN: {}\nat [\x1b[4m{}:{}:{}\x1b[0m]\n",
                    c.message,
                    c.location.file.display(),
                    c.location.line,
                    c.location.column,
                )
            })
            .collect()
    }

    pub fn clear_all(&mut self) {
        self.omens.clear();
        self.curses.clear();
    }
}
