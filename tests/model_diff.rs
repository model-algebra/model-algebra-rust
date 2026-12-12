mod common;
use common::read_json;
use model_algebra::common::{Model, ModelSet};
use model_algebra::*;
use serde_json::{Value, json};

fn town() -> Value {
    json!({ "metadata": { "name": "Town", "version": "1.0.0" },
        "fields": [{ "name": "id", "type": "INT32", "constraints": { "primaryKey": true } }, { "name": "name", "type": "STRING" }] })
}

fn user() -> Value {
    json!({
        "metadata": { "name": "User", "version": "1.0.0", "schema": "app", "description": "Users" },
        "fields": [
            { "name": "id", "type": "INT64", "constraints": { "primaryKey": true, "nullable": false } },
            { "name": "email", "type": "STRING", "parameters": { "length": 100 }, "constraints": { "nullable": false, "unique": true } },
            { "name": "age", "type": "INT16", "constraints": { "min": 0 } },
            { "name": "nick", "type": "STRING" }
        ],
        "constraints": [{ "name": "user_age", "type": "check", "rule": { "field": "age", "op": "<", "value": 150 } }],
        "indexes": [{ "name": "user_nick", "fields": ["nick"] }]
    })
}

fn m(v: &Value) -> Model {
    Model::from_json(v).unwrap()
}
fn set(models: &[Value]) -> ModelSet {
    ModelSet::new(models.iter().map(m)).unwrap()
}

#[test]
fn reads_the_legacy_foreign_key_alias() {
    let model = m(&json!({ "metadata": { "name": "Order" },
        "fields": [{ "name": "userId", "type": "INT64", "constraints": { "foreign_key": { "ref": "User", "field": "id" } } }] }));
    assert_eq!(
        Value::Object(to_model_data(&model).fields[0].constraints.clone()),
        json!({ "foreignKey": { "ref": "User", "field": "id" } })
    );
}

#[test]
fn equal_models_ignoring_key_order_and_version() {
    let mut other = user();
    other["metadata"]["version"] = json!("2.0.0");
    other["fields"][1] = json!({ "constraints": { "unique": true, "nullable": false }, "parameters": { "length": 100 }, "type": "STRING", "name": "email" });
    assert_eq!(diff_models(&m(&user()), &m(&other)).unwrap(), None);
}

#[test]
fn finds_added_removed_and_changed_fields() {
    let mut after = user();
    after["fields"] = json!([
        user()["fields"][0],
        { "name": "email", "type": "STRING", "parameters": { "length": 200 }, "constraints": { "nullable": false } },
        { "name": "age", "type": "INT16", "constraints": { "min": 0 }, "description": "In years" },
        { "name": "phone", "type": "STRING" }
    ]);
    let r = diff_models(&m(&user()), &m(&after)).unwrap().unwrap();
    assert_eq!(
        r.fields.added.iter().map(|f| &f.name).collect::<Vec<_>>(),
        ["phone"]
    );
    assert_eq!(
        r.fields.removed.iter().map(|f| &f.name).collect::<Vec<_>>(),
        ["nick"]
    );
    let changed: Vec<_> = r
        .fields
        .changed
        .iter()
        .map(|c| (c.from.name.clone(), c.changes.clone()))
        .collect();
    assert_eq!(
        changed,
        vec![
            (
                "email".to_string(),
                vec!["parameters".to_string(), "constraints.unique".to_string()]
            ),
            ("age".to_string(), vec!["description".to_string()]),
        ]
    );
    assert_eq!(
        r.fields.changed[0].from.parameter("length"),
        Some(&json!(100))
    );
    assert_eq!(
        r.fields.changed[0].to.parameter("length"),
        Some(&json!(200))
    );
}

#[test]
fn finds_changes_of_metadata_constraints_and_indexes() {
    let mut after = user();
    after["metadata"]["schema"] = json!("core");
    after["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("description");
    after["constraints"] = json!([{ "name": "user_age", "type": "check", "rule": { "field": "age", "op": "<=", "value": 150 } }]);
    after["indexes"] = json!([{ "name": "user_email", "fields": ["email"], "unique": true }]);
    let r = diff_models(&m(&user()), &m(&after)).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&r.metadata).unwrap(),
        json!({
        "schema": { "from": "app", "to": "core" }, "description": { "from": "Users", "to": null } })
    );
    assert_eq!(
        serde_json::to_value(&r.constraints.changed).unwrap(),
        json!([{ "from": user()["constraints"][0], "to": after["constraints"][0] }])
    );
    assert_eq!(r.indexes.added[0].name, "user_email");
    assert_eq!(r.indexes.removed[0].name, "user_nick");
}

#[test]
fn refuses_models_with_different_names() {
    let mut other = user();
    other["metadata"] = json!({ "name": "Person" });
    assert_eq!(
        diff_models(&m(&user()), &m(&other))
            .unwrap_err()
            .to_string(),
        "Cannot compare model User with model Person"
    );
}

#[test]
fn finds_added_removed_and_changed_models() {
    let mut core = read_json("user_core_model.json");
    core["metadata"]["name"] = json!("Core");
    let mut changed_user = user();
    changed_user["fields"].as_array_mut().unwrap().pop();
    let r = diff(&set(&[user(), core]), &set(&[changed_user, town()])).unwrap();
    assert_eq!(
        r.added.iter().map(|m| m.name()).collect::<Vec<_>>(),
        ["Town"]
    );
    assert_eq!(
        r.removed.iter().map(|m| m.name()).collect::<Vec<_>>(),
        ["Core"]
    );
    assert_eq!(
        r.changed
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>(),
        ["User"]
    );
    assert_eq!(r.changed[0].fields.removed[0].name, "nick");
}

#[test]
fn empty_for_equal_sets_and_keeps_whole_models() {
    assert!(diff(&set(&[user()]), &set(&[user()])).unwrap().is_empty());
    let r = diff(&set(&[user()]), &set(&[])).unwrap();
    assert_eq!(r.removed, vec![to_model_data(&m(&user()))]);
}

#[test]
fn is_plain_json() {
    let mut after = user();
    after["fields"][2]["constraints"] = json!({ "min": 1 });
    let r = diff(&set(&[user()]), &set(&[after])).unwrap();
    let back: ModelSetDiff = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
    assert_eq!(back, r);
}

#[test]
fn inverted_diff_goes_back() {
    let mut after = user();
    after["metadata"]["schema"] = json!("core");
    after["fields"][2]["constraints"] = json!({ "min": 1 });
    after["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "phone", "type": "STRING" }));
    let (before, later) = (set(&[user(), town()]), set(&[after.clone()]));
    assert_eq!(
        diff(&before, &later).unwrap().inverted(),
        diff(&later, &before).unwrap()
    );
    let r = diff(&set(&[user()]), &set(&[after])).unwrap();
    assert_eq!(r.inverted().inverted(), r);
}

fn person() -> Value {
    json!({
        "metadata": { "name": "Person", "version": "1.0.0" },
        "fields": [
            { "name": "lastName", "type": "TEXT", "sortable": true, "filterable": { "op": "=" } },
            { "name": "age", "type": "INT16", "filterable": { "ops": [">=", "<="] } }
        ],
        "sortings": { "byName": [{ "field": "lastName" }] },
        "filters": { "adults": { "field": "age", "op": ">=", "value": 18 }, "active": { "predicate": "isActive" } }
    })
}

#[test]
fn sorting_and_filtering_are_compared_by_meaning() {
    let mut same = person();
    same["fields"][0]["sortable"] = json!({});
    same["fields"][0]["filterable"] = json!(true);
    assert_eq!(diff_models(&m(&person()), &m(&same)).unwrap(), None);

    let mut after = person();
    after["fields"][0]["sortable"] = json!({ "plain": {}, "caseless": { "function": "lower" } });
    after["fields"][1]
        .as_object_mut()
        .unwrap()
        .remove("filterable");
    let r = diff_models(&m(&person()), &m(&after)).unwrap().unwrap();
    let changed: Vec<_> = r
        .fields
        .changed
        .iter()
        .map(|c| (c.to.name.clone(), c.changes.clone()))
        .collect();
    assert_eq!(
        changed,
        vec![
            ("lastName".into(), vec!["sortable".to_string()]),
            ("age".into(), vec!["filterable".to_string()])
        ]
    );
}

#[test]
fn sortings_and_filters_of_models_are_matched_by_name() {
    let mut after = person();
    after["sortings"] = json!({ "byName": [{ "field": "lastName", "direction": "desc" }], "byAge": [{ "field": "age" }] });
    after["filters"].as_object_mut().unwrap().remove("active");
    let r = diff_models(&m(&person()), &m(&after)).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&r.sortings).unwrap(),
        json!({
            "added": [{ "name": "byAge", "keys": [{ "field": "age" }] }],
            "removed": [],
            "changed": [{ "from": { "name": "byName", "keys": [{ "field": "lastName" }] }, "to": { "name": "byName", "keys": [{ "field": "lastName", "direction": "desc" }] } }]
        })
    );
    assert_eq!(
        serde_json::to_value(&r.filters.removed).unwrap(),
        json!([{ "name": "active", "filter": { "predicate": "isActive" } }])
    );
    assert_eq!(
        diff(&set(&[person()]), &set(&[after.clone()]))
            .unwrap()
            .inverted(),
        diff(&set(&[after]), &set(&[person()])).unwrap()
    );
}

#[test]
fn a_changed_title_is_a_difference() {
    let mut titled = user();
    titled["title"] = json!(["login"]);
    let difference = diff_models(&m(&user()), &m(&titled)).unwrap().unwrap();
    let title = difference.title.clone().unwrap();
    assert_eq!(
        (title.from, title.to),
        (None, Some(vec!["login".to_string()]))
    );
    assert!(diff_models(&m(&titled), &m(&titled)).unwrap().is_none());
    assert_eq!(
        to_model_data(&m(&titled)).title,
        Some(vec!["login".to_string()])
    );
}
