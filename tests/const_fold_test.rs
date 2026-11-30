mod common;

use std::process::Command;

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

/// Whether any instruction computes something the folder should have computed.
fn has_operation(code: &CompiledCode) -> bool {
    code.instructions.iter().any(|instruction| {
        matches!(
            instruction,
            Instruction::Add { .. }
                | Instruction::Subtract { .. }
                | Instruction::Multiply { .. }
                | Instruction::Divide { .. }
                | Instruction::Mod { .. }
                | Instruction::Concat { .. }
                | Instruction::Equal { .. }
                | Instruction::Greater { .. }
                | Instruction::Less { .. }
                | Instruction::Negate { .. }
                | Instruction::Not { .. }
        )
    })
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

#[test]
fn nested_arithmetic_becomes_one_constant() {
    let code = compile("chant 2 + 3 * 4;");
    assert!(!has_operation(&code), "{:?}", code.instructions);
    assert!(code.constants.contains(&Value::Number(14.0)), "{:?}", code.constants);
    assert!(!code.constants.contains(&Value::Number(3.0)), "{:?}", code.constants);
}

#[test]
fn grouping_and_unary_fold() {
    let code = compile("chant -(2 + 3) * 4;");
    assert!(!has_operation(&code), "{:?}", code.instructions);
    assert!(code.constants.contains(&Value::Number(-20.0)), "{:?}", code.constants);
}

#[test]
fn comparisons_and_truth_fold() {
    let code = compile("chant 1 <= 2; chant 3 != 4; chant !(1 > 2); chant true == false;");
    assert!(!has_operation(&code), "{:?}", code.instructions);
}

#[test]
fn text_concatenation_folds() {
    let code = compile(r#"chant "ei" + "ra";"#);
    assert!(!has_operation(&code), "{:?}", code.instructions);
    assert!(
        code.constants.contains(&Value::String("eira".to_string().into())),
        "{:?}",
        code.constants
    );
}

#[test]
fn variables_are_not_folded() {
    let code = compile("mark x = 2; chant x + 3;");
    assert!(
        code.instructions.iter().any(|i| matches!(i, Instruction::Add { .. })),
        "{:?}",
        code.instructions
    );
}

#[test]
fn partly_constant_expressions_fold_the_constant_part() {
    // (2 * 3) folds to 6; adding x still happens at run time.
    let code = compile("mark x = 1; chant x + (2 * 3);");
    assert!(
        !code.instructions.iter().any(|i| matches!(i, Instruction::Multiply { .. })),
        "{:?}",
        code.instructions
    );
    assert!(code.constants.contains(&Value::Number(6.0)), "{:?}", code.constants);
}

#[test]
fn folded_results_match_the_vm() {
    // Same expressions, once with literals (folded at compile time)
    // and once through marks (computed by the VM).
    let folded = run(r#"
        chant 1 / 0;
        chant 0 % 0;
        chant 7 % 3;
        chant 0.1 + 0.2;
        chant -(-3);
        chant !true;
        chant 2 == 2;
        chant 2 <= 1;
        chant "a" + "b";
        chant "x" != "y";
        "#);
    let computed = run(r#"
        mark zero = 0;
        mark one = 1;
        mark two = 2;
        mark three = 3;
        mark seven = 7;
        mark tenth = 0.1;
        mark fifth = 0.2;
        mark yes = true;
        mark a = "a";
        mark x = "x";
        chant one / zero;
        chant zero % zero;
        chant seven % three;
        chant tenth + fifth;
        chant -(-three);
        chant !yes;
        chant two == two;
        chant two <= one;
        chant a + "b";
        chant x != "y";
        "#);
    assert_eq!(folded, computed);
    assert!(folded.starts_with("inf\nNaN\n1\n"), "{folded}");
}
