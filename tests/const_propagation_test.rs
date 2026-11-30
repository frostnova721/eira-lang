mod common;

use std::{process::Command, rc::Rc};

use common::SourceProject;
use eira::{
    EiraVM, Value,
    compiler::compiler::{CompiledCode, Compiler, CompilerOptions},
    runtime::{Instruction, vm::InterpretResult},
    values::spell::ClosureObject,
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

fn run(source: &str) -> String {
    let project = SourceProject::new(source);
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

fn has(code: &CompiledCode, matches: fn(&Instruction) -> bool) -> bool {
    code.instructions.iter().any(matches)
}

fn text(s: &str) -> Value {
    Value::String(Rc::new(s.to_string()))
}

/// Finds a compiled spell by name, searching nested spells too.
fn find_spell(constants: &[Value], name: &str) -> Option<Rc<ClosureObject>> {
    for constant in constants {
        if let Value::Closure(closure) = constant {
            if closure.spell.name.as_deref() == Some(name) {
                return Some(closure.clone());
            }
            if let Some(found) = find_spell(&closure.spell.constants, name) {
                return Some(found);
            }
        }
    }
    None
}

#[test]
fn bind_reads_fold() {
    let code = compile("bind x = 2; chant x + 3;");
    assert!(!has(&code, |i| matches!(i, Instruction::Add { .. })), "{:?}", code.instructions);
    assert!(code.constants.contains(&Value::Number(5.0)), "{:?}", code.constants);
}

#[test]
fn binds_chain_through_each_other() {
    let code = compile("bind a = 2; bind b = a * 3; chant b + 1;");
    assert!(!has(&code, |i| matches!(i, Instruction::Multiply { .. })), "{:?}", code.instructions);
    assert!(!has(&code, |i| matches!(i, Instruction::Add { .. })), "{:?}", code.instructions);
    assert!(code.constants.contains(&Value::Number(7.0)), "{:?}", code.constants);
}

#[test]
fn text_and_truth_binds_fold() {
    let code = compile(r#"bind name = "Eira"; bind debug = false; chant "hi @(name)!"; chant !debug;"#);
    assert!(!has(&code, |i| matches!(i, Instruction::Concat { .. })), "{:?}", code.instructions);
    assert!(!has(&code, |i| matches!(i, Instruction::Not { .. })), "{:?}", code.instructions);
    assert!(code.constants.contains(&text("hi Eira!")), "{:?}", code.constants);
}

#[test]
fn mark_is_not_propagated() {
    let code = compile("mark x = 2; chant x + 3;");
    assert!(has(&code, |i| matches!(i, Instruction::Add { .. })), "{:?}", code.instructions);
}

#[test]
fn bind_of_a_non_literal_is_not_propagated() {
    let code = compile(r#"bind n = parseNum("4"); chant n + 1;"#);
    assert!(has(&code, |i| matches!(i, Instruction::Add { .. })), "{:?}", code.instructions);
    assert_eq!(run(r#"bind n = parseNum("4"); chant n + 1;"#), "5\n");
}

#[test]
fn bind_of_a_deck_is_not_propagated() {
    let source = "bind d = [1, 2]; d.push(3); chant d[2] + 1;";
    let code = compile(source);
    assert!(has(&code, |i| matches!(i, Instruction::Add { .. })), "{:?}", code.instructions);
    assert_eq!(run(source), "4\n");
}

#[test]
fn maybe_bind_is_not_propagated() {
    // The literal is a Num but the bind is a Maybe<Num>, so reads must stay real reads.
    let source = "bind x: Maybe<Num> = 5; chant x manifests; chant x!;";
    let code = compile(source);
    assert!(has(&code, |i| matches!(i, Instruction::GetGlobal { .. })), "{:?}", code.instructions);
    assert_eq!(run(source), "true\n5\n");
}

#[test]
fn spell_reagents_are_not_propagated() {
    let source = "spell inc(a: Num):: Num { release a + 1; } chant inc(4); chant inc(9);";
    assert_eq!(run(source), "5\n10\n");
}

#[test]
fn inner_mark_shadows_outer_bind() {
    let source = r#"
        bind x = 1;
        {
            mark x = 10;
            x = x + 1;
            chant x;
        }
        chant x;
        "#;
    assert_eq!(run(source), "11\n1\n");
}

#[test]
fn inner_bind_shadows_outer_mark() {
    let source = r#"
        mark x = 1;
        {
            bind x = 5;
            chant x + 1;
        }
        chant x + 1;
        "#;
    let code = compile(source);
    assert!(code.constants.contains(&Value::Number(6.0)), "{:?}", code.constants);
    assert_eq!(run(source), "6\n2\n");
}

#[test]
fn spell_does_not_capture_a_constant_bind() {
    let code = compile(
        r#"
        spell outer():: Num {
            bind k = 5;
            spell inner():: Num { release k + 1; }
            release inner();
        }
        "#,
    );
    let inner = find_spell(&code.constants, "inner").expect("inner spell");
    assert!(inner.upvalues.is_empty(), "captured {:?}", inner.upvalues);
}

#[test]
fn spell_still_captures_a_mark() {
    let code = compile(
        r#"
        spell outer():: Num {
            mark k = 5;
            spell inner():: Num { release k + 1; }
            release inner();
        }
        "#,
    );
    let inner = find_spell(&code.constants, "inner").expect("inner spell");
    assert_eq!(inner.upvalues.len(), 1, "{:?}", inner.upvalues);
}

#[test]
fn propagated_binds_print_the_same_as_marks() {
    let with_binds = run(r#"
        bind a = 7;
        bind b = 2;
        bind word = "spell";
        bind on = true;
        chant a / b;
        chant a % b;
        chant -a;
        chant a >= b;
        chant word + "s";
        chant !on;
        chant a / 0;
        "#);
    let with_marks = run(r#"
        mark a = 7;
        mark b = 2;
        mark word = "spell";
        mark on = true;
        chant a / b;
        chant a % b;
        chant -a;
        chant a >= b;
        chant word + "s";
        chant !on;
        chant a / 0;
        "#);
    assert_eq!(with_binds, with_marks);
    assert_eq!(with_binds, "3.5\n1\n-7\ntrue\nspells\nfalse\ninf\n");
}

#[test]
fn propagated_global_is_still_declared_for_host_casts() {
    let mut compiler = Compiler::new(
        "REPL".to_string(),
        CompilerOptions {
            print_tokens: false,
            print_ast: None,
            print_woven_ast: None,
            print_instructions: false,
            print_bytecode: false,
            no_warnings: false,
        },
        None,
    );
    let compiled = compiler
        .compile_to_bytecode_from_string("bind limit = 3; spell get():: Num { release limit * 2; }")
        .expect("fixture should compile");
    let mut vm = EiraVM::init(compiled);
    assert!(matches!(vm.start(), InterpretResult::InterpretOk));
    assert_eq!(vm.cast("get", vec![]).unwrap(), Value::Number(6.0));
}
