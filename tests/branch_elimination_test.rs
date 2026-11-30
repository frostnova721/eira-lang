mod common;

use std::{process::Command, rc::Rc};

use common::SourceProject;
use eira::{
    Value,
    compiler::compiler::{CompiledCode, Compiler, CompilerOptions},
    runtime::Instruction,
};

fn compile(source: &str) -> CompiledCode {
    let options = CompilerOptions {
        print_tokens: false,
        print_ast: None,
        print_woven_ast: None,
        print_instructions: false,
        print_bytecode: false,
        no_warnings: false,
    };
    let mut compiler = Compiler::new("REPL".to_string(), options, None);
    compiler
        .compile_to_bytecode_from_string(source)
        .expect("fixture should compile")
}

fn compile_error(source: &str) -> String {
    let project = SourceProject::new(source);
    match project.compiler().compile_to_bytecode() {
        Ok(_) => panic!("expected a compile error for:\n{source}"),
        Err(error) => error.msg,
    }
}

fn run(source: &str) -> String {
    let project = SourceProject::new(source);
    if let Err(error) = project.compiler().compile_to_bytecode() {
        panic!("program did not compile:\n{source}\n{}", error.msg);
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

fn count(code: &CompiledCode, matches: fn(&Instruction) -> bool) -> usize {
    code.instructions.iter().filter(|i| matches(i)).count()
}

fn jumps(code: &CompiledCode) -> usize {
    count(code, |i| {
        matches!(
            i,
            Instruction::Jump { .. } | Instruction::JumpIfFalse { .. } | Instruction::Loop { .. }
        )
    })
}

fn has_text(code: &CompiledCode, s: &str) -> bool {
    code.constants.contains(&Value::String(Rc::new(s.to_string())))
}

// ---------- fate ----------

#[test]
fn fate_true_keeps_only_the_then_branch() {
    let source = r#"fate true { chant "yes"; } divert { chant "no"; }"#;
    let code = compile(source);
    assert_eq!(jumps(&code), 0, "{:?}", code.instructions);
    assert!(has_text(&code, "yes"));
    assert!(!has_text(&code, "no"));
    assert_eq!(run(source), "yes\n");
}

#[test]
fn fate_false_keeps_only_the_divert_branch() {
    let source = r#"fate false { chant "yes"; } divert { chant "no"; }"#;
    let code = compile(source);
    assert_eq!(jumps(&code), 0, "{:?}", code.instructions);
    assert!(!has_text(&code, "yes"));
    assert_eq!(run(source), "no\n");
}

#[test]
fn fate_false_without_divert_disappears() {
    let source = r#"fate false { chant "never"; } chant "after";"#;
    let code = compile(source);
    assert_eq!(jumps(&code), 0, "{:?}", code.instructions);
    assert!(!has_text(&code, "never"));
    assert_eq!(run(source), "after\n");
}

#[test]
fn bind_flags_act_as_compile_time_switches() {
    let source = r#"
        bind DEBUG = false;
        bind VERSION = 2;
        fate DEBUG { chant "debug"; }
        fate VERSION >= 2 { chant "new"; } divert { chant "old"; }
        "#;
    let code = compile(source);
    assert_eq!(jumps(&code), 0, "{:?}", code.instructions);
    assert!(!has_text(&code, "debug"));
    assert!(!has_text(&code, "old"));
    assert_eq!(run(source), "new\n");
}

#[test]
fn chained_divert_fates_collapse() {
    let source = r#"
        bind MODE = 2;
        fate MODE == 1 { chant "one"; }
        divert fate MODE == 2 { chant "two"; }
        divert { chant "other"; }
        "#;
    let code = compile(source);
    assert_eq!(jumps(&code), 0, "{:?}", code.instructions);
    assert_eq!(run(source), "two\n");
}

#[test]
fn mark_conditions_are_not_eliminated() {
    let code = compile(r#"mark on = false; fate on { chant "x"; }"#);
    assert_eq!(count(&code, |i| matches!(i, Instruction::JumpIfFalse { .. })), 1);
}

#[test]
fn kept_branch_keeps_its_own_scope() {
    assert_eq!(run(r#"fate true { bind x = 5; chant x; } chant "ok";"#), "5\nok\n");
    let msg = compile_error("fate true { mark y = 1; } chant y;");
    assert!(msg.contains("undefined"), "{msg}");
}

#[test]
fn dead_branches_are_still_checked_for_errors() {
    let msg = compile_error(r#"fate false { chant 1 + "a"; }"#);
    assert!(msg.contains("Cannot perform '+'"), "{msg}");
    let msg = compile_error(r#"fate true { chant 1; } divert { chant missing; }"#);
    assert!(msg.contains("undefined"), "{msg}");
}

// ---------- while ----------

#[test]
fn while_false_disappears() {
    let source = r#"while false { chant "never"; } chant "after";"#;
    let code = compile(source);
    assert_eq!(jumps(&code), 0, "{:?}", code.instructions);
    assert!(!has_text(&code, "never"));
    assert_eq!(run(source), "after\n");
}

#[test]
fn while_false_body_is_still_checked_for_errors() {
    let msg = compile_error("while false { chant missing; }");
    assert!(msg.contains("undefined"), "{msg}");
}

#[test]
fn while_true_has_no_condition_check() {
    let source = r#"
        mark i = 0;
        while true {
            i = i + 1;
            fate i == 3 { sever; }
        }
        chant i;
        "#;
    let code = compile(source);
    // The only conditional jump is the one from `fate i == 3`.
    assert_eq!(count(&code, |i| matches!(i, Instruction::JumpIfFalse { .. })), 1);
    assert_eq!(count(&code, |i| matches!(i, Instruction::Loop { .. })), 1);
    assert_eq!(run(source), "3\n");
}

#[test]
fn while_true_supports_flow_and_sever() {
    let source = r#"
        mark i = 0;
        mark total = 0;
        while true {
            i = i + 1;
            fate i > 5 { sever; }
            fate i % 2 == 0 { flow; }
            total = total + i;
        }
        chant total;
        "#;
    assert_eq!(run(source), "9\n");
}

// ---------- exits() on the simplified tree ----------

#[test]
fn fate_true_release_counts_as_always_releasing() {
    assert_eq!(run("spell f():: Num { fate true { release 1; } } chant f();"), "1\n");
}

#[test]
fn fate_false_release_does_not_count() {
    let msg = compile_error("spell f():: Num { fate false { release 1; } }");
    assert!(msg.contains("can reach its end without releasing"), "{msg}");
}

#[test]
fn while_true_without_sever_never_falls_through() {
    assert_eq!(run("spell f():: Num { while true { release 7; } } chant f();"), "7\n");
}

#[test]
fn while_true_with_sever_can_fall_through() {
    let msg = compile_error("spell f():: Num { while true { sever; } }");
    assert!(msg.contains("can reach its end without releasing"), "{msg}");
}

#[test]
fn inner_loop_sever_does_not_end_the_outer_loop() {
    let source = r#"
        spell f():: Num {
            while true {
                while true { sever; }
                release 2;
            }
        }
        chant f();
        "#;
    assert_eq!(run(source), "2\n");
}

#[test]
fn ordinary_while_can_still_fall_through() {
    let msg = compile_error("spell f(n: Num):: Num { while n > 0 { release 1; } }");
    assert!(msg.contains("can reach its end without releasing"), "{msg}");
}
