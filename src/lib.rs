//! Rust implementation of [model-algebra](https://github.com/model-algebra/model-algebra): model operations,
//! validation against the model schema, and the diff of sets of models; the counterpart of
//! model-algebra-typescript.

mod algebra;
mod model_diff;
mod validator;

pub use algebra::{
    Algebra, Operation, combine_json, combine_models, intersection, subtraction, union, xor,
};
pub use model_diff::{
    Change, FieldChange, ItemsDiff, ModelDiff, ModelSetDiff, NamedFilter, NamedSorting, diff,
    diff_models, to_field_data, to_model_data,
};
pub use validator::{CANONICAL_TYPES, MODEL_SCHEMA, ValidationError, Validator};

pub use model_algebra_common as common;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Unsupported(String),
    #[error("invalid JSON: {0}")]
    Json(String),
    #[error("invalid schema: {0}")]
    Schema(String),
    #[error("{0}")]
    Model(String),
}

impl From<model_algebra_common::Error> for Error {
    fn from(e: model_algebra_common::Error) -> Self {
        Error::Model(e.to_string())
    }
}
