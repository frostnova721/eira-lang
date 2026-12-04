mod common;

use std::{thread, time::Duration};

use common::SourceProject;
use eira::{
    EiraVM, Value,
    runtime::{host_value::HostValue, vm::InterpretResult},
};

fn vm_for(source: &str) -> EiraVM {
    match SourceProject::new(source).compiler().compile_to_bytecode() {
        Ok(code) => EiraVM::init(code),
        Err(error) => panic!("program did not compile: {}", error.msg),
    }
}

fn run(vm: &mut EiraVM) {
    match vm.start() {
        InterpretResult::InterpretOk => {}
        InterpretResult::RuntimeError(error) => panic!("program failed: {error}"),
        _ => panic!("program did not finish"),
    }
}

fn runtime_error(vm: &mut EiraVM) -> String {
    match vm.start() {
        InterpretResult::RuntimeError(error) => error.message,
        _ => panic!("expected a runtime error"),
    }
}

fn text(value: &str) -> Value {
    Value::String(value.to_string().into())
}

fn double(args: Vec<HostValue>) -> Result<HostValue, String> {
    match &args[0] {
        HostValue::Num(n) => Ok(HostValue::Num(n * 2.0)),
        other => Err(format!("expected a number, got {:?}", other)),
    }
}

// ---------- sync ----------

#[test]
fn a_sync_host_spell_answers_a_cast() {
    let mut vm = vm_for(
        r#"
        ethereal spell double(n: Num):: Num;
        spell answer():: Num { release double(21); }
        "#,
    );
    vm.register_sync("double", double);
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(42.0));
}

#[test]
fn reagents_reach_the_host_in_order() {
    let mut vm = vm_for(
        r#"
        ethereal spell join(a: Text, b: Text, n: Num):: Text;
        spell answer():: Text { release join("left", "right", 3); }
        "#,
    );
    vm.register_sync("join", |args| match args.as_slice() {
        [HostValue::Text(a), HostValue::Text(b), HostValue::Num(n)] => {
            Ok(HostValue::Text(format!("{a}-{b}-{n}")))
        }
        _ => Err(format!("unexpected reagents: {:?}", args)),
    });
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("left-right-3"));
}

#[test]
fn a_host_spell_can_be_cast_from_a_deep_frame() {
    // Registers live relative to the frame, so a nested cast must read its own reagents.
    let mut vm = vm_for(
        r#"
        ethereal spell double(n: Num):: Num;
        spell inner(x: Num):: Num { release double(x); }
        spell outer(a: Num, b: Num):: Num { release inner(a + b); }
        spell answer():: Num { release outer(1, 2); }
        "#,
    );
    vm.register_sync("double", double);
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(6.0));
}

#[test]
fn a_host_error_becomes_a_runtime_error() {
    let mut vm = vm_for("ethereal spell fail():: Num; chant fail();");
    vm.register_sync("fail", |_| Err("boom".to_string()));

    assert!(runtime_error(&mut vm).contains("boom"));
}

#[test]
fn a_wrong_result_weave_is_a_runtime_error() {
    let mut vm = vm_for("ethereal spell count():: Num; chant count();");
    vm.register_sync("count", |_| Ok(HostValue::Text("seven".to_string())));

    let message = runtime_error(&mut vm);
    assert!(message.contains("expected Num, got Text"), "{message}");
}

// ---------- async ----------

#[test]
fn an_async_host_spell_can_be_bided() {
    let mut vm = vm_for(
        r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        mark page: Text = bide fetch("eira.dev");
        spell answer():: Text { release page; }
        "#,
    );
    vm.register_async("fetch", |args| match &args[0] {
        HostValue::Text(url) => Ok(HostValue::Text(format!("<html>{url}</html>"))),
        _ => Err("expected a url".to_string()),
    });
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("<html>eira.dev</html>"));
}

#[test]
fn async_host_spells_run_at_the_same_time() {
    let mut vm = vm_for(
        r#"
        ethereal spell nap(ms: Num):: Promise<Num>;
        bind a = nap(200);
        bind b = nap(200);
        mark total: Num = bide a + bide b;
        spell answer():: Num { release total; }
        "#,
    );
    vm.register_async("nap", |args| match &args[0] {
        HostValue::Num(ms) => {
            thread::sleep(Duration::from_millis(*ms as u64));
            Ok(HostValue::Num(*ms))
        }
        _ => Err("expected a number".to_string()),
    });

    let started = std::time::Instant::now();
    run(&mut vm);
    let took = started.elapsed();

    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(400.0));
    assert!(took < Duration::from_millis(380), "the naps ran one after another: {took:?}");
}

#[test]
fn an_async_host_error_breaks_the_promise() {
    let mut vm = vm_for(
        r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        chant bide fetch("nowhere");
        "#,
    );
    vm.register_async("fetch", |_| Err("connection refused".to_string()));

    let message = runtime_error(&mut vm);
    assert!(message.contains("connection refused"), "{message}");
}

// ---------- checked before running ----------

#[test]
fn a_missing_host_spell_stops_the_program_before_it_runs() {
    let mut vm = vm_for(
        r#"
        ethereal spell double(n: Num):: Num;
        chant double(2);
        "#,
    );

    let message = runtime_error(&mut vm);
    assert!(message.contains("'double' is not registered"), "{message}");
}

#[test]
fn every_missing_host_spell_is_reported_at_once() {
    let mut vm = vm_for(
        r#"
        ethereal spell one():: Num;
        ethereal spell two():: Num;
        chant one();
        chant two();
        "#,
    );

    let message = runtime_error(&mut vm);
    assert!(message.contains("'one'"), "{message}");
    assert!(message.contains("'two'"), "{message}");
}

#[test]
fn a_promise_spell_registered_as_sync_is_rejected() {
    let mut vm = vm_for(
        r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        chant bide fetch("x");
        "#,
    );
    vm.register_sync("fetch", |_| Ok(HostValue::Text("too early".to_string())));

    let message = runtime_error(&mut vm);
    assert!(message.contains("'fetch'"), "{message}");
}

#[test]
fn a_plain_spell_registered_as_async_is_rejected() {
    let mut vm = vm_for("ethereal spell double(n: Num):: Num; chant double(2);");
    vm.register_async("double", double);

    let message = runtime_error(&mut vm);
    assert!(message.contains("'double'"), "{message}");
}

#[test]
fn spells_that_are_declared_but_never_cast_need_no_host() {
    let mut vm = vm_for("ethereal spell unused():: Num; chant 1;");
    run(&mut vm);
}
