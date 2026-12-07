# model-algebra-rust (`model-algebra`)

Rust implementation of [model-algebra](https://github.com/model-algebra/model-algebra): model operations,
validation against the model schema, and the diff of sets of models. The counterpart of
[model-algebra-typescript](https://github.com/model-algebra/model-algebra-typescript); models are the types of
[common-rust](../common-rust) (`model-algebra-common`, re-exported as `model_algebra::common`).

## Model operations

```rust
use model_algebra::{Algebra, union};

let user = core.add(&extended)?;                 // Model + Model
let with_form = event_model.union(&form_json)?;  // Model + any JSON with the parts to combine
let json = union(&core_json, &extended_json)?;   // JSON + JSON
```

| Operation | Result |
|---|---|
| `union` / `add` | Fields and keys of both; where both have a value, the first one's wins |
| `intersection` / `intersect` | Fields and keys both have |
| `subtraction` / `sub` | Fields and keys of the first that the second doesn't have |
| `xor` | Fields and keys only one has |

The rules are those of the Java and TypeScript libraries (objects are sets of keys, arrays of named objects sets of
names, nested parts combined level by level, the top level always one level down, the metadata of the first model);
`combine_json()` gives the same results on `model-examples/processor`.

## Validation

```rust
let validator = model_algebra::Validator::new();        // the bundled copy of model-schema.json
let errors = validator.validate(&json);                  // Vec<ValidationError { message, instance_path, schema_path }>
```

`Validator::from_file(path)` uses another copy of the schema.

## Diff

```rust
let d = model_algebra::diff(&old_set, &new_set)?;   // ModelSetDiff { added, removed, changed }
d.inverted();                                       // from the new set back to the old one
```

Models are matched by name, fields/constraints/indexes/sort orders/filters by name; versions and keys of bridges are
not compared; `sortable`/`filterable` are compared by meaning. The diff serializes to plain JSON with serde.

## Tests

`cargo test`; the tests read `../model-examples` and `../model-schema`.
