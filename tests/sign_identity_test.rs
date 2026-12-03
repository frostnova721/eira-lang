mod common;

use std::process::Command;

use common::SourceProject;

/// A sign `Box` with a method, in `lib.eira`, plus a spell that makes one.
const LIB: &str = r#"
    forge sign Box { v: Num }
    attune Box {
        forge spell double():: Num { release ego.v * 2; }
        forge spell count(n: Num):: Num {
            fate n <= 0 { release 0; }
            release 1 + ego.count(n - 1);
        }
    }
    forge spell make():: Box { release ~Box with { v: 7 }; }
"#;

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

fn compile_error(project: &SourceProject) -> String {
    match project.compiler().compile_to_bytecode() {
        Ok(_) => panic!("expected a compile error"),
        Err(error) => error.msg,
    }
}

// ---------- values of signs from a namespaced tether ----------

#[test]
fn fields_of_a_namespaced_sign_can_be_read() {
    let project = project(
        r#"tether "lib.eira" bind lib; bind b = lib.make(); chant b.v;"#,
        &[("lib.eira", LIB)],
    );
    assert_eq!(run(&project), "7\n");
}

#[test]
fn fields_of_a_namespaced_sign_can_be_written() {
    let project = project(
        r#"tether "lib.eira" bind lib; mark b = lib.make(); b.v = 3; chant b.v;"#,
        &[("lib.eira", LIB)],
    );
    assert_eq!(run(&project), "3\n");
}

#[test]
fn methods_of_a_namespaced_sign_can_be_cast() {
    let project = project(
        r#"tether "lib.eira" bind lib; bind b = lib.make(); chant b.double();"#,
        &[("lib.eira", LIB)],
    );
    assert_eq!(run(&project), "14\n");
}

#[test]
fn methods_in_a_tethered_scroll_can_call_themselves() {
    let project = project(
        r#"tether "lib.eira" bind lib; bind b = lib.make(); chant b.count(3);"#,
        &[("lib.eira", LIB)],
    );
    assert_eq!(run(&project), "3\n");
}

#[test]
fn tether_without_a_namespace_still_works() {
    let project = project(
        r#"tether "lib.eira"; bind b = make(); chant b.v; chant b.double();"#,
        &[("lib.eira", LIB)],
    );
    assert_eq!(run(&project), "7\n14\n");
}

// ---------- the same names in two scrolls ----------

#[test]
fn two_scrolls_can_each_declare_a_sign_with_the_same_name() {
    let project = project(
        r#"
        tether "a.eira" bind a;
        tether "b.eira" bind b;
        bind x = a.make();
        bind y = b.make();
        chant x.body;
        chant y.status;
        "#,
        &[
            (
                "a.eira",
                r#"
                forge sign Response { body: Text }
                forge spell make():: Response { release ~Response with { body: "from a" }; }
                "#,
            ),
            (
                "b.eira",
                r#"
                forge sign Response { status: Num }
                forge spell make():: Response { release ~Response with { status: 404 }; }
                "#,
            ),
        ],
    );
    assert_eq!(run(&project), "from a\n404\n");
}

#[test]
fn methods_with_the_same_name_in_two_scrolls_stay_apart() {
    let project = project(
        r#"
        tether "a.eira" bind a;
        tether "b.eira" bind b;
        chant a.make().describe();
        chant b.make().describe();
        "#,
        &[
            (
                "a.eira",
                r#"
                forge sign Box { n: Num }
                attune Box { forge spell describe():: Text { release "box from a"; } }
                forge spell make():: Box { release ~Box with { n: 1 }; }
                "#,
            ),
            (
                "b.eira",
                r#"
                forge sign Box { n: Num }
                attune Box { forge spell describe():: Text { release "box from b"; } }
                forge spell make():: Box { release ~Box with { n: 2 }; }
                "#,
            ),
        ],
    );
    assert_eq!(run(&project), "box from a\nbox from b\n");
}

#[test]
fn signs_with_the_same_name_are_different_weaves() {
    let project = project(
        r#"
        tether "a.eira" bind a;
        tether "b.eira" bind b;
        chant a.read(b.make());
        "#,
        &[
            (
                "a.eira",
                r#"
                forge sign Response { body: Text }
                forge spell read(r: Response):: Text { release r.body; }
                "#,
            ),
            (
                "b.eira",
                r#"
                forge sign Response { body: Text }
                forge spell make():: Response { release ~Response with { body: "b" }; }
                "#,
            ),
        ],
    );
    let msg = compile_error(&project);
    // Both are called `Response`, so the message shows their full ids.
    assert!(
        msg.contains("expected weave 'Sign<a.Response>', got 'Sign<b.Response>'"),
        "{msg}"
    );
}

// ---------- names in messages, and names you write ----------

#[test]
fn messages_show_the_short_sign_name() {
    let project = project(
        r#"
        tether "lib.eira" bind lib;
        bind b = lib.make();
        bide b;
        "#,
        &[("lib.eira", LIB)],
    );
    let msg = compile_error(&project);
    assert!(msg.contains("but got 'Sign<Box>'"), "{msg}");
    assert!(!msg.contains("lib.Box"), "{msg}");
}

#[test]
fn writing_a_namespaced_sign_name_still_needs_it_in_scope() {
    let project = project(
        r#"tether "lib.eira" bind lib; bind c = ~Box with { v: 1 };"#,
        &[("lib.eira", LIB)],
    );
    compile_error(&project);
}
