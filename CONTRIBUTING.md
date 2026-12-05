# Contributing to HoneyScript & HTML+ (Underlisted X)

Thank you for helping extend the web with **HoneyScript & HTML+**! Our core design promise is:

> **"Don't break the internet or workflows. Extend it."**

## Engineering Principles

1. **Zero Breaking Syntax Changes:** All existing `.htmp` and `.hny` programs and tests must continue to compile and run cleanly.
2. **Zero External Bloat:** Keep `honeyscript_core/Cargo.toml` lean (pure Rust, zero C/OpenSSL build dependencies) so static single-file binaries stay fast and small (~3 MB).
3. **Security by Default:** Every I/O, network, process, or device capability must respect `SandboxPolicy`, canonical project-root path confinement, W3C SRI `sha256-...` verification, and hard DoS budgets.
4. **Test Everything:** Every bug fix or feature must include unit or integration tests in `honeyscript_core/src/lib.rs` and pass `cargo test --release` with **0 compiler warnings**.

## Local Development Workflow

```bash
# 1. Run the complete release test suite
cd honeyscript_core
cargo test --release

# 2. Build both `honey` CLI and `visual-honey` Desktop IDE
cargo build --release --bins

# 3. Verify LSP and formatter on sample files
./target/release/honey check ../honeyscript_web/showcases/
```

## Pull Request Checklist

- [ ] `cargo test --release` passes 100% with 0 warnings
- [ ] New syntax/tags/built-ins are documented in `honeyscript_core/src/intellisense.rs`, `vscode-honeyscript/syntaxes/honeyscript.tmLanguage.json`, `honeyscript_web/docs/index.html`, and `honeyscript_web/llms-full.txt`
- [ ] Security boundaries (`Sandboxed`, `ProjectConfined`, opt-in flags) are covered by negative tests
- [ ] Code is licensed under the project's [MIT License](./LICENSE)
