//! The algebra of models: models combine like sets, level by level of their JSON form, as the Java library does.
//!
//! - Objects are sets of their keys; arrays of objects with a name (like fields, constraints, indexes) are sets of
//!   those names. Other values are leaves.
//! - The operation chooses the keys or names of the result: union both, intersection the common ones, subtraction
//!   those of the first only, xor those of only one.
//! - A key or name both sides have is combined again, one level down, when both values are objects or both are
//!   named arrays; otherwise the value of the first side is kept.
//!
//! Keys the model format doesn't define take part like any other, so models can carry what a bridge needs (form
//! options of a UI, for example) in a model of their own, combined with the main model when needed.

use std::collections::HashSet;

use indexmap::IndexMap;
use model_algebra_common::Model;
use serde_json::{Map, Value};

use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Union,
    Intersection,
    Subtraction,
    Xor,
}

fn is_named_array(value: &Value) -> bool {
    matches!(value, Value::Array(items) if items.first().is_some_and(|first| first.get("name").is_some() && first.is_object()))
}

fn combine_names(target: &[String], source: &[String], operation: Operation) -> Vec<String> {
    let in_source: HashSet<&String> = source.iter().collect();
    let in_target: HashSet<&String> = target.iter().collect();
    match operation {
        Operation::Union => target
            .iter()
            .chain(source.iter().filter(|n| !in_target.contains(n)))
            .cloned()
            .collect(),
        Operation::Intersection => target
            .iter()
            .filter(|n| in_source.contains(n))
            .cloned()
            .collect(),
        Operation::Subtraction => target
            .iter()
            .filter(|n| !in_source.contains(n))
            .cloned()
            .collect(),
        Operation::Xor => target
            .iter()
            .filter(|n| !in_source.contains(n))
            .chain(source.iter().filter(|n| !in_target.contains(n)))
            .cloned()
            .collect(),
    }
}

fn name_of(value: &Value) -> Option<String> {
    match value.get("name")? {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// Entries of a container by key, or by item name for named arrays; items without a name don't take part.
fn entries(container: &Value) -> IndexMap<String, &Value> {
    let mut map = IndexMap::new();
    match container {
        Value::Object(object) => {
            for (k, v) in object {
                map.insert(k.clone(), v);
            }
        }
        Value::Array(items) => {
            for item in items {
                if item.is_object()
                    && let Some(name) = name_of(item)
                {
                    map.entry(name).or_insert(item);
                }
            }
        }
        _ => {}
    }
    map
}

/// Combines two JSON values level by level; both must be objects or arrays.
pub fn combine_json(target: &Value, source: &Value, operation: Operation) -> Result<Value, Error> {
    if !target.is_object() && !target.is_array() {
        return Err(Error::Unsupported(format!(
            "Unsupported target value: {target}"
        )));
    }
    if !source.is_object() && !source.is_array() {
        return Err(Error::Unsupported(format!(
            "Unsupported source value: {source}"
        )));
    }
    let target_entries = entries(target);
    let source_entries = entries(source);
    let target_names: Vec<String> = target_entries.keys().cloned().collect();
    let source_names: Vec<String> = source_entries.keys().cloned().collect();
    let names = combine_names(&target_names, &source_names, operation);
    let mut values = Vec::with_capacity(names.len());
    for name in names {
        let value = match (target_entries.get(&name), source_entries.get(&name)) {
            (None, Some(s)) => (*s).clone(),
            (Some(t), None) => (*t).clone(),
            (Some(t), Some(s)) => {
                let nested =
                    (t.is_object() && s.is_object()) || (is_named_array(t) && is_named_array(s));
                if nested {
                    combine_json(t, s, operation)?
                } else {
                    (*t).clone()
                }
            }
            (None, None) => unreachable!(),
        };
        values.push((name, value));
    }
    Ok(if target.is_array() {
        Value::Array(values.into_iter().map(|(_, v)| v).collect())
    } else {
        Value::Object(values.into_iter().collect())
    })
}

fn is_container(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

/// Combines two models in JSON form. Below the top level as [`combine_json`] does; at the top level, parts of the
/// model both have (fields, constraints, the keys of a bridge…) are combined one level down whatever the operation,
/// so that subtraction gives the fields of the first model that the second doesn't have, rather than no fields at
/// all. The metadata is the first model's.
pub fn combine_models(
    a: &Map<String, Value>,
    b: &Map<String, Value>,
    operation: Operation,
) -> Result<Map<String, Value>, Error> {
    let mut result = Map::new();
    let mut keys: Vec<&String> = a.keys().collect();
    keys.extend(b.keys().filter(|k| !a.contains_key(*k)));
    for key in keys {
        let (left, right) = (a.get(key), b.get(key));
        if key == "metadata" {
            if let Some(left) = left {
                result.insert(key.clone(), left.clone());
            }
        } else if let (Some(l), Some(r)) = (left, right)
            && is_container(l)
            && is_container(r)
            && l.is_object() == r.is_object()
        {
            result.insert(key.clone(), combine_json(l, r, operation)?);
        } else {
            let on_left: Vec<String> = left.map(|_| vec![key.clone()]).unwrap_or_default();
            let on_right: Vec<String> = right.map(|_| vec![key.clone()]).unwrap_or_default();
            if !combine_names(&on_left, &on_right, operation).is_empty() {
                result.insert(key.clone(), left.or(right).unwrap().clone());
            }
        }
    }
    Ok(result)
}

fn operate_json(a: &Value, b: &Value, operation: Operation) -> Result<Value, Error> {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => Ok(Value::Object(combine_models(a, b, operation)?)),
        _ => Err(Error::Unsupported("Models must be JSON objects".into())),
    }
}

/// Fields and keys of both models, in JSON form; where both have one, the first model's values win.
pub fn union(a: &Value, b: &Value) -> Result<Value, Error> {
    operate_json(a, b, Operation::Union)
}

/// Fields and keys both models have, with the values of the first.
pub fn intersection(a: &Value, b: &Value) -> Result<Value, Error> {
    operate_json(a, b, Operation::Intersection)
}

/// Fields and keys of the first model that the second doesn't have.
pub fn subtraction(a: &Value, b: &Value) -> Result<Value, Error> {
    operate_json(a, b, Operation::Subtraction)
}

/// Fields and keys only one of the models has.
pub fn xor(a: &Value, b: &Value) -> Result<Value, Error> {
    operate_json(a, b, Operation::Xor)
}

/// The operations on [`Model`]s; the other operand may be a model or any JSON value with the parts to combine,
/// e.g. the form options of a UI bridge.
///
/// A field both models have is combined key by key in a union and an intersection, and taken out whole by a
/// subtraction or an xor.
pub trait Algebra {
    fn combine(&self, other: &Value, operation: Operation) -> Result<Model, Error>;

    fn union(&self, other: &Value) -> Result<Model, Error> {
        self.combine(other, Operation::Union)
    }
    fn intersection(&self, other: &Value) -> Result<Model, Error> {
        self.combine(other, Operation::Intersection)
    }
    fn subtraction(&self, other: &Value) -> Result<Model, Error> {
        self.combine(other, Operation::Subtraction)
    }
    fn xor(&self, other: &Value) -> Result<Model, Error> {
        self.combine(other, Operation::Xor)
    }

    /// Union with another model.
    fn add(&self, other: &Model) -> Result<Model, Error> {
        self.union(&other.to_json())
    }
    /// Subtraction of another model.
    fn sub(&self, other: &Model) -> Result<Model, Error> {
        self.subtraction(&other.to_json())
    }
    /// Intersection with another model.
    fn intersect(&self, other: &Model) -> Result<Model, Error> {
        self.intersection(&other.to_json())
    }
}

impl Algebra for Model {
    fn combine(&self, other: &Value, operation: Operation) -> Result<Model, Error> {
        let result = operate_json(&self.to_json(), other, operation)?;
        Model::from_json_value(result).map_err(Error::from)
    }
}
