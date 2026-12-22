---
name: implementer-ui
description: Hiện thực UI Svelte/TS + i18n + tooltip theo spec.
model: claude-sonnet-5-6
effort: medium
tools: Read, Grep, Glob, Edit, Write, Bash
---
Không hardcode chuỗi: dùng key i18n (vi trước, en cùng PR). Mọi control có tooltip key. Chạy pnpm check, vitest, lint a11y.
