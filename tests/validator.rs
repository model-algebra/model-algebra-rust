mod common;
use common::read_text;
use model_algebra::Validator;
use serde_json::json;

#[test]
fn validates_example_models() {
    let v = Validator::new();
    for name in [
        "user_core_model.json",
        "all_types_model.json",
        "person_search_model.json",
        "shop_database/order.json",
    ] {
        assert_eq!(v.validate_json(&read_text(name)).unwrap(), vec![], "{name}");
    }
}

#[test]
fn reports_errors_with_paths() {
    let v = Validator::new();
    let errors = v.validate_json(&read_text("invalid_model.json")).unwrap();
    assert!(!errors.is_empty());
    assert!(!errors[0].message.is_empty());
    assert!(!errors[0].schema_path.is_empty());
}

#[test]
fn validates_objects() {
    let v = Validator::from_file(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../model-schema/model-schema.json"
    ))
    .unwrap();
    assert!(v.validate(&json!({ "metadata": { "name": "Test", "version": "1.0.0" }, "fields": [{ "name": "id", "type": "INT32" }] })).is_empty());
    assert!(
        !v.validate(&json!({ "metadata": { "name": "Test", "version": "1.0.0" } }))
            .is_empty()
    );
    let errors = v.validate(&json!({ "metadata": { "name": "Test", "version": "1.0.0" }, "fields": [{ "name": "id", "type": "UNKNOWN_TYPE" }] }));
    assert_eq!(errors[0].instance_path, "/fields/0/type");
}
