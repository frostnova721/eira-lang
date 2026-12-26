pub mod args;

use args::{Args, Mode};
use std::{
    env::consts::{ARCH, OS},
    path::Path,
};

use crate::{
    EiraVM, compiler::compiler::Compiler, project::config::Project, runtime::vm::InterpretResult,
    tooling::lsp::server::LspServer,
};

pub fn execute(args: Args) -> Result<(), String> {
    match args.mode {
        Mode::Run | Mode::Check | Mode::Compile => process(args),
        Mode::Format => todo!("formatting will be added later!"), // not yet!
        Mode::Interactive => todo!("Will be added later!"),       // not yet!
        Mode::Lsp => LspServer::new().start().map_err(|err| err.to_string()),
        Mode::Help => help(),
        Mode::Version => version(),
    }
}

fn process(args: Args) -> Result<(), String> {
    let project_root =
        Project::find_root(Path::new(args.target.as_deref().unwrap_or(Path::new("."))));

    let project = if let Some(root) = project_root {
        Project::load_from_toml(root.as_path().to_str().unwrap_or("essence.toml")).ok()
    } else {
        None
    };

    let target_file_path = if let Some(path) = args.target {
        String::from(path.to_str().unwrap())
    } else if let Some(proj) = &project {
        let Some(entry) = &proj.entry_point else {
            return Err(format!(
                "Archive '{}' has no entry. Specify a scroll to run.",
                proj.name
            ));
        };
        entry.clone()
    } else {
        return Err("No source file provided and no project configuration found.".to_string());
    };

    let mut compiler = Compiler::new(target_file_path, args.compiler_options, project);

    let result = match args.mode {
        Mode::Check => compiler.analyze(None).map(|_| None),
        _ => compiler.compile_to_bytecode().map(Some),
    };
    
    if !compiler.options.no_warnings && compiler.augury.has_omens() {
        eprintln!("{}", compiler.augury.list_omens().join("\n"));
    }

    if let (Mode::Run, Some(code)) = (args.mode, result.map_err(|err| err.msg)?) {
        if let InterpretResult::RuntimeError(err) = EiraVM::init(code).start() {
            let err_msg = format!("Oh no! The VM broke down.\nError: {}", err);
            return Err(err_msg);
        }
    }

    Ok(())
}

fn help() -> Result<(), String> {
    println!("Eira Help:");
    println!("Usage: eira [options] [target]");
    println!("Options:");
    println!("  --check          Check the code for errors without running it.");
    println!("  --compile        Compile the code to bytecode without running it.");
    println!("  --fmt            Format the code (not yet implemented).");
    println!(
        "  --lsp            Start the language server over stdin and stdout."
    );
    println!("  --interactive    Start an interactive REPL session (not yet implemented).");
    println!("  --no-warn        Suppress warnings during compilation.");

    println!("\nCompiler Output filters: ");
    println!("  --ptkn           Print tokens during compilation.");
    println!("  --past           Print AST during compilation.");
    println!("  --pwast          Print woven AST during compilation.");
    println!("  --pinst          Print instructions during compilation.");
    println!("  --pbc            Print bytecode during compilation.");
    Ok(())
}

fn version() -> Result<(), String> {
    println!("Eira Version: {} ({OS}-{ARCH}) ", env!("CARGO_PKG_VERSION"));
    Ok(())
}
