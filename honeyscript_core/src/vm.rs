use crate::ast::{
    ArrayMutOp, AssignOp, BinOp, ChannelOpKind, Expr, ExternDecl, HoneyDocument, HtmlNode,
    RouteDecl, Stmt, StructDecl, UnaryOp,
};
use crate::bridges::{device_call, ComputeKernelDecl, WasmModule};
use crate::bytecode::{compile_fn_to_bytecode, run_bytecode, BytecodeChunk};
use crate::concurrency::{HoneyChannel, SpawnedTask, SupervisorDecl};
use crate::crypto::{base64_encode, sha256_hex, verify_integrity};
use crate::db::HoneyDb;
use crate::dom::{HoneyDom, NodeId};
use crate::drivers::{pg_execute_query, redis_execute, PgConnConfig};
use crate::gfx::{self, ShaderDecl};
use crate::ml::{self, AgentDecl, ModelDecl, Tensor, ToolDecl};
use crate::realtime::UploadedFile;
use crate::stdlib;
use crate::parser::{
    parse_expr, parse_honey_document, parse_html_fragment, parse_style_block, ParseError,
};
use crate::security::{
    resolve_confined_path, validate_slot_name, SandboxPolicy, MAX_CALL_DEPTH, MAX_DOM_NODES,
    MAX_INCLUDE_DEPTH, MAX_LOOP_ITERS, MAX_MOUNT_DEPTH, MAX_SIGNAL_DEPTH, MAX_TIMERS,
    MAX_VM_STEPS,
};
use crate::value::{HoneyType, HoneyValue};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Action emitted by the HoneyScript VM to the host engine (Web, Email, Native Binary, 3D World, CLI).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostCommand {
    pub command: String,
    pub target_node: Option<NodeId>,
    pub target_id: Option<String>,
    pub value: HoneyValue,
}

/// Pluggable host interface so `honeyscript_core` works in 3D Worlds, UI apps, Web servers, and CLI!
pub trait HoneyHost {
    fn on_command(&mut self, cmd: HostCommand);
}

/// Default in-memory host that records all logs, notifications, audio triggers, and commands.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct MemoryHost {
    pub logs: Vec<String>,
    pub commands: Vec<HostCommand>,
    pub last_json_reply: Option<serde_json::Value>,
    pub sent_messages: Vec<(String, HoneyValue)>,
}

impl HoneyHost for MemoryHost {
    fn on_command(&mut self, cmd: HostCommand) {
        match cmd.command.as_str() {
            "say" | "notify" | "print" | "log" => {
                self.logs.push(cmd.value.to_display_string());
            }
            "reply-json" => {
                let j = cmd.value.to_json();
                self.logs.push(format!("[JSON] {}", j));
                self.last_json_reply = Some(j);
            }
            _ => {}
        }
        self.commands.push(cmd);
    }
}

#[derive(Debug, Clone)]
struct EventListener {
    owner_node: Option<NodeId>,
    scope_id: Option<usize>,
    target_selector: Option<String>,
    event: String,
    body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
struct ScheduledTimer {
    remaining: f64,
    interval: Option<f64>,
    owner_node: Option<NodeId>,
    scope_id: Option<usize>,
    body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
struct FnRecord {
    params: Vec<String>,
    body: Vec<Stmt>,
    scope_id: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ComponentScope {
    pub id: usize,
    pub root_uid: NodeId,
    pub vars: BTreeMap<String, HoneyValue>,
    pub var_types: BTreeMap<String, HoneyType>,
    pub constants: BTreeSet<String>,
    functions: BTreeMap<String, FnRecord>,
}

#[derive(Debug, Clone)]
struct EachBinding {
    container_uid: NodeId,
    item_var: String,
    list_var: String,
    template_children: Vec<HtmlNode>,
    scope_id: Option<usize>,
}

#[derive(Debug, Clone)]
struct IfBinding {
    node_uid: NodeId,
    cond_expr: Expr,
    scope_id: Option<usize>,
}

#[derive(Debug, Clone)]
struct InputBinding {
    node_uid: NodeId,
    var_name: String,
    scope_id: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchDecl {
    pub uid: NodeId,
    pub id: Option<String>,
    pub url: String,
    pub into: String,
}

#[derive(Debug, Clone)]
enum ExecFlow {
    Continue,
    Return(HoneyValue),
    Throw(String),
}

const CSS_DISPLAY_KEYWORDS: &[&str] = &[
    "block",
    "inline",
    "inline-block",
    "flex",
    "inline-flex",
    "grid",
    "inline-grid",
    "none",
    "contents",
    "table",
    "table-row",
    "table-cell",
    "list-item",
    "flow-root",
];

/// C#-style runtime typed record schema declared via `<type name="User" id="int" email="string" />`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeSchema {
    pub name: String,
    pub fields: Vec<(String, HoneyType)>,
}

/// Real line-by-line execution trace step captured by the Rust VM step debugger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugStep {
    pub step: usize,
    pub line: usize,
    pub kind: String,
    pub hit_breakpoint: bool,
    pub changes: BTreeMap<String, (String, String)>,
}

/// Live HoneyScript (HTSL) v2.4 Virtual Machine + Reactive DOM Engine.
#[derive(Debug, Clone)]
pub struct HoneyRuntime {
    pub imports: Vec<String>,
    pub dom: HoneyDom,
    pub state: BTreeMap<String, HoneyValue>,
    pub var_types: BTreeMap<String, HoneyType>,
    pub constants: BTreeSet<String>,
    pub defines: BTreeMap<String, HtmlNode>,
    pub routes: Vec<RouteDecl>,
    pub structs: BTreeMap<String, StructDecl>,
    pub type_schemas: BTreeMap<String, TypeSchema>,
    pub externs: Vec<ExternDecl>,
    pub fetches: Vec<FetchDecl>,
    pub file_handles: BTreeMap<String, PathBuf>,
    pub databases: BTreeMap<String, HoneyDb>,
    pub models: BTreeMap<String, ModelDecl>,
    pub tools: BTreeMap<String, ToolDecl>,
    pub agents: BTreeMap<String, AgentDecl>,
    pub shaders: BTreeMap<String, ShaderDecl>,
    pub channels: BTreeMap<String, HoneyChannel>,
    pub tasks: Arc<Mutex<BTreeMap<u64, SpawnedTask>>>,
    next_task_id: u64,
    pub supervisors: BTreeMap<String, SupervisorDecl>,
    pub bytecode_cache: BTreeMap<String, BytecodeChunk>,
    pub wasm_modules: BTreeMap<String, WasmModule>,
    pub compute_kernels: BTreeMap<String, ComputeKernelDecl>,
    pub redis_conns: BTreeMap<String, (String, Option<String>)>,
    pub pg_conns: BTreeMap<String, PgConnConfig>,
    pub socket_routes: Vec<(String, String)>,
    pub stream_routes: Vec<(String, String)>,
    pub ws_outbox: Vec<String>,
    pub sse_outbox: Vec<(Option<String>, String)>,
    pub uploaded_files: Vec<UploadedFile>,
    pub allow_device: bool,
    pub watched_files: Vec<PathBuf>,
    pub component_scopes: Vec<ComponentScope>,
    pub saves: BTreeMap<String, BTreeMap<String, HoneyValue>>,
    pub save_dir: Option<PathBuf>,
    pub errors: Vec<String>,
    pub host: MemoryHost,
    pub sandbox: SandboxPolicy,
    pub allow_proc: bool,
    pub debug_enabled: bool,
    pub debug_breakpoints: BTreeSet<usize>,
    pub debug_trace: Vec<DebugStep>,
    pub base_dir: Option<PathBuf>,
    functions: BTreeMap<String, FnRecord>,
    listeners: Vec<EventListener>,
    timers: Vec<ScheduledTimer>,
    each_bindings: Vec<EachBinding>,
    if_bindings: Vec<IfBinding>,
    input_bindings: Vec<InputBinding>,
    locals: Vec<BTreeMap<String, HoneyValue>>,
    active_scope: Option<usize>,
    include_stack: Vec<PathBuf>,
    call_depth: usize,
    mount_depth: usize,
    signal_depth: usize,
    vm_steps: usize,
    rng_state: u64,
}

impl Default for HoneyRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl HoneyRuntime {
    pub fn new() -> Self {
        Self {
            imports: Vec::new(),
            dom: HoneyDom::new(),
            state: BTreeMap::new(),
            var_types: BTreeMap::new(),
            constants: BTreeSet::new(),
            defines: BTreeMap::new(),
            routes: Vec::new(),
            structs: BTreeMap::new(),
            type_schemas: BTreeMap::new(),
            externs: Vec::new(),
            fetches: Vec::new(),
            file_handles: BTreeMap::new(),
            databases: BTreeMap::new(),
            models: BTreeMap::new(),
            tools: BTreeMap::new(),
            agents: BTreeMap::new(),
            shaders: BTreeMap::new(),
            channels: BTreeMap::new(),
            tasks: Arc::new(Mutex::new(BTreeMap::new())),
            next_task_id: 1,
            supervisors: BTreeMap::new(),
            bytecode_cache: BTreeMap::new(),
            wasm_modules: BTreeMap::new(),
            compute_kernels: BTreeMap::new(),
            redis_conns: BTreeMap::new(),
            pg_conns: BTreeMap::new(),
            socket_routes: Vec::new(),
            stream_routes: Vec::new(),
            ws_outbox: Vec::new(),
            sse_outbox: Vec::new(),
            uploaded_files: Vec::new(),
            allow_device: false,
            watched_files: Vec::new(),
            component_scopes: Vec::new(),
            saves: BTreeMap::new(),
            save_dir: None,
            errors: Vec::new(),
            host: MemoryHost::default(),
            sandbox: SandboxPolicy::default(),
            allow_proc: false,
            debug_enabled: false,
            debug_breakpoints: BTreeSet::new(),
            debug_trace: Vec::new(),
            base_dir: None,
            functions: BTreeMap::new(),
            listeners: Vec::new(),
            timers: Vec::new(),
            each_bindings: Vec::new(),
            if_bindings: Vec::new(),
            input_bindings: Vec::new(),
            locals: Vec::new(),
            active_scope: None,
            include_stack: Vec::new(),
            call_depth: 0,
            mount_depth: 0,
            signal_depth: 0,
            vm_steps: 0,
            rng_state: 0x5EED_C0DE_1337_55AA,
        }
    }

    pub fn set_sandbox(&mut self, policy: SandboxPolicy) {
        self.sandbox = policy;
    }

    /// Returns true if `var_name` is bound to a currently visible `<input bind="...">`.
    pub fn is_visible_bound_var(&self, var_name: &str) -> bool {
        let key = Self::canonical_var(var_name);
        self.input_bindings.iter().any(|b| {
            b.var_name == key && self.dom.get(b.node_uid).map(|n| n.visible).unwrap_or(false)
        })
    }

    /// Returns true if `uid` refers to a currently visible `<button>` element in the live DOM.
    pub fn is_visible_button_uid(&self, uid: NodeId) -> bool {
        self.dom
            .get(uid)
            .map(|n| n.visible && n.tag.eq_ignore_ascii_case("button"))
            .unwrap_or(false)
    }

    /// Returns true if `uid` refers to a currently visible `<form>` element in the live DOM.
    pub fn is_visible_form_uid(&self, uid: NodeId) -> bool {
        self.dom
            .get(uid)
            .map(|n| n.visible && n.tag.eq_ignore_ascii_case("form"))
            .unwrap_or(false)
    }

    /// Evaluates a standalone HTML+ expression string against the live VM state.
    pub fn eval_expr_str(&mut self, expr_src: &str) -> Result<HoneyValue, String> {
        let expr = parse_expr(expr_src).map_err(|e| e.to_string())?;
        self.eval_expr(&expr, None)
    }

    /// Invokes a built-in or user `<function>`/`<fn>` cleanly from host/test code.
    pub fn call_fn_public(
        &mut self,
        name: &str,
        args: Vec<HoneyValue>,
    ) -> Result<HoneyValue, String> {
        self.call_fn(name, args, None)
    }

    /// Validates all descendant `<input>`, `<textarea>`, and `<select>` fields inside `selector`
    /// against declarative HTML5 validation attributes (`required`, `type="email"`, `type="url"`,
    /// `type="number"`, `minlength`, `maxlength`, `min`, `max`).
    pub fn validate_form_selector(&self, selector: &str) -> Result<(), String> {
        let uids = self.dom.query(selector, None);
        let Some(&form_uid) = uids.first() else {
            return Err(format!("Form '{}' not found.", selector));
        };
        let mut fields = Vec::new();
        self.collect_descendant_uids(form_uid, &mut fields);
        for uid in fields {
            let Some(node) = self.dom.get(uid) else {
                continue;
            };
            if !node.visible {
                continue;
            }
            let tl = node.tag.to_ascii_lowercase();
            if !matches!(tl.as_str(), "input" | "textarea" | "select") {
                continue;
            }
            let label = node
                .attrs
                .get("name")
                .or_else(|| node.attrs.get("id"))
                .or_else(|| node.raw_attrs.get("bind"))
                .map(|s| s.trim_start_matches('$').to_string())
                .unwrap_or_else(|| "field".to_string());

            let val_str = if let Some(bind_raw) = node.raw_attrs.get("bind").or_else(|| node.attrs.get("bind")) {
                let k = Self::canonical_var(bind_raw);
                self.get_var(&k)
                    .map(|v| v.to_display_string())
                    .unwrap_or_default()
            } else {
                node.attrs.get("value").cloned().unwrap_or_default()
            };
            let trimmed = val_str.trim();

            let is_required = node.attrs.get("required").map(|v| !v.eq_ignore_ascii_case("false")).unwrap_or(false);
            if is_required && trimmed.is_empty() {
                return Err(format!("{} is required.", label));
            }
            if trimmed.is_empty() {
                continue;
            }
            if let Some(ty) = node.attrs.get("type") {
                match ty.to_ascii_lowercase().as_str() {
                    "email" => {
                        if !is_valid_email(trimmed) {
                            return Err(format!("{} must be a valid email address.", label));
                        }
                    }
                    "url" => {
                        if !is_valid_http_url(trimmed) {
                            return Err(format!("{} must be a valid http(s) URL.", label));
                        }
                    }
                    "number" => {
                        let Ok(num) = trimmed.parse::<f64>() else {
                            return Err(format!("{} must be a valid number.", label));
                        };
                        if let Some(min_v) = node.attrs.get("min").and_then(|s| s.parse::<f64>().ok()) {
                            if num < min_v {
                                return Err(format!("{} must be at least {}.", label, min_v));
                            }
                        }
                        if let Some(max_v) = node.attrs.get("max").and_then(|s| s.parse::<f64>().ok()) {
                            if num > max_v {
                                return Err(format!("{} must be at most {}.", label, max_v));
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(minl) = node.attrs.get("minlength").and_then(|s| s.parse::<usize>().ok()) {
                if trimmed.chars().count() < minl {
                    return Err(format!("{} must be at least {} characters.", label, minl));
                }
            }
            if let Some(maxl) = node.attrs.get("maxlength").and_then(|s| s.parse::<usize>().ok()) {
                if trimmed.chars().count() > maxl {
                    return Err(format!("{} must be at most {} characters.", label, maxl));
                }
            }
        }
        Ok(())
    }

    fn collect_descendant_uids(&self, uid: NodeId, out: &mut Vec<NodeId>) {
        if let Some(n) = self.dom.get(uid) {
            for &cid in &n.children {
                out.push(cid);
                self.collect_descendant_uids(cid, out);
            }
        }
    }

    /// Compiles and boots a `.hny` or `.htmp` source string into a live DOM + reactive VM.
    pub fn from_source(src: &str) -> Result<Self, ParseError> {
        Self::from_source_with_policy(src, None, SandboxPolicy::default())
    }

    /// Compiles and boots a `.hny`/`.htmp` source string resolving `<link rel="include">` files confined to `base_dir`.
    pub fn from_source_with_base(src: &str, base_dir: Option<&Path>) -> Result<Self, ParseError> {
        Self::from_source_with_policy(src, base_dir, SandboxPolicy::default())
    }

    /// Compiles and boots a `.hny`/`.htmp` source string under an explicit `SandboxPolicy`.
    pub fn from_source_with_policy(
        src: &str,
        base_dir: Option<&Path>,
        sandbox: SandboxPolicy,
    ) -> Result<Self, ParseError> {
        let doc = parse_honey_document(src)?;
        let mut rt = Self::new();
        rt.sandbox = sandbox;
        rt.base_dir = base_dir.map(|p| p.to_path_buf());
        rt.load_document(&doc);
        Ok(rt)
    }

    /// Loads and boots a `.hny`/`.htmp` file from disk under the default `ProjectConfined` sandbox.
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        Self::from_file_with_policy(path, SandboxPolicy::default())
    }

    /// Loads and boots a `.hny`/`.htmp` file from disk under an explicit `SandboxPolicy`.
    pub fn from_file_with_policy<P: AsRef<Path>>(
        path: P,
        sandbox: SandboxPolicy,
    ) -> Result<Self, String> {
        let p = path.as_ref();
        let src = std::fs::read_to_string(p)
            .map_err(|e| format!("Failed to read '{}': {}", p.display(), e))?;
        let base = p.parent().map(|d| d.to_path_buf());
        let doc = parse_honey_document(&src).map_err(|e| e.to_string())?;
        let mut rt = Self::new();
        rt.sandbox = sandbox;
        rt.base_dir = base;
        if let Ok(canon) = std::fs::canonicalize(p) {
            rt.include_stack.push(canon);
        }
        rt.load_document(&doc);
        Ok(rt)
    }

    pub fn load_document(&mut self, doc: &HoneyDocument) {
        self.imports = doc.imports.clone();
        for s in &doc.structs {
            self.structs.insert(s.name.clone(), s.clone());
        }
        self.externs.extend(doc.externs.clone());
        self.routes.extend(doc.routes.clone());

        let mut deferred_styles: Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)> = Vec::new();
        for root in &doc.roots {
            self.mount_html_recursive(root, None, None, &mut deferred_styles);
        }

        // 1. Run top-level `<style>` blocks first (registers @state, @fn, selectors, CSS pseudo-events)
        let top_stmts = doc.style_blocks.clone();
        self.run_stmts_checked(&top_stmts, None, None);

        // 2. Run deferred element inline `style="..."` and nested `<style>` blocks
        for (uid, scope_id, stmts) in deferred_styles {
            self.run_stmts_checked(&stmts, uid, scope_id);
        }

        // 3. Evaluate reactive `if="..."` conditions, `<each>` lists, and `$var` interpolations
        self.refresh_reactive_dom();

        // 4. Fire `body:load` and legacy `@on(start)` listeners automatically!
        self.trigger_global_event("load");
        self.trigger_global_event("start");
    }

    fn mount_html_recursive(
        &mut self,
        node: &HtmlNode,
        parent: Option<NodeId>,
        scope_id: Option<usize>,
        deferred: &mut Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)>,
    ) {
        if self.mount_depth >= MAX_MOUNT_DEPTH {
            self.errors.push(format!(
                "Security error: component/DOM recursion depth exceeded ({}).",
                MAX_MOUNT_DEPTH
            ));
            return;
        }
        if self.dom.nodes.len() >= MAX_DOM_NODES {
            self.errors.push(format!(
                "Security error: maximum DOM node limit exceeded ({}).",
                MAX_DOM_NODES
            ));
            return;
        }
        self.mount_depth += 1;
        self.mount_html_recursive_inner(node, parent, scope_id, deferred);
        self.mount_depth -= 1;
    }

    fn mount_html_recursive_inner(
        &mut self,
        node: &HtmlNode,
        parent: Option<NodeId>,
        scope_id: Option<usize>,
        deferred: &mut Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)>,
    ) {
        let tag_lower = node.tag.to_ascii_lowercase();

        // 0. Native PHP passthrough node (`<?php ... ?>` / `<?= ... ?>`): store verbatim, never interpolate `$var`!
        if tag_lower == "__php__" {
            let uid = self.dom.insert_html_node_scoped(node, parent, scope_id);
            if let Some(dn) = self.dom.get_mut(uid) {
                dn.text = node.text.clone();
                dn.raw_text.clear();
            }
            return;
        }

        // 1. Native `<link rel="include|html+|honey" href="./file.hny|.htmp" integrity="sha256-..." />`
        if tag_lower == "link" {
            let rel = node
                .attrs
                .get("rel")
                .map(|r| r.to_ascii_lowercase())
                .unwrap_or_default();
            let integrity = node.attrs.get("integrity").map(|s| s.as_str());
            if let Some(href) = node.attrs.get("href") {
                if rel == "honey" || rel == "include" || rel == "html+" || rel == "htmp" {
                    self.mount_linked_honey(href, integrity, parent, scope_id, deferred);
                    return;
                } else if rel == "stylesheet" {
                    self.mount_linked_stylesheet(href, integrity, scope_id, deferred);
                    return;
                } else if rel == "native" {
                    // Systems native library link — record in imports/metadata
                    self.imports.push(format!("native:{}", href));
                    return;
                }
            }
        }

        // 1a. v2.4 Namespaced Module Import: `<import from="./auth.hny" as="auth" integrity="sha256-..." />`
        if tag_lower == "import" {
            let from = node
                .attrs
                .get("from")
                .or_else(|| node.attrs.get("href"))
                .map(|s| s.as_str());
            let alias = node.attrs.get("as").map(|s| s.as_str()).unwrap_or("");
            let integrity = node.attrs.get("integrity").map(|s| s.as_str());
            if let Some(href) = from {
                self.mount_imported_module(href, alias, integrity);
            }
            return;
        }

        // 1ab. v2.5 Native WebAssembly Module Import: `<import-wasm from="./fast.wasm" as="fast" integrity="sha256-..." />`
        if tag_lower == "import-wasm" {
            let from = node
                .attrs
                .get("from")
                .or_else(|| node.attrs.get("href"))
                .map(|s| s.as_str());
            let alias = node.attrs.get("as").map(|s| s.as_str()).unwrap_or("");
            let integrity = node.attrs.get("integrity").map(|s| s.as_str());
            if let Some(href) = from {
                self.mount_wasm_module(href, alias, integrity);
            }
            return;
        }

        // 1ac. v2.5 Go-Style Multi-Core Channel: `<channel id="jobs" capacity="64" />`
        if tag_lower == "channel" {
            if let Some(id) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let key = Self::canonical_var(id);
                let cap = node
                    .attrs
                    .get("capacity")
                    .or_else(|| node.attrs.get("cap"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(64);
                self.channels.insert(key.clone(), HoneyChannel::new(cap));
                self.declare_var(
                    &key,
                    HoneyValue::Text(format!("chan:{}", key)),
                    HoneyType::String,
                    true,
                    scope_id,
                );
            }
            return;
        }

        // 1ad. v2.5 Elixir-Style Worker Supervisor: `<supervisor id="sup" fn="worker" restarts="3" />`
        if tag_lower == "supervisor" {
            if let Some(id) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let key = Self::canonical_var(id);
                let fn_name = node
                    .attrs
                    .get("fn")
                    .or_else(|| node.attrs.get("worker"))
                    .cloned()
                    .unwrap_or_else(|| key.clone());
                let max_restarts = node
                    .attrs
                    .get("restarts")
                    .or_else(|| node.attrs.get("max-restarts"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(3)
                    .clamp(0, 64);
                let sup = SupervisorDecl {
                    id: key.clone(),
                    fn_name,
                    max_restarts,
                    restarts_used: 0,
                    last_error: None,
                    status: "ready".into(),
                };
                self.supervisors.insert(key.clone(), sup);
                self.declare_var(
                    &key,
                    HoneyValue::Text(format!("supervisor:{}", key)),
                    HoneyType::String,
                    true,
                    scope_id,
                );
            }
            return;
        }

        // 1ae. v2.5 Native RFC 6455 WebSocket Endpoint: `<socket path="/ws" id="chat" />`
        if tag_lower == "socket" {
            if let Some(path) = node.attrs.get("path") {
                let id = node
                    .attrs
                    .get("id")
                    .or_else(|| node.attrs.get("name"))
                    .cloned()
                    .unwrap_or_else(|| "ws".into());
                self.socket_routes.push((path.clone(), id.clone()));
                // Also mount a hidden DOM node with that id so `#chat:message` / `#chat:connect` selectors match!
                let mut shell = node.clone();
                shell.attrs.entry("id".into()).or_insert(id);
                let _ = self.dom.insert_html_node_scoped(&shell, parent, scope_id);
                return;
            }
        }

        // 1af. v2.5 Native Server-Sent Events Stream: `<stream path="/events" id="feed" />`
        if tag_lower == "stream" {
            if let Some(path) = node.attrs.get("path") {
                let id = node
                    .attrs
                    .get("id")
                    .or_else(|| node.attrs.get("name"))
                    .cloned()
                    .unwrap_or_else(|| "sse".into());
                self.stream_routes.push((path.clone(), id.clone()));
                let mut shell = node.clone();
                shell.attrs.entry("id".into()).or_insert(id);
                let _ = self.dom.insert_html_node_scoped(&shell, parent, scope_id);
                return;
            }
        }

        // 1ag. v2.5 Parallel GPU Compute Kernel: `<compute id="k" workgroup="64" op="scale">...</compute>`
        if tag_lower == "compute" {
            let id = node
                .attrs
                .get("id")
                .or_else(|| node.attrs.get("name"))
                .cloned()
                .unwrap_or_else(|| format!("compute_{}", self.compute_kernels.len() + 1));
            let key = Self::canonical_var(&id);
            let workgroup_size = node
                .attrs
                .get("workgroup")
                .or_else(|| node.attrs.get("workgroup-size"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(64)
                .clamp(1, 1024);
            let op = node.attrs.get("op").cloned().unwrap_or_else(|| "scale".into());
            let decl = ComputeKernelDecl {
                id: key.clone(),
                workgroup_size,
                wgsl_source: node.text.clone(),
                op,
            };
            if let Err(e) = decl.validate() {
                self.errors.push(e);
            }
            self.compute_kernels.insert(key.clone(), decl);
            self.declare_var(
                &key,
                HoneyValue::Text(format!("compute:{}", key)),
                HoneyType::String,
                true,
                scope_id,
            );
            return;
        }

        // 1aa. v2.4 C#-Style Typed Schema: `<type name="User" id="int" email="string" active="bool" />`
        if tag_lower == "type" || tag_lower == "schema" {
            let has_name_attr = node.attrs.contains_key("name");
            if let Some(tname) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                let mut fields = Vec::new();
                for attr_name in &node.attr_order {
                    if attr_name == "name" || attr_name == "scope" || (!has_name_attr && attr_name == "id") {
                        continue;
                    }
                    if let Some(spec) = node.attrs.get(attr_name) {
                        fields.push((attr_name.clone(), HoneyType::parse_spec(spec)));
                    }
                }
                self.type_schemas.insert(
                    tname.clone(),
                    TypeSchema {
                        name: tname.clone(),
                        fields,
                    },
                );
            }
            return;
        }

        // 1b. `<test>` and `<eval>` blocks are stripped at runtime (executed by `honey test` / `honey eval`).
        if tag_lower == "test" || tag_lower == "eval" {
            return;
        }

        // 1d. HoneyScript AI/ML `<tensor id="w" shape="2,2" values="1,2,3,4" />`
        if tag_lower == "tensor" {
            if let Some(name) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let raw_vals = node
                    .attrs
                    .get("values")
                    .or_else(|| node.attrs.get("data"))
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let raw_shape = node.attrs.get("shape").map(|s| s.as_str());
                let tensor_res = if !raw_vals.trim().is_empty() {
                    ml::parse_csv_f64(&self.interpolate_string(raw_vals)).and_then(|vals| {
                        let shape = match raw_shape {
                            Some(sh) if !sh.trim().is_empty() => ml::parse_shape(&self.interpolate_string(sh))?,
                            _ => vec![vals.len()],
                        };
                        Tensor::from_shape_and_data(shape, vals)
                    })
                } else if let Some(sh) = raw_shape {
                    let fill = node.attrs.get("fill").map(|s| s.as_str()).unwrap_or("zeros");
                    ml::parse_shape(&self.interpolate_string(sh)).and_then(|shape| {
                        if fill.eq_ignore_ascii_case("ones") {
                            Tensor::ones(shape)
                        } else {
                            Tensor::zeros(shape)
                        }
                    })
                } else {
                    Err(format!("Tensor '{}' requires `values` or `shape`.", name))
                };
                match tensor_res {
                    Ok(t) => {
                        let key = Self::canonical_var(name);
                        self.declare_var(&key, t.to_honey_value(), HoneyType::Any, false, scope_id);
                    }
                    Err(e) => self.errors.push(e),
                }
            }
            return;
        }

        // 1e. HoneyScript AI `<model id="llm" provider="local" name="honey-local-v1" max-tokens="1024" />`
        if tag_lower == "model" {
            if let Some(id) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let key = Self::canonical_var(id);
                let provider = node.attrs.get("provider").cloned().unwrap_or_else(|| "local".into());
                let model_name = node.attrs.get("name").cloned().unwrap_or_else(|| key.clone());
                let endpoint = node.attrs.get("endpoint").cloned().unwrap_or_default();
                let max_tokens = node
                    .attrs
                    .get("max-tokens")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(4096)
                    .clamp(16, 1_000_000);
                self.models.insert(
                    key.clone(),
                    ModelDecl {
                        id: key.clone(),
                        provider,
                        name: model_name,
                        endpoint,
                        max_tokens,
                        tokens_used: 0,
                    },
                );
                self.declare_var(
                    &key,
                    HoneyValue::Text(format!("model:{}", key)),
                    HoneyType::String,
                    true,
                    scope_id,
                );
            }
            return;
        }

        // 1f. HoneyScript AI `<tool name="search" fn="lookup" desc="..." />`
        if tag_lower == "tool" {
            if let Some(name) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                let fn_name = node
                    .attrs
                    .get("fn")
                    .or_else(|| node.attrs.get("function"))
                    .cloned()
                    .unwrap_or_else(|| name.clone());
                let description = node
                    .attrs
                    .get("desc")
                    .or_else(|| node.attrs.get("description"))
                    .cloned()
                    .unwrap_or_default();
                self.tools.insert(
                    Self::canonical_var(name),
                    ToolDecl {
                        name: name.clone(),
                        fn_name,
                        description,
                    },
                );
            }
            return;
        }

        // 1g. HoneyScript AI `<agent id="bot" model="$llm" tools="lookup" max-turns="6" system="..." />`
        if tag_lower == "agent" {
            if let Some(id) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let key = Self::canonical_var(id);
                let model_raw = node.attrs.get("model").cloned().unwrap_or_default();
                let model_id = Self::canonical_var(model_raw.trim_start_matches('$').trim_start_matches("model:"));
                let tools: Vec<String> = node
                    .attrs
                    .get("tools")
                    .map(|t| {
                        t.split(',')
                            .map(|s| Self::canonical_var(s.trim()))
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let max_turns = node
                    .attrs
                    .get("max-turns")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(6)
                    .clamp(1, 64);
                let system = node.attrs.get("system").cloned().unwrap_or_default();
                self.agents.insert(
                    key.clone(),
                    AgentDecl {
                        id: key.clone(),
                        model_id,
                        tools,
                        max_turns,
                        system,
                    },
                );
                self.declare_var(
                    &key,
                    HoneyValue::Text(format!("agent:{}", key)),
                    HoneyType::String,
                    true,
                    scope_id,
                );
            }
            return;
        }

        // 1h. HoneyScript GPU `<shader id="neon-pbr" stage="fragment" target="wgsl">...</shader>`
        if tag_lower == "shader" {
            let id = node
                .attrs
                .get("id")
                .or_else(|| node.attrs.get("name"))
                .cloned()
                .unwrap_or_else(|| format!("shader_{}", self.shaders.len() + 1));
            let key = Self::canonical_var(&id);
            let stage = node.attrs.get("stage").cloned().unwrap_or_else(|| "fragment".into());
            let target = node.attrs.get("target").cloned().unwrap_or_else(|| "wgsl".into());
            let decl = ShaderDecl {
                id: key.clone(),
                stage,
                target,
                source: node.text.clone(),
            };
            if let Err(e) = decl.validate() {
                self.errors.push(e);
            }
            let val = decl.to_honey_value();
            self.shaders.insert(key.clone(), decl);
            self.declare_var(&key, val, HoneyType::Any, true, scope_id);
            return;
        }

        // 1c. `<db id="store" src="./app.hdb" />` zero-dependency embedded ACID database!
        if tag_lower == "db" {
            if let Some(name) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let raw_src = node
                    .attrs
                    .get("src")
                    .or_else(|| node.attrs.get("path"))
                    .map(|s| s.as_str())
                    .unwrap_or(":memory:");
                let interp_src = self.interpolate_string(raw_src);
                let db_path = if interp_src.trim().is_empty() || interp_src.trim() == ":memory:" {
                    None
                } else {
                    match self.sandbox {
                        SandboxPolicy::Unrestricted => {
                            let p = Path::new(&interp_src);
                            if p.is_absolute() {
                                Some(p.to_path_buf())
                            } else if let Some(ref base) = self.base_dir {
                                Some(base.join(p))
                            } else {
                                Some(p.to_path_buf())
                            }
                        }
                        SandboxPolicy::ProjectConfined { .. } | SandboxPolicy::Sandboxed => {
                            if let Some(ref base) = self.base_dir {
                                match resolve_confined_path(base, &interp_src) {
                                    Ok(p) => Some(p),
                                    Err(e) => {
                                        self.errors.push(e);
                                        return;
                                    }
                                }
                            } else {
                                None
                            }
                        }
                    }
                };
                match HoneyDb::open(db_path) {
                    Ok(db) => {
                        let key = Self::canonical_var(name);
                        self.databases.insert(key.clone(), db);
                        self.declare_var(
                            &key,
                            HoneyValue::Text(format!("db:{}", key)),
                            HoneyType::String,
                            true,
                            scope_id,
                        );
                    }
                    Err(e) => self.errors.push(e),
                }
            }
            return;
        }

        // 2. `<var ... />` and `<const ... />` strict typed declarations!
        if tag_lower == "var" || tag_lower == "const" {
            let is_const = tag_lower == "const";
            let explicit_type = node.attrs.get("type").map(|s| s.as_str()).or_else(|| {
                node.attrs.get("simd").map(|s| s.as_str())
            });
            let force_global = node
                .attrs
                .get("scope")
                .map(|s| s.eq_ignore_ascii_case("global"))
                .unwrap_or(false);
            let target_scope = if force_global { None } else { scope_id };
            let prev_scope = self.active_scope;
            self.active_scope = scope_id;

            for attr_name in &node.attr_order {
                if matches!(
                    attr_name.as_str(),
                    "type" | "scope" | "atomic" | "simd" | "id" | "class" | "readonly"
                ) {
                    continue;
                }
                if let Some(raw_val) = node.attrs.get(attr_name) {
                    let interp = self.interpolate_string(raw_val);
                    let (val, ty) = HoneyValue::parse_typed_attr(&interp, explicit_type);
                    let key = Self::canonical_var(attr_name);
                    let readonly_attr = node.attrs.contains_key("readonly");
                    self.declare_var(&key, val, ty, is_const || readonly_attr, target_scope);
                }
            }
            self.active_scope = prev_scope;
            return;
        }

        // 3. `<array crew="Veronica, Leon, Bryce" />`
        if tag_lower == "array" {
            let force_global = node
                .attrs
                .get("scope")
                .map(|s| s.eq_ignore_ascii_case("global"))
                .unwrap_or(false);
            let target_scope = if force_global { None } else { scope_id };
            for attr_name in &node.attr_order {
                if matches!(attr_name.as_str(), "scope" | "type" | "id" | "class") {
                    continue;
                }
                if let Some(raw_val) = node.attrs.get(attr_name) {
                    let key = Self::canonical_var(attr_name);
                    let list_val = HoneyValue::parse_array_attr(raw_val);
                    self.declare_var(&key, list_val, HoneyType::Array, false, target_scope);
                }
            }
            return;
        }

        // 4. `<object id="club" name="Club Velvet" ... />` (or legacy `<object profile name="Leon" ... />`)
        if tag_lower == "object" {
            let force_global = node
                .attrs
                .get("scope")
                .map(|s| s.eq_ignore_ascii_case("global"))
                .unwrap_or(false);
            let target_scope = if force_global { None } else { scope_id };
            let mut obj_name: Option<String> = node.attrs.get("id").cloned();
            let schema_name = node.attrs.get("type").cloned();
            let mut map = BTreeMap::new();
            for attr_name in &node.attr_order {
                if attr_name == "scope" || attr_name == "id" || attr_name == "type" {
                    continue;
                }
                let raw = node.attrs.get(attr_name).map(|s| s.as_str()).unwrap_or("");
                if obj_name.is_none() && raw == "true" && node.attr_order.len() > 1 {
                    obj_name = Some(attr_name.clone());
                    continue;
                }
                let (val, _) = HoneyValue::parse_typed_attr(raw, None);
                map.insert(attr_name.clone(), val);
            }
            if obj_name.is_none() {
                obj_name = node.attrs.get("name").cloned();
            }
            if let Some(ref sname) = schema_name {
                if let Err(e) = self.validate_against_schema(sname, &HoneyValue::Map(map.clone())) {
                    self.errors.push(e);
                }
            }
            if let Some(name) = obj_name {
                let key = Self::canonical_var(&name);
                let ty = schema_name.map(HoneyType::Struct).unwrap_or(HoneyType::Object);
                self.declare_var(&key, HoneyValue::Map(map), ty, false, target_scope);
            }
            return;
        }

        // 5. `<function name="..." args="..." scope="global">` / `<fn name="..." args="...">`
        if tag_lower == "function" || tag_lower == "fn" {
            if let Some(name) = node.attrs.get("name") {
                let force_global = node
                    .attrs
                    .get("scope")
                    .map(|s| s.eq_ignore_ascii_case("global"))
                    .unwrap_or(false);
                let fn_scope = if force_global { None } else { scope_id };
                let params: Vec<String> = node
                    .attrs
                    .get("args")
                    .map(|raw| {
                        raw.split(',')
                            .map(|s| s.trim().trim_start_matches('$').to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let rec = FnRecord {
                    params,
                    body: node.inline_stmts.clone(),
                    scope_id: fn_scope,
                };
                if let Some(sid) = fn_scope {
                    if let Some(sc) = self.component_scopes.get_mut(sid) {
                        sc.functions.insert(name.clone(), rec);
                    }
                } else {
                    self.functions.insert(name.clone(), rec);
                }
            }
            return;
        }

        // 6. Nested `<style>...</style>` or `<rules>...</rules>` (global or scoped to `<define>`!)
        if tag_lower == "style" || tag_lower == "rules" {
            if !node.inline_stmts.is_empty() {
                deferred.push((None, scope_id, node.inline_stmts.clone()));
            }
            return;
        }

        // 7. `<define tag="vip-card" name="" role="Guest" paid="false">` custom tag blueprint!
        if tag_lower == "define" {
            if let Some(custom_tag) = node.attrs.get("tag").or_else(|| node.attrs.get("name")) {
                self.defines
                    .insert(custom_tag.to_ascii_lowercase(), node.clone());
            }
            return;
        }

        // 8. `<each item="member" in="crew">` repeating HTML loop!
        if tag_lower == "each" {
            let item_var = node
                .attrs
                .get("item")
                .map(|s| Self::canonical_var(s))
                .unwrap_or_else(|| "item".to_string());
            let list_var = node
                .attrs
                .get("in")
                .map(|s| Self::canonical_var(s))
                .unwrap_or_default();
            let shell = HtmlNode {
                tag: "each".to_string(),
                attrs: node.attrs.clone(),
                attr_order: node.attr_order.clone(),
                inline_stmts: Vec::new(),
                text: String::new(),
                children: Vec::new(),
                line: node.line,
            };
            let container_uid = self.dom.insert_html_node_scoped(&shell, parent, scope_id);
            let binding = EachBinding {
                container_uid,
                item_var,
                list_var,
                template_children: node.children.clone(),
                scope_id,
            };
            self.each_bindings.push(binding.clone());
            self.expand_each_binding(&binding, deferred);
            return;
        }

        // 9. `<fetch id="feed" url="..." into="live" />`
        if tag_lower == "fetch" {
            let shell = HtmlNode {
                tag: node.tag.clone(),
                attrs: node.attrs.clone(),
                attr_order: node.attr_order.clone(),
                inline_stmts: Vec::new(),
                text: String::new(),
                children: Vec::new(),
                line: node.line,
            };
            let uid = self.dom.insert_html_node_scoped(&shell, parent, scope_id);
            let url = node.attrs.get("url").cloned().unwrap_or_default();
            let into = node
                .attrs
                .get("into")
                .map(|s| Self::canonical_var(s))
                .unwrap_or_else(|| "data".to_string());
            self.fetches.push(FetchDecl {
                uid,
                id: node.attrs.get("id").cloned(),
                url,
                into: into.clone(),
            });
            // Initialize target variable as Null if not yet present
            if !self.state.contains_key(&into) {
                self.state.insert(into, HoneyValue::Null);
            }
            return;
        }

        // 10. Systems containers `<thread>` / `<unsafe>` — mount nested `<fn>`/`<var>` cleanly!
        if tag_lower == "thread" || tag_lower == "unsafe" {
            for ch in &node.children {
                self.mount_html_recursive(ch, parent, scope_id, deferred);
            }
            return;
        }

        // 11. Systems metadata & OS I/O tags (`<file>`, `<struct>`, `<arena>`, `<buffer>`, `<channel>`, `<extern>`, `<asm>`)
        if tag_lower == "file" {
            if let Some(name) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                let raw_path = node.attrs.get("path").map(|s| s.as_str()).unwrap_or("");
                let interp_path = self.interpolate_string(raw_path);
                let resolved = match self.sandbox {
                    SandboxPolicy::Sandboxed => {
                        self.errors.push(
                            "Security error: <file> OS I/O is disabled in sandboxed mode.".into(),
                        );
                        return;
                    }
                    SandboxPolicy::ProjectConfined { .. } => {
                        let Some(ref base) = self.base_dir else {
                            self.errors.push(
                                "Security error: <file> requires a project base directory (or --allow-fs).".into(),
                            );
                            return;
                        };
                        match resolve_confined_path(base, &interp_path) {
                            Ok(p) => p,
                            Err(e) => {
                                self.errors.push(e);
                                return;
                            }
                        }
                    }
                    SandboxPolicy::Unrestricted => {
                        if let Some(ref base) = self.base_dir {
                            let p = Path::new(&interp_path);
                            if p.is_absolute() { p.to_path_buf() } else { base.join(p) }
                        } else {
                            PathBuf::from(&interp_path)
                        }
                    }
                };
                let key = Self::canonical_var(name);
                self.file_handles.insert(key.clone(), resolved.clone());
                self.declare_var(
                    &key,
                    HoneyValue::Text(resolved.to_string_lossy().into_owned()),
                    HoneyType::String,
                    false,
                    scope_id,
                );
            }
            return;
        }
        if matches!(
            tag_lower.as_str(),
            "struct" | "arena" | "buffer" | "channel" | "extern" | "asm"
        ) {
            if let Some(name) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                let key = Self::canonical_var(name);
                if tag_lower == "buffer" {
                    let bytes = node
                        .attrs
                        .get("bytes")
                        .and_then(|b| b.parse::<usize>().ok())
                        .unwrap_or(0);
                    self.declare_var(
                        &key,
                        HoneyValue::List(Vec::new()),
                        HoneyType::Buffer(bytes),
                        false,
                        scope_id,
                    );
                } else if tag_lower == "channel" {
                    self.declare_var(
                        &key,
                        HoneyValue::List(Vec::new()),
                        HoneyType::Array,
                        false,
                        scope_id,
                    );
                }
            }
            return;
        }

        // 12. Legacy `<template>` & `<use>` (Studio backward compatibility)
        if tag_lower == "template" {
            let _ = self.dom.insert_html_node_scoped(node, parent, scope_id);
            return;
        }
        if tag_lower == "use" {
            if let Some(tpl_name) = node.attrs.get("template") {
                if let Some(tpl) = self.dom.templates.get(tpl_name).cloned() {
                    for child in &tpl.children {
                        let mut cloned = child.clone();
                        for (k, v) in &node.attrs {
                            if k != "template" {
                                cloned.attrs.insert(k.clone(), v.clone());
                            }
                        }
                        cloned.inline_stmts.extend(node.inline_stmts.clone());
                        self.mount_html_recursive(&cloned, parent, scope_id, deferred);
                    }
                }
            }
            return;
        }

        // 13. User-Defined Custom Tag Instantiation (`<vip-card ... />`, `<3d-character ... />`)!
        if let Some(def) = self.defines.get(&tag_lower).cloned() {
            let prev_scope = self.active_scope;
            self.active_scope = scope_id;

            // Create wrapper host node for this custom tag instance
            let shell = HtmlNode {
                tag: node.tag.clone(),
                attrs: node.attrs.clone(),
                attr_order: node.attr_order.clone(),
                inline_stmts: Vec::new(),
                text: String::new(),
                children: Vec::new(),
                line: node.line,
            };
            let inst_uid = self.dom.insert_html_node_scoped(&shell, parent, None);
            let new_scope_id = self.component_scopes.len();

            let mut comp_vars = BTreeMap::new();
            let mut comp_types = BTreeMap::new();

            // Load default props from `<define tag="..." prop="default">`
            for attr_name in &def.attr_order {
                if matches!(attr_name.as_str(), "tag" | "id" | "class") {
                    continue;
                }
                if let Some(default_val) = def.attrs.get(attr_name) {
                    let (v, ty) = HoneyValue::parse_typed_attr(default_val, None);
                    let key = Self::canonical_var(attr_name);
                    comp_vars.insert(key.clone(), v);
                    comp_types.insert(key, ty);
                }
            }
            // Overlay caller's attributes (interpolating `$member` etc. in caller's scope!)
            for attr_name in &node.attr_order {
                if matches!(attr_name.as_str(), "id" | "class" | "style" | "if") {
                    continue;
                }
                if let Some(raw_val) = node.attrs.get(attr_name) {
                    let interp = self.interpolate_string(raw_val);
                    let (v, ty) = HoneyValue::parse_typed_attr(&interp, None);
                    let key = Self::canonical_var(attr_name);
                    comp_vars.insert(key.clone(), v);
                    comp_types.insert(key, ty);
                }
            }

            self.component_scopes.push(ComponentScope {
                id: new_scope_id,
                root_uid: inst_uid,
                vars: comp_vars,
                var_types: comp_types,
                constants: BTreeSet::new(),
                functions: BTreeMap::new(),
            });
            if let Some(n) = self.dom.get_mut(inst_uid) {
                n.scope_id = Some(new_scope_id);
            }

            if !node.inline_stmts.is_empty() {
                deferred.push((Some(inst_uid), Some(new_scope_id), node.inline_stmts.clone()));
            }
            if let Some(cond_raw) = node.attrs.get("if") {
                if let Ok(expr) = parse_expr(cond_raw) {
                    self.if_bindings.push(IfBinding {
                        node_uid: inst_uid,
                        cond_expr: expr,
                        scope_id,
                    });
                }
            }

            // Expand `<define>` body with `<slot />` substitution
            let slot_children = node.children.clone();
            for ch in &def.children {
                self.mount_define_child(ch, inst_uid, new_scope_id, &slot_children, deferred);
            }

            self.active_scope = prev_scope;
            return;
        }

        // 14. Standard HTML element (`<div>`, `<p>`, `<button>`, `<input>`, `<socket>`, `<actor>`, etc.)
        let shell = HtmlNode {
            tag: node.tag.clone(),
            attrs: node.attrs.clone(),
            attr_order: node.attr_order.clone(),
            inline_stmts: Vec::new(),
            text: node.text.clone(),
            children: Vec::new(),
            line: node.line,
        };
        let uid = self.dom.insert_html_node_scoped(&shell, parent, scope_id);
        if !node.inline_stmts.is_empty() {
            deferred.push((Some(uid), scope_id, node.inline_stmts.clone()));
        }

        // Register `if="$vip == true"` conditional binding
        if let Some(cond_raw) = node.attrs.get("if") {
            if let Ok(expr) = parse_expr(cond_raw) {
                self.if_bindings.push(IfBinding {
                    node_uid: uid,
                    cond_expr: expr,
                    scope_id,
                });
            }
        }

        // Register two-way `<input bind="guest-name" />` binding
        if let Some(bind_var) = node.attrs.get("bind") {
            self.input_bindings.push(InputBinding {
                node_uid: uid,
                var_name: Self::canonical_var(bind_var),
                scope_id,
            });
        }

        for ch in &node.children {
            self.mount_html_recursive(ch, Some(uid), scope_id, deferred);
        }
    }

    fn mount_define_child(
        &mut self,
        node: &HtmlNode,
        parent: NodeId,
        comp_scope: usize,
        slot_children: &[HtmlNode],
        deferred: &mut Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)>,
    ) {
        if node.tag.eq_ignore_ascii_case("slot") {
            for sc in slot_children {
                self.mount_html_recursive(sc, Some(parent), None, deferred);
            }
            return;
        }
        if node.children.iter().any(|c| c.tag.eq_ignore_ascii_case("slot")) {
            // Mount container shell then recurse with slot replacement
            let shell = HtmlNode {
                tag: node.tag.clone(),
                attrs: node.attrs.clone(),
                attr_order: node.attr_order.clone(),
                inline_stmts: Vec::new(),
                text: node.text.clone(),
                children: Vec::new(),
                line: node.line,
            };
            let uid = self
                .dom
                .insert_html_node_scoped(&shell, Some(parent), Some(comp_scope));
            if !node.inline_stmts.is_empty() {
                deferred.push((Some(uid), Some(comp_scope), node.inline_stmts.clone()));
            }
            for ch in &node.children {
                self.mount_define_child(ch, uid, comp_scope, slot_children, deferred);
            }
        } else {
            self.mount_html_recursive(node, Some(parent), Some(comp_scope), deferred);
        }
    }

    /// Validates a `HoneyValue::Map` against a C#-style `<type name="..." />` schema,
    /// including recursive unions (`admin|guest`), generics (`list<User>`), and nullables (`string?`).
    pub fn validate_against_schema(&self, schema_name: &str, val: &HoneyValue) -> Result<(), String> {
        let schema = self
            .type_schemas
            .get(schema_name)
            .ok_or_else(|| format!("Unknown <type> schema '{}'.", schema_name))?;
        let HoneyValue::Map(map) = val else {
            return Err(format!("Schema '{}' requires an object/map value.", schema_name));
        };
        let checker = |sname: &str, v: &HoneyValue| self.validate_against_schema(sname, v);
        for (field, ftype) in &schema.fields {
            match map.get(field) {
                Some(fv) => {
                    ftype.validate_with_struct_checker(
                        fv,
                        &format!("{}.{}", schema_name, field),
                        &checker,
                    )?;
                }
                None => {
                    if matches!(ftype, HoneyType::Nullable(_)) {
                        continue;
                    }
                    return Err(format!(
                        "Schema '{}' missing required field '{}' ({}).",
                        schema_name,
                        field,
                        ftype.display_name()
                    ));
                }
            }
        }
        Ok(())
    }

    /// Loads a WebAssembly v1 binary module (`<import-wasm from="./mod.wasm" as="fast" />`).
    fn mount_wasm_module(&mut self, href: &str, alias: &str, integrity: Option<&str>) {
        let Some(ref base) = self.base_dir.clone() else {
            self.errors
                .push(format!("Cannot <import-wasm> '{}' without a base directory.", href));
            return;
        };
        let path = match resolve_confined_path(base, href) {
            Ok(p) => p,
            Err(e) => {
                self.errors.push(e);
                return;
            }
        };
        let Ok(raw_bytes) = std::fs::read(&path) else {
            self.errors
                .push(format!("Could not read WASM module '{}'", href));
            return;
        };
        if let Some(expected_hash) = integrity {
            if let Err(e) = verify_integrity(&raw_bytes, expected_hash) {
                self.errors.push(format!("'{}': {}", href, e));
                return;
            }
        }
        match WasmModule::parse(&raw_bytes) {
            Ok(wm) => {
                let prefix = if alias.trim().is_empty() {
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("wasm")
                        .to_string()
                } else {
                    alias.trim().to_string()
                };
                self.imports.push(format!("wasm:{}={}", prefix, href));
                self.wasm_modules.insert(prefix, wm);
            }
            Err(e) => self.errors.push(format!("WASM module '{}' error: {}", href, e)),
        }
    }

    /// Loads a namespaced module (`<import from="./auth.hny" as="auth" />`) securely via SandboxPolicy + optional SRI.
    fn mount_imported_module(&mut self, href: &str, alias: &str, integrity: Option<&str>) {
        let Some(ref base) = self.base_dir.clone() else {
            self.errors.push(format!("Cannot import '{}' without a base directory.", href));
            return;
        };
        if self.include_stack.len() >= MAX_INCLUDE_DEPTH {
            self.errors.push(format!("Security error: <import> depth exceeded ({}).", MAX_INCLUDE_DEPTH));
            return;
        }
        let path = match resolve_confined_path(base, href) {
            Ok(p) => p,
            Err(e) => {
                self.errors.push(e);
                return;
            }
        };
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if self.include_stack.contains(&canon) {
            return;
        }
        let Ok(raw_bytes) = std::fs::read(&path) else {
            self.errors.push(format!("Could not read module '{}'", href));
            return;
        };
        if let Some(expected_hash) = integrity {
            if let Err(e) = verify_integrity(&raw_bytes, expected_hash) {
                self.errors.push(format!("'{}': {}", href, e));
                return;
            }
        }
        if !self.watched_files.contains(&canon) {
            self.watched_files.push(canon.clone());
        }
        let Ok(src) = String::from_utf8(raw_bytes) else {
            self.errors.push(format!("Module '{}' is not valid UTF-8.", href));
            return;
        };
        let Ok(doc) = parse_honey_document(&src) else {
            self.errors.push(format!("Parse error in imported module '{}'", href));
            return;
        };
        let prefix = if alias.trim().is_empty() {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("mod")
                .to_string()
        } else {
            alias.trim().to_string()
        };
        self.imports.push(format!("{}={}", prefix, href));
        self.include_stack.push(canon);

        fn register_mod_nodes(rt: &mut HoneyRuntime, nodes: &[HtmlNode], prefix: &str) {
            for node in nodes {
                let tl = node.tag.to_ascii_lowercase();
                if tl == "function" || tl == "fn" {
                    if let Some(fname) = node.attrs.get("name") {
                        let params: Vec<String> = node
                            .attrs
                            .get("args")
                            .map(|raw| {
                                raw.split(',')
                                    .map(|s| HoneyRuntime::canonical_var(s.trim()))
                                    .filter(|s| !s.is_empty())
                                    .collect()
                            })
                            .unwrap_or_default();
                        let qname = format!("{}.{}", prefix, fname.trim());
                        rt.functions.insert(
                            qname,
                            FnRecord {
                                params,
                                body: node.inline_stmts.clone(),
                                scope_id: None,
                            },
                        );
                    }
                } else if tl == "const" || tl == "var" {
                    let is_const = tl == "const" || node.attrs.contains_key("readonly");
                    let explicit_ty = node.attrs.get("type").map(|s| s.as_str());
                    for attr_name in &node.attr_order {
                        if matches!(attr_name.as_str(), "type" | "scope" | "readonly" | "id" | "class") {
                            continue;
                        }
                        if let Some(raw_val) = node.attrs.get(attr_name) {
                            let (val, ty) = HoneyValue::parse_typed_attr(raw_val, explicit_ty);
                            let qkey = format!("{}.{}", prefix, HoneyRuntime::canonical_var(attr_name));
                            rt.declare_var(&qkey, val, ty, is_const, None);
                        }
                    }
                } else if tl == "type" || tl == "schema" {
                    let has_name_attr = node.attrs.contains_key("name");
                    if let Some(tname) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                        let mut fields = Vec::new();
                        for attr_name in &node.attr_order {
                            if attr_name == "name" || attr_name == "scope" || (!has_name_attr && attr_name == "id") {
                                continue;
                            }
                            if let Some(spec) = node.attrs.get(attr_name) {
                                fields.push((attr_name.clone(), HoneyType::parse_spec(spec)));
                            }
                        }
                        rt.type_schemas.insert(
                            format!("{}.{}", prefix, tname),
                            TypeSchema {
                                name: format!("{}.{}", prefix, tname),
                                fields,
                            },
                        );
                    }
                }
                register_mod_nodes(rt, &node.children, prefix);
            }
        }
        register_mod_nodes(self, &doc.roots, &prefix);
        self.include_stack.pop();
    }

    fn mount_linked_honey(
        &mut self,
        href: &str,
        integrity: Option<&str>,
        parent: Option<NodeId>,
        scope_id: Option<usize>,
        deferred: &mut Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)>,
    ) {
        let Some(ref base) = self.base_dir.clone() else {
            return;
        };
        if self.include_stack.len() >= MAX_INCLUDE_DEPTH {
            self.errors.push(format!(
                "Security error: <link> include depth exceeded ({}).",
                MAX_INCLUDE_DEPTH
            ));
            return;
        }
        let path = match resolve_confined_path(base, href) {
            Ok(p) => p,
            Err(e) => {
                self.errors.push(e);
                return;
            }
        };
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        // Prevent infinite circular includes
        if self.include_stack.contains(&canon) {
            return;
        }
        let Ok(raw_bytes) = std::fs::read(&path) else {
            self.errors
                .push(format!("Could not load linked HoneyScript file '{}'", href));
            return;
        };
        if let Some(expected_hash) = integrity {
            if let Err(e) = verify_integrity(&raw_bytes, expected_hash) {
                self.errors.push(format!("'{}': {}", href, e));
                return;
            }
        }
        if !self.watched_files.contains(&canon) {
            self.watched_files.push(canon.clone());
        }
        let Ok(src) = String::from_utf8(raw_bytes) else {
            self.errors
                .push(format!("Linked HoneyScript file '{}' is not valid UTF-8.", href));
            return;
        };
        let Ok(doc) = parse_honey_document(&src) else {
            self.errors
                .push(format!("Parse error in linked HoneyScript file '{}'", href));
            return;
        };

        let prev_base = self.base_dir.clone();
        self.base_dir = path.parent().map(|p| p.to_path_buf());
        self.include_stack.push(canon.clone());

        for s in &doc.structs {
            self.structs.insert(s.name.clone(), s.clone());
        }
        self.externs.extend(doc.externs.clone());
        self.routes.extend(doc.routes.clone());

        for root in &doc.roots {
            self.mount_html_recursive(root, parent, scope_id, deferred);
        }
        if !doc.style_blocks.is_empty() {
            deferred.push((None, scope_id, doc.style_blocks));
        }

        self.include_stack.pop();
        self.base_dir = prev_base;
    }

    fn mount_linked_stylesheet(
        &mut self,
        href: &str,
        integrity: Option<&str>,
        scope_id: Option<usize>,
        deferred: &mut Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)>,
    ) {
        let Some(ref base) = self.base_dir else {
            return;
        };
        let path = match resolve_confined_path(base, href) {
            Ok(p) => p,
            Err(e) => {
                self.errors.push(e);
                return;
            }
        };
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if let Ok(raw_bytes) = std::fs::read(&path) {
            if let Some(expected_hash) = integrity {
                if let Err(e) = verify_integrity(&raw_bytes, expected_hash) {
                    self.errors.push(format!("'{}': {}", href, e));
                    return;
                }
            }
            if !self.watched_files.contains(&canon) {
                self.watched_files.push(canon);
            }
            if let Ok(css) = String::from_utf8(raw_bytes) {
                if let Ok(stmts) = parse_style_block(&css, 1) {
                    deferred.push((None, scope_id, stmts));
                }
            }
        }
    }

    fn expand_each_binding(
        &mut self,
        binding: &EachBinding,
        deferred: &mut Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)>,
    ) {
        let prev_scope = self.active_scope;
        self.active_scope = binding.scope_id;
        let items = match self.get_var(&binding.list_var) {
            Some(HoneyValue::List(v)) => v,
            _ => Vec::new(),
        };
        self.dom.clear_children(binding.container_uid);

        for item in items.into_iter().take(MAX_LOOP_ITERS) {
            let mut loop_scope = BTreeMap::new();
            let item_escaped = escape_interp_literal(&item.to_display_string());
            loop_scope.insert(binding.item_var.clone(), item);
            self.locals.push(loop_scope);
            for tpl_child in &binding.template_children {
                let mut cloned = tpl_child.clone();
                substitute_loop_var_in_node(&mut cloned, &binding.item_var, &item_escaped);
                self.mount_html_recursive(
                    &cloned,
                    Some(binding.container_uid),
                    binding.scope_id,
                    deferred,
                );
            }
            self.locals.pop();
        }
        self.active_scope = prev_scope;
    }

    fn declare_var(
        &mut self,
        key: &str,
        val: HoneyValue,
        ty: HoneyType,
        is_const: bool,
        scope_id: Option<usize>,
    ) {
        if let Some(sid) = scope_id {
            if let Some(sc) = self.component_scopes.get_mut(sid) {
                sc.vars.insert(key.to_string(), val);
                sc.var_types.insert(key.to_string(), ty);
                if is_const {
                    sc.constants.insert(key.to_string());
                }
                return;
            }
        }
        self.state.insert(key.to_string(), val);
        self.var_types.insert(key.to_string(), ty);
        if is_const {
            self.constants.insert(key.to_string());
        }
    }

    /// Normalizes `--cash`, `$cash`, and `cash` to the canonical state key `cash`.
    pub fn canonical_var(name: &str) -> String {
        name.trim()
            .trim_start_matches("--")
            .trim_start_matches('$')
            .to_string()
    }

    pub fn get_var(&self, name: &str) -> Option<HoneyValue> {
        let key = Self::canonical_var(name);
        // Support dot-path lookup like `club.name` or `profile.rank`
        if let Some((root, field)) = key.split_once('.') {
            if let Some(HoneyValue::Map(m)) = self.get_var(root) {
                return m.get(field).cloned();
            }
        }
        for scope in self.locals.iter().rev() {
            if let Some(v) = scope.get(&key) {
                return Some(v.clone());
            }
        }
        if let Some(sid) = self.active_scope {
            if let Some(sc) = self.component_scopes.get(sid) {
                if let Some(v) = sc.vars.get(&key) {
                    return Some(v.clone());
                }
            }
        }
        self.state.get(&key).cloned()
    }

    pub fn set_var(&mut self, name: &str, val: HoneyValue) {
        let _ = self.set_var_checked(name, val);
    }

    /// Strict variable mutation: enforces `<const>` immutability and strict declared types!
    pub fn set_var_checked(&mut self, name: &str, val: HoneyValue) -> Result<(), String> {
        let key = Self::canonical_var(name);

        // Support dot-path mutation: `$club.heat: calc($club.heat + 1);`
        if let Some((root, field)) = key.split_once('.') {
            if self.is_const(root) {
                return Err(format!(
                    "Cannot modify field '{}' of constant '${}'.",
                    field, root
                ));
            }
            if let Some(HoneyValue::Map(mut m)) = self.get_var(root) {
                m.insert(field.to_string(), val);
                return self.set_var_checked(root, HoneyValue::Map(m));
            }
            let mut m = BTreeMap::new();
            m.insert(field.to_string(), val);
            return self.set_var_checked(root, HoneyValue::Map(m));
        }

        // Check local function/block scopes first
        for scope in self.locals.iter_mut().rev() {
            if scope.contains_key(&key) {
                scope.insert(key, val);
                return Ok(());
            }
        }

        // Check active component scope
        if let Some(sid) = self.active_scope {
            if let Some(sc) = self.component_scopes.get_mut(sid) {
                if sc.vars.contains_key(&key) {
                    if sc.constants.contains(&key) {
                        return Err(format!("Cannot reassign constant '${}'.", key));
                    }
                    if let Some(ty) = sc.var_types.get(&key) {
                        ty.validate(&val, &key)?;
                    }
                    sc.vars.insert(key, val);
                    return Ok(());
                }
            }
        }

        // Check global scope
        if self.constants.contains(&key) {
            return Err(format!("Cannot reassign constant '${}'.", key));
        }
        if let Some(ty) = self.var_types.get(&key).cloned() {
            let checker = |sname: &str, v: &HoneyValue| self.validate_against_schema(sname, v);
            ty.validate_with_struct_checker(&val, &key, &checker)?;
        }
        self.state.insert(key, val);
        Ok(())
    }

    fn is_const(&self, key: &str) -> bool {
        if let Some(sid) = self.active_scope {
            if let Some(sc) = self.component_scopes.get(sid) {
                if sc.constants.contains(key) {
                    return true;
                }
            }
        }
        self.constants.contains(key)
    }

    fn resolve_file_target(&self, target: &str) -> Result<PathBuf, String> {
        let key = Self::canonical_var(target);
        match self.sandbox {
            SandboxPolicy::Sandboxed => {
                Err("Security error: filesystem I/O is disabled in sandboxed mode.".into())
            }
            SandboxPolicy::ProjectConfined { .. } => {
                if let Some(p) = self.file_handles.get(&key) {
                    return Ok(p.clone());
                }
                let Some(ref base) = self.base_dir else {
                    return Err(
                        "Security error: file I/O requires a project directory or --allow-fs.".into(),
                    );
                };
                let raw = self
                    .get_var(&key)
                    .map(|v| v.to_display_string())
                    .unwrap_or_else(|| target.to_string());
                // If `raw` already matches a registered confined file handle, allow it!
                if let Some(p) = self
                    .file_handles
                    .values()
                    .find(|p| p.to_string_lossy() == raw)
                {
                    return Ok(p.clone());
                }
                resolve_confined_path(base, &raw)
            }
            SandboxPolicy::Unrestricted => {
                if let Some(p) = self.file_handles.get(&key) {
                    return Ok(p.clone());
                }
                if let Some(v) = self.get_var(&key) {
                    return Ok(PathBuf::from(v.to_display_string()));
                }
                Ok(PathBuf::from(target))
            }
        }
    }

    /// Updates a two-way bound `<input bind="..." />` and triggers its `:input` event!
    pub fn set_input(&mut self, selector: &str, value: &str) {
        let targets = self.dom.query(selector, None);
        let bindings = self.input_bindings.clone();
        for b in bindings {
            if targets.contains(&b.node_uid) {
                let prev = self.active_scope;
                self.active_scope = b.scope_id;
                let _ = self.set_var_checked(&b.var_name, HoneyValue::Text(value.to_string()));
                self.active_scope = prev;
                if let Some(n) = self.dom.get_mut(b.node_uid) {
                    n.attrs.insert("value".to_string(), value.to_string());
                }
            }
        }
        self.trigger_event(selector, "input");
        self.refresh_reactive_dom();
    }

    /// Simulates `<fetch>` lifecycle: triggers `:loading`, then stores data or triggers `:error`!
    pub fn begin_fetch(&mut self, selector: &str) -> usize {
        self.trigger_event(selector, "loading")
    }

    pub fn resolve_fetch(&mut self, selector: &str, result: Result<serde_json::Value, &str>) -> usize {
        let targets = self.dom.query(selector, None);
        let matching: Vec<FetchDecl> = self
            .fetches
            .iter()
            .filter(|f| targets.contains(&f.uid))
            .cloned()
            .collect();
        match result {
            Ok(json) => {
                let hv = HoneyValue::from_json(&json);
                for f in matching {
                    if let Err(e) = self.set_var_checked(&f.into, hv.clone()) {
                        self.errors.push(e);
                    }
                }
                self.refresh_reactive_dom();
                self.trigger_event(selector, "load")
            }
            Err(msg) => {
                self.errors.push(format!("Fetch error: {}", msg));
                self.trigger_event(selector, "error")
            }
        }
    }

    /// Triggers an event on a specific `#id` / `.class` / tag target (e.g., `trigger_event("#admit-btn", "click")`).
    pub fn trigger_event(&mut self, selector: &str, event: &str) -> usize {
        let targets = self.dom.query(selector, None);
        self.trigger_event_on_nodes(&targets, event)
    }

    /// Triggers an event directly on a specific `NodeId` (super useful for per-card `<vip-card>` clicks!).
    pub fn trigger_event_on_node(&mut self, uid: NodeId, event: &str) -> usize {
        self.trigger_event_on_nodes(&[uid], event)
    }

    fn trigger_event_on_nodes(&mut self, targets: &[NodeId], event: &str) -> usize {
        let mut fired = 0usize;
        let listeners = self.listeners.clone();
        for l in &listeners {
            if !l.event.eq_ignore_ascii_case(event) {
                continue;
            }
            let scope_root = l
                .scope_id
                .and_then(|sid| self.component_scopes.get(sid).map(|s| s.root_uid));
            let matched = if let Some(ref lsel) = l.target_selector {
                let ltargets = self.dom.query_scoped(lsel, l.owner_node, scope_root);
                ltargets.iter().any(|t| targets.contains(t))
            } else if let Some(owner) = l.owner_node {
                targets.contains(&owner)
            } else {
                false
            };
            if matched {
                let ctx_node = l.owner_node.or_else(|| targets.first().copied());
                self.run_stmts_checked(&l.body, ctx_node, l.scope_id);
                fired += 1;
            }
        }
        self.refresh_reactive_dom();
        fired
    }

    /// Triggers RAII `:drop` cleanup listeners on a node (Systems Tier).
    pub fn drop_node(&mut self, selector: &str) -> usize {
        self.trigger_event(selector, "drop")
    }

    /// Emits a world-wide custom signal (`emit-signal: "police-raid"`).
    pub fn emit_signal(&mut self, signal_name: &str) -> usize {
        if self.signal_depth >= MAX_SIGNAL_DEPTH {
            self.errors.push(format!(
                "Security error: signal recursion depth exceeded ({}).",
                MAX_SIGNAL_DEPTH
            ));
            return 0;
        }
        self.signal_depth += 1;
        let key = format!("signal:{}", signal_name.trim());
        let mut fired = self.trigger_global_event(&key);
        fired += self.trigger_global_event(signal_name.trim());
        self.signal_depth -= 1;
        fired
    }

    pub fn trigger_global_event(&mut self, event: &str) -> usize {
        let listeners = self.listeners.clone();
        let mut fired = 0usize;
        for l in &listeners {
            if l.event.eq_ignore_ascii_case(event) {
                let scope_root = l
                    .scope_id
                    .and_then(|sid| self.component_scopes.get(sid).map(|s| s.root_uid));
                let target_node = l
                    .target_selector
                    .as_deref()
                    .and_then(|s| self.dom.query_scoped(s, l.owner_node, scope_root).first().copied())
                    .or(l.owner_node);
                self.run_stmts_checked(&l.body, target_node, l.scope_id);
                fired += 1;
            }
        }
        self.refresh_reactive_dom();
        fired
    }

    /// Calls a top-level `<function>` / `<fn>` directly from Rust/CLI!
    pub fn call_function(&mut self, name: &str, args: Vec<HoneyValue>) -> HoneyValue {
        self.vm_steps = 0;
        let prev = self.active_scope;
        self.active_scope = None;
        let res = match self.call_fn(name, args, None) {
            Ok(v) => v,
            Err(e) => {
                self.errors.push(e);
                HoneyValue::Null
            }
        };
        self.active_scope = prev;
        self.refresh_reactive_dom();
        res
    }

    /// Advances all `@after(...)` and `@every(...)` timers by `dt` seconds.
    pub fn tick(&mut self, dt: f64) -> usize {
        if !dt.is_finite() || dt < 0.0 {
            return 0;
        }
        let mut fired = 0usize;
        let mut due: Vec<(Option<NodeId>, Option<usize>, Vec<Stmt>)> = Vec::new();
        let mut i = 0;
        while i < self.timers.len() {
            self.timers[i].remaining -= dt;
            if self.timers[i].remaining <= 0.0 {
                due.push((
                    self.timers[i].owner_node,
                    self.timers[i].scope_id,
                    self.timers[i].body.clone(),
                ));
                if let Some(iv) = self.timers[i].interval {
                    self.timers[i].remaining = iv.max(0.01);
                    i += 1;
                } else {
                    self.timers.remove(i);
                }
            } else {
                i += 1;
            }
        }
        for (owner, sid, body) in due {
            self.run_stmts_checked(&body, owner, sid);
            fired += 1;
        }
        if fired > 0 {
            self.refresh_reactive_dom();
        }
        fired
    }

    /// Lists all active registered events (used by Studio's Interactive Trigger tester & CLI).
    pub fn list_triggers(&self) -> Vec<(String, String)> {
        self.listeners
            .iter()
            .map(|l| {
                let target = if let Some(ref sel) = l.target_selector {
                    sel.clone()
                } else if let Some(uid) = l.owner_node {
                    self.dom
                        .get(uid)
                        .and_then(|n| n.id.as_ref().map(|i| format!("#{}", i)))
                        .unwrap_or_else(|| format!("node#{}", uid))
                } else {
                    "global".to_string()
                };
                (target, l.event.clone())
            })
            .collect()
    }

    fn run_stmts_checked(
        &mut self,
        stmts: &[Stmt],
        self_node: Option<NodeId>,
        scope_id: Option<usize>,
    ) {
        if self.call_depth == 0 && self.signal_depth == 0 {
            self.vm_steps = 0;
        }
        let prev_scope = self.active_scope;
        self.active_scope = scope_id;
        if let ExecFlow::Throw(err) = self.exec_stmts(stmts, self_node) {
            self.errors.push(err.clone());
            self.host.logs.push(format!("[Error] {}", err));
        }
        self.active_scope = prev_scope;
    }

    /// Runs an event (`#btn:click`, `#form:submit`, `body:load`) with line-by-line VM tracing enabled!
    pub fn debug_event(&mut self, selector: &str, event: &str, breakpoints: &[usize]) -> Vec<DebugStep> {
        self.debug_enabled = true;
        self.debug_breakpoints = breakpoints.iter().copied().collect();
        self.debug_trace.clear();
        self.trigger_event(selector, event);
        self.debug_enabled = false;
        self.debug_trace.clone()
    }

    fn stmt_debug_meta(stmt: &Stmt) -> (usize, &'static str) {
        match stmt {
            Stmt::VarAssign { line, .. } => (*line, "VarAssign"),
            Stmt::ArrayMut { line, .. } => (*line, "ArrayMut"),
            Stmt::ChannelOp { line, .. } => (*line, "ChannelOp"),
            Stmt::Assign { line, .. } => (*line, "Assign"),
            Stmt::Property { line, .. } => (*line, "Property"),
            Stmt::If { line, .. } => (*line, "If"),
            Stmt::Switch { line, .. } => (*line, "Switch"),
            Stmt::ForRange { line, .. } => (*line, "ForRange"),
            Stmt::Each { line, .. } => (*line, "Each"),
            Stmt::While { line, .. } => (*line, "While"),
            Stmt::TryCatch { line, .. } => (*line, "TryCatch"),
            Stmt::Throw { line, .. } => (*line, "Throw"),
            Stmt::Call { line, .. } => (*line, "Call"),
            Stmt::SelectorBlock { line, .. } => (*line, "SelectorBlock"),
            Stmt::SaveState { line, .. } => (*line, "SaveState"),
            Stmt::LoadState { line, .. } => (*line, "LoadState"),
            Stmt::Return(_) => (0, "Return"),
            _ => (0, "Stmt"),
        }
    }

    fn exec_stmts(&mut self, stmts: &[Stmt], self_node: Option<NodeId>) -> ExecFlow {
        for stmt in stmts {
            let flow = if self.debug_enabled && self.debug_trace.len() < 400 {
                let (line, kind) = Self::stmt_debug_meta(stmt);
                let before = self.state.clone();
                let res = self.exec_stmt(stmt, self_node);
                let mut changes = BTreeMap::new();
                for (k, v_after) in &self.state {
                    let prev_s = before
                        .get(k)
                        .map(|v| v.to_display_string())
                        .unwrap_or_else(|| "unset".into());
                    let after_s = v_after.to_display_string();
                    if prev_s != after_s {
                        changes.insert(k.clone(), (prev_s, after_s));
                    }
                }
                if line > 0 || !changes.is_empty() {
                    let step_idx = self.debug_trace.len() + 1;
                    self.debug_trace.push(DebugStep {
                        step: step_idx,
                        line,
                        kind: kind.to_string(),
                        hit_breakpoint: line > 0 && self.debug_breakpoints.contains(&line),
                        changes,
                    });
                }
                res
            } else {
                self.exec_stmt(stmt, self_node)
            };
            match flow {
                ExecFlow::Continue => {}
                other => return other,
            }
        }
        ExecFlow::Continue
    }

    fn exec_stmt(&mut self, stmt: &Stmt, self_node: Option<NodeId>) -> ExecFlow {
        self.vm_steps += 1;
        if self.vm_steps > MAX_VM_STEPS {
            return ExecFlow::Throw(format!(
                "Security error: VM execution budget exceeded ({} steps).",
                MAX_VM_STEPS
            ));
        }
        match stmt {
            Stmt::StateBlock(pairs) => {
                for (k, expr) in pairs {
                    let v = match self.eval_expr(expr, self_node) {
                        Ok(v) => v,
                        Err(e) => return ExecFlow::Throw(e),
                    };
                    if let Err(e) = self.set_var_checked(k, v) {
                        return ExecFlow::Throw(e);
                    }
                }
            }
            Stmt::VarAssign { target, value, .. } => {
                let is_str_lit = matches!(value, Expr::Literal(HoneyValue::Text(_)));
                let mut v = match self.eval_expr(value, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                // Only interpolate static string literals — NEVER runtime user values (prevents SSTI!)
                if is_str_lit {
                    if let HoneyValue::Text(s) = v {
                        v = HoneyValue::Text(self.interpolate_string(&s));
                    }
                }
                if let Err(e) = self.set_var_checked(target, v) {
                    return ExecFlow::Throw(e);
                }
            }
            Stmt::ArrayMut {
                target, op, value, ..
            } => {
                let is_str_lit = matches!(value, Expr::Literal(HoneyValue::Text(_)));
                let mut item = match self.eval_expr(value, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                if is_str_lit {
                    if let HoneyValue::Text(s) = item {
                        item = HoneyValue::Text(self.interpolate_string(&s));
                    }
                }
                let mut list = match self.get_var(target) {
                    Some(HoneyValue::List(v)) => v,
                    _ => Vec::new(),
                };
                match op {
                    ArrayMutOp::Add => {
                        if list.len() >= MAX_LOOP_ITERS {
                            return ExecFlow::Throw("Array size safety limit exceeded.".into());
                        }
                        list.push(item);
                    }
                    ArrayMutOp::Remove => list.retain(|x| !x.eq_loose(&item)),
                }
                if let Err(e) = self.set_var_checked(target, HoneyValue::List(list)) {
                    return ExecFlow::Throw(e);
                }
                self.re_expand_each_for(target);
            }
            Stmt::ChannelOp {
                target, op, value, ..
            } => {
                let is_str_lit = matches!(value, Expr::Literal(HoneyValue::Text(_)));
                let mut payload = match self.eval_expr(value, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                if is_str_lit {
                    if let HoneyValue::Text(s) = payload {
                        payload = HoneyValue::Text(self.interpolate_string(&s));
                    }
                }
                match op {
                    ChannelOpKind::Send => {
                        let ckey = Self::canonical_var(target);
                        if let Some(ch) = self.channels.get(&ckey).cloned() {
                            if let Err(e) = ch.send(payload.clone()) {
                                return ExecFlow::Throw(e);
                            }
                        }
                        self.host.sent_messages.push((target.clone(), payload.clone()));
                        if let Some(HoneyValue::List(mut q)) = self.get_var(target) {
                            q.push(payload);
                            let _ = self.set_var_checked(target, HoneyValue::List(q));
                        }
                    }
                    ChannelOpKind::Write => {
                        let path = match self.resolve_file_target(target) {
                            Ok(p) => p,
                            Err(e) => return ExecFlow::Throw(e),
                        };
                        if let Some(parent) = path.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                        }
                        if let Err(e) = std::fs::write(&path, payload.to_display_string()) {
                            return ExecFlow::Throw(format!("File write error '{}': {}", path.display(), e));
                        }
                    }
                    ChannelOpKind::Append => {
                        use std::io::Write;
                        let path = match self.resolve_file_target(target) {
                            Ok(p) => p,
                            Err(e) => return ExecFlow::Throw(e),
                        };
                        if let Some(parent) = path.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                        }
                        let res = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&path)
                            .and_then(|mut f| f.write_all(payload.to_display_string().as_bytes()));
                        if let Err(e) = res {
                            return ExecFlow::Throw(format!("File append error '{}': {}", path.display(), e));
                        }
                    }
                }
            }
            Stmt::Assign { name, op, value, .. } => {
                let rhs = match self.eval_expr(value, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let cur = self.get_var(name).unwrap_or(HoneyValue::Number(0.0));
                let next = match op {
                    AssignOp::Set => rhs,
                    AssignOp::Add => cur.add(&rhs),
                    AssignOp::Sub => cur.sub(&rhs),
                    AssignOp::Mul => cur.mul(&rhs),
                    AssignOp::Div => match cur.div_checked(&rhs) {
                        Ok(v) => v,
                        Err(e) => return ExecFlow::Throw(e),
                    },
                };
                if let Err(e) = self.set_var_checked(name, next) {
                    return ExecFlow::Throw(e);
                }
            }
            Stmt::Property { name, value, .. } => {
                let is_quoted_text = matches!(value, Expr::Literal(HoneyValue::Text(_)));
                let mut val = match self.eval_expr(value, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                if is_quoted_text {
                    if let HoneyValue::Text(s) = val {
                        val = HoneyValue::Text(self.interpolate_string(&s));
                    }
                }
                let lower = name.to_ascii_lowercase();
                if name.starts_with("--") {
                    if let Err(e) = self.set_var_checked(name, val) {
                        return ExecFlow::Throw(e);
                    }
                    return ExecFlow::Continue;
                }
                match lower.as_str() {
                    "text" | "content" => {
                        let s = val.to_display_string();
                        if let Some(uid) = self_node {
                            if let Some(n) = self.dom.get_mut(uid) {
                                n.text = s;
                                // Clear template `raw_text` so dynamic runtime text is NEVER re-interpolated (prevents SSTI!)
                                n.raw_text.clear();
                            }
                        } else {
                            self.host.logs.push(s);
                        }
                    }
                    "display" => {
                        let s = val.to_display_string();
                        let is_css_kw = !is_quoted_text
                            && CSS_DISPLAY_KEYWORDS.contains(&s.to_ascii_lowercase().as_str());
                        if let Some(uid) = self_node {
                            if let Some(n) = self.dom.get_mut(uid) {
                                if is_css_kw {
                                    n.styles.insert(name.clone(), val);
                                } else {
                                    // HTML+ legacy alias `display: "JPD is on you!";` sets node text
                                    n.text = s;
                                    n.raw_text.clear();
                                }
                            }
                        } else if !is_css_kw {
                            self.host.logs.push(s);
                        }
                    }
                    "add-class" => {
                        if let Some(uid) = self_node {
                            if let Some(n) = self.dom.get_mut(uid) {
                                n.add_class(&val.to_display_string());
                            }
                        }
                    }
                    "remove-class" => {
                        if let Some(uid) = self_node {
                            if let Some(n) = self.dom.get_mut(uid) {
                                n.remove_class(&val.to_display_string());
                            }
                        }
                    }
                    "emit-signal" => {
                        let sig = val.to_display_string();
                        self.emit_signal(&sig);
                    }
                    "say" | "notify" | "print" | "log" | "play" | "play-audio" | "spawn-fx"
                    | "explode" | "reply-json" | "unlock" => {
                        let tid = self_node.and_then(|u| self.dom.get(u).and_then(|n| n.id.clone()));
                        self.host.on_command(HostCommand {
                            command: lower,
                            target_node: self_node,
                            target_id: tid,
                            value: val,
                        });
                    }
                    _ => {
                        if let Some(uid) = self_node {
                            if let Some(n) = self.dom.get_mut(uid) {
                                n.styles.insert(name.clone(), val.clone());
                            }
                        } else {
                            let _ = self.set_var_checked(name, val.clone());
                        }
                        let tid = self_node.and_then(|u| self.dom.get(u).and_then(|n| n.id.clone()));
                        self.host.on_command(HostCommand {
                            command: lower,
                            target_node: self_node,
                            target_id: tid,
                            value: val,
                        });
                    }
                }
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                for (cond, body) in branches {
                    let ok = match self.eval_expr(cond, self_node) {
                        Ok(v) => v.is_truthy(),
                        Err(e) => return ExecFlow::Throw(e),
                    };
                    if ok {
                        return self.exec_stmts(body, self_node);
                    }
                }
                if !else_body.is_empty() {
                    return self.exec_stmts(else_body, self_node);
                }
            }
            Stmt::Switch {
                expr,
                cases,
                default_body,
                ..
            } => {
                let target_val = match self.eval_expr(expr, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                for (case_expr, body) in cases {
                    let cv = match self.eval_expr(case_expr, self_node) {
                        Ok(v) => v,
                        Err(e) => return ExecFlow::Throw(e),
                    };
                    if target_val.eq_loose(&cv) {
                        return self.exec_stmts(body, self_node);
                    }
                }
                if !default_body.is_empty() {
                    return self.exec_stmts(default_body, self_node);
                }
            }
            Stmt::ForRange {
                var_name,
                start,
                end,
                inclusive,
                body,
                ..
            } => {
                let s = match self.eval_expr(start, self_node) {
                    Ok(v) => v.as_f64().round() as i64,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let e = match self.eval_expr(end, self_node) {
                    Ok(v) => v.as_f64().round() as i64,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let last = if *inclusive { e } else { e.saturating_sub(1) };
                self.locals.push(BTreeMap::new());
                let mut flow = ExecFlow::Continue;
                let mut guard = 0usize;
                for idx in s..=last {
                    guard += 1;
                    if guard > MAX_LOOP_ITERS {
                        flow = ExecFlow::Throw(format!(
                            "Loop safety limit exceeded ({} iterations in @for)",
                            MAX_LOOP_ITERS
                        ));
                        break;
                    }
                    if let Some(top) = self.locals.last_mut() {
                        top.insert(var_name.clone(), HoneyValue::Number(idx as f64));
                    }
                    match self.exec_stmts(body, self_node) {
                        ExecFlow::Continue => {}
                        other => {
                            flow = other;
                            break;
                        }
                    }
                }
                self.locals.pop();
                return flow;
            }
            Stmt::Each {
                var_name,
                iterable,
                body,
                ..
            } => {
                let list_val = match self.eval_expr(iterable, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let items: Vec<(HoneyValue, Option<NodeId>)> = match list_val {
                    HoneyValue::List(v) => v.into_iter().map(|x| (x, self_node)).collect(),
                    HoneyValue::Text(sel) if sel.starts_with('#') || sel.starts_with('.') => {
                        let matched = self.dom.query(&sel, self_node);
                        matched
                            .into_iter()
                            .map(|uid| (HoneyValue::Text(format!("node#{}", uid)), Some(uid)))
                            .collect()
                    }
                    _ => Vec::new(),
                };
                self.locals.push(BTreeMap::new());
                let mut flow = ExecFlow::Continue;
                for (item, node_override) in items {
                    if let Some(top) = self.locals.last_mut() {
                        top.insert(var_name.clone(), item);
                    }
                    match self.exec_stmts(body, node_override) {
                        ExecFlow::Continue => {}
                        other => {
                            flow = other;
                            break;
                        }
                    }
                }
                self.locals.pop();
                return flow;
            }
            Stmt::While { cond, body, .. } => {
                let mut guard = 0usize;
                loop {
                    let ok = match self.eval_expr(cond, self_node) {
                        Ok(v) => v.is_truthy(),
                        Err(e) => return ExecFlow::Throw(e),
                    };
                    if !ok {
                        break;
                    }
                    guard += 1;
                    if guard > 10_000 {
                        return ExecFlow::Throw(
                            "Loop safety limit exceeded (10,000 iterations in @while)".into(),
                        );
                    }
                    match self.exec_stmts(body, self_node) {
                        ExecFlow::Continue => {}
                        other => return other,
                    }
                }
            }
            Stmt::TryCatch {
                try_body,
                err_var,
                catch_body,
                ..
            } => {
                match self.exec_stmts(try_body, self_node) {
                    ExecFlow::Throw(msg) => {
                        let mut scope = BTreeMap::new();
                        scope.insert(err_var.clone(), HoneyValue::Text(msg));
                        self.locals.push(scope);
                        let res = self.exec_stmts(catch_body, self_node);
                        self.locals.pop();
                        return res;
                    }
                    other => return other,
                }
            }
            Stmt::Throw { expr, .. } => {
                let v = match self.eval_expr(expr, self_node) {
                    Ok(v) => v,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let s = self.interpolate_string(&v.to_display_string());
                return ExecFlow::Throw(s);
            }
            Stmt::FnDef {
                name, params, body, ..
            } => {
                let rec = FnRecord {
                    params: params.clone(),
                    body: body.clone(),
                    scope_id: self.active_scope,
                };
                if let Some(sid) = self.active_scope {
                    if let Some(sc) = self.component_scopes.get_mut(sid) {
                        sc.functions.insert(name.clone(), rec);
                        return ExecFlow::Continue;
                    }
                }
                self.functions.insert(name.clone(), rec);
            }
            Stmt::Return(opt) => {
                let v = match opt {
                    Some(e) => match self.eval_expr(e, self_node) {
                        Ok(v) => v,
                        Err(err) => return ExecFlow::Throw(err),
                    },
                    None => HoneyValue::Null,
                };
                return ExecFlow::Return(v);
            }
            Stmt::OnEvent {
                target_selector,
                event,
                body,
                ..
            } => {
                self.listeners.push(EventListener {
                    owner_node: self_node,
                    scope_id: self.active_scope,
                    target_selector: target_selector.clone(),
                    event: event.clone(),
                    body: body.clone(),
                });
            }
            Stmt::After { delay, body, .. } => {
                if self.timers.len() >= MAX_TIMERS {
                    return ExecFlow::Throw(format!(
                        "Timer safety limit exceeded ({} active timers).",
                        MAX_TIMERS
                    ));
                }
                let secs = match self.eval_expr(delay, self_node) {
                    Ok(v) => {
                        let s = v.as_seconds();
                        if s.is_finite() { s.max(0.0) } else { 0.0 }
                    }
                    Err(e) => return ExecFlow::Throw(e),
                };
                self.timers.push(ScheduledTimer {
                    remaining: secs,
                    interval: None,
                    owner_node: self_node,
                    scope_id: self.active_scope,
                    body: body.clone(),
                });
            }
            Stmt::Every { interval, body, .. } => {
                if self.timers.len() >= MAX_TIMERS {
                    return ExecFlow::Throw(format!(
                        "Timer safety limit exceeded ({} active timers).",
                        MAX_TIMERS
                    ));
                }
                let secs = match self.eval_expr(interval, self_node) {
                    Ok(v) => {
                        let s = v.as_seconds();
                        if s.is_finite() { s.max(0.01) } else { 1.0 }
                    }
                    Err(e) => return ExecFlow::Throw(e),
                };
                self.timers.push(ScheduledTimer {
                    remaining: secs,
                    interval: Some(secs),
                    owner_node: self_node,
                    scope_id: self.active_scope,
                    body: body.clone(),
                });
            }
            Stmt::Spawn { body, .. } => {
                // Go-style real OS multi-threaded task execution sharing Arc channels!
                let mut worker_rt = self.clone();
                worker_rt.debug_enabled = false;
                let stmts = body.clone();
                let handle = std::thread::spawn(move || {
                    worker_rt.vm_steps = 0;
                    match worker_rt.exec_stmts(&stmts, None) {
                        ExecFlow::Return(v) => Ok(v),
                        ExecFlow::Throw(e) => Err(e),
                        ExecFlow::Continue => Ok(HoneyValue::Bool(true)),
                    }
                });
                let tid = self.next_task_id;
                self.next_task_id += 1;
                if let Ok(mut map) = self.tasks.lock() {
                    map.insert(
                        tid,
                        SpawnedTask {
                            id: tid,
                            handle: Some(handle),
                            result: None,
                        },
                    );
                }
            }
            Stmt::SaveState { slot, .. } => {
                let raw_slot = match self.eval_expr(slot, self_node) {
                    Ok(v) => v.to_display_string(),
                    Err(e) => return ExecFlow::Throw(e),
                };
                let slot_name = match validate_slot_name(&raw_slot) {
                    Ok(s) => s,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let snapshot = self.state.clone();
                self.saves.insert(slot_name.clone(), snapshot.clone());
                if let Some(ref dir) = self.save_dir {
                    let _ = std::fs::create_dir_all(dir);
                    if let Ok(path) = resolve_confined_path(dir, &format!("{}.json", slot_name)) {
                        if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
                            let _ = std::fs::write(path, json);
                        }
                    }
                }
            }
            Stmt::LoadState { slot, .. } => {
                let raw_slot = match self.eval_expr(slot, self_node) {
                    Ok(v) => v.to_display_string(),
                    Err(e) => return ExecFlow::Throw(e),
                };
                let slot_name = match validate_slot_name(&raw_slot) {
                    Ok(s) => s,
                    Err(e) => return ExecFlow::Throw(e),
                };
                let loaded = if let Some(snap) = self.saves.get(&slot_name).cloned() {
                    Some(snap)
                } else if let Some(ref dir) = self.save_dir {
                    resolve_confined_path(dir, &format!("{}.json", slot_name))
                        .ok()
                        .and_then(|p| std::fs::read_to_string(&p).ok())
                        .and_then(|s| serde_json::from_str(&s).ok())
                } else {
                    None
                };
                match loaded {
                    Some(snap) => {
                        for (k, v) in snap {
                            if !self.constants.contains(&k) {
                                let _ = self.set_var_checked(&k, v);
                            }
                        }
                    }
                    None => {
                        return ExecFlow::Throw(format!("Save slot '{}' not found", slot_name));
                    }
                }
            }
            Stmt::SelectorBlock { selector, body, .. } => {
                let scope_root = self
                    .active_scope
                    .and_then(|sid| self.component_scopes.get(sid).map(|s| s.root_uid));
                let targets = if let Some(vname) = selector.strip_prefix('$') {
                    if let Some(HoneyValue::Text(s)) = self.get_var(vname) {
                        if let Some(num) = s.strip_prefix("node#").and_then(|n| n.parse::<usize>().ok()) {
                            vec![num]
                        } else {
                            self.dom.query_scoped(&s, self_node, scope_root)
                        }
                    } else {
                        Vec::new()
                    }
                } else {
                    self.dom.query_scoped(selector, self_node, scope_root)
                };
                if targets.is_empty()
                    && (selector.eq_ignore_ascii_case("#out") || selector.eq_ignore_ascii_case("#log"))
                {
                    match self.exec_stmts(body, None) {
                        ExecFlow::Continue => {}
                        other => return other,
                    }
                }
                for uid in targets {
                    match self.exec_stmts(body, Some(uid)) {
                        ExecFlow::Continue => {}
                        other => return other,
                    }
                }
            }
            Stmt::DomAdd { html_fragment, .. } => {
                if let Ok(nodes) = parse_html_fragment(html_fragment) {
                    let mut deferred = Vec::new();
                    for n in &nodes {
                        self.mount_html_recursive(n, self_node, self.active_scope, &mut deferred);
                    }
                    for (uid, sid, stmts) in deferred {
                        self.run_stmts_checked(&stmts, uid, sid);
                    }
                }
            }
            Stmt::DomRemove { .. } => {
                if let Some(uid) = self_node {
                    self.dom.remove_node(uid);
                }
            }
            Stmt::Call { name, args, .. } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for a in args {
                    match self.eval_expr(a, self_node) {
                        Ok(v) => eval_args.push(v),
                        Err(e) => return ExecFlow::Throw(e),
                    }
                }
                if let Err(e) = self.call_fn(name, eval_args, self_node) {
                    return ExecFlow::Throw(e);
                }
            }
            Stmt::RawCssRule(_) => {}
        }
        ExecFlow::Continue
    }

    #[inline(never)]
    fn call_user_fn(
        &mut self,
        frec: FnRecord,
        args: Vec<HoneyValue>,
        self_node: Option<NodeId>,
    ) -> Result<HoneyValue, String> {
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(format!(
                "Security error: call stack recursion limit exceeded ({}).",
                MAX_CALL_DEPTH
            ));
        }
        let mut scope = BTreeMap::new();
        for (idx, pname) in frec.params.iter().enumerate() {
            let v = args.get(idx).cloned().unwrap_or(HoneyValue::Null);
            scope.insert(pname.clone(), v);
        }
        let prev_scope = self.active_scope;
        self.active_scope = frec.scope_id;
        self.locals.push(scope);
        self.call_depth += 1;
        let flow = self.exec_stmts(&frec.body, self_node);
        self.call_depth -= 1;
        self.locals.pop();
        self.active_scope = prev_scope;
        match flow {
            ExecFlow::Return(v) => Ok(v),
            ExecFlow::Throw(e) => Err(e),
            ExecFlow::Continue => Ok(HoneyValue::Null),
        }
    }

    #[inline(never)]
    fn call_fn(
        &mut self,
        name: &str,
        args: Vec<HoneyValue>,
        self_node: Option<NodeId>,
    ) -> Result<HoneyValue, String> {
        let lower = name.to_ascii_lowercase();
        if let Some(res) = self.eval_builtin(&lower, &args, self_node) {
            return res;
        }

        // v2.5.0 WebAssembly imported module call (`alias.exported_fn(a, b)`)
        if let Some((alias, export_fn)) = name.split_once('.') {
            if let Some(wmod) = self.wasm_modules.get(alias).cloned() {
                return wmod.call_export(export_fn, &args);
            }
        }

        // Look up user `<function>` / `<fn>`: check active component scope first, then global!
        let frec = self
            .active_scope
            .and_then(|sid| {
                self.component_scopes
                    .get(sid)
                    .and_then(|sc| sc.functions.get(name).cloned())
            })
            .or_else(|| self.functions.get(name).cloned());

        if let Some(frec) = frec {
            return self.call_user_fn(frec, args, self_node);
        }

        Ok(HoneyValue::Null)
    }

    #[inline(never)]
    fn eval_builtin(
        &mut self,
        lower_str: &str,
        args_ref: &[HoneyValue],
        self_node: Option<NodeId>,
    ) -> Option<Result<HoneyValue, String>> {
        let lower = lower_str.to_string();
        let args = args_ref.to_vec();
        let mut not_builtin = false;
        let res = self.eval_builtin_body(lower, args, self_node, &mut not_builtin);
        if not_builtin {
            None
        } else {
            Some(res)
        }
    }

    #[inline(never)]
    fn eval_builtin_body(
        &mut self,
        lower: String,
        args: Vec<HoneyValue>,
        self_node: Option<NodeId>,
        not_builtin: &mut bool,
    ) -> Result<HoneyValue, String> {
        match lower.as_str() {
            "push" => {
                if let Some(HoneyValue::List(mut v)) = args.first().cloned() {
                    if let Some(item) = args.get(1).cloned() {
                        v.push(item);
                    }
                    return Ok(HoneyValue::List(v));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "pop" => {
                if let Some(HoneyValue::List(mut v)) = args.first().cloned() {
                    v.pop();
                    return Ok(HoneyValue::List(v));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "len" | "count" => {
                return Ok(match args.first() {
                    Some(HoneyValue::List(v)) => HoneyValue::Number(v.len() as f64),
                    Some(HoneyValue::Text(s)) => HoneyValue::Number(s.chars().count() as f64),
                    Some(HoneyValue::Map(m)) => HoneyValue::Number(m.len() as f64),
                    _ => HoneyValue::Number(0.0),
                });
            }
            "contains" => {
                if let (Some(HoneyValue::List(v)), Some(needle)) = (args.first(), args.get(1)) {
                    return Ok(HoneyValue::Bool(v.iter().any(|x| x.eq_loose(needle))));
                }
                if let (Some(HoneyValue::Text(s)), Some(needle)) = (args.first(), args.get(1)) {
                    return Ok(HoneyValue::Bool(s.contains(&needle.to_display_string())));
                }
                return Ok(HoneyValue::Bool(false));
            }
            "min" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                let b = args.get(1).map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(a.min(b)));
            }
            "max" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                let b = args.get(1).map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(a.max(b)));
            }
            "round" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(a.round()));
            }
            "floor" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(a.floor()));
            }
            "ceil" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(a.ceil()));
            }
            "abs" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(a.abs()));
            }
            "random" => {
                let raw_lo = args.first().map(|v| v.as_i64()).unwrap_or(0);
                let raw_hi = args.get(1).map(|v| v.as_i64()).unwrap_or(100);
                let (lo, hi) = if raw_lo <= raw_hi { (raw_lo, raw_hi) } else { (raw_hi, raw_lo) };
                self.rng_state = self
                    .rng_state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let span = ((hi as i128 - lo as i128) + 1).max(1) as u128;
                let offset = ((self.rng_state >> 33) as u128 % span) as i128;
                let pick = (lo as i128 + offset).clamp(i64::MIN as i128, i64::MAX as i128) as i64;
                return Ok(HoneyValue::Number(pick as f64));
            }
            "lowercase" | "lower" => {
                let s = args
                    .first()
                    .map(|v| v.to_display_string().to_lowercase())
                    .unwrap_or_default();
                return Ok(HoneyValue::Text(s));
            }
            "uppercase" | "upper" => {
                let s = args
                    .first()
                    .map(|v| v.to_display_string().to_uppercase())
                    .unwrap_or_default();
                return Ok(HoneyValue::Text(s));
            }
            "trim" => {
                let s = args
                    .first()
                    .map(|v| v.to_display_string().trim().to_string())
                    .unwrap_or_default();
                return Ok(HoneyValue::Text(s));
            }
            "starts-with" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let p = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(s.starts_with(&p)));
            }
            "ends-with" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let p = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(s.ends_with(&p)));
            }
            "replace" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let from = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let to = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(if from.is_empty() { s } else { s.replace(&from, &to) }));
            }
            "split" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let sep = args.get(1).map(|v| v.to_display_string()).unwrap_or_else(|| ",".into());
                let parts: Vec<HoneyValue> = s
                    .split(&sep)
                    .map(|p| HoneyValue::Text(p.trim().to_string()))
                    .collect();
                return Ok(HoneyValue::List(parts));
            }
            "join" => {
                let sep = args.get(1).map(|v| v.to_display_string()).unwrap_or_else(|| ", ".into());
                if let Some(HoneyValue::List(v)) = args.first() {
                    let s = v.iter().map(|x| x.to_display_string()).collect::<Vec<_>>().join(&sep);
                    return Ok(HoneyValue::Text(s));
                }
                return Ok(HoneyValue::Text(String::new()));
            }
            "clamp" => {
                let v = args.first().map(|x| x.as_f64()).unwrap_or(0.0);
                let lo = args.get(1).map(|x| x.as_f64()).unwrap_or(0.0);
                let hi = args.get(2).map(|x| x.as_f64()).unwrap_or(1.0);
                return Ok(HoneyValue::Number(v.clamp(lo.min(hi), lo.max(hi))));
            }
            "sha256" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(sha256_hex(s.as_bytes())));
            }
            "valid-email" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(is_valid_email(s.trim())));
            }
            "valid-url" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(is_valid_http_url(s.trim())));
            }
            "valid-form" => {
                let sel = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(self.validate_form_selector(&sel).is_ok()));
            }
            "form-error" => {
                let sel = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(
                    self.validate_form_selector(&sel).err().unwrap_or_default(),
                ));
            }
            "db-create" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let cols_raw = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                let cols: Vec<String> = cols_raw
                    .split(',')
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .collect();
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared (add `<db id=\"{}\" />`).", db_key, db_key))?;
                db.create_table(&tbl, &cols)?;
                return Ok(HoneyValue::Bool(true));
            }
            "db-insert" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let vals = if args.len() > 2 { &args[2..] } else { &[] };
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let id = db.insert_positional(&tbl, vals)?;
                return Ok(HoneyValue::Number(id as f64));
            }
            "db-query" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let filters = if args.len() >= 4 {
                    vec![(args[2].to_display_string(), args[3].clone())]
                } else {
                    Vec::new()
                };
                let db = self
                    .databases
                    .get(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let rows = db.query_rows(&tbl, &filters)?;
                return Ok(HoneyValue::List(rows));
            }
            "db-update" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let mcol = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                let mval = args.get(3).cloned().unwrap_or(HoneyValue::Null);
                let scol = args.get(4).map(|v| v.to_display_string()).unwrap_or_default();
                let sval = args.get(5).cloned().unwrap_or(HoneyValue::Null);
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let n = db.update_rows(&tbl, &mcol, &mval, &[(scol, sval)])?;
                return Ok(HoneyValue::Number(n as f64));
            }
            "db-delete" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let mcol = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                let mval = args.get(3).cloned().unwrap_or(HoneyValue::Null);
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let n = db.delete_rows(&tbl, &mcol, &mval)?;
                return Ok(HoneyValue::Number(n as f64));
            }
            "db-count" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let filters = if args.len() >= 4 {
                    vec![(args[2].to_display_string(), args[3].clone())]
                } else {
                    Vec::new()
                };
                let db = self
                    .databases
                    .get(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let n = db.count_rows(&tbl, &filters)?;
                return Ok(HoneyValue::Number(n as f64));
            }
            "sql" => {
                let db_key = resolve_db_handle(args.first())?;
                let query = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let params = if args.len() > 2 { &args[2..] } else { &[] };
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                return db.exec_sql(&query, params);
            }
            "db-vec-insert" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let title = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                let text = args.get(3).map(|v| v.to_display_string()).unwrap_or_default();
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let id = db.vec_insert(&tbl, &title, &text)?;
                return Ok(HoneyValue::Number(id as f64));
            }
            "db-vec-search" => {
                let db_key = resolve_db_handle(args.first())?;
                let tbl = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let query = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                let top_k = args.get(3).map(|v| v.as_f64().max(1.0) as usize).unwrap_or(5);
                let db = self
                    .databases
                    .get(&db_key)
                    .ok_or_else(|| format!("Database '{}' not declared.", db_key))?;
                let rows = db.vec_search(&tbl, &query, top_k)?;
                return Ok(HoneyValue::List(rows));
            }
            // =================================================================
            // HONEYSCRIPT AI / ML TENSOR, EMBEDDING & AGENT BUILT-INS (v2.3)
            // =================================================================
            "tensor-zeros" => {
                let shape: Vec<usize> = args.iter().map(|v| v.as_f64().max(1.0) as usize).collect();
                let t = Tensor::zeros(if shape.is_empty() { vec![1] } else { shape })?;
                return Ok(t.to_honey_value());
            }
            "tensor-ones" => {
                let shape: Vec<usize> = args.iter().map(|v| v.as_f64().max(1.0) as usize).collect();
                let t = Tensor::ones(if shape.is_empty() { vec![1] } else { shape })?;
                return Ok(t.to_honey_value());
            }
            "tensor-from" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let vals = ml::parse_csv_f64(&raw)?;
                let shape = if args.len() >= 2 {
                    args[1..].iter().map(|v| v.as_f64().max(1.0) as usize).collect()
                } else {
                    vec![vals.len()]
                };
                return Ok(Tensor::from_shape_and_data(shape, vals)?.to_honey_value());
            }
            "matmul" => {
                let a = Tensor::from_honey_value(args.first().ok_or("matmul() requires 2 tensors.")?)?;
                let b = Tensor::from_honey_value(args.get(1).ok_or("matmul() requires 2 tensors.")?)?;
                return Ok(a.matmul(&b)?.to_honey_value());
            }
            "dot" => {
                let a = Tensor::from_honey_value(args.first().ok_or("dot() requires 2 vectors.")?)?;
                let b = Tensor::from_honey_value(args.get(1).ok_or("dot() requires 2 vectors.")?)?;
                return Ok(HoneyValue::Number(a.dot(&b)?));
            }
            "cosine-sim" => {
                let a = Tensor::from_honey_value(args.first().ok_or("cosine-sim() requires 2 vectors.")?)?;
                let b = Tensor::from_honey_value(args.get(1).ok_or("cosine-sim() requires 2 vectors.")?)?;
                return Ok(HoneyValue::Number(ml::cosine_similarity_slices(&a.data, &b.data)?));
            }
            "tensor-add" => {
                let a = Tensor::from_honey_value(args.first().ok_or("tensor-add() requires 2 tensors.")?)?;
                let b = Tensor::from_honey_value(args.get(1).ok_or("tensor-add() requires 2 tensors.")?)?;
                return Ok(a.add(&b)?.to_honey_value());
            }
            "tensor-scale" => {
                let a = Tensor::from_honey_value(args.first().ok_or("tensor-scale() requires a tensor and scalar.")?)?;
                let s = args.get(1).map(|v| v.as_f64()).unwrap_or(1.0);
                return Ok(a.scale(s).to_honey_value());
            }
            "transpose" => {
                let a = Tensor::from_honey_value(args.first().ok_or("transpose() requires a 2D tensor.")?)?;
                return Ok(a.transpose()?.to_honey_value());
            }
            "relu" => {
                let a = Tensor::from_honey_value(args.first().ok_or("relu() requires a tensor.")?)?;
                return Ok(a.relu().to_honey_value());
            }
            "sigmoid" => {
                let a = Tensor::from_honey_value(args.first().ok_or("sigmoid() requires a tensor.")?)?;
                return Ok(a.sigmoid().to_honey_value());
            }
            "softmax" => {
                let a = Tensor::from_honey_value(args.first().ok_or("softmax() requires a tensor.")?)?;
                return Ok(a.softmax().to_honey_value());
            }
            "argmax" => {
                let a = Tensor::from_honey_value(args.first().ok_or("argmax() requires a tensor.")?)?;
                return Ok(HoneyValue::Number(a.argmax() as f64));
            }
            "sum" => {
                let a = Tensor::from_honey_value(args.first().ok_or("sum() requires a tensor.")?)?;
                return Ok(HoneyValue::Number(a.sum()));
            }
            "mean" => {
                let a = Tensor::from_honey_value(args.first().ok_or("mean() requires a tensor.")?)?;
                return Ok(HoneyValue::Number(a.mean()));
            }
            "norm" => {
                let a = Tensor::from_honey_value(args.first().ok_or("norm() requires a tensor.")?)?;
                return Ok(HoneyValue::Number(a.l2_norm()));
            }
            "mse-loss" => {
                let pred = Tensor::from_honey_value(args.first().ok_or("mse-loss() requires pred and target.")?)?;
                let target = Tensor::from_honey_value(args.get(1).ok_or("mse-loss() requires pred and target.")?)?;
                return Ok(HoneyValue::Number(pred.mse_loss(&target)?));
            }
            "sgd-step" => {
                let w = Tensor::from_honey_value(args.first().ok_or("sgd-step() requires weights, grad, lr.")?)?;
                let g = Tensor::from_honey_value(args.get(1).ok_or("sgd-step() requires weights, grad, lr.")?)?;
                let lr = args.get(2).map(|v| v.as_f64()).unwrap_or(0.01);
                return Ok(w.sgd_step(&g, lr)?.to_honey_value());
            }
            "embed" => {
                let text = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let dim = args.get(1).map(|v| v.as_f64().max(8.0) as usize).unwrap_or(ml::DEFAULT_EMBED_DIM);
                let vec = ml::embed_text(&text, dim);
                return Ok(Tensor::from_shape_and_data(vec![vec.len()], vec)?.to_honey_value());
            }
            "ask" => {
                let raw_handle = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let mkey = Self::canonical_var(raw_handle.trim_start_matches("model:"));
                let prompt = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let est_tokens = (prompt.split_whitespace().count() * 2).max(4);
                let model = self
                    .models
                    .get_mut(&mkey)
                    .ok_or_else(|| format!("Model '{}' not declared (add `<model id=\"{}\" />`).", mkey, mkey))?;
                if model.tokens_used.saturating_add(est_tokens) > model.max_tokens {
                    return Err(format!(
                        "Model '{}' token budget exceeded ({} + {} > {}).",
                        mkey, model.tokens_used, est_tokens, model.max_tokens
                    ));
                }
                model.tokens_used += est_tokens;
                return Ok(HoneyValue::Text(format!(
                    "[{}::{}] {}",
                    model.provider, model.name, prompt.trim()
                )));
            }
            "agent-run" => {
                let raw_handle = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let akey = Self::canonical_var(raw_handle.trim_start_matches("agent:"));
                let goal = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let agent = self
                    .agents
                    .get(&akey)
                    .cloned()
                    .ok_or_else(|| format!("Agent '{}' not declared (add `<agent id=\"{}\" />`).", akey, akey))?;
                let mut tool_outputs = Vec::new();
                for (turn, tname) in agent.tools.iter().enumerate() {
                    if turn >= agent.max_turns {
                        break;
                    }
                    if let Some(tool) = self.tools.get(tname).cloned() {
                        let res = self.call_function(&tool.fn_name, vec![HoneyValue::Text(goal.clone())]);
                        tool_outputs.push(format!("{}=>{}", tool.name, res.to_display_string()));
                    }
                }
                let summary = if tool_outputs.is_empty() {
                    format!("[agent:{}] {}", agent.id, goal.trim())
                } else {
                    format!("[agent:{}] {} | tools: {}", agent.id, goal.trim(), tool_outputs.join("; "))
                };
                return Ok(HoneyValue::Text(summary));
            }
            // =================================================================
            // HONEYSCRIPT HARDWARE GRAPHICS, SHADER & 3D GAME BUILT-INS (v2.3)
            // =================================================================
            "vec3" => {
                let x = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                let y = args.get(1).map(|v| v.as_f64()).unwrap_or(0.0);
                let z = args.get(2).map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(gfx::make_vec3(x, y, z));
            }
            "vec3-add" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-add() requires 2 vectors.")?)?;
                let b = gfx::parse_vec3(args.get(1).ok_or("vec3-add() requires 2 vectors.")?)?;
                let r = gfx::vec3_add(a, b);
                return Ok(gfx::make_vec3(r[0], r[1], r[2]));
            }
            "vec3-sub" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-sub() requires 2 vectors.")?)?;
                let b = gfx::parse_vec3(args.get(1).ok_or("vec3-sub() requires 2 vectors.")?)?;
                let r = gfx::vec3_sub(a, b);
                return Ok(gfx::make_vec3(r[0], r[1], r[2]));
            }
            "vec3-scale" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-scale() requires vec3 and scalar.")?)?;
                let s = args.get(1).map(|v| v.as_f64()).unwrap_or(1.0);
                let r = gfx::vec3_scale(a, s);
                return Ok(gfx::make_vec3(r[0], r[1], r[2]));
            }
            "vec3-dot" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-dot() requires 2 vectors.")?)?;
                let b = gfx::parse_vec3(args.get(1).ok_or("vec3-dot() requires 2 vectors.")?)?;
                return Ok(HoneyValue::Number(gfx::vec3_dot(a, b)));
            }
            "vec3-cross" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-cross() requires 2 vectors.")?)?;
                let b = gfx::parse_vec3(args.get(1).ok_or("vec3-cross() requires 2 vectors.")?)?;
                let r = gfx::vec3_cross(a, b);
                return Ok(gfx::make_vec3(r[0], r[1], r[2]));
            }
            "vec3-len" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-len() requires a vec3.")?)?;
                return Ok(HoneyValue::Number(gfx::vec3_len(a)));
            }
            "vec3-norm" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-norm() requires a vec3.")?)?;
                let r = gfx::vec3_norm(a);
                return Ok(gfx::make_vec3(r[0], r[1], r[2]));
            }
            "vec3-dist" => {
                let a = gfx::parse_vec3(args.first().ok_or("vec3-dist() requires 2 vectors.")?)?;
                let b = gfx::parse_vec3(args.get(1).ok_or("vec3-dist() requires 2 vectors.")?)?;
                return Ok(HoneyValue::Number(gfx::vec3_dist(a, b)));
            }
            "lerp" => {
                let a = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                let b = args.get(1).map(|v| v.as_f64()).unwrap_or(0.0);
                let t = args.get(2).map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(gfx::lerp(a, b, t)));
            }
            "smoothstep" => {
                let e0 = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                let e1 = args.get(1).map(|v| v.as_f64()).unwrap_or(1.0);
                let x = args.get(2).map(|v| v.as_f64()).unwrap_or(0.0);
                return Ok(HoneyValue::Number(gfx::smoothstep(e0, e1, x)));
            }
            "sin" => return Ok(HoneyValue::Number(args.first().map(|v| v.as_f64()).unwrap_or(0.0).sin())),
            "cos" => return Ok(HoneyValue::Number(args.first().map(|v| v.as_f64()).unwrap_or(0.0).cos())),
            "sqrt" => return Ok(HoneyValue::Number(args.first().map(|v| v.as_f64().max(0.0)).unwrap_or(0.0).sqrt())),
            "atan2" => {
                let y = args.first().map(|v| v.as_f64()).unwrap_or(0.0);
                let x = args.get(1).map(|v| v.as_f64()).unwrap_or(1.0);
                return Ok(HoneyValue::Number(y.atan2(x)));
            }
            "aabb-hit" => {
                let a = gfx::parse_vec3(args.first().ok_or("aabb-hit() requires posA, radA, posB, radB.")?)?;
                let ar = args.get(1).map(|v| v.as_f64()).unwrap_or(0.5);
                let b = gfx::parse_vec3(args.get(2).ok_or("aabb-hit() requires posA, radA, posB, radB.")?)?;
                let br = args.get(3).map(|v| v.as_f64()).unwrap_or(0.5);
                return Ok(HoneyValue::Bool(gfx::aabb_hit(a, ar, b, br)));
            }
            "step-physics" => {
                let pos = gfx::parse_vec3(args.first().ok_or("step-physics() requires pos, vel, accel, dt.")?)?;
                let vel = gfx::parse_vec3(args.get(1).ok_or("step-physics() requires pos, vel, accel, dt.")?)?;
                let acc = gfx::parse_vec3(args.get(2).ok_or("step-physics() requires pos, vel, accel, dt.")?)?;
                let dt = args.get(3).map(|v| v.as_f64()).unwrap_or(1.0 / 60.0);
                return Ok(gfx::step_physics(pos, vel, acc, dt));
            }
            "shader-valid" => {
                let id = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let key = Self::canonical_var(&id);
                let ok = self
                    .shaders
                    .get(&key)
                    .map(|s| s.validate().is_ok())
                    .unwrap_or(false);
                return Ok(HoneyValue::Bool(ok));
            }
            // =================================================================
            // HONEYSCRIPT v2.4 GENERAL-PURPOSE STDLIB (PYTHON + C# + C++ POWER)
            // =================================================================
            "json-parse" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return stdlib::json_parse(&raw);
            }
            "json-stringify" => {
                let v = args.first().cloned().unwrap_or(HoneyValue::Null);
                return Ok(HoneyValue::Text(stdlib::json_stringify(&v, false)));
            }
            "json-pretty" => {
                let v = args.first().cloned().unwrap_or(HoneyValue::Null);
                return Ok(HoneyValue::Text(stdlib::json_stringify(&v, true)));
            }
            "json-get" => {
                let root = args.first().cloned().unwrap_or(HoneyValue::Null);
                let path = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(stdlib::json_get(&root, &path));
            }
            "csv-parse" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(stdlib::csv_parse(&raw));
            }
            "csv-stringify" => {
                let v = args.first().cloned().unwrap_or(HoneyValue::Null);
                return Ok(HoneyValue::Text(stdlib::csv_stringify(&v)));
            }
            "regex-match" => {
                let text = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let pat = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(stdlib::regex_match(&text, &pat)?));
            }
            "regex-find" => {
                let text = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let pat = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(stdlib::regex_find(&text, &pat)?
                    .map(HoneyValue::Text)
                    .unwrap_or(HoneyValue::Null));
            }
            "regex-find-all" => {
                let text = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let pat = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let hits = stdlib::regex_find_all(&text, &pat)?;
                return Ok(HoneyValue::List(hits.into_iter().map(HoneyValue::Text).collect()));
            }
            "regex-replace" => {
                let text = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let pat = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let rep = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(stdlib::regex_replace(&text, &pat, &rep)?));
            }
            "now" => return Ok(HoneyValue::Text(stdlib::now_iso())),
            "unix-sec" => return Ok(HoneyValue::Number(stdlib::unix_sec() as f64)),
            "unix-ms" => return Ok(HoneyValue::Number(stdlib::unix_ms() as f64)),
            "date-format" => {
                let ts = match args.first() {
                    Some(v) => stdlib::parse_timestamp_sec(v)?,
                    None => stdlib::unix_sec(),
                };
                let fmt = args
                    .get(1)
                    .map(|v| v.to_display_string())
                    .unwrap_or_else(|| "YYYY-MM-DD HH:mm:ss".into());
                return Ok(HoneyValue::Text(stdlib::date_format(ts, &fmt)));
            }
            "date-add" => {
                let ts = match args.first() {
                    Some(v) => stdlib::parse_timestamp_sec(v)?,
                    None => stdlib::unix_sec(),
                };
                let delta = args.get(1).map(|v| v.as_f64()).unwrap_or(0.0) as i64;
                return Ok(HoneyValue::Text(stdlib::date_format(
                    ts + delta,
                    "YYYY-MM-DDTHH:mm:ssZ",
                )));
            }
            "date-diff" => {
                let a = args
                    .first()
                    .map(stdlib::parse_timestamp_sec)
                    .transpose()?
                    .unwrap_or(0);
                let b = args
                    .get(1)
                    .map(stdlib::parse_timestamp_sec)
                    .transpose()?
                    .unwrap_or(0);
                return Ok(HoneyValue::Number((a - b) as f64));
            }
            "uuid" => return Ok(HoneyValue::Text(stdlib::uuid_v4())),
            "base64-encode" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(base64_encode(s.as_bytes())));
            }
            "base64-decode" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let bytes = stdlib::base64_decode(&s)?;
                return Ok(HoneyValue::Text(String::from_utf8_lossy(&bytes).into_owned()));
            }
            "url-encode" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(stdlib::url_encode(&s)));
            }
            "url-decode" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(stdlib::url_decode(&s)));
            }
            "hex-encode" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(stdlib::hex_encode(s.as_bytes())));
            }
            "hex-decode" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let bytes = stdlib::hex_decode(&s)?;
                return Ok(HoneyValue::Text(String::from_utf8_lossy(&bytes).into_owned()));
            }
            "crc32" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Number(stdlib::crc32(s.as_bytes()) as f64));
            }
            "pack-u32" => {
                let n = args.first().map(|v| v.as_f64()).unwrap_or(0.0) as u32;
                return Ok(HoneyValue::Text(stdlib::hex_encode(&n.to_le_bytes())));
            }
            "unpack-u32" => {
                let s = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let b = stdlib::hex_decode(&s)?;
                if b.len() < 4 {
                    return Err("unpack-u32 requires at least 4 bytes (8 hex chars).".into());
                }
                return Ok(HoneyValue::Number(
                    u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                ));
            }
            "hmac-sha256" => {
                let msg = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let key = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(stdlib::hmac_sha256_hex(
                    key.as_bytes(),
                    msg.as_bytes(),
                )));
            }
            "password-hash" => {
                let pw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Text(stdlib::password_hash(&pw)));
            }
            "password-verify" => {
                let pw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let hash = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return Ok(HoneyValue::Bool(stdlib::password_verify(&pw, &hash)));
            }
            "jwt-sign" => {
                let payload = args.first().cloned().unwrap_or(HoneyValue::Null);
                let secret = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let ttl = args.get(2).map(|v| v.as_i64());
                return Ok(HoneyValue::Text(stdlib::jwt_sign(&payload, &secret, ttl)?));
            }
            "jwt-verify" => {
                let tok = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let secret = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return stdlib::jwt_verify(&tok, &secret);
            }
            "validate-type" => {
                let sname = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let val = args.get(1).cloned().unwrap_or(HoneyValue::Null);
                return Ok(HoneyValue::Bool(
                    self.validate_against_schema(&sname, &val).is_ok(),
                ));
            }
            "type-fields" => {
                let sname = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let cols = self
                    .type_schemas
                    .get(&sname)
                    .map(|s| {
                        s.fields
                            .iter()
                            .map(|(f, _)| f.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                return Ok(HoneyValue::Text(cols));
            }
            "get" | "dict-get" => {
                let container = args.first().cloned().unwrap_or(HoneyValue::Null);
                let key = args.get(1).cloned().unwrap_or(HoneyValue::Null);
                let def = args.get(2).cloned().unwrap_or(HoneyValue::Null);
                return Ok(match container {
                    HoneyValue::Map(m) => m.get(&key.to_display_string()).cloned().unwrap_or(def),
                    HoneyValue::List(v) => {
                        let idx = key.as_i64();
                        let actual = if idx < 0 { v.len() as i64 + idx } else { idx };
                        if actual >= 0 && (actual as usize) < v.len() {
                            v[actual as usize].clone()
                        } else {
                            def
                        }
                    }
                    _ => def,
                });
            }
            "set" | "dict-set" => {
                let container = args.first().cloned().unwrap_or(HoneyValue::Null);
                let key = args.get(1).cloned().unwrap_or(HoneyValue::Null);
                let val = args.get(2).cloned().unwrap_or(HoneyValue::Null);
                return Ok(match container {
                    HoneyValue::Map(mut m) => {
                        m.insert(key.to_display_string(), val);
                        HoneyValue::Map(m)
                    }
                    HoneyValue::List(mut v) => {
                        let idx = key.as_i64();
                        if idx >= 0 && (idx as usize) < v.len() {
                            v[idx as usize] = val;
                        }
                        HoneyValue::List(v)
                    }
                    _ => {
                        let mut m = BTreeMap::new();
                        m.insert(key.to_display_string(), val);
                        HoneyValue::Map(m)
                    }
                });
            }
            "keys" => {
                if let Some(HoneyValue::Map(m)) = args.first() {
                    return Ok(HoneyValue::List(
                        m.keys().cloned().map(HoneyValue::Text).collect(),
                    ));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "values" => {
                if let Some(HoneyValue::Map(m)) = args.first() {
                    return Ok(HoneyValue::List(m.values().cloned().collect()));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "entries" => {
                if let Some(HoneyValue::Map(m)) = args.first() {
                    return Ok(HoneyValue::List(
                        m.iter()
                            .map(|(k, v)| HoneyValue::List(vec![HoneyValue::Text(k.clone()), v.clone()]))
                            .collect(),
                    ));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "has-key" => {
                let k = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let hit = matches!(args.first(), Some(HoneyValue::Map(m)) if m.contains_key(&k));
                return Ok(HoneyValue::Bool(hit));
            }
            "merge" => {
                let mut out = BTreeMap::new();
                for a in args {
                    if let HoneyValue::Map(m) = a {
                        for (k, v) in m {
                            out.insert(k, v);
                        }
                    }
                }
                return Ok(HoneyValue::Map(out));
            }
            "range" => {
                let (start, end, step) = if args.len() == 1 {
                    (0i64, args[0].as_i64(), 1i64)
                } else {
                    (
                        args.first().map(|v| v.as_i64()).unwrap_or(0),
                        args.get(1).map(|v| v.as_i64()).unwrap_or(0),
                        args.get(2).map(|v| v.as_i64()).unwrap_or(1).max(1),
                    )
                };
                let mut out = Vec::new();
                let mut cur = start;
                while cur < end && out.len() < MAX_LOOP_ITERS {
                    out.push(HoneyValue::Number(cur as f64));
                    cur += step;
                }
                return Ok(HoneyValue::List(out));
            }
            "sort" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let desc = args
                        .get(1)
                        .map(|x| x.to_display_string().eq_ignore_ascii_case("desc") || x.is_truthy())
                        .unwrap_or(false);
                    return Ok(HoneyValue::List(stdlib::list_sort(v, None, desc)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "sort-by" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let field = args.get(1).map(|x| x.to_display_string()).unwrap_or_default();
                    let desc = args
                        .get(2)
                        .map(|x| x.to_display_string().eq_ignore_ascii_case("desc"))
                        .unwrap_or(false);
                    return Ok(HoneyValue::List(stdlib::list_sort(v, Some(&field), desc)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "reverse" => {
                return Ok(match args.first() {
                    Some(HoneyValue::List(v)) => {
                        let mut r = v.clone();
                        r.reverse();
                        HoneyValue::List(r)
                    }
                    Some(HoneyValue::Text(s)) => HoneyValue::Text(s.chars().rev().collect()),
                    _ => HoneyValue::List(Vec::new()),
                });
            }
            "unique" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    return Ok(HoneyValue::List(stdlib::list_unique(v)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "slice" => {
                let target = args.first().cloned().unwrap_or(HoneyValue::Null);
                let start = args.get(1).map(|v| v.as_i64()).unwrap_or(0);
                let end = args.get(2).map(|v| v.as_i64());
                return Ok(stdlib::list_slice(&target, start, end));
            }
            "flatten" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    return Ok(HoneyValue::List(stdlib::list_flatten(v)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "zip" => {
                if let (Some(HoneyValue::List(a)), Some(HoneyValue::List(b))) =
                    (args.first(), args.get(1))
                {
                    return Ok(HoneyValue::List(stdlib::list_zip(a, b)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "chunk" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let sz = args.get(1).map(|x| x.as_i64().max(1) as usize).unwrap_or(2);
                    return Ok(HoneyValue::List(stdlib::list_chunk(v, sz)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "pluck" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let f = args.get(1).map(|x| x.to_display_string()).unwrap_or_default();
                    return Ok(HoneyValue::List(stdlib::list_pluck(v, &f)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "group-by" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let f = args.get(1).map(|x| x.to_display_string()).unwrap_or_default();
                    return Ok(stdlib::list_group_by(v, &f));
                }
                return Ok(HoneyValue::Map(BTreeMap::new()));
            }
            "filter-eq" | "filter-gt" | "filter-lt" | "filter-contains" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let f = args.get(1).map(|x| x.to_display_string()).unwrap_or_default();
                    let target = args.get(2).cloned().unwrap_or(HoneyValue::Null);
                    let op = match lower.as_str() {
                        "filter-eq" => "eq",
                        "filter-gt" => "gt",
                        "filter-lt" => "lt",
                        _ => "contains",
                    };
                    return Ok(HoneyValue::List(stdlib::list_filter_field(v, &f, op, &target)));
                }
                return Ok(HoneyValue::List(Vec::new()));
            }
            "avg" | "min-of" | "max-of" | "sum-by" => {
                if let Some(HoneyValue::List(v)) = args.first() {
                    let field = args.get(1).map(|x| x.to_display_string());
                    let (sum, avg, min, max) = stdlib::list_numeric_stats(v, field.as_deref());
                    let out = match lower.as_str() {
                        "sum-by" => sum,
                        "avg" => avg,
                        "min-of" => min,
                        _ => max,
                    };
                    return Ok(HoneyValue::Number(out));
                }
                return Ok(HoneyValue::Number(0.0));
            }
            // Higher-order Python / C# LINQ pipelines invoking user `<fn>`!
            "map" => {
                let HoneyValue::List(items) = args.first().cloned().unwrap_or(HoneyValue::List(Vec::new())) else {
                    return Ok(HoneyValue::List(Vec::new()));
                };
                let fn_name = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let mut out = Vec::with_capacity(items.len());
                for item in items.into_iter().take(MAX_LOOP_ITERS) {
                    out.push(self.call_function(&fn_name, vec![item]));
                }
                return Ok(HoneyValue::List(out));
            }
            "filter" => {
                let HoneyValue::List(items) = args.first().cloned().unwrap_or(HoneyValue::List(Vec::new())) else {
                    return Ok(HoneyValue::List(Vec::new()));
                };
                if args.len() >= 3 {
                    let field = args[1].to_display_string();
                    let target = args[2].clone();
                    return Ok(HoneyValue::List(stdlib::list_filter_field(
                        &items, &field, "eq", &target,
                    )));
                }
                let fn_name = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let mut out = Vec::new();
                for item in items.into_iter().take(MAX_LOOP_ITERS) {
                    if self.call_function(&fn_name, vec![item.clone()]).is_truthy() {
                        out.push(item);
                    }
                }
                return Ok(HoneyValue::List(out));
            }
            "reduce" => {
                let HoneyValue::List(items) = args.first().cloned().unwrap_or(HoneyValue::List(Vec::new())) else {
                    return Ok(args.get(2).cloned().unwrap_or(HoneyValue::Null));
                };
                let fn_name = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let mut acc = args.get(2).cloned().unwrap_or(HoneyValue::Number(0.0));
                for item in items.into_iter().take(MAX_LOOP_ITERS) {
                    acc = self.call_function(&fn_name, vec![acc, item]);
                }
                return Ok(acc);
            }
            // Full HTTP Client (`http-get`, `http-post`, `http-request`) — blocked in strict `Sandboxed` mode
            "http-get" | "http-post" | "http-request" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: outbound HTTP requests are disabled in strict sandbox mode.".into());
                }
                let (method, url, headers_val, body) = match lower.as_str() {
                    "http-get" => (
                        "GET".to_string(),
                        args.first().map(|v| v.to_display_string()).unwrap_or_default(),
                        args.get(1).cloned(),
                        String::new(),
                    ),
                    "http-post" => (
                        "POST".to_string(),
                        args.first().map(|v| v.to_display_string()).unwrap_or_default(),
                        args.get(2).cloned(),
                        args.get(1)
                            .map(|v| match v {
                                HoneyValue::Map(_) | HoneyValue::List(_) => stdlib::json_stringify(v, false),
                                other => other.to_display_string(),
                            })
                            .unwrap_or_default(),
                    ),
                    _ => (
                        args.first().map(|v| v.to_display_string()).unwrap_or_else(|| "GET".into()),
                        args.get(1).map(|v| v.to_display_string()).unwrap_or_default(),
                        args.get(2).cloned(),
                        args.get(3)
                            .map(|v| match v {
                                HoneyValue::Map(_) | HoneyValue::List(_) => stdlib::json_stringify(v, false),
                                other => other.to_display_string(),
                            })
                            .unwrap_or_default(),
                    ),
                };
                let mut hdrs = BTreeMap::new();
                if let Some(HoneyValue::Map(m)) = headers_val {
                    for (k, v) in m {
                        hdrs.insert(k, v.to_display_string());
                    }
                }
                return stdlib::http_request_native(&method, &url, &hdrs, &body);
            }
            // OS Process Automation (`exec`) — strictly opt-in (`--allow-proc` or `Unrestricted`)
            "exec" => {
                if !self.allow_proc && !matches!(self.sandbox, SandboxPolicy::Unrestricted) {
                    return Err(
                        "Security error: exec() is disabled by default (enable with --allow-proc)."
                            .into(),
                    );
                }
                let prog = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                if prog.trim().is_empty() {
                    return Err("exec() requires a command name.".into());
                }
                let mut cmd = std::process::Command::new(prog.trim());
                for a in args.iter().skip(1) {
                    cmd.arg(a.to_display_string());
                }
                if let Some(ref bd) = self.base_dir {
                    cmd.current_dir(bd);
                }
                let out = cmd
                    .output()
                    .map_err(|e| format!("exec('{}') failed: {}", prog, e))?;
                let mut res = BTreeMap::new();
                res.insert(
                    "status".into(),
                    HoneyValue::Number(out.status.code().unwrap_or(-1) as f64),
                );
                res.insert("ok".into(), HoneyValue::Bool(out.status.success()));
                res.insert(
                    "stdout".into(),
                    HoneyValue::Text(String::from_utf8_lossy(&out.stdout).into_owned()),
                );
                res.insert(
                    "stderr".into(),
                    HoneyValue::Text(String::from_utf8_lossy(&out.stderr).into_owned()),
                );
                return Ok(HoneyValue::Map(res));
            }
            "concat" => {
                let joined: String = args.iter().map(|a| a.to_display_string()).collect();
                return Ok(HoneyValue::Text(joined));
            }
            "read" => {
                if let Some(arg) = args.first() {
                    let s = arg.to_display_string();
                    let path = self.resolve_file_target(&s)?;
                    return std::fs::read_to_string(&path)
                        .map(HoneyValue::Text)
                        .map_err(|e| format!("File read error '{}': {}", path.display(), e));
                }
                return Err("read() requires a file handle or path".into());
            }
            "exists" => {
                if let Some(arg) = args.first() {
                    let s = arg.to_display_string();
                    let path = self.resolve_file_target(&s)?;
                    return Ok(HoneyValue::Bool(path.exists()));
                }
                return Ok(HoneyValue::Bool(false));
            }
            "env" => {
                let allowed = matches!(
                    self.sandbox,
                    SandboxPolicy::Unrestricted | SandboxPolicy::ProjectConfined { allow_env: true }
                );
                if !allowed {
                    return Err(
                        "Security error: env() is disabled in sandboxed mode (enable with --allow-env)."
                            .into(),
                    );
                }
                if let Some(arg) = args.first() {
                    let key = arg.to_display_string();
                    return Ok(std::env::var(&key)
                        .map(HoneyValue::Text)
                        .unwrap_or(HoneyValue::Text(String::new())));
                }
                return Ok(HoneyValue::Text(String::new()));
            }
            "recv" | "chan-recv" => {
                if let Some(first) = args.first() {
                    let raw = first.to_display_string();
                    let cname = Self::canonical_var(raw.trim_start_matches("chan:"));
                    if let Some(ch) = self.channels.get(&cname).cloned() {
                        let timeout = args.get(1).map(|v| v.as_f64() as u64).unwrap_or(2000);
                        return match ch.recv(timeout)? {
                            Some(v) => Ok(v),
                            None => Ok(HoneyValue::Null),
                        };
                    }
                }
                if let Some(HoneyValue::List(v)) = args.first() {
                    if let Some(first) = v.first().cloned() {
                        return Ok(first);
                    }
                }
                return Err("Channel is empty".into());
            }
            "chan-send" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let cname = Self::canonical_var(raw.trim_start_matches("chan:"));
                let payload = args.get(1).cloned().unwrap_or(HoneyValue::Null);
                let ch = self
                    .channels
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("Unknown <channel> '{}'.", cname))?;
                ch.send(payload)?;
                return Ok(HoneyValue::Bool(true));
            }
            "chan-try-recv" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let cname = Self::canonical_var(raw.trim_start_matches("chan:"));
                let ch = self
                    .channels
                    .get(&cname)
                    .cloned()
                    .ok_or_else(|| format!("Unknown <channel> '{}'.", cname))?;
                return Ok(ch.try_recv()?.unwrap_or(HoneyValue::Null));
            }
            "chan-len" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let cname = Self::canonical_var(raw.trim_start_matches("chan:"));
                let n = self.channels.get(&cname).map(|c| c.len()).unwrap_or(0);
                return Ok(HoneyValue::Number(n as f64));
            }
            "chan-close" => {
                let raw = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let cname = Self::canonical_var(raw.trim_start_matches("chan:"));
                if let Some(ch) = self.channels.get(&cname) {
                    ch.close();
                }
                return Ok(HoneyValue::Bool(true));
            }
            // Go-style parallel function spawning & awaiting
            "spawn-call" => {
                let fn_name = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let call_args: Vec<HoneyValue> = args.iter().skip(1).cloned().collect();
                let mut worker_rt = self.clone();
                worker_rt.debug_enabled = false;
                let handle = std::thread::spawn(move || {
                    worker_rt.vm_steps = 0;
                    worker_rt.call_fn(&fn_name, call_args, None)
                });
                let tid = self.next_task_id;
                self.next_task_id += 1;
                if let Ok(mut map) = self.tasks.lock() {
                    map.insert(
                        tid,
                        SpawnedTask {
                            id: tid,
                            handle: Some(handle),
                            result: None,
                        },
                    );
                }
                return Ok(HoneyValue::Number(tid as f64));
            }
            "task-await" => {
                let tid = args.first().map(|v| v.as_f64() as u64).unwrap_or(0);
                let mut handle_opt = None;
                if let Ok(mut map) = self.tasks.lock() {
                    if let Some(t) = map.get_mut(&tid) {
                        if let Some(ref res) = t.result {
                            return res.clone();
                        }
                        handle_opt = t.handle.take();
                    }
                }
                if let Some(h) = handle_opt {
                    let res = match h.join() {
                        Ok(r) => r,
                        Err(_) => Err("Spawned worker thread panicked.".into()),
                    };
                    if let Ok(mut map) = self.tasks.lock() {
                        if let Some(t) = map.get_mut(&tid) {
                            t.result = Some(res.clone());
                        }
                    }
                    return res;
                }
                return Ok(HoneyValue::Null);
            }
            "await-all" => {
                let ids: Vec<u64> = self
                    .tasks
                    .lock()
                    .map(|m| m.keys().copied().collect())
                    .unwrap_or_default();
                let mut results = Vec::new();
                for tid in ids {
                    let mut handle_opt = None;
                    if let Ok(mut map) = self.tasks.lock() {
                        if let Some(t) = map.get_mut(&tid) {
                            if let Some(ref res) = t.result {
                                results.push(res.clone()?);
                                continue;
                            }
                            handle_opt = t.handle.take();
                        }
                    }
                    if let Some(h) = handle_opt {
                        let res = match h.join() {
                            Ok(r) => r,
                            Err(_) => Err("Spawned worker thread panicked.".into()),
                        };
                        if let Ok(mut map) = self.tasks.lock() {
                            if let Some(t) = map.get_mut(&tid) {
                                t.result = Some(res.clone());
                            }
                        }
                        results.push(res?);
                    }
                }
                return Ok(HoneyValue::List(results));
            }
            // Elixir-style worker supervision (auto-restarts failing worker up to max_restarts)
            "supervisor-run" | "supervise" => {
                let raw_id = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let skey = Self::canonical_var(raw_id.trim_start_matches("supervisor:"));
                let (fn_name, max_restarts, is_decl) = if let Some(sup) = self.supervisors.get(&skey) {
                    (sup.fn_name.clone(), sup.max_restarts, true)
                } else {
                    let max_r = args.get(1).map(|v| v.as_f64() as usize).unwrap_or(3).clamp(0, 64);
                    (raw_id.clone(), max_r, false)
                };
                let mut restarts = 0usize;
                let mut last_err: Option<String> = None;
                let mut final_val = HoneyValue::Null;
                let mut succeeded = false;
                for attempt in 0..=max_restarts {
                    match self.call_fn(&fn_name, vec![HoneyValue::Number(attempt as f64)], self_node) {
                        Ok(v) => {
                            final_val = v;
                            succeeded = true;
                            break;
                        }
                        Err(e) => {
                            last_err = Some(e);
                            if attempt < max_restarts {
                                restarts += 1;
                            }
                        }
                    }
                }
                if is_decl {
                    if let Some(sup) = self.supervisors.get_mut(&skey) {
                        sup.restarts_used = restarts;
                        sup.last_error = last_err.clone();
                        sup.status = if succeeded { "healthy".into() } else { "failed".into() };
                    }
                }
                let mut m = BTreeMap::new();
                m.insert("ok".into(), HoneyValue::Bool(succeeded));
                m.insert("restarts".into(), HoneyValue::Number(restarts as f64));
                m.insert("value".into(), final_val);
                m.insert(
                    "last_error".into(),
                    last_err.map(HoneyValue::Text).unwrap_or(HoneyValue::Null),
                );
                return Ok(HoneyValue::Map(m));
            }
            "supervisor-status" => {
                let raw_id = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let skey = Self::canonical_var(raw_id.trim_start_matches("supervisor:"));
                if let Some(sup) = self.supervisors.get(&skey) {
                    return Ok(sup.to_honey_value());
                }
                return Ok(HoneyValue::Null);
            }
            // RFC 6455 WebSocket & SSE outbox helpers
            "ws-send" | "ws-broadcast" => {
                let msg = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                self.ws_outbox.push(msg);
                return Ok(HoneyValue::Bool(true));
            }
            "sse-send" => {
                if args.len() >= 2 {
                    let ev = args[0].to_display_string();
                    let data = args[1].to_display_string();
                    self.sse_outbox.push((Some(ev), data));
                } else if let Some(data) = args.first() {
                    self.sse_outbox.push((None, data.to_display_string()));
                }
                return Ok(HoneyValue::Bool(true));
            }
            // Multipart upload inspection & project-confined save
            "upload-count" => {
                return Ok(HoneyValue::Number(self.uploaded_files.len() as f64));
            }
            "upload-name" => {
                let idx = args.first().map(|v| v.as_f64() as usize).unwrap_or(0);
                return Ok(HoneyValue::Text(
                    self.uploaded_files
                        .get(idx)
                        .map(|f| f.filename.clone())
                        .unwrap_or_default(),
                ));
            }
            "upload-size" => {
                let idx = args.first().map(|v| v.as_f64() as usize).unwrap_or(0);
                return Ok(HoneyValue::Number(
                    self.uploaded_files
                        .get(idx)
                        .map(|f| f.bytes.len() as f64)
                        .unwrap_or(0.0),
                ));
            }
            "upload-text" => {
                let idx = args.first().map(|v| v.as_f64() as usize).unwrap_or(0);
                return Ok(HoneyValue::Text(
                    self.uploaded_files
                        .get(idx)
                        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
                        .unwrap_or_default(),
                ));
            }
            "upload-save" => {
                let idx = args.first().map(|v| v.as_f64() as usize).unwrap_or(0);
                let dest = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let bytes = self
                    .uploaded_files
                    .get(idx)
                    .map(|f| f.bytes.clone())
                    .ok_or_else(|| format!("No uploaded file at index {}.", idx))?;
                let path = self.resolve_file_target(&dest)?;
                if let Some(p) = path.parent() {
                    if !p.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(p);
                    }
                }
                std::fs::write(&path, &bytes)
                    .map_err(|e| format!("Failed to save upload '{}': {}", path.display(), e))?;
                return Ok(HoneyValue::Bool(true));
            }
            // Flat Bytecode VM compiler & executor (`vm-compile("fn")`, `vm-run("fn", ...)`)
            "vm-compile" => {
                let fn_name = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let frec = self
                    .functions
                    .get(&fn_name)
                    .cloned()
                    .ok_or_else(|| format!("Unknown function '{}' for vm-compile.", fn_name))?;
                let chunk = compile_fn_to_bytecode(&fn_name, &frec.params, &frec.body)?;
                let op_count = chunk.ops.len();
                self.bytecode_cache.insert(fn_name, chunk);
                return Ok(HoneyValue::Number(op_count as f64));
            }
            "vm-run" => {
                let fn_name = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let call_args: Vec<HoneyValue> = args.iter().skip(1).cloned().collect();
                if !self.bytecode_cache.contains_key(&fn_name) {
                    if let Some(frec) = self.functions.get(&fn_name).cloned() {
                        if let Ok(chunk) = compile_fn_to_bytecode(&fn_name, &frec.params, &frec.body) {
                            self.bytecode_cache.insert(fn_name.clone(), chunk);
                        }
                    }
                }
                if let Some(chunk) = self.bytecode_cache.get(&fn_name).cloned() {
                    return run_bytecode(&chunk, &call_args, &self.state);
                }
                return self.call_fn(&fn_name, call_args, self_node);
            }
            // Database Schema Migrations (`db-migrate($store, "001_init", "CREATE TABLE ...")`)
            "db-migrate" => {
                let raw_db = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let db_key = Self::canonical_var(raw_db.trim_start_matches("db:"));
                let ver = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let sql_stmt = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                let db = self
                    .databases
                    .get_mut(&db_key)
                    .ok_or_else(|| format!("Unknown <db> '{}'.", db_key))?;
                let applied = db.migrate(&ver, &sql_stmt)?;
                return Ok(HoneyValue::Bool(applied));
            }
            // Native Redis RESP2 wire-protocol client
            "redis-connect" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: redis-connect() is disabled in Sandboxed mode.".into());
                }
                let id = Self::canonical_var(&args.first().map(|v| v.to_display_string()).unwrap_or_default());
                let addr = args.get(1).map(|v| v.to_display_string()).unwrap_or_else(|| "127.0.0.1:6379".into());
                let pw = args.get(2).map(|v| v.to_display_string());
                self.redis_conns.insert(id, (addr, pw));
                return Ok(HoneyValue::Bool(true));
            }
            "redis-cmd" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: redis-cmd() is disabled in Sandboxed mode.".into());
                }
                let id = Self::canonical_var(&args.first().map(|v| v.to_display_string()).unwrap_or_default());
                let (addr, pw) = self
                    .redis_conns
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| format!("Unknown Redis connection '{}'. Call redis-connect() first.", id))?;
                let cmd_args: Vec<String> = args.iter().skip(1).map(|v| v.to_display_string()).collect();
                return redis_execute(&addr, &cmd_args, pw.as_deref());
            }
            "redis-set" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: redis-set() is disabled in Sandboxed mode.".into());
                }
                let id = Self::canonical_var(&args.first().map(|v| v.to_display_string()).unwrap_or_default());
                let (addr, pw) = self
                    .redis_conns
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| format!("Unknown Redis connection '{}'.", id))?;
                let k = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                let v = args.get(2).map(|v| v.to_display_string()).unwrap_or_default();
                return redis_execute(&addr, &["SET".into(), k, v], pw.as_deref());
            }
            "redis-get" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: redis-get() is disabled in Sandboxed mode.".into());
                }
                let id = Self::canonical_var(&args.first().map(|v| v.to_display_string()).unwrap_or_default());
                let (addr, pw) = self
                    .redis_conns
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| format!("Unknown Redis connection '{}'.", id))?;
                let k = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return redis_execute(&addr, &["GET".into(), k], pw.as_deref());
            }
            // Native PostgreSQL v3.0 wire-protocol client
            "pg-connect" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: pg-connect() is disabled in Sandboxed mode.".into());
                }
                let id = Self::canonical_var(&args.first().map(|v| v.to_display_string()).unwrap_or_default());
                let addr = args.get(1).map(|v| v.to_display_string()).unwrap_or_else(|| "127.0.0.1:5432".into());
                let user = args.get(2).map(|v| v.to_display_string()).unwrap_or_else(|| "postgres".into());
                let database = args.get(3).map(|v| v.to_display_string()).unwrap_or_else(|| user.clone());
                let password = args.get(4).map(|v| v.to_display_string()).unwrap_or_default();
                self.pg_conns.insert(
                    id,
                    PgConnConfig {
                        addr,
                        user,
                        database,
                        password,
                    },
                );
                return Ok(HoneyValue::Bool(true));
            }
            "pg-query" => {
                if matches!(self.sandbox, SandboxPolicy::Sandboxed) {
                    return Err("Security error: pg-query() is disabled in Sandboxed mode.".into());
                }
                let id = Self::canonical_var(&args.first().map(|v| v.to_display_string()).unwrap_or_default());
                let cfg = self
                    .pg_conns
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| format!("Unknown PostgreSQL connection '{}'. Call pg-connect() first.", id))?;
                let sql_stmt = args.get(1).map(|v| v.to_display_string()).unwrap_or_default();
                return pg_execute_query(&cfg, &sql_stmt);
            }
            // Parallel GPU Compute Shader Dispatch (`gpu-dispatch($kernel, $tensor, $param?)`)
            "gpu-dispatch" => {
                let raw_k = args.first().map(|v| v.to_display_string()).unwrap_or_default();
                let kkey = Self::canonical_var(raw_k.trim_start_matches("compute:"));
                let kernel = self
                    .compute_kernels
                    .get(&kkey)
                    .cloned()
                    .ok_or_else(|| format!("Unknown <compute> kernel '{}'.", kkey))?;
                let t_val = args
                    .get(1)
                    .ok_or_else(|| "gpu-dispatch() requires a tensor as 2nd argument.".to_string())?;
                let tensor = Tensor::from_honey_value(t_val)?;
                let param = args.get(2).map(|v| v.as_f64()).unwrap_or(1.0);
                let out = kernel.dispatch(&tensor, param)?;
                return Ok(out.to_honey_value());
            }
            // Cross-Platform Device Hardware Bridge (`device-info`, `device-gps`, `device-camera`, `device-biometric`, `device-notify`)
            "device-info" => return device_call("info", &args, self.allow_device),
            "device-gps" => return device_call("gps", &args, self.allow_device),
            "device-camera" => return device_call("camera", &args, self.allow_device),
            "device-biometric" => return device_call("biometric", &args, self.allow_device),
            "device-notify" => return device_call("notify", &args, self.allow_device),
            "cast" => {
                return Ok(args.first().cloned().unwrap_or(HoneyValue::Null));
            }
            "close" => {
                return Ok(HoneyValue::Bool(true));
            }
            _ => {
                *not_builtin = true;
                return Ok(HoneyValue::Null);
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr, self_node: Option<NodeId>) -> Result<HoneyValue, String> {
        match expr {
            Expr::Literal(v) => Ok(v.clone()),
            Expr::RawTokens(s) => Ok(HoneyValue::Text(s.clone())),
            Expr::SelectorRef(sel) => Ok(HoneyValue::Text(sel.clone())),
            Expr::Var(name) => {
                if let Some(val) = self.get_var(name) {
                    Ok(val)
                } else {
                    // Bare CSS keyword token like `smoky-neon-purple`, `gold`, `lime`
                    Ok(HoneyValue::Text(name.clone()))
                }
            }
            Expr::List(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for e in items {
                    vals.push(self.eval_expr(e, self_node)?);
                }
                Ok(HoneyValue::List(vals))
            }
            Expr::Map(pairs) => {
                let mut m = BTreeMap::new();
                for (k, v) in pairs {
                    m.insert(k.clone(), self.eval_expr(v, self_node)?);
                }
                Ok(HoneyValue::Map(m))
            }
            Expr::Unary { op, rhs } => {
                let v = self.eval_expr(rhs, self_node)?;
                Ok(match op {
                    UnaryOp::Neg => HoneyValue::Number(-v.as_f64()),
                    UnaryOp::Not => HoneyValue::Bool(!v.is_truthy()),
                    UnaryOp::BitNot => v.bit_not(),
                })
            }
            Expr::Binary { lhs, op, rhs } => {
                let a = self.eval_expr(lhs, self_node)?;
                let b = self.eval_expr(rhs, self_node)?;
                match op {
                    BinOp::Add => Ok(a.add(&b)),
                    BinOp::Sub => Ok(a.sub(&b)),
                    BinOp::Mul => Ok(a.mul(&b)),
                    BinOp::Div => a.div_checked(&b),
                    BinOp::Mod => {
                        let d = b.as_f64();
                        if d.abs() < 1e-12 {
                            return Err("Modulo by zero".into());
                        }
                        Ok(HoneyValue::Number(a.as_f64() % d))
                    }
                    BinOp::BitAnd => Ok(a.bit_and(&b)),
                    BinOp::BitOr => Ok(a.bit_or(&b)),
                    BinOp::BitXor => Ok(a.bit_xor(&b)),
                    BinOp::Shl => Ok(a.shl(&b)),
                    BinOp::Shr => Ok(a.shr(&b)),
                    BinOp::Eq => Ok(HoneyValue::Bool(a.eq_loose(&b))),
                    BinOp::Neq => Ok(HoneyValue::Bool(!a.eq_loose(&b))),
                    BinOp::Lt => Ok(HoneyValue::Bool(a.as_f64() < b.as_f64())),
                    BinOp::Lte => Ok(HoneyValue::Bool(a.as_f64() <= b.as_f64())),
                    BinOp::Gt => Ok(HoneyValue::Bool(a.as_f64() > b.as_f64())),
                    BinOp::Gte => Ok(HoneyValue::Bool(a.as_f64() >= b.as_f64())),
                    BinOp::And => Ok(HoneyValue::Bool(a.is_truthy() && b.is_truthy())),
                    BinOp::Or => Ok(HoneyValue::Bool(a.is_truthy() || b.is_truthy())),
                }
            }
            Expr::Call { name, args } => {
                let mut vals = Vec::with_capacity(args.len());
                for e in args {
                    vals.push(self.eval_expr(e, self_node)?);
                }
                self.call_fn(name, vals, self_node)
            }
            Expr::Member { object, field } => {
                let obj = self.eval_expr(object, self_node)?;
                if let HoneyValue::Map(m) = obj {
                    return Ok(m.get(field).cloned().unwrap_or(HoneyValue::Null));
                }
                if let HoneyValue::Text(sel) = obj {
                    if let Some(&uid) = self.dom.query(&sel, self_node).first() {
                        if let Some(n) = self.dom.get(uid) {
                            if field == "text" {
                                return Ok(HoneyValue::Text(n.text.clone()));
                            }
                            if let Some(sv) = n.styles.get(field) {
                                return Ok(sv.clone());
                            }
                            if let Some(av) = n.attrs.get(field) {
                                return Ok(HoneyValue::Text(av.clone()));
                            }
                        }
                    }
                }
                Ok(HoneyValue::Null)
            }
            Expr::Index { object, index } => {
                let obj = self.eval_expr(object, self_node)?;
                let idx = self.eval_expr(index, self_node)?;
                if let HoneyValue::List(ref v) = obj {
                    let i = idx.as_i64();
                    if i >= 0 && (i as usize) < v.len() {
                        return Ok(v[i as usize].clone());
                    }
                }
                if let HoneyValue::Map(ref m) = obj {
                    let k = idx.to_display_string();
                    return Ok(m.get(&k).cloned().unwrap_or(HoneyValue::Null));
                }
                Ok(HoneyValue::Null)
            }
        }
    }

    fn re_expand_each_for(&mut self, list_var: &str) {
        let key = Self::canonical_var(list_var);
        let matching: Vec<EachBinding> = self
            .each_bindings
            .iter()
            .filter(|b| b.list_var == key)
            .cloned()
            .collect();
        for b in matching {
            let mut deferred = Vec::new();
            self.expand_each_binding(&b, &mut deferred);
            for (uid, sid, stmts) in deferred {
                self.run_stmts_checked(&stmts, uid, sid);
            }
        }
    }

    /// Refreshes all reactive `if="..."` visibility flags and `$var` / `{$var}` / `{expr}` text & attribute interpolations.
    pub fn refresh_reactive_dom(&mut self) {
        // 1. Evaluate reactive `if="..."` visibility flags
        let if_list = self.if_bindings.clone();
        for ib in if_list {
            let prev = self.active_scope;
            self.active_scope = ib.scope_id;
            let show = self
                .eval_expr(&ib.cond_expr, Some(ib.node_uid))
                .map(|v| v.is_truthy())
                .unwrap_or(false);
            self.active_scope = prev;
            if let Some(n) = self.dom.get_mut(ib.node_uid) {
                n.visible = show;
            }
        }

        // 2. Interpolate raw_text & raw_attrs across all live DOM nodes using each node's scope
        let prev_scope = self.active_scope;
        for uid in 0..self.dom.nodes.len() {
            if self.dom.nodes[uid].removed {
                continue;
            }
            let scope = self.dom.nodes[uid].scope_id;
            self.active_scope = scope;

            let raw = self.dom.nodes[uid].raw_text.clone();
            if raw.contains('$') || raw.contains('{') {
                let rendered = self.interpolate_string(&raw);
                self.dom.nodes[uid].text = rendered;
            }

            let raw_attrs = self.dom.nodes[uid].raw_attrs.clone();
            for (k, v) in raw_attrs {
                if k == "if" || k == "style" || k == "bind" || k == "bind-x" || k == "bind-y" {
                    continue;
                }
                if v.contains('$') || v.contains('{') {
                    let rendered = self.interpolate_string(&v);
                    self.dom.nodes[uid].attrs.insert(k, rendered);
                }
            }
        }
        self.active_scope = prev_scope;
    }

    /// Interpolates bare `$var`, `$club.name`, `{$count}px`, `{len($crew)}`, legacy `{cash}`,
    /// preserves literal `$50` (digit after `$`), and unescapes `\$` -> literal `$`!
    pub fn interpolate_string(&mut self, input: &str) -> String {
        let bytes = input.as_bytes();
        let mut i = 0;
        let mut out = String::with_capacity(input.len());

        while i < bytes.len() {
            // 0. Preserve PHP tags (`<?php ... ?>` / `<?= ... ?>`) verbatim so PHP `$vars` never collide!
            if bytes[i] == b'<'
                && i + 2 < bytes.len()
                && bytes[i + 1] == b'?'
                && (bytes[i + 2] == b'='
                    || input[i..].len() >= 5 && input[i..i + 5].eq_ignore_ascii_case("<?php"))
            {
                if let Some(rel_end) = input[i + 2..].find("?>") {
                    let end = i + 2 + rel_end + 2;
                    out.push_str(&input[i..end]);
                    i = end;
                    continue;
                }
            }

            // 1. Escaped dollar sign `\$` -> literal `$`, `\{` -> literal `{`
            if bytes[i] == b'\\' && i + 1 < bytes.len() && (bytes[i + 1] == b'$' || bytes[i + 1] == b'{') {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }

            // 2. Braced interpolation: `{$cash}`, `{$club.name}`, `{cash}`, `{len($crew)}`
            if bytes[i] == b'{' {
                if let Some(rel_close) = input[i + 1..].find('}') {
                    let inner = input[i + 1..i + 1 + rel_close].trim();
                    if !inner.is_empty() {
                        if let Some(v) = self.eval_interpolation_token(inner) {
                            out.push_str(&v);
                            i += rel_close + 2;
                            continue;
                        }
                    }
                }
                out.push('{');
                i += 1;
                continue;
            }

            // 3. Bare `$var` or `$obj.field` (ONLY when followed by ASCII letter or `_`, so `$50` stays literal!)
            if bytes[i] == b'$'
                && i + 1 < bytes.len()
                && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_')
            {
                let start = i + 1;
                let mut j = start;
                while j < bytes.len() {
                    let c = bytes[j];
                    if c.is_ascii_alphanumeric() || c == b'_' {
                        j += 1;
                    } else if (c == b'-' || c == b'.')
                        && j + 1 < bytes.len()
                        && (bytes[j + 1].is_ascii_alphanumeric() || bytes[j + 1] == b'_')
                    {
                        j += 1;
                    } else {
                        break;
                    }
                }
                let ident = &input[start..j];
                if let Some(v) = self.get_var(ident) {
                    out.push_str(&v.to_display_string());
                    i = j;
                    continue;
                }
            }

            // Advance one valid UTF-8 char
            if let Some(ch) = input[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        out
    }

    fn eval_interpolation_token(&mut self, inner: &str) -> Option<String> {
        let trimmed = inner.trim();
        if let Some(v) = self.get_var(trimmed) {
            return Some(v.to_display_string());
        }
        // Expression inside braces such as `{len($crew)}` or `{calc($a + $b)}`
        // Security: restrict `{...}` template interpolation to pure read-only expressions (ZERO I/O / side effects!)
        if trimmed.contains('(') || trimmed.contains(' ') {
            if let Ok(expr) = parse_expr(trimmed) {
                if is_pure_interpolation_expr(&expr) {
                    if let Ok(val) = self.eval_expr(&expr, None) {
                        return Some(val.to_display_string());
                    }
                }
            }
        }
        None
    }
}

fn is_pure_interpolation_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(_) | Expr::Var(_) | Expr::RawTokens(_) | Expr::SelectorRef(_) => true,
        Expr::Unary { rhs, .. } => is_pure_interpolation_expr(rhs),
        Expr::Binary { lhs, rhs, .. } => {
            is_pure_interpolation_expr(lhs) && is_pure_interpolation_expr(rhs)
        }
        Expr::Member { object, .. } => is_pure_interpolation_expr(object),
        Expr::Index { object, index } => {
            is_pure_interpolation_expr(object) && is_pure_interpolation_expr(index)
        }
        Expr::List(items) => items.iter().all(is_pure_interpolation_expr),
        Expr::Map(pairs) => pairs.iter().all(|(_, v)| is_pure_interpolation_expr(v)),
        Expr::Call { name, args } => {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "len"
                    | "count"
                    | "round"
                    | "floor"
                    | "ceil"
                    | "abs"
                    | "min"
                    | "max"
                    | "lowercase"
                    | "uppercase"
                    | "trim"
                    | "contains"
                    | "concat"
            ) && args.iter().all(is_pure_interpolation_expr)
        }
    }
}

/// Escapes `$` and `{` inside substituted loop values so user-entered data can NEVER trigger second-order SSTI!
fn escape_interp_literal(raw: &str) -> String {
    raw.replace('$', "\\$").replace('{', "\\{")
}

/// Replaces ONLY occurrences of `$item_var` / `{$item_var}` in a cloned `<each>` template node,
/// leaving any other `$vars` untouched for reactive updates while keeping user data inert.
fn substitute_loop_var_in_node(node: &mut HtmlNode, item_var: &str, escaped_val: &str) {
    node.text = replace_single_var_token(&node.text, item_var, escaped_val);
    let keys: Vec<String> = node.attrs.keys().cloned().collect();
    for k in keys {
        if k == "if" || k == "style" {
            continue;
        }
        if let Some(v) = node.attrs.get(&k).cloned() {
            node.attrs
                .insert(k, replace_single_var_token(&v, item_var, escaped_val));
        }
    }
    for ch in &mut node.children {
        substitute_loop_var_in_node(ch, item_var, escaped_val);
    }
}

fn replace_single_var_token(input: &str, var_name: &str, replacement: &str) -> String {
    let braced_dollar = format!("{{${}}}", var_name);
    let braced_bare = format!("{{{}}}", var_name);
    let tmp = input
        .replace(&braced_dollar, replacement)
        .replace(&braced_bare, replacement);

    let bytes = tmp.as_bytes();
    let vbytes = var_name.as_bytes();
    let mut out = String::with_capacity(tmp.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'$' {
            out.push_str("\\$");
            i += 2;
            continue;
        }
        if bytes[i] == b'$'
            && i + 1 + vbytes.len() <= bytes.len()
            && &bytes[i + 1..i + 1 + vbytes.len()] == vbytes
        {
            let after = bytes.get(i + 1 + vbytes.len()).copied();
            let continues = after
                .map(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
                .unwrap_or(false);
            if !continues {
                out.push_str(replacement);
                i += 1 + vbytes.len();
                continue;
            }
        }
        if let Some(ch) = tmp[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub(crate) fn is_valid_email(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 5 || t.len() > 254 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((local, domain)) = t.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || domain.starts_with('.') || domain.ends_with('.') {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty() && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

pub(crate) fn is_valid_http_url(s: &str) -> bool {
    let t = s.trim();
    if t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let rest = if let Some(r) = t.strip_prefix("https://") {
        r
    } else if let Some(r) = t.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let host = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
    !host.is_empty() && (host.contains('.') || host.starts_with("localhost"))
}

fn resolve_db_handle(arg: Option<&HoneyValue>) -> Result<String, String> {
    let raw = arg
        .map(|v| v.to_display_string())
        .unwrap_or_default();
    let clean = raw
        .trim()
        .strip_prefix("db:")
        .unwrap_or(raw.trim())
        .trim_start_matches('$');
    if clean.is_empty() {
        return Err("DB operation requires a database handle (e.g. `$store`).".into());
    }
    Ok(clean.to_string())
}
