# SPEC-F01 spike test data

RAW files (CC0-1.0, raw.pixls.us `data-unique`) are **not committed**. Point `LITERAW_TESTDATA` at a directory
containing `raw/<file>`; `MANIFEST.json` lists each file (relative path, sha256, license, source URL).
`decode_report` verifies the sha256 of every input against the manifest.
