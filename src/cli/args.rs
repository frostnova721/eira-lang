use std::path::PathBuf;

use crate::compiler::compiler::CompilerOptions;

#[derive(Debug, Clone, Copy, Default)]
pub enum Mode {
    #[default]
    Run,
    Check,
    Compile,
    Format,
    Lsp,
    Interactive,

    Help,
    Version,
}

pub struct Args {
    pub mode: Mode,
    pub compiler_options: CompilerOptions,
    pub target: Option<PathBuf>,
}

impl Args {
    pub fn new() -> Self {
        Args {
            mode: Mode::default(),
            compiler_options: CompilerOptions::default(),
            target: None,
        }
    }

    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Args::new();
        let mut mode: Option<Mode> = None;
        for arg in args {
            match arg.as_str() {
                "-h" | "--help" => Self::set_mode(&mut mode, Mode::Help)?,
                "-v" | "--version" => Self::set_mode(&mut mode, Mode::Version)?,

                "--check" => Self::set_mode(&mut mode, Mode::Check)?,
                "--compile" => Self::set_mode(&mut mode, Mode::Compile)?,
                "--fmt" => Self::set_mode(&mut mode, Mode::Format)?,
                "--lsp" => Self::set_mode(&mut mode, Mode::Lsp)?,
                "--interactive" => Self::set_mode(&mut mode, Mode::Interactive)?,

                "--ptkn" => parsed.compiler_options.print_tokens = true,
                "--past" => parsed.compiler_options.print_ast = Some(0),
                "--pwast" => parsed.compiler_options.print_woven_ast = Some(0),
                "--pinst" => parsed.compiler_options.print_instructions = true,
                "--pbc" => parsed.compiler_options.print_bytecode = true,

                "--no-warn" => parsed.compiler_options.no_warnings = true,

                flag if flag.starts_with('-') => {
                    return Err(format!("Unknown flag: {flag}"));
                }

                path => {
                    if parsed.target.is_some() {
                        return Err("Multiple targets provided".into());
                    }

                    parsed.target = Some(PathBuf::from(path));
                }
            }
        }

        parsed.mode = mode.unwrap_or_default();

        Ok(parsed)
    }

    #[inline(always)]
    fn set_mode(current: &mut Option<Mode>, mode: Mode) -> Result<(), String> {
        if let Some(curr) = current {
            return Err(format!("Multiple modes specified. {curr:?} and {mode:?}"));
        }
        *current = Some(mode);
        Ok(())
    }
}
