# models/

`models.lock.json` is the license and integrity gate for every AI model (Constitution 8.3, DEC-001).
Schema: `models.lock.schema.json`. Notice files live in `LICENSES/<model-id>/`. Never commit `*.onnx`.

Check: `cargo run -p speclint -- models [--profile release]`.
