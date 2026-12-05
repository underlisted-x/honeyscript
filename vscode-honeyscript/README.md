# HoneyScript (HTML+) v2.2 for VS Code

Official Visual Studio Code extension for **HoneyScript / HTML+ (`.hny` / `.htmp`)** — *"Don't break the internet or workflows. Extend it."*

**Clean Mental Model:** **HTML+** owns structure & typed state (`<var>`, `<const>`, `<array>`, `<object>`, `<db>`, `<each>`, `<define>`, `<link rel="include">`, `<test>`), **`<style>`** stays pure declarative CSS3 visual styling, and **`<rules>`** owns reactive behavior (`:click`, `:submit`, `:enter`, `calc()`, `content:`, `@if`/`@else`, `@after`) using the exact same CSS selector syntax.

## Features (v2.2.0)
- **Full Syntax Highlighting** for `.hny`, `.htmp`, and `.honey` files including `<db>`, `<test>`, `integrity="sha256-..."`, `:submit`, `valid-form()`, `form-error()`, and parameterized `sql()`.
- **Native Document Formatter (`Shift+Alt+F` / Format on Save):** Powered directly by `honey fmt --stdout`.
- **Context-Aware Live IntelliSense (`<`, `@`, `$`, `#`, `.`, `:`):** Discovers live `#id`s, `.class`es, `$var`s, `<const>`s, `<object>`s, `<db>` handles, and `<function>`s in your active document.
- **Live Diagnostics & Auto-Fix Lightbulbs (`honey check`):** Underlines syntax errors, `<const>` mutations, and property typos with one-click fixes.
- **1-Click Editor Commands:**
  - `HoneyScript: Start Dev Server with Hot Reload (honey serve --watch)`
  - `HoneyScript: Run <test> Suite (honey test)`
  - `HoneyScript: Format Document (honey fmt)`
  - `HoneyScript: Copy SRI Integrity Hash (honey hash)`
  - `HoneyScript: Build Zero-JS Static Site (--web --zero-js)`
  - `HoneyScript: Build HTML Email (--email)`
  - `HoneyScript: Build Web App (--web)`
  - `HoneyScript: Build Standalone Executable (--exe)`
