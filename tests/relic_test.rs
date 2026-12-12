mod common;

use std::fs;

use common::SourceProject;
use eira::project::config::Project;

const ARCHIVE: &str = r#"[archive]
name = "demo"
incarnation = "1"
entry = "main.eira"
"#;

#[test]
fn resolves_relic_relative_to_declaring_manifest() {
    let fixture = SourceProject::new("");
    let sdk = fixture.root.join("provins");
    fs::create_dir(&sdk).unwrap();
    fs::create_dir(fixture.root.join("provider")).unwrap();
    fixture.write(
        "provider/essence.toml",
        &format!("{ARCHIVE}\n[relics]\nprovins = {{ path = \"../provins\" }}"),
    );

    let manifest = fixture.root.join("provider/essence.toml");
    let project = Project::load_from_toml(manifest.to_str().unwrap()).unwrap();
    let resolved = project.relic_path("provins").expect("declared relic");
    assert_eq!(
        resolved.canonicalize().unwrap(),
        sdk.canonicalize().unwrap()
    );
    assert_eq!(project.relic_path("unknown"), None);
}

#[test]
fn loads_manifest_without_relics() {
    let fixture = SourceProject::new("");
    fixture.write("essence.toml", ARCHIVE);

    let manifest = fixture.root.join("essence.toml");
    let project = Project::load_from_toml(manifest.to_str().unwrap()).unwrap();
    assert_eq!(project.entry_point.as_deref(), Some("main.eira"));
    assert!(project.relics.is_empty());
    assert_eq!(project.relic_path("provins"), None);
}

#[test]
fn library_relic_uses_its_own_source_root_without_an_entry() {
    let fixture = SourceProject::new(r#"tether provins.network; chant get("example");"#);
    fs::create_dir_all(fixture.root.join("provins/lib")).unwrap();
    fixture.write(
        "essence.toml",
        &format!("{ARCHIVE}\n[relics]\nprovins = {{ path = \"provins\" }}"),
    );
    fixture.write(
        "provins/essence.toml",
        "[archive]\nname = \"provins\"\nincarnation = \"1\"\nroot = \"lib\"",
    );
    fixture.write(
        "provins/lib/network.eira",
        "forge ethereal spell get(url: Text):: Text;",
    );

    let manifest = fixture.root.join("essence.toml");
    let mut compiler = fixture.compiler();
    compiler.project = Some(Project::load_from_toml(manifest.to_str().unwrap()).unwrap());
    let compiled = compiler.compile_to_bytecode().unwrap();
    assert_eq!(compiled.host_imports[0].name, "provins.network.get");
}

#[test]
fn invalid_relic_manifest_reports_its_path_instead_of_loading_a_loose_scroll() {
    let fixture = SourceProject::new("tether provins.network;");
    fs::create_dir(fixture.root.join("provins")).unwrap();
    fixture.write(
        "essence.toml",
        &format!("{ARCHIVE}\n[relics]\nprovins = {{ path = \"provins\" }}"),
    );
    fixture.write("provins/essence.toml", "[archive");
    fixture.write("provins/network.eira", "");

    let manifest = fixture.root.join("essence.toml");
    let mut compiler = fixture.compiler();
    compiler.project = Some(Project::load_from_toml(manifest.to_str().unwrap()).unwrap());
    let error = compiler.compile_to_bytecode().unwrap_err();
    assert!(error.msg.contains("provins.network"), "{}", error.msg);
    assert!(error.msg.contains("essence.toml"), "{}", error.msg);
}

#[test]
fn tethers_relic_scrolls_with_qualified_host_spell_names() {
    let fixture = SourceProject::new(
        r#"
        tether provins.network bind network;
        tether provins.html.parser;
        chant network.get("example");
        chant parse("example");
        "#,
    );
    fs::create_dir_all(fixture.root.join("sdk/html")).unwrap();
    fixture.write(
        "essence.toml",
        &format!("{ARCHIVE}\n[relics]\nprovins = {{ path = \"sdk\" }}"),
    );
    fixture.write(
        "sdk/network.eira",
        "forge ethereal spell get(url: Text):: Text;",
    );
    fixture.write(
        "sdk/html/parser.eira",
        "forge ethereal spell parse(html: Text):: Text;",
    );

    let manifest = fixture.root.join("essence.toml");
    let mut compiler = fixture.compiler();
    compiler.project = Some(Project::load_from_toml(manifest.to_str().unwrap()).unwrap());
    let compiled = compiler
        .compile_to_bytecode()
        .unwrap_or_else(|error| panic!("{}", error.msg));
    let host_names: Vec<_> = compiled
        .host_imports
        .iter()
        .map(|spell| spell.name.as_str())
        .collect();
    assert_eq!(
        host_names,
        ["provins.network.get", "provins.html.parser.parse"]
    );
}
