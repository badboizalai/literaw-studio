# T-F04-01 spike report — tauri-specta (branch `spike/f04-specta`, never merged)

Pinned: `tauri = "2"` (resolved 2.13.1), `tauri-specta = "=2.0.0-rc.30"` (features `derive`,`typescript`),
`specta = "=2.0.0-rc.29"`, `specta-typescript = "=0.0.16"` (specta-serde 0.0.16). tauri-specta needs tauri >= 2.13.
Method: standalone crate (this dir), Tauri MockRuntime (`tauri` feature `test`), run in Docker (ubuntu 26.04 + gtk3/webkit2gtk-4.1/libsoup3;
the host lacks them). `cargo test -- --nocapture` = 4 pass. Generated bindings: `bindings.ts` (committed). No real webview/Svelte run (not needed for these 5 questions).

## 1. Event name `dev://x` — YES
`#[derive(Event)] #[tauri_specta(event_name = "dev://x")]` compiles; allowed charset is alphanumerics + `- / : _` (so `://` is legal; `.` and `"` are rejected at compile time; `tauri://` prefix reserved). Without the attribute the name is derived from the struct name (kebab-ish), so F04 must set `event_name` explicitly.
Bindings: `devX: makeEvent<DevX, DevX>("dev://x"),`. Runtime: `DevX{n:7}.emit(&app)` reached `app.listen("dev://x")` with payload `{"n":7}`.
=> Q-F04-04 resolved: keep `dev://...` convention, no rename needed.

## 2. `Channel<InvokeResponseBody>` in bindings — NOT directly; workaround works
`Channel<InvokeResponseBody>` fails: `the trait specta::Type is not implemented for InvokeResponseBody`. Typed channels work: `stream: (on: Channel<Progress>, ...)`.
Workaround (src/lib.rs `Bin`): newtype implementing `tauri::ipc::IpcResponse` (-> `InvokeResponseBody::Raw`) with `#[specta(transparent)]` + `#[specta(type = Any)]`; command `raw(on: Channel<Bin>)` exports as
`raw: (on: Channel<Bin>, ...) => __TAURI_INVOKE<void>("raw", { on }, options)` and `export type Bin = any;` (pick a better TS type, e.g. ArrayBuffer alias, in T-F04-04). Channel must be a top-level argument (not nested in structs/events).

## 3. `u64` + BigInt Fail — YES, and it is the default
`BigIntExportBehavior` no longer exists in specta-typescript 0.0.16; BigInt types (u64/i64/usize/isize/i128/u128) FAIL by default:
`Attempted to export "" but Specta forbids exporting BigInt-style types (usize, isize, i64, u64, i128, u128) ...` (export returns Err). Opt-out is `Builder::dangerously_cast_bigints_to_number()` (do not call). SPEC wording "BigIntExportBehavior::Fail" must change to "default behaviour; never call dangerously_cast_bigints_to_number" — TC-UNIT-IPC-003 = assert `export()` Err for a `u64` command (feature `u64` here) and Ok for the real builder.

## 4. `catch_unwind` for async command — need our own wrapper; Tauri does NOT catch
Guarded (`futures::FutureExt::catch_unwind` + `AssertUnwindSafe` inside the command): response `{"code":"E_UNKNOWN"}` as `Err(IpcError)`.
Unguarded async panic: the tokio task dies, response channel is dropped; the harness got no response (in a real webview the `invoke` promise never settles). => `ipc_guard` (T-F04-03) is mandatory and must wrap every command; sync commands not tested (same wrapper applies).

## 5. Parameter deserialize error shape
Plain JSON string rejected to JS (NOT IpcError), e.g.:
- wrong type: `invalid args \`n\` for command \`ping\`: invalid type: string "x", expected u32`
- missing: `invalid args \`n\` for command \`ping\`: command ping missing required key n`
- negative for u32: `invalid args \`n\` for command \`ping\`: invalid value: integer \`-1\`, expected u32`
- unknown command: `Command nope not found`
Generated TS cannot type these (typedError cannot distinguish them from command errors; tauri-specta docs say the same). => frontend `ipc` wrapper must treat a rejected `string` as `E_BAD_REQUEST`/`E_UNKNOWN` IpcError; Rust cannot intercept (args are parsed before the handler). Alternative if needed: take one `serde_json::Value`/struct arg and deserialize inside the guard.

## Other findings affecting SPEC-F04
- Do NOT add `#[specta::specta]`; rc.30 reads `#[tauri::command]` directly (adding it => E0255 duplicate macros).
- `pub` commands must NOT live in the crate root (E0255 on `__cmd__*`); put them in `ipc::commands` module — fine for `literaw-app/src/ipc/`.
- `ErrorHandlingMode::Result` (default for tauri-specta `Result` commands) emits `typedError` => `{status:"ok"|"error"}`; `Throw` emits plain `__TAURI_INVOKE<T>`. Pick one in T-F04-04 (spec's IpcError union suggests `Result`).
- Builder needs a concrete runtime generic (`Builder::<Wry>` in app; MockRuntime for tests/gen tool). A `gen-contracts` bin therefore links Tauri (gtk/webkit on Linux CI): CI runner must have libwebkit2gtk-4.1-dev, or build gen with `Builder::<MockRuntime>` + tauri `test` feature (still needs gtk dev libs on Linux).
- Host-side tests of IPC are possible with `tauri::test::get_ipc_response` and URL `tauri://localhost` (an `http://tauri.localhost` URL is rejected by ACL: "not allowed. Plugin not found").

## Go / no-go
T-F04-02 GO (independent of specta). T-F04-04 GO with: rc.30/rc.29/0.0.16 pinned (`=`), `event_name` explicit, `Bin` newtype for raw channels, no `#[specta::specta]`, ipc/commands module, CI libs. Suggest BOM row updated to "tauri-specta =2.0.0-rc.30, specta =2.0.0-rc.29, specta-typescript =0.0.16".
