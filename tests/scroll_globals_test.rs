mod common;

use std::process::Command;

use common::SourceProject;
use eira::{EiraVM, Value, runtime::vm::InterpretResult};

fn project(main: &str, files: &[(&str, &str)]) -> SourceProject {
    let project = SourceProject::new(main);
    for (name, source) in files {
        project.write(name, source);
    }
    project
}

fn run(project: &SourceProject) -> String {
    if let Err(error) = project.compiler().compile_to_bytecode() {
        panic!("program did not compile: {}", error.msg);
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

#[test]
fn spells_with_the_same_name_in_two_scrolls_stay_apart() {
    let project = project(
        r#"
        tether "a.eira" bind a;
        tether "b.eira" bind b;
        chant a.make();
        chant b.make();
        chant a.make();
        "#,
        &[
            ("a.eira", r#"forge spell make():: Text { release "from a"; }"#),
            ("b.eira", r#"forge spell make():: Text { release "from b"; }"#),
        ],
    );
    assert_eq!(run(&project), "from a\nfrom b\nfrom a\n");
}

#[test]
fn top_level_marks_with_the_same_name_keep_their_own_values() {
    let scroll = |start: u32| {
        format!(
            "mark count = {start};\nforge spell bump():: Num {{ count = count + 1; release count; }}"
        )
    };
    let a = scroll(10);
    let b = scroll(100);
    let project = project(
        r#"
        tether "a.eira" bind a;
        tether "b.eira" bind b;
        chant a.bump();
        chant b.bump();
        chant a.bump();
        "#,
        &[("a.eira", &a), ("b.eira", &b)],
    );
    assert_eq!(run(&project), "11\n101\n12\n");
}

#[test]
fn signs_with_the_same_name_draw_from_their_own_scroll() {
    let project = project(
        r#"
        tether "a.eira" bind a;
        tether "b.eira" bind b;
        chant a.make_a().label;
        chant b.make_b().n;
        "#,
        &[
            (
                "a.eira",
                r#"
                forge sign Box { label: Text }
                forge spell make_a():: Box { release ~Box with { label: "a" }; }
                "#,
            ),
            (
                "b.eira",
                r#"
                forge sign Box { n: Num }
                forge spell make_b():: Box { release ~Box with { n: 2 }; }
                "#,
            ),
        ],
    );
    assert_eq!(run(&project), "a\n2\n");
}

#[test]
fn tether_without_a_namespace_reads_the_scrolls_own_globals() {
    let project = project(
        r#"
        tether "a.eira";
        chant bump();
        chant bump();
        "#,
        &[(
            "a.eira",
            "mark count = 0;\nforge spell bump():: Num { count = count + 1; release count; }",
        )],
    );
    assert_eq!(run(&project), "1\n2\n");
}

#[test]
fn main_scroll_names_stay_bare_for_host_casts() {
    let project = project(
        r#"
        tether "a.eira" bind a;
        spell answer():: Num { release 42; }
        "#,
        &[("a.eira", "forge spell answer():: Num { release 7; }")],
    );
    let compiled = project.compiler().compile_to_bytecode().expect("compiles");
    let mut vm = EiraVM::init(compiled);
    assert!(matches!(vm.start(), InterpretResult::InterpretOk));
    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(42.0));
}
