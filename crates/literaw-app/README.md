# literaw-app

Tauri 2 host for LiteRAW Studio (commands, events, SessionManager, JobScheduler).

- Status: skeleton with one empty window (SPEC-F00).
- Tauri is pinned to `2.x`; `cargo deny` bans `>=3.0.0-0`.
- Dev: `pnpm tauri dev` (WSLg). Build check: `cargo build -p literaw-app`.
- Frontend: `ui/` (Svelte 5 + Vite), built into `ui/dist`.
