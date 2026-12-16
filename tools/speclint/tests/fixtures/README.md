# speclint fixtures

Good fixtures live in `good/`; each error code has a minimal negative fixture. `repo/` is a mini repository providing ID sources (`--root`).

| Error code | Fixture |
|---|---|
| `FRONTMATTER_MISSING` | bad/frontmatter-missing |
| `FRONTMATTER_FIELD` | bad/frontmatter-field |
| `FRONTMATTER_STATUS` | bad/frontmatter-status |
| `ID_PATTERN` | bad/id-pattern |
| `TEMPLATE_SECTION_MISSING` | bad/template-section-missing |
| `ID_UNKNOWN` | bad/id-unknown |
| `ID_DUPLICATE` | bad/id-duplicate |
| `LINK_BROKEN` | bad/link-broken |
| `EARS_KEYWORD` | bad/ears-keyword, bad/ears-keyword-wrong-trigger |
| `REQ_NO_AC` | bad/req-no-ac |
| `AC_NO_TC` | bad/ac-no-tc |
| `AC_IMAGE_NEEDS_GOLD_PERF` | (warn; covered by unit test with inline text) |
| `OPEN_QUESTIONS_NOT_EMPTY` | bad/open-questions-not-empty |
| `OPEN_QUESTION_NO_OWNER` | bad/open-question-no-owner |
| `SPEC_LOCKED` | (temp git repo built in tests/locked.rs) |
| `TASK_FIELD_MISSING` | bad/task-field-missing |
| `TASK_DEP_UNKNOWN` | bad/task-dep-unknown |
| `TASK_DEP_CYCLE` | bad/task-dep-cycle |
| `TASK_ROUTING_INVALID` | bad/task-routing-invalid |
| `RTM_FR_UNMAPPED` | rtm/repo (FR-002 unmapped) |
| `RTM_TC_MISSING` | rtm/repo (TC-UNIT-GOOD-003 untagged) |
| `CI_TOOLCHAIN_UNPINNED` | ci/bad-stable, ci/bad-explicit |
| `MODEL_SCHEMA` | models/schema-bad |
| `MODEL_LICENSE_MISSING` | models/missing-dataset |
| `MODEL_RED` | models/red |
| `MODEL_UNAPPROVED` | models/yellow-ship-unapproved (error), models/yellow-dev-only (warn) |
| `MODEL_NOTICE_MISSING` | models/notice-missing |
| `MODEL_SHIP_NOT_ALLOWED` | (profile=release; inline model in tests/models.rs) |
