// HoneyScript & HTML+ v2.5.0 VS Code Extension — Zero external dependencies
// Powered by the native Rust `honey lsp` Language Server with automatic JS fallback.
const vscode = require("vscode");
const { execFile, spawn } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");

const HTMLPLUS_TAGS = [
  { name: "var", snippet: "var ${1:cash}=\"${2:500}\" />", doc: "Declares strict typed reactive variables (`int`, `float`, `bool`, `string`)." },
  { name: "const", snippet: "const ${1:tax}=\"${2:1.08}\" />", doc: "Declares strict compile-time constants that cannot be overwritten." },
  { name: "array", snippet: "array ${1:crew}=\"${2:Veronica, Leon, Bryce}\" />", doc: "Declares a reactive list/array (mutate with `$crew: add($x);`)." },
  { name: "object", snippet: "object id=\"${1:profile}\" name=\"${2:Leon}\" rank=\"${3:VIP}\" />", doc: "Declares a structured object readable/writable via `$profile.name`." },
  { name: "db", snippet: "db id=\"${1:store}\" src=\"./${2:app}.hdb\" />", doc: "Declares an embedded ACID relational & Vector RAG database (`db-query()`, parameterized `sql()`, `db-vec-search()`)." },
  { name: "test", snippet: "test name=\"${1:works as expected}\">\n  trigger: #${2:btn}:click;\n  assert: \\$${3:cash} == ${4:550};\n</test>", doc: "Declarative unit test block executed by `honey test` and stripped from production builds." },
  { name: "eval", snippet: "eval name=\"${1:model accuracy check}\">\n  assert: \\$${2:score} > ${3:0.5};\n</eval>", doc: "HoneyScript v2.3 AI/ML & GPU evaluation block executed by `honey eval`." },
  { name: "tensor", snippet: "tensor id=\"${1:weights}\" shape=\"2,2\" data=\"0.5,-0.2,0.1,0.8\" />", doc: "HoneyScript v2.3 N-dimensional float64 tensor (`matmul`, `softmax`, `mse-loss`, `sgd-step`)." },
  { name: "model", snippet: "model id=\"${1:assistant}\" provider=\"local-rag\" temp=\"0.2\" />", doc: "HoneyScript v2.3 local/hybrid AI model endpoint bound to `<agent>`." },
  { name: "tool", snippet: "tool name=\"${1:lookup}\" args=\"${2:\\$query}\">\n  ${0}\n</tool>", doc: "HoneyScript v2.3 sandboxed callable tool exposed to an `<agent>`." },
  { name: "agent", snippet: "agent id=\"${1:coach}\" model=\"${2:assistant}\" memory=\"${3:store}\">\n  ${0}\n</agent>", doc: "HoneyScript v2.3 autonomous agent with typed memory and verified tool bindings." },
  { name: "shader", snippet: "shader id=\"${1:neon}\" target=\"wgsl\" stage=\"fragment\">\n  ${0}\n</shader>", doc: "HoneyScript v2.3 hardware WGSL/GLSL GPU shader validated by `honey check` & `honey eval`." },
  { name: "function", snippet: "function name=\"${1:action}\" args=\"${2:\\$arg}\">\n  ${0}\n</function>", doc: "Declares a reusable function whose body is written in CSS+ Reactive Rules." },
  { name: "fn", snippet: "fn name=\"${1:helper}\" args=\"${2:\\$x}\">\n  return: ${0};\n</fn>", doc: "Short alias for `<function>` — ideal for helpers returning a value." },
  { name: "define", snippet: "define tag=\"${1:vip-card}\" name=\"\">\n  <div class=\"card\">\n    <h3>$name</h3>\n    <slot />\n  </div>\n</define>", doc: "Registers a reusable custom HTML tag with isolated local scope." },
  { name: "each", snippet: "each item=\"${1:member}\" in=\"\\$${2:crew}\">\n  <p>$${1:member}</p>\n</each>", doc: "Repeats an HTML block for every item in an `<array>`." },
  { name: "link", snippet: "link rel=\"include\" href=\"./${1:header}.htmp\" />", doc: "Includes external `.hny`/`.htmp` partials (optional `integrity=\"sha256-...\"` SRI verification) or `.css` stylesheets." },
  { name: "fetch", snippet: "fetch id=\"${1:feed}\" url=\"${2:https://api.example.com}\" into=\"${3:live}\" />", doc: "Fetches JSON from a URL with `:loading`, `:load`, and `:error` CSS+ states." },
  { name: "route", snippet: "route path=\"/${1:vip}\" href=\"./${1:vip}.htmp\" />", doc: "Maps a URL route to a `.hny`/`.htmp` page or JSON endpoint for `honey serve`." },
  { name: "style", snippet: "style>\n  ${0}\n</style>", doc: "Pure declarative CSS3 visual styling and layout." },
  { name: "rules", snippet: "rules>\n  #${1:btn}:click {\n    ${0}\n  }\n</rules>", doc: "Reactive behavior block (`:click`, `:submit`, `:enter`, `:load`, `@if`, `@after`, `db-*`/`sql()`). Keeps `<style>` pure CSS." },
  // Opt-in Systems Engineering Tier
  { name: "struct", snippet: "struct name=\"${1:Packet}\" magic=\"u16\" flags=\"u8\" len=\"u32\" packed=\"true\" />", doc: "Opt-in Systems Tier: C-layout / packed / generic struct (`--native`)." },
  { name: "arena", snippet: "arena name=\"${1:frame-pool}\" bytes=\"${2:65536}\" />", doc: "Opt-in Systems Tier: Zero-GC bump-allocator arena (`--native`)." },
  { name: "buffer", snippet: "buffer name=\"${1:rx}\" bytes=\"${2:4096}\" />", doc: "Opt-in Systems Tier: Fixed raw byte buffer (`--native`)." },
  { name: "socket", snippet: "socket id=\"${1:srv}\" protocol=\"tcp\" port=\"${2:8080}\" />", doc: "Opt-in Systems Tier: Native TCP/UDP socket (`--native`)." },
  { name: "thread", snippet: "thread name=\"${1:worker}\">\n  ${0}\n</thread>", doc: "Opt-in Systems Tier: OS worker thread (`--native`)." },
  { name: "channel", snippet: "channel name=\"${1:jobs}\" type=\"${2:Packet}\" capacity=\"256\" />", doc: "Opt-in Systems Tier: Typed lock-free message channel (`--native`)." },
  { name: "extern", snippet: "extern fn=\"${1:getpid}\" returns=\"${2:i32}\" />", doc: "Opt-in Systems Tier: Direct C ABI / OS library FFI binding (`--native`)." },
  { name: "unsafe", snippet: "unsafe>\n  ${0}\n</unsafe>", doc: "Opt-in Systems Tier: Explicit opt-in block for raw pointers / FFI." }
];

const HTMLPLUS_AT_RULES = [
  { name: "@if", snippet: "@if (${1:\\$cond}) {\n  ${0}\n} @else {\n  \n}", doc: "CSS conditional branching (`@if` / `@else if` / `@else`)." },
  { name: "@else", snippet: "@else {\n  ${0}\n}", doc: "Fallback branch for `@if`." },
  { name: "@switch", snippet: "@switch (${1:\\$rank}) {\n  @case \"${2:VIP}\" { ${3} }\n  @default { ${0} }\n}", doc: "Multi-branch pattern matching inside CSS logic." },
  { name: "@for", snippet: "@for (${1:\\$member} in ${2:\\$crew}) {\n  ${0}\n}", doc: "Loops over an array (`$crew`) or range (`1..=5`)." },
  { name: "@while", snippet: "@while (${1:\\$count > 0}) {\n  ${0}\n}", doc: "Repeats a CSS block while the condition is true." },
  { name: "@try", snippet: "@try {\n  ${1}\n} @catch ($err) {\n  #banner { color: red; content: \"Error: $err\"; }\n}", doc: "Catches runtime errors (`<const>` reassignment, missing save, divide-by-zero)." },
  { name: "@after", snippet: "@after(${1:3s}) {\n  ${0}\n}", doc: "Runs a block once after a delay (`3s`, `500ms`)." },
  { name: "@every", snippet: "@every(${1:10s}) {\n  ${0}\n}", doc: "Runs a block repeatedly on a timer interval." }
];

const HTMLPLUS_EVENTS = [
  { name: "click", doc: "Fires when the element is clicked." },
  { name: "submit", doc: "Fires when a `<form>` is submitted (automatically validated with `valid-form()` / `form-error()`)." },
  { name: "enter", doc: "Fires when Enter is pressed inside an input." },
  { name: "input", doc: "Fires whenever an input's value changes." },
  { name: "hover", doc: "CSS hover state or pointer enter event." },
  { name: "load", doc: "Fires when `body` or a `<fetch>` finishes loading." },
  { name: "loading", doc: "Fires while a `<fetch>` request is in flight." },
  { name: "error", doc: "Fires when a `<fetch>` request fails." },
  { name: "connect", doc: "Systems Tier: fires when a `<socket>` accepts a connection." },
  { name: "close", doc: "Systems Tier: fires when a `<socket>` closes." },
  { name: "drop", doc: "Systems Tier RAII: automatic deterministic cleanup when scope exits." }
];

const HTMLPLUS_CSS_PROPS = [
  { name: "content", snippet: "content: \"${1:Ready!}\";", doc: "Native CSS3 text property — updates the element's text content cleanly without colliding with `display: flex/grid/none`." },
  { name: "display", snippet: "display: ${1:flex};", doc: "Standard CSS layout (`flex`, `grid`, `block`, `none`). Also accepts a quoted string alias for setting text." },
  { name: "call", snippet: "call: ${1:my-action}();", doc: "Calls a `<function>` or `<fn>` by name." },
  { name: "return", snippet: "return: ${1:calc(\\$x * 2)};", doc: "Returns a value from `<function>` or `<fn>`." },
  { name: "save", snippet: "save: \"${1:slot1}\";", doc: "Persists reactive `$var` state to a named save slot." },
  { name: "load", snippet: "load: \"${1:slot1}\";", doc: "Restores saved state from a named slot (catchable with `@try`)." },
  { name: "throw", snippet: "throw: \"${1:Invalid input}\";", doc: "Throws a catchable error into `@try / @catch ($err)`." }
];

const HOVER_DOCS = new Map([
  ...HTMLPLUS_TAGS.map((t) => [t.name, `**\`<${t.name}>\`** — ${t.doc}`]),
  ...HTMLPLUS_AT_RULES.map((r) => [r.name, `**\`${r.name}\`** — ${r.doc}`]),
  ...HTMLPLUS_CSS_PROPS.map((p) => [p.name, `**\`${p.name}:\`** — ${p.doc}`]),
  ["calc", "**`calc(expr)`** — Evaluates math and bitwise expressions (`+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`, `<<`, `>>`)."],
  ["concat", "**`concat(a, b, ...)`** — Joins multiple strings and variables into one string."],
  ["len", "**`len($x)`** — Returns length of an array, string, or object."],
  ["round", "**`round($x)`** — Rounds a float to the nearest integer."],
  ["random", "**`random(min, max)`** — Returns a random integer between `min` and `max` inclusive."],
  ["valid-form", "**`valid-form(\"#form\")`** — Validates all descendant `<input>`/`<textarea>`/`<select>` fields against `required`, `type=\"email|url|number\"`, `minlength`, `maxlength`, `min`, `max`."],
  ["form-error", "**`form-error(\"#form\")`** — Returns the first human-readable form validation error message, or `\"\"` if valid."],
  ["valid-email", "**`valid-email($email)`** — Returns `true` if `$email` is a valid email address."],
  ["valid-url", "**`valid-url($url)`** — Returns `true` if `$url` is a valid `http://` or `https://` URL."],
  ["sql", "**`sql($store, \"SELECT ... WHERE col = ?\", $param)`** — Executes a strictly parameterized `?` SQL statement against `<db id=\"store\" />` (immune to SQL injection)."],
  ["db-create", "**`db-create($store, \"users\", \"name, email\")`** — Creates a table in `<db id=\"store\" />` if it does not already exist."],
  ["db-insert", "**`db-insert($store, \"users\", $name, $email)`** — Inserts a row atomically and returns its auto-increment `id`."],
  ["db-query", "**`db-query($store, \"users\", \"role\", \"vip\")`** — Queries matching rows as an array of objects."],
  ["db-count", "**`db-count($store, \"users\")`** — Returns total row count in a `<db>` table."],
  ["matmul", "**`matmul($a, $b)`** — Performs matrix multiplication on two `<tensor>` matrices."],
  ["softmax", "**`softmax($logits)`** — Normalizes raw `<tensor>` logits into probabilities summing to 1.0."],
  ["mse-loss", "**`mse-loss($pred, $target)`** — Computes Mean Squared Error between two `<tensor>` values."],
  ["sgd-step", "**`sgd-step($weights, $grad, $lr)`** — Applies one Stochastic Gradient Descent update step to `$weights`."],
  ["embed", "**`embed($text)`** — Generates a deterministic local semantic vector embedding for Vector RAG."],
  ["db-vec-search", "**`db-vec-search($store, \"docs\", $query_vec, 3)`** — Runs local cosine-similarity top-K retrieval inside `<db>`."],
  ["vec3-add", "**`vec3-add($a, $b)`** — Adds two 3D vectors `[x, y, z]`."],
  ["vec3-dot", "**`vec3-dot($a, $b)`** — Computes the dot product of two 3D vectors."],
  ["lerp", "**`lerp($a, $b, $t)`** — Linearly interpolates between `$a` and `$b` by factor `$t`."],
  ["aabb-hit", "**`aabb-hit($boxA, $boxB)`** — Checks 3D Axis-Aligned Bounding Box collision."],
  ["step-physics", "**`step-physics($pos, $vel, $dt)`** — Advances 3D position/velocity physics cleanly."],
  ["sha256", "**`sha256($text)`** — Computes the 64-character hex SHA-256 digest of `$text`."]
]);

function resolveCliPath(docUri) {
  const cfg = vscode.workspace.getConfiguration("honeyscript");
  const configured = (cfg.get("cliPath") || "").trim();
  if (configured && configured !== "honey" && fs.existsSync(configured)) {
    return configured;
  }
  const binName = process.platform === "win32" ? "honey.exe" : "honey";
  if (docUri && docUri.scheme === "file") {
    let dir = path.dirname(docUri.fsPath);
    for (let i = 0; i < 6; i++) {
      const cand = path.join(dir, binName);
      if (fs.existsSync(cand)) return cand;
      const parent = path.dirname(dir);
      if (parent === dir) break;
      dir = parent;
    }
  }
  if (process.platform === "win32" && process.env.LOCALAPPDATA) {
    const winSetupBin = path.join(process.env.LOCALAPPDATA, "HoneyScript", "bin", "honey.exe");
    if (fs.existsSync(winSetupBin)) return winSetupBin;
  }
  const userBin = path.join(os.homedir(), ".honey", "bin", binName);
  if (fs.existsSync(userBin)) return userBin;
  const localBin = path.join(os.homedir(), ".local", "bin", binName);
  if (fs.existsSync(localBin)) return localBin;
  return configured || "honey";
}

// =============================================================================
// ZERO-DEPENDENCY NATIVE RUST `honey lsp` JSON-RPC 2.0 STDIO CLIENT
// =============================================================================
class HoneyLspClient {
  constructor(output, diagCollection) {
    this.output = output;
    this.diagCollection = diagCollection;
    this.proc = null;
    this.ready = false;
    this.failed = false;
    this.nextId = 1;
    this.pending = new Map();
    this.rxBuf = Buffer.alloc(0);
    this.syncedUris = new Set();
  }

  isEnabled() {
    return vscode.workspace.getConfiguration("honeyscript").get("useLsp", true);
  }

  async ensureStarted(docUri) {
    if (!this.isEnabled() || this.failed) return false;
    if (this.proc && this.ready) return true;
    if (this._starting) return this._starting;

    this._starting = (async () => {
      const cli = resolveCliPath(docUri);
      try {
        const child = spawn(cli, ["lsp"], { stdio: ["pipe", "pipe", "pipe"] });
        this.proc = child;
        this.rxBuf = Buffer.alloc(0);
        this.syncedUris.clear();

        child.on("error", (err) => {
          this.output.appendLine(`[honey-lsp] Could not start "${cli} lsp": ${err.message} (using built-in JS fallback).`);
          this.failed = true;
          this.ready = false;
          this._rejectAll();
        });
        child.on("exit", (code) => {
          this.output.appendLine(`[honey-lsp] Server exited (code=${code}).`);
          this.proc = null;
          this.ready = false;
          this._rejectAll();
        });
        child.stderr.on("data", (chunk) => {
          const text = chunk.toString("utf8").trim();
          if (text) this.output.appendLine(`[honey-lsp stderr] ${text}`);
        });
        child.stdout.on("data", (chunk) => this._onStdout(chunk));

        const initRes = await this._rawRequest(
          "initialize",
          {
            processId: process.pid,
            rootUri: vscode.workspace.workspaceFolders?.[0]?.uri?.toString() || null,
            capabilities: {}
          },
          3000
        );
        if (!initRes || !initRes.capabilities) {
          this.failed = true;
          this.stop();
          return false;
        }
        this.notify("initialized", {});
        this.ready = true;
        this.output.appendLine(
          `[honey-lsp] Connected to ${initRes.serverInfo?.name || "honey-lsp"} v${initRes.serverInfo?.version || "2.5.0"} (${cli})`
        );

        // Sync any already-open HoneyScript / HTML+ documents
        for (const doc of vscode.workspace.textDocuments) {
          if (doc.languageId === "honeyscript") {
            this.didOpen(doc);
          }
        }
        return true;
      } catch (e) {
        this.output.appendLine(`[honey-lsp] Initialization failed: ${e.message}`);
        this.failed = true;
        this.ready = false;
        return false;
      } finally {
        this._starting = null;
      }
    })();

    return this._starting;
  }

  _rejectAll() {
    for (const { resolve, timer } of this.pending.values()) {
      clearTimeout(timer);
      resolve(null);
    }
    this.pending.clear();
  }

  _writeFrame(obj) {
    if (!this.proc || !this.proc.stdin || this.proc.stdin.destroyed) return;
    const body = Buffer.from(JSON.stringify(obj), "utf8");
    const hdr = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii");
    try {
      this.proc.stdin.write(Buffer.concat([hdr, body]));
    } catch (_) {}
  }

  notify(method, params) {
    if (!this.proc) return;
    this._writeFrame({ jsonrpc: "2.0", method, params });
  }

  _rawRequest(method, params, timeoutMs = 2500) {
    return new Promise((resolve) => {
      if (!this.proc) return resolve(null);
      const id = this.nextId++;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        resolve(null);
      }, timeoutMs);
      this.pending.set(id, { resolve, timer });
      this._writeFrame({ jsonrpc: "2.0", id, method, params });
    });
  }

  async request(method, params, docUri, timeoutMs = 2500) {
    const ok = await this.ensureStarted(docUri);
    if (!ok) return null;
    return this._rawRequest(method, params, timeoutMs);
  }

  _onStdout(chunk) {
    this.rxBuf = Buffer.concat([this.rxBuf, chunk]);
    while (true) {
      const hdrEnd = this.rxBuf.indexOf("\r\n\r\n");
      if (hdrEnd === -1) break;
      const hdrStr = this.rxBuf.slice(0, hdrEnd).toString("ascii");
      const m = hdrStr.match(/Content-Length:\s*(\d+)/i);
      if (!m) {
        this.rxBuf = this.rxBuf.slice(hdrEnd + 4);
        continue;
      }
      const len = parseInt(m[1], 10);
      const total = hdrEnd + 4 + len;
      if (this.rxBuf.length < total) break;
      const bodyStr = this.rxBuf.slice(hdrEnd + 4, total).toString("utf8");
      this.rxBuf = this.rxBuf.slice(total);
      try {
        const msg = JSON.parse(bodyStr);
        this._handleIncoming(msg);
      } catch (_) {}
    }
  }

  _handleIncoming(msg) {
    if (msg.id !== undefined && this.pending.has(msg.id)) {
      const entry = this.pending.get(msg.id);
      this.pending.delete(msg.id);
      clearTimeout(entry.timer);
      entry.resolve(msg.result ?? null);
      return;
    }
    if (msg.method === "textDocument/publishDiagnostics" && msg.params) {
      const uriStr = msg.params.uri;
      if (!uriStr) return;
      const uri = vscode.Uri.parse(uriStr);
      const items = Array.isArray(msg.params.diagnostics) ? msg.params.diagnostics : [];
      const diags = items.map((d) => {
        const range = new vscode.Range(
          d.range?.start?.line || 0,
          d.range?.start?.character || 0,
          d.range?.end?.line || 0,
          d.range?.end?.character || 1
        );
        const sev =
          d.severity === 1
            ? vscode.DiagnosticSeverity.Error
            : d.severity === 2
              ? vscode.DiagnosticSeverity.Warning
              : vscode.DiagnosticSeverity.Information;
        const vd = new vscode.Diagnostic(range, d.message || "", sev);
        vd.source = d.source || "honey-lsp";
        return vd;
      });
      this.diagCollection.set(uri, diags);
    }
  }

  async didOpen(doc) {
    if (doc.languageId !== "honeyscript") return;
    const ok = await this.ensureStarted(doc.uri);
    if (!ok) return;
    const uri = doc.uri.toString();
    this.syncedUris.add(uri);
    this.notify("textDocument/didOpen", {
      textDocument: {
        uri,
        languageId: "honeyscript",
        version: doc.version,
        text: doc.getText()
      }
    });
  }

  async didChange(doc) {
    if (doc.languageId !== "honeyscript") return;
    const ok = await this.ensureStarted(doc.uri);
    if (!ok) return;
    const uri = doc.uri.toString();
    if (!this.syncedUris.has(uri)) {
      return this.didOpen(doc);
    }
    this.notify("textDocument/didChange", {
      textDocument: { uri, version: doc.version },
      contentChanges: [{ text: doc.getText() }]
    });
  }

  didClose(doc) {
    if (!this.ready || doc.languageId !== "honeyscript") return;
    const uri = doc.uri.toString();
    this.syncedUris.delete(uri);
    this.notify("textDocument/didClose", { textDocument: { uri } });
  }

  async restart(docUri) {
    this.stop();
    this.failed = false;
    return this.ensureStarted(docUri);
  }

  stop() {
    if (this.proc) {
      try {
        this._writeFrame({ jsonrpc: "2.0", id: this.nextId++, method: "shutdown", params: null });
        this._writeFrame({ jsonrpc: "2.0", method: "exit", params: null });
        this.proc.kill();
      } catch (_) {}
      this.proc = null;
    }
    this.ready = false;
    this.syncedUris.clear();
    this._rejectAll();
  }
}

function mapLspCompletionKind(lspKind) {
  switch (lspKind) {
    case 3: return vscode.CompletionItemKind.Function;
    case 6: return vscode.CompletionItemKind.Variable;
    case 10: return vscode.CompletionItemKind.Property;
    case 12: return vscode.CompletionItemKind.Value;
    case 14: return vscode.CompletionItemKind.Keyword;
    case 18: return vscode.CompletionItemKind.Reference;
    case 23: return vscode.CompletionItemKind.Event;
    default: return vscode.CompletionItemKind.Text;
  }
}

function scanDocumentSymbols(text) {
  const ids = new Map();
  const classes = new Set();
  const vars = new Map();
  const fns = new Set();

  for (const m of text.matchAll(/<([a-zA-Z][a-zA-Z0-9_-]*)[^>]*?\bid=["']([^"']+)["']/g)) {
    ids.set(m[2], m[1]);
  }
  for (const m of text.matchAll(/\bclass=["']([^"']+)["']/g)) {
    for (const c of m[1].split(/\s+/)) {
      if (c.trim()) classes.add(c.trim());
    }
  }
  for (const m of text.matchAll(/<(var|const|array)\b([^>]*?)\/?>/gi)) {
    const kind = m[1].toLowerCase();
    const attrs = m[2];
    for (const am of attrs.matchAll(/\b([a-zA-Z_][a-zA-Z0-9_-]*)=["']([^"']*)["']/g)) {
      const k = am[1];
      if (["type", "scope", "atomic", "simd", "id", "class", "readonly"].includes(k)) continue;
      vars.set(k, { kind, value: am[2] });
    }
  }
  for (const m of text.matchAll(/<object\b([^>]*?)\/?>/gi)) {
    const attrs = m[1];
    const idm = attrs.match(/\bid=["']([^"']+)["']/i);
    if (idm) {
      vars.set(idm[1], { kind: "object", value: "{...}" });
    } else {
      const bare = attrs.match(/^\s*([a-zA-Z_][a-zA-Z0-9_-]*)(?!\s*=)/);
      if (bare) vars.set(bare[1], { kind: "object", value: "{...}" });
    }
  }
  for (const m of text.matchAll(/<(db|tensor|model|agent|shader)\b([^>]*?)\/?>/gi)) {
    const kind = m[1].toLowerCase();
    const idm = m[2].match(/\bid=["']([^"']+)["']/i);
    if (idm) vars.set(idm[1], { kind, value: `<${kind}>` });
  }
  for (const m of text.matchAll(/<(?:function|fn|tool)\b[^>]*?\bname=["']([^"']+)["']/gi)) {
    fns.add(m[1]);
  }

  return { ids, classes, vars, fns };
}

function runFallbackDiagnostics(document, collection) {
  if (document.languageId !== "honeyscript" || document.uri.scheme !== "file") {
    return;
  }
  const cli = resolveCliPath(document.uri);
  execFile(cli, ["check", document.uri.fsPath], { timeout: 8000 }, (_err, stdout, stderr) => {
    const output = `${stdout || ""}\n${stderr || ""}`;
    const diags = [];
    for (const line of output.split(/\r?\n/)) {
      const m = line.match(/^\[(Error|Hint)\]\s+Line\s+(\d+):\s*(.+)$/i);
      if (!m) continue;
      const severity =
        m[1].toLowerCase() === "error"
          ? vscode.DiagnosticSeverity.Error
          : vscode.DiagnosticSeverity.Warning;
      const lineIdx = Math.max(0, parseInt(m[2], 10) - 1);
      const docLine =
        lineIdx < document.lineCount ? document.lineAt(lineIdx) : document.lineAt(document.lineCount - 1);
      const diag = new vscode.Diagnostic(docLine.range, m[3].trim(), severity);
      diag.source = "HoneyScript";
      diags.push(diag);
    }
    collection.set(document.uri, diags);
  });
}

let globalLspClient = null;

function activate(context) {
  const output = vscode.window.createOutputChannel("HoneyScript (HTML+)");
  const diagCollection = vscode.languages.createDiagnosticCollection("honeyscript");
  const lspClient = new HoneyLspClient(output, diagCollection);
  globalLspClient = lspClient;
  context.subscriptions.push(output, diagCollection, { dispose: () => lspClient.stop() });

  // 1. Live IntelliSense Completion Provider (Rust `honey lsp` first -> JS fallback)
  const completionProvider = vscode.languages.registerCompletionItemProvider(
    "honeyscript",
    {
      async provideCompletionItems(document, position) {
        const lspItems = await lspClient.request(
          "textDocument/completion",
          {
            textDocument: { uri: document.uri.toString() },
            position: { line: position.line, character: position.character }
          },
          document.uri
        );
        if (Array.isArray(lspItems) && lspItems.length > 0) {
          return lspItems.map((it) => {
            const ci = new vscode.CompletionItem(it.label, mapLspCompletionKind(it.kind));
            if (it.detail) ci.detail = it.detail;
            if (it.documentation) {
              const docVal = typeof it.documentation === "string" ? it.documentation : it.documentation.value;
              ci.documentation = new vscode.MarkdownString(docVal || "");
            }
            if (it.textEdit && it.textEdit.range) {
              const r = it.textEdit.range;
              ci.range = new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
              ci.insertText = it.textEdit.newText;
            }
            return ci;
          });
        }

        // Built-in zero-dependency fallback when `honey` CLI is not installed yet
        const lineText = document.lineAt(position).text.slice(0, position.character);
        const fullText = document.getText();
        const symbols = scanDocumentSymbols(fullText);
        const items = [];

        if (/<[a-zA-Z0-9_-]*$/.test(lineText)) {
          for (const t of HTMLPLUS_TAGS) {
            const it = new vscode.CompletionItem(`<${t.name}>`, vscode.CompletionItemKind.Keyword);
            it.insertText = new vscode.SnippetString(t.snippet);
            it.documentation = new vscode.MarkdownString(t.doc);
            items.push(it);
          }
          return items;
        }
        if (/@[a-zA-Z]*$/.test(lineText)) {
          for (const r of HTMLPLUS_AT_RULES) {
            const it = new vscode.CompletionItem(r.name, vscode.CompletionItemKind.Keyword);
            it.insertText = new vscode.SnippetString(r.snippet.slice(1));
            it.documentation = new vscode.MarkdownString(r.doc);
            items.push(it);
          }
          return items;
        }
        if (/\$[a-zA-Z0-9_.-]*$/.test(lineText)) {
          for (const [k, info] of symbols.vars.entries()) {
            const kind =
              info.kind === "const"
                ? vscode.CompletionItemKind.Constant
                : vscode.CompletionItemKind.Variable;
            const it = new vscode.CompletionItem(`$${k}`, kind);
            it.insertText = k;
            it.detail = `<${info.kind}> = ${info.value}`;
            it.documentation = new vscode.MarkdownString(
              `HoneyScript **${info.kind}** \`$${k}\` (initial value: \`${info.value}\`).`
            );
            items.push(it);
          }
          return items;
        }
        if (/#[a-zA-Z0-9_-]*$/.test(lineText)) {
          for (const [id, tag] of symbols.ids.entries()) {
            const it = new vscode.CompletionItem(`#${id}`, vscode.CompletionItemKind.Reference);
            it.insertText = id;
            it.detail = `<${tag}>`;
            items.push(it);
          }
          return items;
        }
        if (/\.[a-zA-Z0-9_-]*$/.test(lineText)) {
          for (const cls of symbols.classes) {
            const it = new vscode.CompletionItem(`.${cls}`, vscode.CompletionItemKind.Class);
            it.insertText = cls;
            items.push(it);
          }
          return items;
        }
        if (/[#.\w-]:[a-zA-Z]*$/.test(lineText)) {
          for (const ev of HTMLPLUS_EVENTS) {
            const it = new vscode.CompletionItem(`:${ev.name}`, vscode.CompletionItemKind.Event);
            it.insertText = new vscode.SnippetString(`${ev.name} {\n  $0\n}`);
            it.documentation = new vscode.MarkdownString(ev.doc);
            items.push(it);
          }
          return items;
        }
        for (const fnName of symbols.fns) {
          const it = new vscode.CompletionItem(fnName, vscode.CompletionItemKind.Function);
          it.insertText = new vscode.SnippetString(`${fnName}($1)`);
          it.detail = "HoneyScript <function>";
          items.push(it);
        }
        for (const p of HTMLPLUS_CSS_PROPS) {
          const it = new vscode.CompletionItem(p.name, vscode.CompletionItemKind.Property);
          it.insertText = new vscode.SnippetString(p.snippet);
          it.documentation = new vscode.MarkdownString(p.doc);
          items.push(it);
        }
        return items;
      }
    },
    "<",
    "@",
    "$",
    "#",
    ".",
    ":"
  );

  // 2. Hover Documentation Provider (Rust `honey lsp` Teacher Coach -> JS fallback)
  const hoverProvider = vscode.languages.registerHoverProvider("honeyscript", {
    async provideHover(document, position) {
      const lspHover = await lspClient.request(
        "textDocument/hover",
        {
          textDocument: { uri: document.uri.toString() },
          position: { line: position.line, character: position.character }
        },
        document.uri
      );
      if (lspHover && lspHover.contents) {
        const md = typeof lspHover.contents === "string" ? lspHover.contents : lspHover.contents.value;
        if (md) return new vscode.Hover(new vscode.MarkdownString(md));
      }

      const range = document.getWordRangeAtPosition(position, /[@$]?[a-zA-Z_][a-zA-Z0-9_-]*/);
      if (!range) return null;
      const word = document.getText(range);
      if (HOVER_DOCS.has(word)) {
        return new vscode.Hover(new vscode.MarkdownString(HOVER_DOCS.get(word)), range);
      }
      if (word.startsWith("$")) {
        const key = word.slice(1);
        const symbols = scanDocumentSymbols(document.getText());
        if (symbols.vars.has(key)) {
          const info = symbols.vars.get(key);
          return new vscode.Hover(
            new vscode.MarkdownString(
              `**\`$${key}\`** — declared via \`<${info.kind}>\` with initial value \`${info.value}\`.`
            ),
            range
          );
        }
      }
      return null;
    }
  });

  // 3. Lightbulb Quick Fix Provider (Rust `honey lsp` codeAction -> regex fallback)
  const codeActionProvider = vscode.languages.registerCodeActionsProvider(
    "honeyscript",
    {
      async provideCodeActions(document, range, ctx) {
        const uriStr = document.uri.toString();
        const lspActions = await lspClient.request(
          "textDocument/codeAction",
          {
            textDocument: { uri: uriStr },
            range: {
              start: { line: range.start.line, character: range.start.character },
              end: { line: range.end.line, character: range.end.character }
            },
            context: { diagnostics: [] }
          },
          document.uri
        );
        if (Array.isArray(lspActions) && lspActions.length > 0) {
          return lspActions.map((a) => {
            const act = new vscode.CodeAction(a.title || "HoneyScript Auto-Fix", vscode.CodeActionKind.QuickFix);
            act.isPreferred = Boolean(a.isPreferred);
            if (a.edit && a.edit.changes) {
              const wsEdit = new vscode.WorkspaceEdit();
              for (const [chgUri, edits] of Object.entries(a.edit.changes)) {
                const targetUri = vscode.Uri.parse(chgUri);
                for (const ed of edits) {
                  wsEdit.replace(
                    targetUri,
                    new vscode.Range(
                      ed.range.start.line,
                      ed.range.start.character,
                      ed.range.end.line,
                      ed.range.end.character
                    ),
                    ed.newText
                  );
                }
              }
              act.edit = wsEdit;
            }
            return act;
          });
        }

        const actions = [];
        for (const diag of ctx.diagnostics) {
          const m = diag.message.match(/Fix\s+`([^`]+)`\s*(?:→|->)\s*`([^`]+)`/);
          if (!m) continue;
          const bad = m[1];
          const good = m[2];
          const lineText = document.lineAt(diag.range.start.line).text;
          const col = lineText.indexOf(bad);
          if (col === -1) continue;
          const fix = new vscode.CodeAction(
            `HoneyScript Auto-Fix: '${bad}' → '${good}'`,
            vscode.CodeActionKind.QuickFix
          );
          fix.edit = new vscode.WorkspaceEdit();
          fix.edit.replace(
            document.uri,
            new vscode.Range(diag.range.start.line, col, diag.range.start.line, col + bad.length),
            good
          );
          fix.diagnostics = [diag];
          fix.isPreferred = true;
          actions.push(fix);
        }
        return actions;
      }
    },
    { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }
  );

  // 3b. Native Document Formatting Provider (`honey lsp` -> `honey fmt --stdout` fallback)
  const fmtProvider = vscode.languages.registerDocumentFormattingEditProvider("honeyscript", {
    async provideDocumentFormattingEdits(document) {
      const lspEdits = await lspClient.request(
        "textDocument/formatting",
        { textDocument: { uri: document.uri.toString() }, options: { tabSize: 2, insertSpaces: true } },
        document.uri
      );
      if (Array.isArray(lspEdits) && lspEdits.length > 0) {
        return lspEdits.map((ed) =>
          vscode.TextEdit.replace(
            new vscode.Range(
              ed.range.start.line,
              ed.range.start.character,
              ed.range.end.line,
              ed.range.end.character
            ),
            ed.newText
          )
        );
      }

      return new Promise((resolve) => {
        if (document.uri.scheme !== "file") return resolve([]);
        const cli = resolveCliPath(document.uri);
        const tmp = path.join(os.tmpdir(), `hny_fmt_${process.pid}_${Date.now()}.hny`);
        try {
          fs.writeFileSync(tmp, document.getText(), "utf8");
        } catch (_) {
          return resolve([]);
        }
        execFile(cli, ["fmt", tmp, "--stdout"], { timeout: 8000 }, (err, stdout) => {
          try { fs.unlinkSync(tmp); } catch (_) {}
          if (err || !stdout) return resolve([]);
          const fullRange = new vscode.Range(
            document.positionAt(0),
            document.positionAt(document.getText().length)
          );
          resolve([vscode.TextEdit.replace(fullRange, stdout)]);
        });
      });
    }
  });

  context.subscriptions.push(completionProvider, hoverProvider, codeActionProvider, fmtProvider);

  // 4. Live Document Sync & Diagnostics hooks
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument(async (doc) => {
      if (doc.languageId !== "honeyscript") return;
      const ok = await lspClient.ensureStarted(doc.uri);
      if (ok) {
        await lspClient.didOpen(doc);
      } else {
        runFallbackDiagnostics(doc, diagCollection);
      }
    }),
    vscode.workspace.onDidChangeTextDocument((ev) => {
      if (ev.document.languageId === "honeyscript") {
        lspClient.didChange(ev.document);
      }
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (doc.languageId !== "honeyscript") return;
      if (lspClient.ready) {
        lspClient.didChange(doc);
      } else {
        const checkOnSave = vscode.workspace
          .getConfiguration("honeyscript")
          .get("checkOnSave", true);
        if (checkOnSave) runFallbackDiagnostics(doc, diagCollection);
      }
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      lspClient.didClose(doc);
      diagCollection.delete(doc.uri);
    })
  );

  if (vscode.window.activeTextEditor && vscode.window.activeTextEditor.document.languageId === "honeyscript") {
    const activeDoc = vscode.window.activeTextEditor.document;
    lspClient.ensureStarted(activeDoc.uri).then((ok) => {
      if (ok) lspClient.didOpen(activeDoc);
      else runFallbackDiagnostics(activeDoc, diagCollection);
    });
  }

  // 5. CLI Command Runner Helper
  async function execHoney(args, title, revealOutput = true) {
    const editor = vscode.window.activeTextEditor;
    if (!editor) {
      vscode.window.showWarningMessage("Open a .hny or .htmp file first.");
      return;
    }
    if (editor.document.isDirty) {
      await editor.document.save();
    }
    const filePath = editor.document.uri.fsPath;
    const cli = resolveCliPath(editor.document.uri);
    const fullArgs = [...args, filePath];

    output.clear();
    if (revealOutput) output.show(true);
    output.appendLine(`> ${cli} ${fullArgs.join(" ")}`);

    execFile(cli, fullArgs, { cwd: path.dirname(filePath), timeout: 30000 }, (err, stdout, stderr) => {
      if (stdout) output.appendLine(stdout.trim());
      if (stderr) output.appendLine(stderr.trim());
      if (err) {
        vscode.window.showErrorMessage(`HoneyScript ${title} failed — see Output panel.`);
      } else {
        vscode.window.showInformationMessage(`HoneyScript: ${title} succeeded!`);
      }
    });
  }

  async function startServerTerminal(watchMode) {
    const editor = vscode.window.activeTextEditor;
    if (!editor) {
      vscode.window.showWarningMessage("Open a .hny or .htmp file to serve.");
      return;
    }
    if (editor.document.isDirty) await editor.document.save();
    const cli = resolveCliPath(editor.document.uri);
    const rawPort = Number(vscode.workspace.getConfiguration("honeyscript").get("servePort", 8080));
    const port = Number.isInteger(rawPort) && rawPort >= 1 && rawPort <= 65535 ? rawPort : 8080;
    const filePath = editor.document.uri.fsPath;
    const shellArgs = ["serve", filePath, "--port", String(port)];
    if (watchMode) shellArgs.push("--watch");
    const term = vscode.window.createTerminal({
      name: watchMode ? "HoneyScript Dev Server (--watch)" : "HoneyScript Server",
      shellPath: cli,
      shellArgs,
      cwd: path.dirname(filePath)
    });
    term.show();
  }

  context.subscriptions.push(
    vscode.commands.registerCommand("honeyscript.runFile", () => execHoney(["run"], "Run")),
    vscode.commands.registerCommand("honeyscript.checkFile", () => {
      const editor = vscode.window.activeTextEditor;
      if (editor) {
        if (lspClient.ready) lspClient.didChange(editor.document);
        else runFallbackDiagnostics(editor.document, diagCollection);
      }
      execHoney(["check"], "Check");
    }),
    vscode.commands.registerCommand("honeyscript.formatFile", async () => {
      await vscode.commands.executeCommand("editor.action.formatDocument");
    }),
    vscode.commands.registerCommand("honeyscript.testFile", () => execHoney(["test"], "Test Suite")),
    vscode.commands.registerCommand("honeyscript.evalFile", () => execHoney(["eval"], "Eval Suite")),
    vscode.commands.registerCommand("honeyscript.hashFile", async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) {
        vscode.window.showWarningMessage("Open a .hny or .htmp file first.");
        return;
      }
      if (editor.document.isDirty) await editor.document.save();
      const cli = resolveCliPath(editor.document.uri);
      execFile(cli, ["hash", editor.document.uri.fsPath], { timeout: 8000 }, async (err, stdout) => {
        if (err || !stdout) {
          vscode.window.showErrorMessage("HoneyScript: Failed to compute SRI hash.");
          return;
        }
        const firstLine = stdout.split(/\r?\n/)[0].trim();
        await vscode.env.clipboard.writeText(firstLine);
        vscode.window.showInformationMessage(`Copied to clipboard: ${firstLine}`);
      });
    }),
    vscode.commands.registerCommand("honeyscript.buildWeb", () =>
      execHoney(["build", "--web"], "Web Build (--web)")
    ),
    vscode.commands.registerCommand("honeyscript.buildZeroJs", () =>
      execHoney(["build", "--web", "--zero-js"], "Zero-JS Static Build (--web --zero-js)")
    ),
    vscode.commands.registerCommand("honeyscript.buildEmail", () =>
      execHoney(["build", "--email"], "HTML Email Build (--email)")
    ),
    vscode.commands.registerCommand("honeyscript.buildExe", () =>
      execHoney(["build", "--exe"], "Standalone Executable (--exe)")
    ),
    vscode.commands.registerCommand("honeyscript.buildNative", () =>
      execHoney(["build", "--native"], "Native Binary Build (--native)")
    ),
    vscode.commands.registerCommand("honeyscript.serveApp", () => startServerTerminal(false)),
    vscode.commands.registerCommand("honeyscript.serveWatch", () => startServerTerminal(true)),
    vscode.commands.registerCommand("honeyscript.restartLsp", async () => {
      const uri = vscode.window.activeTextEditor?.document?.uri;
      const ok = await lspClient.restart(uri);
      if (ok) {
        vscode.window.showInformationMessage("HoneyScript: Native Rust `honey lsp` restarted.");
      } else {
        vscode.window.showWarningMessage("HoneyScript: `honey` CLI not found on PATH — using built-in JS IntelliSense.");
      }
    })
  );
}

function deactivate() {
  if (globalLspClient) {
    globalLspClient.stop();
    globalLspClient = null;
  }
}

module.exports = { activate, deactivate };
