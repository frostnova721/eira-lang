mod common;

use std::process::Command;

use common::SourceProject;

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

fn compile_error(source: &str) -> String {
    let project = SourceProject::new(source);
    match project.compiler().compile_to_bytecode() {
        Ok(_) => panic!("expected a compile error for:\n{source}"),
        Err(error) => error.msg,
    }
}

#[test]
fn maybe_accepts_plain_values_everywhere() {
    let cases = [
        ("mark x: Maybe<Num> = 5; chant x!;", "5\n"),
        ("bind x: Maybe<Num> = 5; chant x!;", "5\n"),
        ("mark x: Maybe<Num> = 2 + 3; chant x!;", "5\n"),
        ("mark x: Maybe<Num> = -5; chant x!;", "-5\n"),
        ("bind n = 5; mark x: Maybe<Num> = n; chant x!;", "5\n"),
        ("mark n = 5; mark x: Maybe<Num> = n; chant x!;", "5\n"),
        ("mark x: Maybe<Num>; x = 5; chant x!;", "5\n"),
        (r#"mark x: Maybe<Text> = "a"; chant x!;"#, "a\n"),
        ("mark x: Maybe<Truth> = true; chant x!;", "true\n"),
        ("spell f():: Maybe<Num> { release 5; } chant f()!;", "5\n"),
        (
            r#"spell show(x: Maybe<Text>):: Text { release x!; } chant show("hi");"#,
            "hi\n",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(run(source), expected, "{source}");
    }
}

#[test]
fn maybe_starts_empty_without_initializer() {
    assert_eq!(run("mark x: Maybe<Num>; chant x manifests;"), "false\n");
}

#[test]
fn maybe_manifests_vanish_and_refill() {
    let output = run(r#"
        mark x: Maybe<Num> = 5;
        chant x manifests;
        vanish x;
        chant x manifests;
        x = 9;
        chant x!;
        "#);
    assert_eq!(output, "true\nfalse\n9\n");
}

#[test]
fn asserting_an_empty_maybe_stops_execution() {
    let output = run(r#"
        mark x: Maybe<Num>;
        chant x!;
        chant "unreachable";
        "#);
    assert!(output.contains("Safe Assertion failed"), "{output}");
    assert!(!output.contains("unreachable"), "{output}");
}

#[test]
fn maybe_is_not_accepted_where_a_plain_value_is_expected() {
    let sources = [
        "bind m: Maybe<Num> = 5; bind n: Num = m;",
        "spell f(x: Num):: Num { release x; } mark m: Maybe<Num> = 5; chant f(m);",
        "spell f(m: Maybe<Num>):: Num { release m; }",
        "mark m: Maybe<Num> = 5; chant m + 1;",
    ];
    for source in sources {
        compile_error(source);
    }
}

#[test]
fn maybe_rejects_the_wrong_inner_weave() {
    for source in [
        r#"mark x: Maybe<Num> = "a";"#,
        "mark x: Maybe<Num> = true;",
        r#"spell f(x: Maybe<Num>):: Num { release 1; } chant f("a");"#,
    ] {
        let msg = compile_error(source);
        assert!(msg.contains("does not match"), "{source}\n{msg}");
    }
}

#[test]
fn typed_unary_expressions_compile() {
    let output = run(r#"
        mark n: Num = -5;
        bind t: Truth = !false;
        mark a = 2;
        mark m: Num = -a;
        chant n;
        chant t;
        chant m;
        "#);
    assert_eq!(output, "-5\ntrue\n-2\n");
}

#[test]
fn typed_unary_rejects_the_wrong_weave() {
    let msg = compile_error("mark t: Truth = -5;");
    assert!(msg.contains("does not match"), "{msg}");
}
