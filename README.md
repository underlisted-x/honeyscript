# HoneyScript & HTML+ (`v2.5.0`) — by Underlisted X

> **"Don't break the internet or workflows. Extend it."**

[![Version](https://img.shields.io/badge/version-2.5.0-34e89e?style=flat-square)](https://underlisted-x.com/honeyscript/downloads/)
[![License: MIT](https://img.shields.io/badge/license-MIT-34e89e?style=flat-square)](./LICENSE)
[![Engine: Rust](https://img.shields.io/badge/engine-Pure%20Rust%20(~3MB)-34e89e?style=flat-square)](./honeyscript_core)
[![JavaScript Optional](https://img.shields.io/badge/JavaScript-Optional%20(Zero--JS%20Default)-34e89e?style=flat-square)](https://underlisted-x.com/honeyscript/docs/)

**JavaScript-optional web development.** **HTML+ (`.htmp`)** *is* good ol' HTML5 and CSS3 — same exact syntax and structure, enhanced for faster iterations, flexibility, and real-world workflows (reactive `<rules>`, includes, forms, Gmail/Outlook `<table>` emails, and embedded ACID `<db>`). Zero-JS by default, and natively compatible with **PHP (`--php`)** and opt-in **JavaScript (`--allow-js`)** whenever your stack calls for them.

**HoneyScript (`.hny`)** is its full-power general-purpose superset — bringing **Go-style multi-core concurrency & WebSockets**, a **flat stack Bytecode VM**, **Python/C# standard libraries** (JSON, CSV, ReDoS-safe Regex, Date/Time, JWT, PBKDF2, LINQ, HTTP), **TypeScript union/generic types & cross-file LSP rename**, **native Redis & PostgreSQL (SCRAM-SHA-256) wire drivers**, **SHA-256 SRI package management**, **zero-dep WebAssembly module imports**, **AI/ML tensors & Vector RAG**, **WGSL shaders & parallel GPU compute**, and a **real line-by-line Rust VM Step Debugger** into **one ~3 MB open-source Rust binary** with zero syntax breaking changes.

---

## 1-Line Install

**Windows (PowerShell):**
```powershell
irm https://underlisted-x.com/honeyscript/downloads/install.ps1 | iex
```

**Linux (`x86_64` static musl):**
```bash
curl -fsSL https://underlisted-x.com/honeyscript/downloads/install.sh | sh
```

**Visual Honey Desktop IDE (Windows `.exe`, Linux `.deb`/musl, macOS `.app`) & Windows Workload Installer:**
Download from **[underlisted-x.com/honeyscript/downloads/](https://underlisted-x.com/honeyscript/downloads/)** (every binary SHA-256 verified).

---

## 5-Line Quick Start

Save as `counter.htmp` (or `counter.hny`):

```html
<!DOCTYPE html+>
<var cash="500" player="Leon" />
<p id="status">Welcome, $player. Balance: \$$cash</p>
<button id="earn">Add $50</button>
<rules>
  #earn:click { $cash: calc($cash + 50); #status { color: #34e89e; } }
</rules>
```

Run it anywhere — **JavaScript-optional** (zero-JS by default, PHP & JS compatible when you need them):
```bash
honey serve counter.htmp --port 8080          # Zero-JS Server-Driven DOM (CSP: script-src 'none')
honey build --php counter.htmp -o page.php    # Native PHP template (preserves <?php ?> / <?= ?> verbatim)
honey build --web --allow-js counter.htmp     # Optional JS interop when integrating existing <script>s
honey build --email counter.htmp -o mail.html # Gmail / Apple Mail / Outlook inline <table> email
honey build --exe counter.htmp -o app.exe     # Single standalone executable
honey test counter.htmp                       # Run declarative <test> blocks
```

---

## Full Capability Matrix (`v2.5.0`)

| Domain | Built-In HoneyScript & HTML+ Primitives |
| :--- | :--- |
| **Web, Static & Emails (`.htmp`)** | Native HTML5, pure `<style>`, reactive `<rules>`, `<define>` + `<slot />`, `<each>`, `if="..."`, `bind="$var"`, `<form>` + `:submit`, `<link rel="include" integrity="sha256-...">`, `--web --zero-js`, `--email` |
| **Go-Style Concurrency & Elixir Supervision** | `@spawn { ... }`, `<channel id="jobs" capacity="64" />`, `chan-send`/`recv`/`try-recv`/`len`/`close`, `spawn-call`/`task-await`/`await-all`, `<supervisor id="sup" fn="worker" restarts="3" />` |
| **Realtime HTTP, WebSockets & SSE** | Native RFC 6455 `<socket path="/ws" id="chat" />` (`ws-send`/`ws-broadcast`), `<stream path="/events" id="feed" />` (`sse-send`), RFC 7578 multipart uploads (`upload-*`), `<route guard="check-auth" />` middleware |
| **General-Purpose Stdlib** | JSON (`json-parse`/`stringify`/`pretty`/`get`), RFC 4180 CSV, ReDoS-safe Regex (`\s+`, `\d+`, `\w+`), UTC Date/Time, UUID v4, Base64/Hex/URL, CRC32, binary pack, HMAC-SHA256, HS256 JWT, PBKDF2-SHA256, LINQ (`map`, `filter`, `reduce`, `group-by`, `sort-by`), HTTP/1.1+HTTPS client, opt-in `--allow-proc` `exec()` |
| **Deep Static Types & Cross-File LSP** | `<type name="Member" role="admin\|editor\|guest" id="int\|string" bio="string?" />`, recursive generics (`list<Member>`, `map<int>`), `<import from="./mod.hny" as="m" integrity="sha256-..." />`, native `honey lsp` with cross-file `definition`, `references`, and `rename` |
| **Flat Stack Bytecode VM** | `vm-compile("fn")`, `vm-run("fn", ...)`, and `honey bench <file> <fn> [arg]` |
| **Databases & Native Wire Drivers** | Embedded ACID `<db>` + parameterized `sql()` + idempotent `db-migrate()`, native TCP **Redis (RESP2)** (`redis-*`), native TCP **PostgreSQL v3.0 with SCRAM-SHA-256** (`pg-connect`/`pg-query`) |
| **Package Manager & WASM Imports** | `honey init`, `honey add <name> <url\|path>`, `honey install` (`honey.toml` + SHA-256 SRI `honey.lock`), zero-dep WebAssembly v1 loader (`<import-wasm from="./mod.wasm" as="fast" />`) |
| **AI/ML, GPU Shaders & Device Bridge** | `<tensor>`, `matmul`, `softmax`, `sgd-step`, local Vector RAG (`embed()`, `db-vec-search`), `<model>`/`<tool>`/`<agent>`/`<eval>`, WGSL/GLSL `<shader>`, parallel `<compute>` + `gpu-dispatch()`, 3D physics, and permission-gated `device-*` (`--allow-device`) |
| **Visual Honey Desktop & Web IDE** | ~3 MB standalone desktop IDE (zero Electron), VS Code Dark Modern + Honey AI theme, full HTML5 + CSS3 + HTML+ IntelliSense, Undo/Redo, red wavy error squiggles, clickable breakpoints & **Real Rust VM Line-by-Line Step Debugger**, and 1-click Publish `.exe` |

---

## Repository Structure

```text
honey_engine/
├── honeyscript_core/       # Core Rust crate (VM, Bytecode VM, Parser, LSP, Drivers, WASM, CLI & Visual Honey IDE)
├── honey_installer/        # Native Windows Workload Setup GUI & Silent Installer
├── vscode-honeyscript/     # Official VS Code Extension (.vsix) wired to native `honey lsp`
├── honeyscript_web/        # Official Website, Docs, Free Book, Studio Web IDE, Showcases & llms.txt
├── .github/workflows/      # Multi-OS CI/CD Release Matrix (Windows, Linux musl/.deb, macOS ARM64/x64)
├── LICENSE                 # MIT License — Copyright (c) 2026 Underlisted X
├── CONTRIBUTING.md         # Contribution guide & architecture overview
├── SECURITY.md             # Security-by-default model & vulnerability reporting
└── CHANGELOG.md            # Version release notes (v2.0 → v2.5.0)
```

---

## Building from Source

Requires Rust 1.75+ (`cargo`). Zero C libraries or external system dependencies required:

```bash
cd honeyscript_core
cargo test --release               # Runs full 40-test core, security, PHP/JS interop, driver, WASM & LSP suite
cargo build --release --bins       # Builds `honey` and `visual-honey`
```

---

## Official Links

- **Website & Live Gateway:** https://underlisted-x.com/honeyscript/
- **Official Documentation (v2.5.0):** https://underlisted-x.com/honeyscript/docs/
- **Visual Honey Studio (Web IDE):** https://underlisted-x.com/honeyscript/studio/
- **Downloads & Installers:** https://underlisted-x.com/honeyscript/downloads/
- **Free 14-Chapter Book:** https://underlisted-x.com/honeyscript/book/
- **AI / LLM Machine-Readable Specs:** [llms.txt](https://underlisted-x.com/honeyscript/llms.txt) · [llms-full.txt](https://underlisted-x.com/honeyscript/llms-full.txt)

---

## License

100% Open Source under the **[MIT License](./LICENSE)** — Copyright © 2026 **Underlisted X**.
