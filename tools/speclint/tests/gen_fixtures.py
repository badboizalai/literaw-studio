import os, re, shutil
import pathlib
R = str(pathlib.Path(__file__).parent / "fixtures")
shutil.rmtree(R, ignore_errors=True)
def w(path, text):
    p = os.path.join(R, path); os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, "w", encoding="utf-8").write(text)

# ---------- mini repo (id sources) ----------
w("repo/docs/03-requirements/01_SRS_FUNCTIONAL.md", """# SRS
| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-001 | Mở RAW | mô tả | M | MVP | US-001 | ok |
| FR-002 | Mở ảnh chuẩn | mô tả | M | MVP | US-001 | ok |
| FR-003 | Nhập thẻ nhớ | mô tả | S | v1 | US-001 | ok |
""")
w("repo/docs/03-requirements/02_NFR.md", "| ID | Tên |\n|---|---|\n| NFR-004 | Hiệu năng |\n")
w("repo/docs/02-ba/03_USER_STORIES.md", "| ID | P |\n|---|---|\n| US-001 | P1 |\n")
w("repo/docs/01-pm/05_RISK_BLOCKER_REGISTER.md", "| ID | M |\n|---|---|\n| RISK-001 | r |\n| BLK-008 | b |\n| BLK-ARCH-01 | b |\n")
w("repo/docs/07-engineering/04_IMPLEMENTATION_PLAN.md", "| ID | M |\n|---|---|\n| IMP-FND-001 | i |\n")
w("repo/docs/04-architecture/adr/ADR-001-rust-core.md", "# ADR-001\n")
w("repo/docs/note.md", "# note\n")

SPEC = """---
id: SPEC-G00
title: Good fixture
status: {status}
version: 0.1
owner: QA
refs:
  fr: [FR-001]
  us: [US-001]
  nfr: [NFR-004]
  adr: [ADR-001]
---
# SPEC-G00 — Good fixture

## 1. Bối cảnh & mục tiêu
Nội dung. Xem [ghi chú](../../repo/docs/note.md).

## 2. Phạm vi
- Trong phạm vi: x
- **Ngoài phạm vi (Out of scope):** y

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-G00-01 | Event | WHEN a file is opened, the system SHALL show it | FR-001 |
| REQ-G00-02 | State | WHILE busy, the system SHALL show progress | FR-001 |
| REQ-G00-03 | Unwanted | IF the file is corrupt THEN the system SHALL report an error | FR-001 |
| REQ-G00-04 | Optional | WHERE GPU is present, the system SHALL use it | NFR-004 |
| REQ-G00-05 | Ubiquitous | The system SHALL be offline-first | ADR-001 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-G00-01** (REQ-G00-01, 02, 03)
  - Given a, When b, Then c
  - Kiểm chứng: TC-UNIT-GOOD-001, TC-INT-GOOD-002
- **AC-G00-02** (REQ-G00-04, REQ-G00-05)
  - Given a, When b, Then c
  - Kiểm chứng: TC-UNIT-GOOD-003

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Thời gian | 1 s | time | TC-PERF-GOOD-001 |

## 6. UX, i18n, tooltip, hướng dẫn
- n/a

## 7. Dữ liệu & hợp đồng
- none

## 8. Rủi ro & phụ thuộc
- RISK-001 `FR-999` inside code is ignored.

## 9. Câu hỏi mở (phải rỗng trước Approved)
{questions}"""
def spec(status="Draft", questions="- [x] Q1 — done"):
    return SPEC.format(status=status, questions=questions)

def good_dir(name, **kw):
    w(f"good/{name}/spec.md", spec(**kw))
good_dir("draft")
good_dir("approved", status="Approved")
good_dir("review-open-with-owner", status="Review", questions="- [ ] Q1 — text — Tech Lead — D2 Sprint 0")
w("good/draft/plan.md", """---
id: PLAN-G00
spec: SPEC-G00
status: Draft
version: 0.1
---
# Plan
## 1. Kiểm tra hiến chương
## 2. Thiết kế
## 3. Contracts
## 4. Chiến lược kiểm thử
## 5. Rollout
## 6. Rủi ro
""")
w("good/draft/tasks.md", """---
id: TASKS-G00
spec: SPEC-G00
status: Draft
---
# Tasks
## T-G00-01 — First
- **Refs:** REQ-G00-01
- **Depends:** —
- **Files (phạm vi được sửa):** a
- **Mô tả:** x
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **DoD:**
  - [ ] ok
- **Trạng thái:** Todo

## T-G00-02 — Second
- **Refs:** REQ-G00-02
- **Depends:** T-G00-01
- **Files (phạm vi được sửa):** b
- **Mô tả:** x
- **Routing:** model=human · agent=—
- **DoD:**
  - [ ] ok
- **Trạng thái:** Todo
""")

# ---------- bad specs: each isolates one code ----------
def bad(case, text): w(f"bad/{case}/spec.md", text)
base = spec()
bad("frontmatter-missing", re.sub(r"\A---.*?---\n", "", base, flags=re.S))
bad("frontmatter-field", base.replace("owner: QA\n", ""))
bad("frontmatter-status", base.replace("status: Draft", "status: Wip"))
bad("id-pattern", base.replace("id: SPEC-G00", "id: SPEC-GG"))
bad("template-section-missing", base.replace("## 7. Dữ liệu & hợp đồng\n- none\n\n", ""))
bad("id-unknown", base.replace("RISK-001 `FR-999` inside code is ignored.", "FR-999 does not exist; NFR-004 does."))
bad("link-broken", base.replace("../../repo/docs/note.md", "../nope.md"))
bad("ears-keyword", base.replace("WHEN a file is opened, the system SHALL show it", "the system shows it"))
bad("ears-keyword-wrong-trigger", base.replace("WHILE busy, the system SHALL show progress", "WHEN busy, the system SHALL show progress"))
bad("req-no-ac", base.replace("(REQ-G00-04, REQ-G00-05)", "(REQ-G00-04)"))
bad("ac-no-tc", base.replace("  - Kiểm chứng: TC-UNIT-GOOD-003\n", ""))
bad("id-duplicate", base.replace("| REQ-G00-05 | Ubiquitous | The system SHALL be offline-first | ADR-001 |",
    "| REQ-G00-05 | Ubiquitous | The system SHALL be offline-first | ADR-001 |\n| REQ-G00-05 | Ubiquitous | The system SHALL be fast | ADR-001 |"))
w("bad/open-questions-not-empty/spec.md", spec(status="Approved", questions="- [ ] Q1 — still open — TL — D2"))
w("bad/open-question-no-owner/spec.md", spec(status="Review", questions="- [ ] Q1 — missing owner and deadline"))

# tasks
T = open("/dev/null").read() if False else None
def task(n, depends="—", routing="model=sonnet · effort=medium · agent=x", extra_missing=None, title="t"):
    lines = [f"## T-G00-{n:02d} — {title}",
        "- **Refs:** REQ-G00-01", f"- **Depends:** {depends}", "- **Files (phạm vi được sửa):** a", "- **Mô tả:** x",
        f"- **Routing:** {routing}", "- **DoD:**", "  - [ ] ok", "- **Trạng thái:** Todo"]
    if extra_missing: lines = [l for l in lines if not l.startswith(f"- **{extra_missing}")]
    return "\n".join(lines) + "\n"
def tasks(*ts): return "---\nid: TASKS-G00\nspec: SPEC-G00\nstatus: Draft\n---\n# Tasks\n" + "\n".join(ts)
w("bad/task-field-missing/tasks.md", tasks(task(1, extra_missing="Mô tả")))
w("bad/task-dep-unknown/tasks.md", tasks(task(1, depends="T-G00-09")))
w("bad/task-dep-cycle/tasks.md", tasks(task(1, depends="T-G00-02"), task(2, depends="T-G00-01")))
w("bad/task-routing-invalid/tasks.md", tasks(task(1, routing="model=gpt · effort=medium")))

# models
GOOD_MODEL = {
 "id": "good-model", "version": "1.0.0", "task": "face_detection",
 "source": {"url": "https://example.com/m", "retrieved_on": "2026-01-01"},
 "licenses": {k: {"id": "Apache-2.0", "commercial_ok": "yes", "evidence": [{"ref": "https://example.com/LICENSE", "grade": "primary"}]} for k in ("code","weights","dataset")},
 "verdict": "GREEN", "commercial": "yes",
 "files": [{"name": "m.onnx", "sha256": "a"*64, "size": 10, "format": "onnx", "precision": "fp32"}],
 "notice_files": ["LICENSE"], "ship": True, "dev_only": False,
}
import json, copy
def lock(*models, **top): return json.dumps({"schema_version": 1, "generated_by": "test", "models": list(models), **top}, indent=2, ensure_ascii=False) + "\n"
def mod(**over):
    m = copy.deepcopy(GOOD_MODEL)
    for k, v in over.items(): m[k] = v
    return m
w("models/good/models.lock.json", lock(GOOD_MODEL))
w("models/good/LICENSES/good-model/LICENSE", "Apache-2.0\n")
m = mod(); del m["licenses"]["dataset"]; w("models/missing-dataset/models.lock.json", lock(m))
w("models/red/models.lock.json", lock(mod(verdict="RED", ship=False, commercial="no")))
w("models/yellow-ship-unapproved/models.lock.json", lock(mod(verdict="YELLOW", commercial="conditional")))
w("models/yellow-ship-unapproved/LICENSES/good-model/LICENSE", "x\n")
m = mod(verdict="YELLOW", commercial="conditional", ship=False, dev_only=True)
w("models/yellow-dev-only/models.lock.json", lock(m))
w("models/yellow-dev-only/LICENSES/good-model/LICENSE", "x\n")
w("models/notice-missing/models.lock.json", lock(mod(notice_files=["NOTICE"])))
w("models/notice-missing/LICENSES/good-model/LICENSE", "x\n")
w("models/schema-bad/models.lock.json", lock(mod(files=[{"name": "m.onnx", "sha256": "xyz", "size": 10, "format": "onnx"}])))
w("models/schema-bad/LICENSES/good-model/LICENSE", "x\n")
# mixed: one shippable + one dev_only for release profile
dev = mod(id="dev-model", verdict="YELLOW", commercial="conditional", ship=False, dev_only=True)
# release only accepts v2, where a shipping entry needs I/O, runtime needs and a location
good = mod(pre_post_impl="m03.blazeface_short@1", requirements={"providers": ["cpu"]},
    io={"inputs": [], "outputs": [], "canary": {"seed": 1, "tol_max_abs": 0.01}},
    files=[dict(GOOD_MODEL["files"][0], bundled=True)])
w("models/mixed/models.lock.json", lock(good, dev, schema_version=2, lock_seq=1))
w("models/mixed/LICENSES/good-model/LICENSE", "x\n")
w("models/mixed/LICENSES/dev-model/LICENSE", "x\n")

# ci-lint
w("repo/rust-toolchain.toml", '[toolchain]\nchannel = "1.97.0"\n')
w("ci/good/pr.yml", "jobs:\n  a:\n    steps:\n      - run: rustup show active-toolchain\n      - uses: actions/checkout@v4\n")
w("ci/bad-stable/pr.yml", "jobs:\n  a:\n    steps:\n      - uses: dtolnay/rust-toolchain@stable\n")
w("ci/bad-explicit/pr.yml", "jobs:\n  a:\n    steps:\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: 1.80.0\n")

# rtm
w("rtm/repo/docs/03-requirements/01_SRS_FUNCTIONAL.md", open(R+"/repo/docs/03-requirements/01_SRS_FUNCTIONAL.md").read())
w("rtm/repo/specs/features/SPEC-G00-x/spec.md", spec(status="Verified"))
w("rtm/repo/specs/features/SPEC-G00-x/verification.md", "---\nid: VER-G00\nspec: SPEC-G00\nstatus: Draft\n---\n# V\n| TC | R |\n|---|---|\n| TC-UNIT-GOOD-001 | ok |\n| TC-UNIT-GOOD-003 | ok |\n")
w("rtm/repo/crates/x/src/lib.rs", "// TC-UNIT-GOOD-001\nfn a() {}\n")
w("rtm/repo/speclint.rules.yaml", "")  # placeholder; rules come from the shipped default

# README mapping
codes = {
 "FRONTMATTER_MISSING":"bad/frontmatter-missing","FRONTMATTER_FIELD":"bad/frontmatter-field","FRONTMATTER_STATUS":"bad/frontmatter-status",
 "ID_PATTERN":"bad/id-pattern","TEMPLATE_SECTION_MISSING":"bad/template-section-missing","ID_UNKNOWN":"bad/id-unknown","ID_DUPLICATE":"bad/id-duplicate",
 "LINK_BROKEN":"bad/link-broken","EARS_KEYWORD":"bad/ears-keyword, bad/ears-keyword-wrong-trigger","REQ_NO_AC":"bad/req-no-ac","AC_NO_TC":"bad/ac-no-tc",
 "AC_IMAGE_NEEDS_GOLD_PERF":"(warn; covered by unit test with inline text)","OPEN_QUESTIONS_NOT_EMPTY":"bad/open-questions-not-empty","OPEN_QUESTION_NO_OWNER":"bad/open-question-no-owner",
 "SPEC_LOCKED":"(temp git repo built in tests/locked.rs)","TASK_FIELD_MISSING":"bad/task-field-missing","TASK_DEP_UNKNOWN":"bad/task-dep-unknown",
 "TASK_DEP_CYCLE":"bad/task-dep-cycle","TASK_ROUTING_INVALID":"bad/task-routing-invalid","RTM_FR_UNMAPPED":"rtm/repo (FR-002 unmapped)","RTM_TC_MISSING":"rtm/repo (TC-UNIT-GOOD-003 untagged)",
 "CI_TOOLCHAIN_UNPINNED":"ci/bad-stable, ci/bad-explicit","MODEL_SCHEMA":"models/schema-bad","MODEL_LICENSE_MISSING":"models/missing-dataset","MODEL_RED":"models/red",
 "MODEL_UNAPPROVED":"models/yellow-ship-unapproved (error), models/yellow-dev-only (warn)","MODEL_NOTICE_MISSING":"models/notice-missing","MODEL_SHIP_NOT_ALLOWED":"(profile=release; inline model in tests/models.rs)"}
rows = "\n".join(f"| `{k}` | {v} |" for k, v in codes.items())
w("README.md", f"# speclint fixtures\n\nGood fixtures live in `good/`; each error code has a minimal negative fixture. `repo/` is a mini repository providing ID sources (`--root`).\n\n| Error code | Fixture |\n|---|---|\n{rows}\n")
