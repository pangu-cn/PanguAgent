use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn official_layers() -> BTreeMap<&'static str, u8> {
    BTreeMap::from([
        ("pangu-core", 0),
        ("pangu-journal", 0),
        ("pangu-workspace", 0),
        ("pangu-goal", 1),
        ("pangu-world", 1),
        ("pangu-memory", 1),
        ("pangu-boundary", 2),
        ("pangu-budget", 2),
        ("pangu-metacog", 2),
        ("pangu-plugin", 3),
        ("pangu-plugin-abi", 3),
        ("pangu-plugin-host", 3),
        ("pangu-tools", 3),
        ("pangu-skill", 3),
        ("pangu-agent", 3),
        ("pangu-collab", 3),
        ("pangu-audit", 4),
        ("pangu-interface", 4),
        ("pangu", 5),
        ("pangu-desktop", 5),
        ("pangu-tool-example", 5),
    ])
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk_rs(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn dependency_layers_are_irreversible_and_acyclic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let layers = official_layers();
    let root_manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let workspace: toml::Value = toml::from_str(&root_manifest).unwrap();
    let members: Vec<&str> = workspace["workspace"]["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for name in layers.keys() {
        assert!(
            members.contains(&format!("crates/{name}").as_str()),
            "missing member {name}"
        );
        let map = std::fs::read_to_string(root.join(format!("map/{name}.md"))).unwrap();
        for section in ["## 关键文件", "## 不变量", "## 常见错误", "## 不要改什么"]
        {
            assert!(map.contains(section), "{name} map missing {section}");
        }
    }
    assert!(workspace["workspace"]["exclude"]
        .to_string()
        .contains("pangu-web"));
    assert!(!root.join("map/pangu-web.md").exists());
    assert!(!root.join("map/pangu-tauri.md").exists());

    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in layers.keys() {
        let path = root.join(format!("crates/{name}/Cargo.toml"));
        let doc: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut edges = Vec::new();
        if let Some(deps) = doc.get("dependencies").and_then(|d| d.as_table()) {
            for key in deps.keys() {
                if let Some(target_layer) = layers.get(key.as_str()) {
                    assert!(
                        target_layer <= &layers[name],
                        "layer violation: {name} (L{}) depends on {key} (L{target_layer})",
                        layers[name]
                    );
                    edges.push(key.clone());
                }
            }
        }
        graph.insert((*name).to_string(), edges);
    }

    fn visit(
        node: &str,
        graph: &BTreeMap<String, Vec<String>>,
        visiting: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
    ) {
        if done.contains(node) {
            return;
        }
        assert!(
            visiting.insert(node.to_string()),
            "dependency cycle at {node}"
        );
        for next in &graph[node] {
            visit(next, graph, visiting, done);
        }
        visiting.remove(node);
        done.insert(node.to_string());
    }
    let mut visiting = BTreeSet::new();
    let mut done = BTreeSet::new();
    for name in graph.keys() {
        visit(name, &graph, &mut visiting, &mut done);
    }
}

#[test]
fn verified_action_issuance_and_audit_boundaries_hold() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let layers = official_layers();
    for name in layers.keys() {
        let mut files = Vec::new();
        walk_rs(&root.join(format!("crates/{name}")), &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            if text.contains("VerifiedAction::issue(") {
                assert!(
                    file.ends_with("crates/pangu-agent/src/gate.rs")
                        || file.ends_with("crates\\pangu-agent\\src\\gate.rs"),
                    "forbidden VerifiedAction::issue in {}",
                    file.display()
                );
            }
            if *name == "pangu-audit" {
                for forbidden in [
                    "VerifiedAction::issue",
                    ".execute(",
                    "OpenOptions",
                    "std::fs::write",
                ] {
                    assert!(
                        !text.contains(forbidden),
                        "audit must stay read-only ({forbidden}) in {}",
                        file.display()
                    );
                }
            }
        }
        let lib = std::fs::read_to_string(root.join(format!("crates/{name}/src/lib.rs"))).unwrap();
        for marker in ["承诺", "不承诺", "不变量"] {
            assert!(
                lib.contains(marker),
                "{name} lib.rs missing contract marker {marker}"
            );
        }
    }
}
