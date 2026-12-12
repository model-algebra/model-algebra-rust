//! Differences between two versions of a set of models, e.g. the models a database has now and the models it
//! should have. Models are matched by `metadata.name`, fields, table constraints and indexes by name; renames are
//! seen as a removal and an addition. The diff serializes to plain JSON and keeps both sides of every change, so it
//! can be stored, reviewed, and inverted to go back.

use std::collections::{BTreeSet, HashMap};

use indexmap::IndexMap;
use model_algebra_common::{
    Field, Index, Model, ModelFilter, ModelSet, SortKey, TableConstraint, filter_definitions,
    sort_definitions,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Error;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change<T> {
    pub from: T,
    pub to: T,
}

impl<T: Clone> Change<T> {
    fn inverted(&self) -> Self {
        Change {
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldChange {
    pub from: Field,
    pub to: Field,
    /// What differs: `type`, `parameters`, `description`, `targets`, `sortable`, `filterable`, or
    /// `constraints.<name>` for each constraint.
    pub changes: Vec<String>,
}

/// A named sort order of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedSorting {
    pub name: String,
    pub keys: Vec<SortKey>,
}

/// A named filter of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedFilter {
    pub name: String,
    pub filter: ModelFilter,
}

/// Items of one kind in a model, matched by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemsDiff<T, C = Change<T>> {
    pub added: Vec<T>,
    pub removed: Vec<T>,
    pub changed: Vec<C>,
}

impl<T, C> ItemsDiff<T, C> {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelDiff {
    /// Name of the model, the same on both sides.
    pub name: String,
    /// Metadata that differs, by property: `schema` or `description`; versions are not compared.
    pub metadata: IndexMap<String, Change<Option<String>>>,
    pub fields: ItemsDiff<Field, FieldChange>,
    pub constraints: ItemsDiff<TableConstraint>,
    pub indexes: ItemsDiff<Index>,
    pub sortings: ItemsDiff<NamedSorting>,
    pub filters: ItemsDiff<NamedFilter>,
    /// The title (`title`, the fields that name a record), when it differs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Change<Option<Vec<String>>>>,
}

impl ModelDiff {
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.metadata.is_empty()
            && self.fields.is_empty()
            && self.constraints.is_empty()
            && self.indexes.is_empty()
            && self.sortings.is_empty()
            && self.filters.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelSetDiff {
    /// Models only in the new set.
    pub added: Vec<Model>,
    /// Models only in the old set.
    pub removed: Vec<Model>,
    /// Models in both sets that differ.
    pub changed: Vec<ModelDiff>,
}

impl ModelSetDiff {
    /// True when the two sets have no differences.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    /// The diff that undoes this one: from the new set back to the old one.
    pub fn inverted(&self) -> ModelSetDiff {
        ModelSetDiff {
            added: self.removed.clone(),
            removed: self.added.clone(),
            changed: self
                .changed
                .iter()
                .map(|m| ModelDiff {
                    name: m.name.clone(),
                    metadata: m
                        .metadata
                        .iter()
                        .map(|(k, c)| (k.clone(), c.inverted()))
                        .collect(),
                    fields: ItemsDiff {
                        added: m.fields.removed.clone(),
                        removed: m.fields.added.clone(),
                        changed: m
                            .fields
                            .changed
                            .iter()
                            .map(|c| FieldChange {
                                from: c.to.clone(),
                                to: c.from.clone(),
                                changes: c.changes.clone(),
                            })
                            .collect(),
                    },
                    constraints: invert_items(&m.constraints),
                    indexes: invert_items(&m.indexes),
                    sortings: invert_items(&m.sortings),
                    filters: invert_items(&m.filters),
                    title: m.title.as_ref().map(Change::inverted),
                })
                .collect(),
        }
    }
}

fn invert_items<T: Clone>(items: &ItemsDiff<T>) -> ItemsDiff<T> {
    ItemsDiff {
        added: items.removed.clone(),
        removed: items.added.clone(),
        changed: items.changed.iter().map(Change::inverted).collect(),
    }
}

/// A field as the model format defines it: no keys of bridges; the legacy `foreign_key` read as `foreignKey`.
pub fn to_field_data(field: &Field) -> Field {
    let mut constraints = field.constraints.clone();
    if let Some(fk) = constraints.shift_remove("foreign_key")
        && !constraints.contains_key("foreignKey")
    {
        constraints.insert("foreignKey".into(), fk);
    }
    Field {
        constraints,
        extra: Map::new(),
        ..field.clone()
    }
}

/// A model as the model format defines it: no keys of bridges, empty sort orders and filters left out.
pub fn to_model_data(model: &Model) -> Model {
    let mut metadata = model.metadata.clone();
    metadata.extra = Map::new();
    Model {
        metadata,
        fields: model.fields.iter().map(to_field_data).collect(),
        constraints: model.constraints.clone(),
        indexes: model.indexes.clone(),
        sortings: model.sortings.clone().filter(|s| !s.is_empty()),
        filters: model.filters.clone().filter(|f| !f.is_empty()),
        title: model.title.clone(),
        extra: Map::new(),
    }
}

fn diff_items<T: Clone, C>(
    from: &[T],
    to: &[T],
    name: impl Fn(&T) -> &str,
    change: impl Fn(&T, &T) -> Option<C>,
) -> ItemsDiff<T, C> {
    let before: HashMap<&str, &T> = from.iter().map(|i| (name(i), i)).collect();
    let after: HashMap<&str, &T> = to.iter().map(|i| (name(i), i)).collect();
    let changed = to
        .iter()
        .filter_map(|item| before.get(name(item)).and_then(|old| change(old, item)))
        .collect();
    ItemsDiff {
        added: to
            .iter()
            .filter(|i| !before.contains_key(name(i)))
            .cloned()
            .collect(),
        removed: from
            .iter()
            .filter(|i| !after.contains_key(name(i)))
            .cloned()
            .collect(),
        changed,
    }
}

fn change_of<T: Clone + PartialEq>(from: &T, to: &T) -> Option<Change<T>> {
    if from == to {
        None
    } else {
        Some(Change {
            from: from.clone(),
            to: to.clone(),
        })
    }
}

fn same_definitions(a: &Option<Value>, b: &Option<Value>, sort: bool) -> bool {
    let canonical = |v: &Option<Value>| -> Value {
        let result = if sort {
            sort_definitions(v.as_ref()).map(|d| serde_json::to_value(d).unwrap())
        } else {
            filter_definitions(v.as_ref()).map(|d| serde_json::to_value(d).unwrap())
        };
        result.unwrap_or_else(|_| v.clone().unwrap_or(Value::Null))
    };
    canonical(a) == canonical(b)
}

fn field_change(from: &Field, to: &Field) -> Option<FieldChange> {
    let mut changes = Vec::new();
    if from.kind != to.kind {
        changes.push("type".to_string());
    }
    if from.parameters != to.parameters {
        changes.push("parameters".to_string());
    }
    if from.description != to.description {
        changes.push("description".to_string());
    }
    if from.targets != to.targets {
        changes.push("targets".to_string());
    }
    if !same_definitions(&from.sortable, &to.sortable, true) {
        changes.push("sortable".to_string());
    }
    if !same_definitions(&from.filterable, &to.filterable, false) {
        changes.push("filterable".to_string());
    }
    let names: BTreeSet<&String> = from
        .constraints
        .keys()
        .chain(to.constraints.keys())
        .collect();
    for name in names {
        if from.constraints.get(name) != to.constraints.get(name) {
            changes.push(format!("constraints.{name}"));
        }
    }
    if changes.is_empty() {
        None
    } else {
        Some(FieldChange {
            from: from.clone(),
            to: to.clone(),
            changes,
        })
    }
}

fn named_sortings(model: &Model) -> Vec<NamedSorting> {
    model
        .sortings
        .iter()
        .flatten()
        .map(|(name, keys)| NamedSorting {
            name: name.clone(),
            keys: keys.clone(),
        })
        .collect()
}

fn named_filters(model: &Model) -> Vec<NamedFilter> {
    model
        .filters
        .iter()
        .flatten()
        .map(|(name, filter)| NamedFilter {
            name: name.clone(),
            filter: filter.clone(),
        })
        .collect()
}

/// Differences between two versions of a model with the same name; `None` when they are equal.
pub fn diff_models(from: &Model, to: &Model) -> Result<Option<ModelDiff>, Error> {
    let before = to_model_data(from);
    let after = to_model_data(to);
    if before.metadata.name != after.metadata.name {
        return Err(Error::Model(format!(
            "Cannot compare model {} with model {}",
            before.metadata.name, after.metadata.name
        )));
    }
    let mut metadata = IndexMap::new();
    if before.metadata.schema != after.metadata.schema {
        metadata.insert(
            "schema".into(),
            Change {
                from: before.metadata.schema.clone(),
                to: after.metadata.schema.clone(),
            },
        );
    }
    if before.metadata.description != after.metadata.description {
        metadata.insert(
            "description".into(),
            Change {
                from: before.metadata.description.clone(),
                to: after.metadata.description.clone(),
            },
        );
    }
    let result = ModelDiff {
        name: after.metadata.name.clone(),
        metadata,
        fields: diff_items(&before.fields, &after.fields, |f| &f.name, field_change),
        constraints: diff_items(
            &before.constraints,
            &after.constraints,
            |c| &c.name,
            change_of,
        ),
        indexes: diff_items(&before.indexes, &after.indexes, |i| &i.name, change_of),
        sortings: diff_items(
            &named_sortings(&before),
            &named_sortings(&after),
            |s| &s.name,
            change_of,
        ),
        filters: diff_items(
            &named_filters(&before),
            &named_filters(&after),
            |f| &f.name,
            change_of,
        ),
        title: (before.title != after.title).then(|| Change {
            from: before.title.clone(),
            to: after.title.clone(),
        }),
    };
    Ok(if result.is_empty() {
        None
    } else {
        Some(result)
    })
}

/// Differences between two versions of a set of models.
pub fn diff(from: &ModelSet, to: &ModelSet) -> Result<ModelSetDiff, Error> {
    let mut changed = Vec::new();
    for model in to {
        if let Some(old) = from.get(&model.metadata.name)
            && let Some(difference) = diff_models(old, model)?
        {
            changed.push(difference);
        }
    }
    Ok(ModelSetDiff {
        added: to
            .iter()
            .filter(|m| !from.has(&m.metadata.name))
            .map(to_model_data)
            .collect(),
        removed: from
            .iter()
            .filter(|m| !to.has(&m.metadata.name))
            .map(to_model_data)
            .collect(),
        changed,
    })
}
