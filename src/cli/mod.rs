pub mod args;

use args::{Args, Mode};
use std::{
    env::consts::{ARCH, OS},
    path::Path,
};

use crate::{
    EiraVM, compiler::compiler::Compiler, project::config::Project, runtime::vm::InterpretResult,
};

pub fn execute(args: Args) -> Result<(), String> {
    match args.mode {
        Mode::Run | Mode::Check | Mode::Compile => process(args),
        Mode::Format => todo!("formatting will be added later!"), // not yet!
        Mode::Interactive => todo!("Will be added later!"),       // not yet!
        Mode::Lsp => todo!("Will be added later!"),               // not yet!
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

    let compiled_code = compiler.compile_to_bytecode();

    if compiled_code.is_err() {
        let msg = format!(
            "Oh no! Eira was cursed during the compilation of the scroll!\n{}",
            compiled_code.err().unwrap().msg
        );
        return Err(msg);
    }

    if matches!(args.mode, Mode::Run) {
        if let InterpretResult::RuntimeError(err) = EiraVM::init(compiled_code.unwrap()).start() {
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
        "  --lsp            Start the Language Server Protocol (LSP) server (not yet implemented)."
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
