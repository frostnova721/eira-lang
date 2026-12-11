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
    assert!(project.relics.is_empty());
    assert_eq!(project.relic_path("provins"), None);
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
