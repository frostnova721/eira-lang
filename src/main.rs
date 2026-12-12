use std::path::Path;

use eira::{
    EiraVM,
    compiler::compiler::{Compiler, CompilerOptions},
    project::config::Project,
    runtime::vm::InterpretResult,
};

fn main() {
    // let start = Instant::now();
    let mut args = std::env::args().collect::<Vec<String>>();

    let mut compiler_options = CompilerOptions {
        print_tokens: false,
        print_ast: None,
        print_woven_ast: None,
        print_instructions: false,
        print_bytecode: false,
        no_warnings: false,
    };

    let mut stop_after_compile = false;

    let mut i = 0;

    loop {
        if i >= args.len() {
            break;
        }
        let arg = &args[i];
        if arg.starts_with("--") {
            let arg = &arg.replace("--", "");
            if *arg == "ptkn".to_owned() {
                compiler_options.print_tokens = true;
            } else if arg.starts_with("past") {
                let verbosity = arg
                    .strip_prefix("past=")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                compiler_options.print_ast = Some(verbosity);
            } else if arg.starts_with("pwast") {
                let verbosity = arg
                    .strip_prefix("pwast=")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                compiler_options.print_woven_ast = Some(verbosity);
            } else if *arg == "pinst".to_owned() {
                compiler_options.print_instructions = true;
            } else if *arg == "pbc".to_owned() {
                compiler_options.print_bytecode = true;
            } else if *arg == "no-run".to_owned() {
               stop_after_compile = true;
            } else if *arg == "no-warn".to_owned() {
                compiler_options.no_warnings = true;
            }
            args.remove(i);
        } else {
            i += 1;
        }
    }

    let project_root = Project::find_root(Path::new(
        &args.get(1).cloned().unwrap_or_else(|| ".".to_string()),
    ));

    let project = if let Some(root) = project_root {
        Project::load_from_toml(root.as_path().to_str().unwrap_or("essence.toml")).ok()
    } else {
        None
    };

    let target_file_path = if let Some(path) = args.get(1) {
        path.clone()
    } else if let Some(proj) = &project {
        let Some(entry) = &proj.entry_point else {
            eprintln!("Archive '{}' has no entry. Specify a scroll to run.", proj.name);
            return;
        };
        entry.clone()
    } else {
        eprintln!("No source file provided and no project configuration found.");
        return;
    };

    let mut compiler = Compiler::new(target_file_path.clone(), compiler_options, project);

    let compiled = compiler.compile_to_bytecode();

    if compiled.is_err() {
        eprintln!("Oh no! Eira was cursed during the compilation of the scroll!\n");
        eprintln!("{}", compiled.err().unwrap().msg);
        return;
    } else {
        // println!("Compilation finished successfully without errors.");
    }

    if stop_after_compile {
        return;
    }

    if let InterpretResult::RuntimeError(error) = EiraVM::init(compiled.ok().unwrap()).start() {
        eprintln!("Oh no! The VM broke down.\nError: {}", error);
    }
}
