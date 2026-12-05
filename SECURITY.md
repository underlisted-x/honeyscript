# Security Policy — HoneyScript & HTML+ (Underlisted X)

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `2.5.x` | ✅ Actively supported |
| `2.4.x` | ⚠️ Security fixes only |
| `< 2.4` | ❌ Please upgrade to `2.5.0` |

## Built-In Security Architecture

HoneyScript is designed to be **secure by default**:

- **Four-Gate Permission Model:** `honey serve` and Web/Email builds run in strict `Sandboxed` mode. `honey run` defaults to `ProjectConfined` (blocking `../`, absolute/UNC paths, NUL bytes, and symlink escapes). Host filesystem, environment variables, OS processes, and device hardware require explicit opt-in (`--allow-fs`, `--allow-env`, `--allow-proc`, `--allow-device`).
- **SHA-256 SRI Supply Chain:** `<link rel="include">`, `<import>`, `<import-wasm>`, and `honey.lock` verify constant-time SHA-256 digests before parsing or running.
- **Anti-SSTI & XSS:** Single-pass variable interpolation prevents double-evaluation; HTML/CSS/URL sanitizers strip `<script>`, `on*`, and unsafe URI schemes automatically.
- **Hardened Server:** Strict `Content-Security-Policy: script-src 'none'`, `X-Frame-Options: DENY`, same-origin CSRF checks, `<route guard="...">` auth middleware, multipart filename sanitization, and visible-control whitelisting.
- **Bounded Execution:** Hard DoS caps on source size, parser/call/mount depth, loop iterations, regex matching (ReDoS-safe), DOM nodes, timers, AST/Bytecode/WASM execution steps, and WebSocket frame size.

## Reporting a Vulnerability

Please report security issues responsibly to **Underlisted X** via GitHub Security Advisories or `security@underlisted-x.com` rather than opening a public issue. Include a minimal `.hny`/`.htmp` reproduction and the `honey --version` output. We aim to acknowledge reports within 48 hours and publish a verified fix promptly.
