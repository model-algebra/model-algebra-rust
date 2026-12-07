use serde::Serialize;
use serde_json::Value;

use crate::Error;

/// The JSON Schema of models ([model-schema](https://github.com/model-algebra/model-schema)), a copy bundled with
/// the crate.
pub const MODEL_SCHEMA: &str = include_str!("../resources/model-schema.json");

/// The catalog of canonical types of model-schema, a copy bundled with the crate.
pub const CANONICAL_TYPES: &str = include_str!("../resources/canonical-types.json");

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationError {
    pub message: String,
    pub instance_path: String,
    pub schema_path: String,
}

/// Checks models against the JSON Schema of the model format.
pub struct Validator {
    validator: jsonschema::Validator,
}

impl Validator {
    /// A validator with the bundled schema.
    pub fn new() -> Self {
        let schema: Value = serde_json::from_str(MODEL_SCHEMA).expect("the bundled schema is JSON");
        Validator::from_schema(&schema).expect("the bundled schema is valid")
    }

    pub fn from_schema(schema: &Value) -> Result<Self, Error> {
        let validator =
            jsonschema::validator_for(schema).map_err(|e| Error::Schema(e.to_string()))?;
        Ok(Validator { validator })
    }

    /// A validator with the schema of a file, e.g. `../model-schema/model-schema.json`.
    pub fn from_file(path: impl AsRef<std::path::Path>) -> Result<Self, Error> {
        let text =
            std::fs::read_to_string(path.as_ref()).map_err(|e| Error::Schema(e.to_string()))?;
        let schema: Value =
            serde_json::from_str(&text).map_err(|e| Error::Schema(e.to_string()))?;
        Validator::from_schema(&schema)
    }

    /// The errors of the model; empty when it is valid.
    pub fn validate(&self, data: &Value) -> Vec<ValidationError> {
        self.validator
            .iter_errors(data)
            .map(|e| ValidationError {
                message: e.to_string(),
                instance_path: e.instance_path().to_string(),
                schema_path: e.schema_path().to_string(),
            })
            .collect()
    }

    pub fn validate_json(&self, text: &str) -> Result<Vec<ValidationError>, Error> {
        let data: Value = serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))?;
        Ok(self.validate(&data))
    }
}

impl Default for Validator {
    fn default() -> Self {
        Validator::new()
    }
}
