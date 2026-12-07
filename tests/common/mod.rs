#![allow(dead_code)]
use serde_json::Value;

pub fn read_json(name: &str) -> Value {
    let path = format!("{}/../model-examples/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
        .unwrap()
}

pub fn read_text(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../model-examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}
