use std::{collections::HashMap, path::PathBuf};

use crate::{
    CodeGen, Parser, Value,
    assembler::Assembler,
    compiler::{
        analysis::AnalysisResult,
        diagnostics::{Augury, CompilationPhase, SourceLocation},
        qualified_name::QualifiedName,
        scanner::{Scanner, Token},
        scroll_reader::ScrollReader,
        weave_analyser::WeaveAnalyzerContext,
    },
    print_ast, print_byte_code, print_woven_ast,
    project::config::Project,
    runtime::{
        Instruction,
        host_value::{HostImport, SignLayouts, sign_layouts},
    },
    values::{sign::SignInfo, spell::LineTable},
    weave_analyser::WeaveAnalyzer,
};

type Result<T> = std::result::Result<T, CompileError>;

#[derive(Debug)]
pub struct CompileError {
    pub msg: String,
}

#[derive(Default)]
pub struct CompilerOptions {
    pub print_tokens: bool,
    pub print_ast: Option<u8>,
    pub print_woven_ast: Option<u8>,
    pub print_instructions: bool,
    pub print_bytecode: bool,
    pub no_warnings: bool,
}

pub struct Compiler {
    pub source_path: String,
    pub options: CompilerOptions,
    pub project: Option<Project>,

    pub augury: Augury,
    pub modules: HashMap<String, String>,
}

#[derive(Debug, Default)]
pub struct CompiledCode {
    pub bytecode: Vec<u8>,
    pub instructions: Vec<Instruction>,
    pub constants: Vec<Value>,
    /// Source locations for the top-level bytecode.
    pub lines: LineTable,
    /// Ethereal spells the program casts; `HostCast` refers to them by index.
    pub host_imports: Vec<HostImport>,
    /// Signs that cross to the host, so the runtime can build them from host values.
    pub host_signs: SignLayouts,
}

pub enum CompileState {
    NotCompiled,
    Compiling,
    Compiled,
}

impl Compiler {
    pub fn new(source_path: String, options: CompilerOptions, project: Option<Project>) -> Self {
        Compiler {
            source_path,
            options,
            project,
            augury: Augury::new(),
            modules: HashMap::new(),
        }
    }

    fn compile(&mut self, string_source: Option<&str>) -> Result<CompiledCode> {
        let analysis_result = self.analyze(string_source)?;
        let mut compiled_code = self.gen_instructions(analysis_result.woven_ast)?;
        compiled_code.host_signs =
            sign_layouts(&compiled_code.host_imports, &analysis_result.signs);
        crate::runtime::host_value::add_cast_layouts(
            &compiled_code.constants,
            &analysis_result.signs,
            &mut compiled_code.host_signs,
        );

        Ok(compiled_code)
    }

    pub fn analyze(&mut self, source: Option<&str>) -> Result<AnalysisResult> {
        // for lsp, we need to clear the previously recorded issues!
        self.augury.clear_all();
        let tokens = if let Some(source) = source {
            self.scan_from_string(source)
        } else {
            self.scan()
        }?;

        if self.options.print_tokens {
            println!("Tokens:");
            for token in &tokens {
                println!("{}", token);
            }
        }

        let ast = self.parse(tokens)?;

        if self.options.print_ast.is_some() {
            println!("AST:");
            print_ast(&ast, self.options.print_ast.unwrap());
        }

        let (woven_ast, signs) = self.analyze_weaves(ast)?;

        if self.options.print_woven_ast.is_some() {
            println!("Woven AST:");
            print_woven_ast(&woven_ast, self.options.print_woven_ast.unwrap());
        }

        if self.augury.is_cursed() {
            return Err(CompileError {
                msg: self.augury.list_curses().join("\n"),
            });
        }

        Ok(AnalysisResult { woven_ast, signs })
    }

    pub fn compile_to_bytecode_from_string(&mut self, source: &str) -> Result<CompiledCode> {
        let mut compiled_code = self.compile(Some(source))?;
        compiled_code.bytecode = self.gen_bytecode(&compiled_code.instructions);

        if self.options.print_bytecode {
            print_byte_code(&compiled_code.bytecode);
        }

        Ok(compiled_code)
    }

    pub fn compile_to_bytecode(&mut self) -> Result<CompiledCode> {
        let mut compiled_code = self.compile(None)?;
        compiled_code.bytecode = self.gen_bytecode(&compiled_code.instructions);

        if self.options.print_bytecode {
            print_byte_code(&compiled_code.bytecode);
        }

        Ok(compiled_code)
    }

    fn scan_from_string(&self, source: &str) -> Result<Vec<Token>> {
        Ok(Scanner::init(source).tokenize())
    }

    fn scan(&self) -> Result<Vec<Token>> {
        let scroll_reader = ScrollReader::new();

        let content = scroll_reader.read_scroll(&PathBuf::from(&self.source_path));

        if content.is_err() {
            return Err(CompileError {
                msg: content.err().unwrap().msg,
            });
        }

        Ok(Scanner::init(&content.ok().unwrap()).tokenize())
    }

    fn parse(&mut self, tokens: Vec<Token>) -> Result<Vec<crate::compiler::ast::decl::Decl>> {
        Parser::new(tokens, self.source_path.clone())
            .parse_with_diagnostics(&mut self.augury)
            .map_err(|_| CompileError {
                msg: self.augury.list_curses().join("\n"),
            })
    }

    fn analyze_weaves(
        &mut self,
        ast: Vec<crate::compiler::ast::decl::Decl>,
    ) -> Result<(
        Vec<crate::compiler::ast::decl::WovenDecl>,
        HashMap<QualifiedName, SignInfo>,
    )> {
        let mut context =
            WeaveAnalyzerContext::new(self.source_path.clone(), self.project.clone(), false);
        context.modules.clone_from(&self.modules);

        let mut weave_analyzer = WeaveAnalyzer::new(&mut context, &mut self.augury);
        match weave_analyzer.analyze(ast) {
            Err(no_no) => {
                self.augury.forsee_curse(
                    SourceLocation::from_token(&self.source_path, &no_no.token),
                    no_no.msg.clone(),
                    CompilationPhase::Weave,
                );
                let errstr = format!(
                    "Weave Error: {}\nat '{}' in {}:{}:{}",
                    no_no.msg,
                    no_no.token.lexeme,
                    self.source_path,
                    no_no.token.line,
                    no_no.token.column,
                );
                return Err(CompileError { msg: errstr });
            }
            Ok(woven_ast) => Ok((woven_ast, context.signs)),
        }
    }

    fn gen_bytecode(&self, instructions: &Vec<Instruction>) -> Vec<u8> {
        Assembler::convert_to_byte_code(instructions)
    }

    fn gen_instructions(
        &mut self,
        woven_ast: Vec<crate::compiler::ast::decl::WovenDecl>,
    ) -> Result<CompiledCode> {
        let mut cg = CodeGen::new(
            woven_ast,
            self.options.print_instructions,
            self.options.print_bytecode,
        )
        .with_source_name(&self.source_path);
        match cg.summon_instructions() {
            Err(gen_error) => {
                // Report through Augury so every compile-time error reads the same way.
                let location = gen_error.location.unwrap_or_else(|| SourceLocation {
                    file: PathBuf::from(&self.source_path),
                    line: 0,
                    column: 0,
                    span: None,
                });
                self.augury
                    .forsee_curse(location, gen_error.msg, CompilationPhase::CodeGen);
                return Err(CompileError {
                    msg: self.augury.list_curses().join("\n"),
                });
            }
            Ok(instructions) => Ok(CompiledCode {
                bytecode: vec![],
                instructions,
                constants: cg.get_constants(),
                lines: cg.get_line_table(),
                host_imports: cg.get_host_imports(),
                host_signs: SignLayouts::new(),
            }),
        }
    }
}
