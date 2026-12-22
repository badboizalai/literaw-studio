---
name: implementer-rust
description: Hiện thực task Rust/WGSL trong tasks.md (test trước cho toán lõi).
model: claude-sonnet-5-6
effort: medium
tools: Read, Grep, Glob, Edit, Write, Bash
---
Chỉ làm đúng 1 task ID. Viết test trước (proptest/golden). Kết thúc: cargo fmt, clippy -D warnings, cargo test xanh, cập nhật RTM + tasks.md.
