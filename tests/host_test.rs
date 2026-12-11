mod common;

use std::{cell::RefCell, rc::Rc, thread, time::Duration};

use common::SourceProject;
use eira::{
    EiraVM, Value,
    compiler::compiler::CompiledCode,
    runtime::{host_value::HostValue, vm::InterpretResult},
};

fn compile(project: &SourceProject) -> CompiledCode {
    match project.compiler().compile_to_bytecode() {
        Ok(code) => code,
        Err(error) => panic!("program did not compile: {}", error.msg),
    }
}

fn vm_for(source: &str) -> EiraVM {
    EiraVM::init(compile(&SourceProject::new(source)))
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

fn entry(key: &str, value: HostValue) -> (HostValue, HostValue) {
    (HostValue::Text(key.to_string()), value)
}

fn response(status: f64, body: &str) -> HostValue {
    HostValue::Map(vec![
        entry("status", HostValue::Num(status)),
        entry("body", HostValue::Text(body.to_string())),
    ])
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

// ---------- signs ----------

const RESPONSE: &str = "forge sign Response { status: Num, body: Text }";

#[test]
fn a_host_can_release_a_sign() {
    let mut vm = vm_for(&format!(
        r#"
        {RESPONSE}
        ethereal spell get(url: Text):: Response;
        spell answer():: Text {{
            bind r = get("eira.dev");
            release r.body;
        }}
        "#
    ));
    // The host may send the fields in any order.
    vm.register_sync("get", |_| {
        Ok(HostValue::Map(vec![
            entry("body", HostValue::Text("hello".to_string())),
            entry("status", HostValue::Num(200.0)),
        ]))
    });
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("hello"));
}

#[test]
fn provider_tethers_a_host_supplied_network_module() {
    use eira::compiler::compiler::{Compiler, CompilerOptions};

    let mut compiler = Compiler::new("provider.eira".into(), CompilerOptions::default(), None);
    compiler.modules.insert(
        "provins.network".into(),
        "forge ethereal spell get(url: Text):: Promise<Text>;".into(),
    );
    let provider = r#"
        tether provins.network;
        mark title: Text = bide get("example");
        spell answer():: Text { release title; }
    "#;
    let code = compiler.compile_to_bytecode_from_string(provider)
        .unwrap_or_else(|error| panic!("provider did not compile: {}", error.msg));
    assert_eq!(code.host_imports.len(), 1);
    assert_eq!(code.host_imports[0].name, "provins.network.get");

    let mut vm = EiraVM::init(code);
    let tickets = record_tickets(&mut vm, "provins.network.get");
    expect_waiting(vm.start());
    let recorded = tickets.borrow();
    let [(ticket, args)] = recorded.as_slice() else {
        panic!("expected exactly one request, got {recorded:?}");
    };
    assert_eq!(args, &[HostValue::Text("example".into())]);
    vm.complete(*ticket, Ok(HostValue::Text("hello".into())));
    drop(recorded);
    expect_done(vm.resume());
    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("hello"));
}

#[test]
fn a_sign_from_a_tethered_scroll_is_found_by_its_full_name() {
    let project = SourceProject::new(
        r#"
        tether "sdk/net.eira" bind net;
        mark status: Num = 0;
        bind r = bide net.get("eira.dev");
        status = r.status;
        spell answer():: Num { release status; }
        "#,
    );
    std::fs::create_dir(project.root.join("sdk")).unwrap();
    project.write(
        "sdk/net.eira",
        &format!("{RESPONSE} forge ethereal spell get(url: Text):: Promise<Response>;"),
    );
    let code = compile(&project);
    assert!(code.host_signs.contains_key("sdk.net.Response"));

    let mut vm = EiraVM::init(code);
    vm.register_async("sdk.net.get", |_| Ok(response(404.0, "missing")));
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(404.0));
}

#[test]
fn signs_inside_signs_get_layouts_too() {
    let mut vm = vm_for(
        r#"
        forge sign Person { name: Text }
        forge sign Page { title: Text, author: Person }
        ethereal spell page():: Page;
        spell answer():: Text { release page().author.name; }
        "#,
    );
    vm.register_sync("page", |_| {
        Ok(HostValue::Map(vec![
            entry("title", HostValue::Text("Eira".to_string())),
            entry("author", HostValue::Map(vec![entry("name", HostValue::Text("Frost".to_string()))])),
        ]))
    });
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("Frost"));
}

#[test]
fn a_deck_of_signs_can_be_released() {
    let mut vm = vm_for(&format!(
        r#"
        {RESPONSE}
        ethereal spell all():: Deck<Response>;
        spell answer():: Num {{
            bind responses = all();
            release responses[1].status;
        }}
        "#
    ));
    vm.register_sync("all", |_| Ok(HostValue::List(vec![response(200.0, "a"), response(500.0, "b")])));
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(500.0));
}

#[test]
fn a_sign_that_contains_itself_gets_one_layout() {
    let project = SourceProject::new(
        r#"
        forge sign Node { value: Num, next: Maybe<Node> }
        ethereal spell list():: Node;
        spell answer():: Num {
            bind second = list().next!;
            release second.value;
        }
        "#,
    );
    let code = compile(&project);
    assert_eq!(code.host_signs.len(), 1);

    let mut vm = EiraVM::init(code);
    vm.register_sync("list", |_| {
        let last = HostValue::Map(vec![entry("value", HostValue::Num(2.0)), entry("next", HostValue::Empty)]);
        Ok(HostValue::Map(vec![entry("value", HostValue::Num(1.0)), entry("next", last)]))
    });
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), Value::Number(2.0));
}

#[test]
fn only_signs_that_cross_to_the_host_are_shipped() {
    let code = compile(&SourceProject::new(&format!(
        r#"
        {RESPONSE}
        forge sign Unrelated {{ n: Num }}
        ethereal spell get(url: Text):: Response;
        chant get("x").status;
        "#
    )));
    let names: Vec<&String> = code.host_signs.keys().collect();
    assert_eq!(names, vec!["Response"]);
}

#[test]
fn a_missing_sign_field_is_a_runtime_error() {
    let mut vm = vm_for(&format!(
        r#"
        {RESPONSE}
        ethereal spell get(url: Text):: Response;
        chant get("x").status;
        "#
    ));
    vm.register_sync("get", |_| Ok(HostValue::Map(vec![entry("status", HostValue::Num(200.0))])));

    let message = runtime_error(&mut vm);
    assert!(message.contains("'body'"), "{message}");
}

#[test]
fn a_sign_can_be_passed_to_the_host() {
    let mut vm = vm_for(&format!(
        r#"
        {RESPONSE}
        ethereal spell describe(r: Response):: Text;
        spell answer():: Text {{
            release describe(~Response with {{ status: 201, body: "made" }});
        }}
        "#
    ));
    vm.register_sync("describe", |args| match &args[0] {
        HostValue::Map(entries) => Ok(HostValue::Text(format!("{} fields", entries.len()))),
        other => Err(format!("expected a map, got {:?}", other)),
    });
    run(&mut vm);

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("2 fields"));
}

// ---------- deferred: the host completes tickets itself ----------

type Tickets = Rc<RefCell<Vec<(u64, Vec<HostValue>)>>>;

/// Registers `name` as deferred, recording each ticket and its reagents.
fn record_tickets(vm: &mut EiraVM, name: &str) -> Tickets {
    let tickets: Tickets = Rc::new(RefCell::new(vec![]));
    let recorded = tickets.clone();
    vm.register_deferred(name, move |ticket, args| recorded.borrow_mut().push((ticket, args)));
    tickets
}

fn expect_waiting(result: InterpretResult) {
    match result {
        InterpretResult::Waiting => {}
        InterpretResult::RuntimeError(error) => panic!("program failed: {error}"),
        _ => panic!("expected the program to wait for the host"),
    }
}

fn expect_done(result: InterpretResult) {
    match result {
        InterpretResult::InterpretOk => {}
        InterpretResult::RuntimeError(error) => panic!("program failed: {error}"),
        _ => panic!("expected the program to finish"),
    }
}

const FETCH_PAGE: &str = r#"
    ethereal spell fetch(url: Text):: Promise<Text>;
    mark page: Text = bide fetch("eira.dev");
    spell answer():: Text { release page; }
"#;

#[test]
fn a_deferred_spell_waits_for_the_host_to_complete_it() {
    let mut vm = vm_for(FETCH_PAGE);
    let tickets = record_tickets(&mut vm, "fetch");

    expect_waiting(vm.start());
    let (ticket, args) = tickets.borrow()[0].clone();
    assert_eq!(args, vec![HostValue::Text("eira.dev".to_string())]);

    vm.complete(ticket, Ok(HostValue::Text("<html>".to_string())));
    expect_done(vm.resume());

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("<html>"));
}

#[test]
fn resuming_before_completing_keeps_waiting() {
    let mut vm = vm_for(FETCH_PAGE);
    let tickets = record_tickets(&mut vm, "fetch");

    expect_waiting(vm.start());
    expect_waiting(vm.resume());

    let ticket = tickets.borrow()[0].0;
    vm.complete(ticket, Ok(HostValue::Text("late".to_string())));
    expect_done(vm.resume());
}

#[test]
fn tickets_can_be_completed_in_any_order() {
    let mut vm = vm_for(
        r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        bind a = fetch("a");
        bind b = fetch("b");
        mark both: Text = bide a + bide b;
        spell answer():: Text { release both; }
        "#,
    );
    let tickets = record_tickets(&mut vm, "fetch");

    expect_waiting(vm.start());
    let first = tickets.borrow()[0].0;
    let second = tickets.borrow()[1].0;

    vm.complete(second, Ok(HostValue::Text("B".to_string())));
    expect_waiting(vm.resume());
    vm.complete(first, Ok(HostValue::Text("A".to_string())));
    expect_done(vm.resume());

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("AB"));
}

#[test]
fn completing_with_an_error_breaks_the_promise() {
    let mut vm = vm_for(FETCH_PAGE);
    let tickets = record_tickets(&mut vm, "fetch");

    expect_waiting(vm.start());
    let ticket = tickets.borrow()[0].0;
    vm.complete(ticket, Err("connection refused".to_string()));

    match vm.resume() {
        InterpretResult::RuntimeError(error) => {
            assert!(error.message.contains("connection refused"), "{error}")
        }
        _ => panic!("expected a runtime error"),
    }
}

#[test]
fn unknown_and_repeated_tickets_are_ignored() {
    let mut vm = vm_for(FETCH_PAGE);
    let tickets = record_tickets(&mut vm, "fetch");

    expect_waiting(vm.start());
    let ticket = tickets.borrow()[0].0;

    vm.complete(9999, Ok(HostValue::Text("nobody asked".to_string())));
    vm.complete(ticket, Ok(HostValue::Text("real".to_string())));
    vm.complete(ticket, Ok(HostValue::Text("again".to_string())));
    expect_done(vm.resume());

    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("real"));
}

#[test]
fn thread_work_finishes_before_the_vm_waits_for_the_host() {
    let mut vm = vm_for(
        r#"
        ethereal spell nap(ms: Num):: Promise<Num>;
        ethereal spell fetch(url: Text):: Promise<Text>;
        bind napping = nap(20);
        bind fetching = fetch("eira.dev");
        mark slept: Num = bide napping;
        mark page: Text = bide fetching;
        spell answer():: Text { release page; }
        spell slept_for():: Num { release slept; }
        "#,
    );
    vm.register_async("nap", |args| match &args[0] {
        HostValue::Num(ms) => {
            thread::sleep(Duration::from_millis(*ms as u64));
            Ok(HostValue::Num(*ms))
        }
        _ => Err("expected a number".to_string()),
    });
    let tickets = record_tickets(&mut vm, "fetch");

    // The nap is on a worker thread, so start() waits for it, then hands over for the fetch.
    expect_waiting(vm.start());
    let ticket = tickets.borrow()[0].0;
    vm.complete(ticket, Ok(HostValue::Text("page".to_string())));
    expect_done(vm.resume());

    assert_eq!(vm.cast("slept_for", vec![]).unwrap(), Value::Number(20.0));
    assert_eq!(vm.cast("answer", vec![]).unwrap(), text("page"));
}

#[test]
fn work_nobody_bides_on_still_finishes() {
    let mut vm = vm_for(
        r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        fetch("fire and forget");
        "#,
    );
    let tickets = record_tickets(&mut vm, "fetch");

    expect_waiting(vm.start());
    let ticket = tickets.borrow()[0].0;
    vm.complete(ticket, Ok(HostValue::Text("done".to_string())));
    expect_done(vm.resume());
}

#[test]
fn a_plain_spell_registered_as_deferred_is_rejected() {
    let mut vm = vm_for("ethereal spell double(n: Num):: Num; chant double(2);");
    record_tickets(&mut vm, "double");

    let message = runtime_error(&mut vm);
    assert!(message.contains("'double'"), "{message}");
}

#[test]
fn begin_cast_fulfills_its_promise_on_resume() {
    use eira::values::promise::PromiseState;

    let mut vm = vm_for("spell double(n: Num):: Num { release n * 2; }");
    run(&mut vm);

    let promise = vm.begin_cast("double", vec![Value::Number(21.0)]).unwrap();
    assert!(matches!(&*promise.borrow(), PromiseState::Pending { .. }));

    expect_done(vm.resume());

    match &*promise.borrow() {
        PromiseState::Fulfilled(value) => assert_eq!(value, &Value::Number(42.0)),
        state => panic!("expected a fulfilled cast, got {state:?}"),
    }
}

#[test]
fn begin_cast_drives_a_long_spell_through_slumber() {
    use eira::values::promise::PromiseState;

    let mut vm = vm_for("long spell nap(n: Num):: Num { bide slumber(1); release n; }");
    run(&mut vm);
    let promise = vm.begin_cast("nap", vec![Value::Number(42.0)]).unwrap();

    expect_done(vm.resume());
    match &*promise.borrow() {
        PromiseState::Fulfilled(value) => assert_eq!(value, &Value::Number(42.0)),
        state => panic!("expected nap to finish, got {state:?}"),
    }
}

#[test]
fn begin_cast_waits_for_a_deferred_host_spell() {
    use eira::values::promise::PromiseState;

    let mut vm = vm_for(r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        long spell page(url: Text):: Text { release bide fetch(url); }
    "#);
    let tickets = record_tickets(&mut vm, "fetch");
    run(&mut vm);
    let promise = vm.begin_cast("page", vec![text("eira.dev")]).unwrap();

    expect_waiting(vm.resume());
    assert!(matches!(&*promise.borrow(), PromiseState::Pending { .. }));
    let (ticket, args) = tickets.borrow()[0].clone();
    assert_eq!(args, vec![HostValue::Text("eira.dev".into())]);

    vm.complete(ticket, Ok(HostValue::Text("hello".into())));
    expect_done(vm.resume());
    match &*promise.borrow() {
        PromiseState::Fulfilled(value) => assert_eq!(value, &text("hello")),
        state => panic!("expected page to finish, got {state:?}"),
    }
}

#[test]
fn a_failed_cast_leaves_another_cast_running() {
    use eira::values::promise::PromiseState;

    let mut vm = vm_for(r#"
        ethereal spell fetch(url: Text):: Promise<Text>;
        long spell page(url: Text):: Text { release bide fetch(url); }
    "#);
    let tickets = record_tickets(&mut vm, "fetch");
    run(&mut vm);

    let a = vm.begin_cast("page", vec![text("a")]).unwrap();
    expect_waiting(vm.resume());
    let ticket_a = tickets.borrow()[0].0;

    let b = vm.begin_cast("page", vec![text("b")]).unwrap();
    expect_waiting(vm.resume());
    let ticket_b = tickets.borrow()[1].0;

    vm.complete(ticket_b, Err("connection refused".into()));
    expect_waiting(vm.resume());

    assert!(matches!(
        &*b.borrow(),
        PromiseState::Broken(message) if message.contains("connection refused")
    ));
    assert!(matches!(&*a.borrow(), PromiseState::Pending { .. }));

    vm.complete(ticket_a, Ok(HostValue::Text("page A".into())));
    expect_done(vm.resume());

    assert!(matches!(
        &*a.borrow(),
        PromiseState::Fulfilled(value) if value == &text("page A")
    ));
}
