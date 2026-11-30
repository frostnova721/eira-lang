mod common;

use std::{
    process::Command,
    time::{Duration, Instant},
};

use common::SourceProject;
use eira::{
    EiraVM, Value,
    compiler::compiler::{Compiler, CompilerOptions},
    runtime::vm::InterpretResult,
};

fn options() -> CompilerOptions {
    CompilerOptions {
        print_tokens: false,
        print_ast: None,
        print_woven_ast: None,
        print_instructions: false,
        print_bytecode: false,
        no_warnings: false,
    }
}

fn vm_for(source: &str) -> EiraVM {
    let mut compiler = Compiler::new("REPL".to_string(), options(), None);
    let compiled = compiler
        .compile_to_bytecode_from_string(source)
        .expect("fixture should compile");
    EiraVM::init(compiled)
}

/// Runs a program through the CLI and returns stdout and stderr together.
fn run(source: &str) -> String {
    let project = SourceProject::new(source);
    if let Err(error) = project.compiler().compile_to_bytecode() {
        panic!("test program did not compile: {}", error.msg);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_eira"))
        .current_dir(&project.root)
        .arg(project.root.join("main.eira"))
        .output()
        .expect("run Eira");
    format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    )
}

fn compile_error(source: &str) -> String {
    let project = SourceProject::new(source);
    match project.compiler().compile_to_bytecode() {
        Ok(_) => panic!("expected a compile error"),
        Err(error) => error.msg,
    }
}

#[test]
fn bide_reads_the_released_value() {
    let output = run(r#"
        long spell double(n: Num):: Num { release n * 2; }
        bind p: Promise<Num> = double(21);
        chant bide p;
        "#);
    assert_eq!(output, "42\n");
}

#[test]
fn long_spells_are_scheduled_not_run_inline() {
    let output = run(r#"
        long spell greet():: Empty { chant "inside"; }
        bind p = greet();
        chant "caller";
        bide p;
        chant "done";
        "#);
    assert_eq!(output, "caller\ninside\ndone\n");
}

#[test]
fn long_spells_slumber_concurrently() {
    let mut vm = vm_for(
        r#"
        long spell nap(ms: Num):: Num {
            bide slumber(ms);
            release ms;
        }
        bind a = nap(150);
        bind b = nap(150);
        bide a;
        bide b;
        "#,
    );
    let started = Instant::now();
    assert!(matches!(vm.start(), InterpretResult::InterpretOk));
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_millis(150), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(280), "{elapsed:?}");
}

#[test]
fn shorter_slumber_wakes_first() {
    let output = run(r#"
        long spell nap(name: Text, ms: Num):: Empty {
            bide slumber(ms);
            chant name;
        }
        bind slow = nap("slow", 120);
        bind fast = nap("fast", 10);
        bide slow;
        bide fast;
        "#);
    assert_eq!(output, "fast\nslow\n");
}

#[test]
fn long_spells_can_be_attuned() {
    let output = run(r#"
        sign Cat { name: Text }
        attune Cat {
            long spell nap():: Text {
                bide slumber(5);
                release ego.name + " napped";
            }
        }
        bind tom = ~Cat with { name: "Tom" };
        chant bide tom.nap();
        "#);
    assert_eq!(output, "Tom napped\n");
}

#[test]
fn host_cast_waits_for_long_spells() {
    let mut vm = vm_for(
        r#"
        long spell compute(x: Num):: Num {
            bide slumber(5);
            release x * 2;
        }
        "#,
    );
    assert!(matches!(vm.start(), InterpretResult::InterpretOk));
    assert_eq!(vm.cast("compute", vec![Value::Number(3.0)]).unwrap(), Value::Number(6.0));
}

#[test]
fn bide_in_ordinary_spell_is_a_compile_error() {
    let msg = compile_error("spell sync():: Num { bide slumber(1); release 1; }");
    assert!(msg.contains("'bide' can only be used inside a long spell"), "{msg}");
}

#[test]
fn bide_on_non_promise_is_a_compile_error() {
    let msg = compile_error("chant bide 5;");
    assert!(msg.contains("'bide' expects a Promise"), "{msg}");
}

#[test]
fn promise_never_fulfilled_is_a_runtime_error() {
    let output = run(r#"
        long spell first():: Num { release 1; }
        mark p = first();
        long spell loop_back():: Num { release bide p; }
        p = loop_back();
        chant bide p;
        chant "unreachable";
        "#);
    assert!(output.contains("will never be fulfilled"), "{output}");
    assert!(!output.contains("unreachable"), "{output}");
}

#[test]
fn error_inside_long_spell_reports_its_trace() {
    let output = run(r#"
        long spell boom(xs: Deck<Num>):: Num {
            bide slumber(1);
            release xs[9];
        }
        chant bide boom([1, 2]);
        "#);
    assert!(output.contains("Index out of bounds"), "{output}");
    assert!(output.contains("spell 'boom'"), "{output}");
}

#[test]
fn slumber_rejects_negative_durations() {
    let output = run("bide slumber(-1);");
    assert!(output.contains("non-negative number of milliseconds"), "{output}");
}
