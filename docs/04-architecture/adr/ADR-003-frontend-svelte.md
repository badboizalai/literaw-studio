# ADR-003 — Frontend framework: Svelte 5 vs React
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
UI có nhiều slider/panel cập nhật tần suất cao (kéo slider → 60 lần/giây), cần bundle nhỏ, ít re-render, code dễ đọc cho team nhỏ.

## Decision
**Svelte 5 (runes) + TypeScript + Vite**; state toàn cục bằng runes (`$state`, `$derived`) + store module; component test bằng Vitest + Testing Library (`@testing-library/svelte`).

## Alternatives
| | Svelte 5 | React 18/19 | Solid |
|---|---|---|---|
| Bundle (runtime) | ~2–5 KB | ~40+ KB | ~7 KB |
| Cập nhật slider | compile-time fine-grained | VDOM, cần memo | fine-grained |
| Hệ sinh thái UI kit | Nhỏ hơn (bits-ui, Melt) | Rất lớn (Radix, shadcn) | Nhỏ |
| Tuyển dụng | Ít hơn | Nhiều | Ít |
| RapidRAW dùng | – | React | – |

## Consequences
- (+) Hiệu năng & kích thước tốt, ít boilerplate, runes dễ cho state phức tạp (params tree).
- (−) Ít thư viện hơn → tự xây vài component (curve editor, color wheel, tooltip, virtual grid) — đã nằm trong IMP plan.
- (−) Rủi ro nhân sự: cung cấp guideline, ví dụ. Có thể chuyển logic sang module TS thuần để giảm khóa chặt vào framework.
- Chuẩn: không dùng SvelteKit router (SPA thuần Vite), SSR tắt.
