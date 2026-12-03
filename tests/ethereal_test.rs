mod common;

use common::SourceProject;
use eira::{
    EiraVM,
    compiler::{compiler::CompiledCode, qualified_name::QualifiedName, weaves::Weave},
    runtime::{Instruction, host_value::HostImport, vm::InterpretResult},
};

fn compile(project: &SourceProject) -> CompiledCode {
    match project.compiler().compile_to_bytecode() {
        Ok(code) => code,
        Err(error) => panic!("program did not compile: {}", error.msg),
    }
}

fn compile_source(source: &str) -> CompiledCode {
    compile(&SourceProject::new(source))
}

fn compile_error(source: &str) -> String {
    match SourceProject::new(source).compiler().compile_to_bytecode() {
        Ok(_) => panic!("expected a compile error for:\n{source}"),
        Err(error) => error.msg,
    }
}

fn import_names(code: &CompiledCode) -> Vec<String> {
    code.host_imports.iter().map(|import| import.name.clone()).collect()
}

fn count(code: &CompiledCode, matches: fn(&Instruction) -> bool) -> usize {
    code.instructions.iter().filter(|i| matches(i)).count()
}

/// A project with an SDK scroll at `sdk/net.eira`.
fn project_with_sdk(main: &str) -> SourceProject {
    let project = SourceProject::new(main);
    std::fs::create_dir(project.root.join("sdk")).unwrap();
    project.write(
        "sdk/net.eira",
        r#"
        forge sign Response { status: Num, body: Text }
        forge ethereal spell get(url: Text):: Promise<Response>;
        forge ethereal spell sha(data: Text):: Text;
        "#,
    );
    project
}

// ---------- declaring and casting ----------

#[test]
fn casting_an_ethereal_spell_records_a_host_import() {
    let code = compile_source("ethereal spell double(n: Num):: Num; chant double(2);");
    assert_eq!(
        code.host_imports,
        vec![HostImport {
            name: "double".to_string(),
            reagents: vec![Weave::Num],
            release: Weave::Num,
        }]
    );
    assert_eq!(count(&code, |i| matches!(i, Instruction::HostCast { .. })), 1);
    assert_eq!(count(&code, |i| matches!(i, Instruction::Cast { .. })), 0);
}

#[test]
fn cast_keyword_form_also_works() {
    let code = compile_source("ethereal spell add(a: Num, b: Num):: Num; chant cast add with 1, 2;");
    assert_eq!(import_names(&code), vec!["add"]);
}

#[test]
fn only_cast_spells_are_imported_once_each_in_first_cast_order() {
    let code = compile_source(
        r#"
        ethereal spell a():: Num;
        ethereal spell b():: Num;
        ethereal spell unused():: Num;
        chant b();
        chant a();
        chant b();
        "#,
    );
    assert_eq!(import_names(&code), vec!["b", "a"]);
    assert_eq!(count(&code, |i| matches!(i, Instruction::HostCast { .. })), 3);
}

#[test]
fn casts_from_inside_spells_are_imported() {
    let code = compile_source(
        r#"
        ethereal spell sha(data: Text):: Text;
        spell hash_twice(data: Text):: Text { release sha(sha(data)); }
        chant hash_twice("x");
        "#,
    );
    assert_eq!(import_names(&code), vec!["sha"]);
}

#[test]
fn full_name_comes_from_the_tether_path() {
    let code = compile(&project_with_sdk(r#"tether "sdk/net.eira"; chant sha("abc");"#));
    assert_eq!(import_names(&code), vec!["sdk.net.sha"]);
}

#[test]
fn namespaced_tether_keeps_the_same_full_name() {
    let code = compile(&project_with_sdk(r#"tether "sdk/net.eira" bind net; chant net.sha("abc");"#));
    assert_eq!(import_names(&code), vec!["sdk.net.sha"]);
}

#[test]
fn promise_release_makes_the_cast_async() {
    // A cast inside a spell body is in the bytecode, so it is imported
    // whether or not that spell ever runs.
    let code = compile(&project_with_sdk(
        r#"
        tether "sdk/net.eira";
        long spell fetch(url: Text):: Text {
            bind res = bide get(url);
            release res.body;
        }
        "#,
    ));
    assert_eq!(import_names(&code), vec!["sdk.net.get"]);
    assert_eq!(
        code.host_imports[0].release,
        Weave::Promise(Box::new(Weave::Sign(QualifiedName::new("sdk.net", "Response"))))
    );
}

#[test]
fn async_cast_gives_a_promise_not_its_value() {
    let msg = compile_error(r#"ethereal spell get(url: Text):: Promise<Text>; bind t: Text = get("x");"#);
    assert!(msg.contains("does not match"), "{msg}");
}

#[test]
fn ethereal_spell_with_a_release_weave_needs_no_body() {
    compile_source("ethereal spell answer():: Num;");
}

#[test]
fn boundary_weaves_are_accepted() {
    compile_source(
        r#"
        sign Item { name: Text }
        ethereal spell pick(xs: Deck<Maybe<Text>>, scores: Vault<Text, Num>, item: Item):: Promise<Deck<Num>>;
        "#,
    );
}

// ---------- calls are type-checked ----------

#[test]
fn reagent_weaves_are_checked() {
    let msg = compile_error(r#"ethereal spell double(n: Num):: Num; chant double("two");"#);
    assert!(msg.contains("expected weave 'Num', got 'Text'"), "{msg}");

    let msg = compile_error(r#"ethereal spell double(n: Num):: Num; bind t = "two"; chant double(t);"#);
    assert!(msg.contains("does not match the expected weave 'Num'"), "{msg}");
}

#[test]
fn reagent_count_is_checked() {
    let msg = compile_error("ethereal spell double(n: Num):: Num; chant double(1, 2);");
    assert!(msg.contains("expected 1 reagent"), "{msg}");
}

// ---------- what is not allowed ----------

#[test]
fn ethereal_spell_with_a_body_is_a_parse_error() {
    compile_error("ethereal spell f():: Num { release 1; }");
}

#[test]
fn ethereal_must_be_followed_by_spell() {
    compile_error("ethereal long spell f():: Num;");
    compile_error("long ethereal spell f():: Num;");
}

#[test]
fn ethereal_spells_cannot_be_attuned() {
    compile_error("sign A { n: Num } attune A { ethereal spell f():: Num; }");
}

#[test]
fn ethereal_spells_live_at_the_top_level() {
    let msg = compile_error("spell outer() { ethereal spell inner():: Num; }");
    assert!(msg.contains("only be declared at the top level"), "{msg}");

    let msg = compile_error("{ ethereal spell inner():: Num; }");
    assert!(msg.contains("only be declared at the top level"), "{msg}");
}

#[test]
fn spells_and_promises_cannot_be_reagents() {
    let msg = compile_error("ethereal spell f(g: Spell<Num>):: Num;");
    assert!(msg.contains("cannot be passed to an ethereal spell"), "{msg}");

    let msg = compile_error("ethereal spell f(p: Promise<Num>):: Num;");
    assert!(msg.contains("cannot be passed to an ethereal spell"), "{msg}");
}

#[test]
fn only_the_outer_release_may_be_a_promise() {
    let msg = compile_error("ethereal spell f():: Spell<Num>;");
    assert!(msg.contains("cannot be released by an ethereal spell"), "{msg}");

    let msg = compile_error("ethereal spell f():: Promise<Promise<Num>>;");
    assert!(msg.contains("cannot be released by an ethereal spell"), "{msg}");
}

#[test]
fn ethereal_spell_cannot_be_used_as_a_value() {
    let msg = compile_error("ethereal spell f():: Num; bind g = f;");
    assert!(msg.contains("can only be cast, not used as a value"), "{msg}");
}

// ---------- running ----------

#[test]
fn casting_without_a_provider_is_a_runtime_error() {
    let mut vm = EiraVM::init(compile_source("ethereal spell double(n: Num):: Num; chant double(2);"));
    match vm.start() {
        InterpretResult::RuntimeError(error) => {
            assert!(
                error.message.contains("The ethereal spell 'double' is not provided by this host."),
                "{error}"
            );
        }
        _ => panic!("expected a runtime error"),
    }
}

#[test]
fn declaring_without_casting_runs_fine() {
    let mut vm = EiraVM::init(compile_source("ethereal spell double(n: Num):: Num; chant 1;"));
    assert!(matches!(vm.start(), InterpretResult::InterpretOk));
}
