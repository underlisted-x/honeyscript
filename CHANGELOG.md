# Changelog — HoneyScript & HTML+ (Underlisted X)

All notable changes to **HoneyScript & HTML+** are documented in this file.

## [2.5.0] — 2026-12-05 — Open-Source Full-Power Release (MIT — Underlisted X)
- **100% Open Source (MIT License):** Published full repository kit (`LICENSE`, `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md`) under **Underlisted X**.
- **Go-Style Multi-Core Concurrency & Elixir Supervision:** Added `@spawn { ... }`, `<channel id="jobs" capacity="64" />`, `chan-send`/`recv`/`try-recv`/`len`/`close`, `spawn-call`/`task-await`/`await-all`, and `<supervisor>` automatic crash-restart recovery.
- **Native RFC 6455 WebSockets, SSE, Multipart Uploads & Auth Guards:** Added `<socket>`, `<stream>`, `ws-send`/`ws-broadcast`, `sse-send`, RFC 7578 `multipart/form-data` parsing (`upload-*`), and `<route guard="...">` middleware.
- **Flat Stack Bytecode VM:** Added `vm-compile`, `vm-run`, and `honey bench <file> <fn> [arg]`.
- **Deep TypeScript/C# Static Types & Cross-File LSP:** Added literal union enums (`admin|editor|guest`), type unions (`int|string`), nullables (`string?`), recursive generics (`list<User>`, `map<int>`), and cross-file `definition` / `references` / `rename` in `honey lsp`.
- **Native Redis & PostgreSQL (SCRAM-SHA-256) Wire Drivers + Migrations:** Added zero-dep TCP Redis RESP2 client, PostgreSQL v3.0 client with full RFC 5802/7677 `SCRAM-SHA-256` auth (Neon, Supabase, RDS ready), and idempotent `db-migrate()`.
- **Package Manager, WASM Imports, GPU Compute & Device Bridge:** Added `honey init/add/install` (`honey.toml` + SHA-256 `honey.lock`), pure-Rust WebAssembly v1 loader (`<import-wasm>`), parallel GPU `<compute>` dispatch (`gpu-dispatch`), and permission-gated `device-*` (`--allow-device`).
- **VS Code Extension Sync:** Updated TextMate syntax highlighting for all v2.4 and v2.5 tags, events, and built-ins.

## [2.4.0] — 2026-12-05 — General-Purpose Standard Library & Real Step Debugger
- Added zero-dep JSON, RFC 4180 CSV, ReDoS-safe Regex (with natural `\s`/`\d`/`\w` escapes), UTC Date/Time, UUID v4, Base64/Hex/URL, CRC32, binary pack, HMAC-SHA256, HS256 JWT, PBKDF2-SHA256, Python/LINQ collections + higher-order `map`/`filter`/`reduce`, HTTP/1.1+HTTPS client, opt-in `--allow-proc` `exec()`, `<type>` schemas, and SRI-verified `<import>` modules.
- Added real line-by-line Rust VM Step Debugger (`Step Over`, `Continue`, live `$var` diffs), VS Code Dark Modern + Honey AI theme, Undo/Redo, and full HTML5 + CSS3 + HTML+ IntelliSense in Visual Honey IDE.

## [2.3.0] — 2026-12-05 — AI/ML, Vector RAG, GPU Shaders, Visual Honey IDE & LSP
- Added `<tensor>`, local Vector RAG (`embed()`, `db-vec-search`), `<model>`/`<tool>`/`<agent>`/`<eval>`, WGSL/GLSL `<shader>`, 3D physics, native JSON-RPC `honey lsp`, Visual Honey Desktop IDE, and multi-OS CI/CD workflow.

## [2.2.0] — 2026-12-04 — HTML+ Production Web, Email & ACID `<db>`
- Separated pure `<style>` from reactive `<rules>`, added zero-dep embedded ACID `<db>` + parameterized `sql()`, native `<form>` validation, hash-pinned `<link rel="include" integrity="sha256-...">`, `<test>` suites, `honey fmt`, and `--watch` hot reload.
