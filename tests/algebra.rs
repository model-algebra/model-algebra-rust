mod common;
use common::read_json;
use model_algebra::common::Model;
use model_algebra::*;
use serde_json::{Value, json};

// The examples the Java library is tested with: the same inputs give the same results
#[test]
fn combine_json_gives_the_results_of_the_java_library() {
    for (op, file) in [
        (Operation::Union, "result_union.json"),
        (Operation::Intersection, "result_intersection.json"),
        (Operation::Subtraction, "result_subtraction.json"),
        (Operation::Xor, "result_xor.json"),
    ] {
        let actual = combine_json(
            &read_json("processor/source1.json"),
            &read_json("processor/source2.json"),
            op,
        )
        .unwrap();
        assert_eq!(actual, read_json(&format!("processor/{file}")), "{op:?}");
    }
}

#[test]
fn combines_nested_objects_and_named_arrays_and_keeps_first_leaf() {
    let r = combine_json(
        &json!({ "a": { "x": 1, "list": [{ "name": "p", "v": 1 }] }, "b": [1, 2], "c": "first" }),
        &json!({ "a": { "y": 2, "list": [{ "name": "p", "w": 2 }, { "name": "q" }] }, "b": [3], "c": { "not": "combined" }, "d": true }),
        Operation::Union,
    ).unwrap();
    assert_eq!(
        r,
        json!({ "a": { "x": 1, "list": [{ "name": "p", "v": 1, "w": 2 }, { "name": "q" }], "y": 2 }, "b": [1, 2], "c": "first", "d": true })
    );
}

#[test]
fn needs_objects_or_arrays() {
    assert_eq!(
        combine_json(&json!(1), &json!({}), Operation::Union)
            .unwrap_err()
            .to_string(),
        "Unsupported target value: 1"
    );
}

fn event() -> Value {
    json!({
        "metadata": { "name": "Event", "version": "1.0.0" },
        "fields": [
            { "name": "id", "type": "INT64", "constraints": { "primaryKey": true } },
            { "name": "title", "type": "STRING", "description": "Shown in the calendar", "constraints": { "nullable": false } },
            { "name": "seats", "type": "INT32" }
        ],
        "constraints": [{ "name": "title_unique", "type": "unique", "fields": ["title"] }]
    })
}

// What a UI bridge needs to show the model in a form, kept apart from the model
fn event_form() -> Value {
    json!({
        "metadata": { "name": "Event" },
        "fields": [
            { "name": "title", "form": { "label": "Name", "cols": 12 } },
            { "name": "seats", "form": { "control": "VSlider", "props": { "min": 1, "max": 500 } } }
        ],
        "form": { "order": ["title", "seats"], "submitText": "Publish" }
    })
}

#[test]
fn union_adds_the_keys_of_another_model() {
    let combined = union(&event(), &event_form()).unwrap();
    let mut expected = event();
    expected["fields"][1]["form"] = json!({ "label": "Name", "cols": 12 });
    expected["fields"][2]["form"] =
        json!({ "control": "VSlider", "props": { "min": 1, "max": 500 } });
    expected["form"] = event_form()["form"].clone();
    assert_eq!(combined, expected);
}

#[test]
fn a_model_gives_a_model_with_the_keys_of_the_other() {
    let combined = Model::from_json(&event())
        .unwrap()
        .union(&event_form())
        .unwrap();
    assert_eq!(
        combined.fields[1].extra["form"],
        json!({ "label": "Name", "cols": 12 })
    );
    assert_eq!(
        combined.fields[1].constraints.keys().collect::<Vec<_>>(),
        vec!["nullable"]
    );
    assert_eq!(combined.extra["form"]["submitText"], json!("Publish"));
    assert_eq!(combined.to_json(), union(&event(), &event_form()).unwrap());
}

#[test]
fn the_first_model_wins() {
    let r = union(&event(), &json!({ "metadata": { "name": "Other", "version": "2" }, "fields": [{ "name": "seats", "type": "INT16" }] })).unwrap();
    assert_eq!(r["fields"][2], json!({ "name": "seats", "type": "INT32" }));
}

#[test]
fn subtraction_gives_what_the_second_does_not_have() {
    let mut expected = event();
    expected["fields"].as_array_mut().unwrap().pop();
    assert_eq!(
        subtraction(&event(), &json!({ "fields": [{ "name": "seats" }] })).unwrap(),
        expected
    );
    let both = union(&event(), &event_form()).unwrap();
    assert_eq!(
        subtraction(&both, &json!({ "form": { "submitText": "" } })).unwrap()["form"],
        json!({ "order": ["title", "seats"] })
    );
    assert_eq!(
        subtraction(
            &both,
            &json!({ "metadata": {}, "fields": [], "form": event_form()["form"] })
        )
        .unwrap()["form"],
        json!({})
    );
}

#[test]
fn intersection_and_xor_work_on_fields_and_keys() {
    assert_eq!(
        intersection(&event(), &event_form()).unwrap()["fields"],
        json!([{ "name": "title" }, { "name": "seats" }])
    );
    let mut expected = event();
    expected["fields"] = json!([event()["fields"][0]]);
    expected["form"] = event_form()["form"].clone();
    assert_eq!(xor(&event(), &event_form()).unwrap(), expected);
}

fn names(model: &Value) -> Vec<String> {
    model["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_string())
        .collect()
}
fn field<'a>(model: &'a Value, name: &str) -> &'a Value {
    model["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap()
}

#[test]
fn examples_union() {
    let (core, extended, db, person) = (
        read_json("user_core_model.json"),
        read_json("user_extended_model.json"),
        read_json("user_db_model.json"),
        read_json("person_search_model.json"),
    );
    assert_eq!(
        union(&core, &extended).unwrap(),
        read_json("user_core_add_extended.json")
    );
    let user = union(&core, &db).unwrap();
    assert_eq!(names(&user), ["id", "userName", "firstName", "secondName"]);
    let mut id = field(&core, "id").clone();
    id["primaryKey"] = json!(true);
    assert_eq!(field(&user, "id"), &id);
    assert_eq!(
        field(&user, "userName")["constraints"],
        json!({ "nullable": false, "unique": true })
    );
    assert_eq!(union(&db, &core).unwrap()["metadata"], db["metadata"]);
    assert_eq!(
        union(&person, &core).unwrap()["sortings"],
        person["sortings"]
    );
    // With Model: the same
    let m = Model::from_json(&core)
        .unwrap()
        .add(&Model::from_json(&extended).unwrap())
        .unwrap();
    assert_eq!(m.to_json(), read_json("user_core_add_extended.json"));
}

#[test]
fn examples_subtraction() {
    let (core, extended, db) = (
        read_json("user_core_model.json"),
        read_json("user_extended_model.json"),
        read_json("user_db_model.json"),
    );
    assert_eq!(
        subtraction(&union(&core, &extended).unwrap(), &extended).unwrap(),
        core
    );
    assert_eq!(
        names(&subtraction(&core, &db).unwrap()),
        ["firstName", "secondName"]
    );
    assert_eq!(
        subtraction(&core, &core).unwrap(),
        json!({ "metadata": core["metadata"], "fields": [] })
    );
}

#[test]
fn examples_intersection() {
    let (core, extended, db, person) = (
        read_json("user_core_model.json"),
        read_json("user_extended_model.json"),
        read_json("user_db_model.json"),
        read_json("person_search_model.json"),
    );
    assert_eq!(
        intersection(&union(&core, &extended).unwrap(), &core).unwrap(),
        core
    );
    assert_eq!(
        intersection(&core, &db).unwrap()["fields"],
        json!([{ "name": "id" }, { "name": "userName", "constraints": {} }])
    );
    assert_eq!(
        names(&intersection(&person, &core).unwrap()),
        ["id", "firstName"]
    );
    assert!(
        intersection(&person, &core)
            .unwrap()
            .get("sortings")
            .is_none()
    );
}

#[test]
fn examples_xor() {
    let (core, extended, db) = (
        read_json("user_core_model.json"),
        read_json("user_extended_model.json"),
        read_json("user_db_model.json"),
    );
    assert_eq!(
        names(&xor(&core, &union(&core, &extended).unwrap()).unwrap()),
        names(&extended)
    );
    assert_eq!(
        names(&xor(&core, &db).unwrap()),
        ["firstName", "secondName"]
    );
    assert_eq!(xor(&core, &core).unwrap()["fields"], json!([]));
}
