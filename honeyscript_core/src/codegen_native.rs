use crate::ast::{BinOp, Expr, HoneyDocument, HtmlNode, Stmt, StructDecl, UnaryOp};
use crate::parser::parse_honey_document;
use crate::security::{is_valid_c_symbol, sanitize_rust_ident, MAX_NATIVE_STACK_BYTES};
use crate::value::{HoneyType, HoneyValue};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Opt-In Systems Engineering Compiler Backend (`honey build --native app.hny`):
/// Lowers `.hny` (including `<const>`, fixed-width `<var type="u32" atomic="true" simd="f32x4">`,
/// packed/generic `<struct>`, zero-GC `<arena>`, `<buffer>`, `<thread>`, `<channel>`, `<socket>`,
/// `<extern>`, `<unsafe>`, `<fn>`, bitwise `calc()`, `@switch`, `@while`, `@for`, and RAII `:drop`)
/// into zero-GC, standalone Rust source code compiled via `rustc -O` to a real native executable!
pub fn transpile_to_rust(src: &str) -> Result<String, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let mut g = NativeCodegen::default();
    g.collect(&doc);
    Ok(g.emit(&doc))
}

/// Compiles a `.hny` file all the way down to a standalone native binary executable using `rustc -O`.
pub fn compile_native_binary(
    input_path: &Path,
    output_bin: &Path,
    keep_rs: bool,
) -> Result<String, String> {
    let src = std::fs::read_to_string(input_path)
        .map_err(|e| format!("Failed to read '{}': {}", input_path.display(), e))?;
    let rs_code = transpile_to_rust(&src)?;

    let stem = output_bin
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("honey_app");
    let crate_name = rust_ident(stem);
    let rs_path = output_bin.with_file_name(format!("{}_generated.rs", crate_name));
    std::fs::write(&rs_path, &rs_code)
        .map_err(|e| format!("Failed to write '{}': {}", rs_path.display(), e))?;

    let status = Command::new("rustc")
        .arg("-O")
        .arg("-A")
        .arg("warnings")
        .arg("--crate-name")
        .arg(&crate_name)
        .arg(&rs_path)
        .arg("-o")
        .arg(output_bin)
        .output()
        .map_err(|e| format!("Failed to launch `rustc` for --native compilation: {}", e))?;

    if !keep_rs {
        let _ = std::fs::remove_file(&rs_path);
    }

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(format!("Native compilation failed:\n{}", stderr));
    }
    Ok(rs_code)
}

#[derive(Default)]
struct NativeCodegen {
    consts: Vec<(String, String, String)>, // (RUST_NAME, rust_type, rust_expr)
    vars: Vec<VarDecl>,
    structs: Vec<StructDecl>,
    arenas: Vec<(String, usize)>,
    buffers: Vec<(String, usize)>,
    files: Vec<(String, String)>,
    channels: Vec<(String, String)>,
    threads: Vec<(String, Vec<Stmt>)>,
    sockets: Vec<(String, String, u16)>,
    externs: Vec<(String, Vec<(String, String)>, Option<String>)>,
    fns: Vec<(String, Vec<String>, Vec<Stmt>, bool)>, // (name, params, body, is_unsafe)
    drop_hooks: Vec<(String, Vec<Stmt>)>,
    load_stmts: Vec<Stmt>,
    has_arena: bool,
    has_atomic: bool,
    has_socket: bool,
    has_thread: bool,
    has_channel: bool,
    var_types: BTreeMap<String, HoneyType>,
}

struct VarDecl {
    name: String,
    rust_name: String,
    ty: HoneyType,
    val: HoneyValue,
    atomic: bool,
}

impl NativeCodegen {
    fn collect(&mut self, doc: &HoneyDocument) {
        self.structs = doc.structs.clone();
        for ex in &doc.externs {
            self.externs
                .push((ex.fn_name.clone(), ex.args.clone(), ex.returns.clone()));
        }
        for r in &doc.roots {
            self.walk_html(r, false);
        }
        self.collect_style_stmts(&doc.style_blocks);
    }

    fn walk_html(&mut self, node: &HtmlNode, in_unsafe: bool) {
        let tl = node.tag.to_ascii_lowercase();
        match tl.as_str() {
            "const" => {
                let explicit = node.attrs.get("type").map(|s| s.as_str());
                for k in &node.attr_order {
                    if matches!(k.as_str(), "type" | "scope" | "id" | "class") {
                        continue;
                    }
                    if let Some(raw) = node.attrs.get(k) {
                        let (val, ty) = HoneyValue::parse_typed_attr(raw, explicit);
                        let rname = rust_const_ident(k);
                        let (rty, rexpr) = const_to_rust(&val, &ty);
                        self.var_types.insert(k.clone(), ty);
                        self.consts.push((rname, rty, rexpr));
                    }
                }
            }
            "var" => {
                let explicit = node
                    .attrs
                    .get("type")
                    .or_else(|| node.attrs.get("simd"))
                    .map(|s| s.as_str());
                let atomic = node
                    .attrs
                    .get("atomic")
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                if atomic {
                    self.has_atomic = true;
                }
                for k in &node.attr_order {
                    if matches!(
                        k.as_str(),
                        "type" | "scope" | "atomic" | "simd" | "id" | "class" | "readonly"
                    ) {
                        continue;
                    }
                    if let Some(raw) = node.attrs.get(k) {
                        let (val, ty) = HoneyValue::parse_typed_attr(raw, explicit);
                        self.var_types.insert(k.clone(), ty.clone());
                        self.vars.push(VarDecl {
                            name: k.clone(),
                            rust_name: rust_ident(k),
                            ty,
                            val,
                            atomic,
                        });
                    }
                }
            }
            "arena" => {
                if let Some(name) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                    let bytes = node
                        .attrs
                        .get("bytes")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(4096)
                        .min(MAX_NATIVE_STACK_BYTES);
                    self.has_arena = true;
                    self.arenas.push((rust_ident(name), bytes));
                }
            }
            "buffer" => {
                if let Some(name) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                    let bytes = node
                        .attrs
                        .get("bytes")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1024)
                        .min(MAX_NATIVE_STACK_BYTES);
                    self.buffers.push((rust_ident(name), bytes));
                }
            }
            "file" => {
                if let Some(name) = node.attrs.get("id").or_else(|| node.attrs.get("name")) {
                    let path = node.attrs.get("path").cloned().unwrap_or_default();
                    self.files.push((rust_ident(name), path));
                }
            }
            "channel" => {
                if let Some(name) = node.attrs.get("name").or_else(|| node.attrs.get("id")) {
                    let ty = node.attrs.get("type").cloned().unwrap_or_else(|| "i64".into());
                    self.has_channel = true;
                    self.channels.push((rust_ident(name), ty));
                }
            }
            "thread" => {
                let name = node
                    .attrs
                    .get("name")
                    .or_else(|| node.attrs.get("id"))
                    .cloned()
                    .unwrap_or_else(|| "worker".into());
                let mut body = Vec::new();
                for ch in &node.children {
                    if ch.tag.eq_ignore_ascii_case("fn") || ch.tag.eq_ignore_ascii_case("function") {
                        body.extend(ch.inline_stmts.clone());
                    }
                }
                self.has_thread = true;
                self.threads.push((rust_ident(&name), body));
                return;
            }
            "socket" => {
                let id = node
                    .attrs
                    .get("id")
                    .or_else(|| node.attrs.get("name"))
                    .cloned()
                    .unwrap_or_else(|| "srv".into());
                let proto = node
                    .attrs
                    .get("protocol")
                    .cloned()
                    .unwrap_or_else(|| "tcp".into());
                let port = node
                    .attrs
                    .get("port")
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or(8080);
                self.has_socket = true;
                self.sockets.push((rust_ident(&id), proto, port));
            }
            "function" | "fn" => {
                if let Some(name) = node.attrs.get("name") {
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
                    self.fns
                        .push((name.clone(), params, node.inline_stmts.clone(), in_unsafe));
                }
            }
            "style" => {
                self.collect_style_stmts(&node.inline_stmts);
            }
            "unsafe" => {
                for ch in &node.children {
                    self.walk_html(ch, true);
                }
                return;
            }
            _ => {}
        }

        for ch in &node.children {
            self.walk_html(ch, in_unsafe);
        }
    }

    fn collect_style_stmts(&mut self, stmts: &[Stmt]) {
        for st in stmts {
            match st {
                Stmt::OnEvent {
                    target_selector,
                    event,
                    body,
                    ..
                } => {
                    if event.eq_ignore_ascii_case("load") || event.eq_ignore_ascii_case("start") {
                        self.load_stmts.extend(body.clone());
                    } else if event.eq_ignore_ascii_case("drop") {
                        let target = target_selector
                            .clone()
                            .unwrap_or_else(|| "resource".into())
                            .trim_start_matches('#')
                            .to_string();
                        self.drop_hooks.push((target, body.clone()));
                    }
                }
                Stmt::FnDef {
                    name, params, body, ..
                } => {
                    self.fns
                        .push((name.clone(), params.clone(), body.clone(), false));
                }
                _ => {}
            }
        }
    }

    fn emit(&self, _doc: &HoneyDocument) -> String {
        let mut out = String::new();
        out.push_str("// Generated by HoneyScript (HTSL) v2 Native Compiler (`honey build --native`)\n");
        out.push_str("// Zero-GC, LLVM/Rust ahead-of-time compiled binary.\n\n");
        if self.has_atomic {
            out.push_str("use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};\n");
        }
        if self.has_socket {
            out.push_str("use std::net::TcpListener;\n");
        }
        if self.has_channel {
            out.push_str("use std::sync::mpsc;\n");
        }
        if self.has_thread {
            out.push_str("use std::thread;\n");
        }
        out.push('\n');

        // Zero-GC bump allocator arena (when `<arena>` is used — overflow-safe!)
        if self.has_arena {
            out.push_str("pub struct HoneyArena<const N: usize> {\n");
            out.push_str("    mem: [u8; N],\n");
            out.push_str("    cursor: usize,\n");
            out.push_str("}\n");
            out.push_str("impl<const N: usize> HoneyArena<N> {\n");
            out.push_str("    pub fn new() -> Self { Self { mem: [0u8; N], cursor: 0 } }\n");
            out.push_str("    pub fn alloc(&mut self, size: usize) -> Option<&mut [u8]> {\n");
            out.push_str("        let end = self.cursor.checked_add(size)?;\n");
            out.push_str("        if end > N { return None; }\n");
            out.push_str("        let start = self.cursor;\n");
            out.push_str("        self.cursor = end;\n");
            out.push_str("        Some(&mut self.mem[start..end])\n");
            out.push_str("    }\n");
            out.push_str("    pub fn reset(&mut self) { self.cursor = 0; }\n");
            out.push_str("}\n\n");
        }

        // Packed / Generic `<struct>` definitions (strictly sanitized against Rust code injection!)
        for s in &self.structs {
            if s.packed {
                out.push_str("#[repr(C, packed)]\n");
            } else {
                out.push_str("#[repr(C)]\n");
            }
            out.push_str("#[derive(Debug, Clone, Copy, Default)]\n");
            let safe_struct_name = rust_ident(&s.name);
            let safe_generic = s.generic.as_ref().map(|g| rust_ident(g));
            let gen = safe_generic
                .as_ref()
                .map(|g| format!("<{}>", g))
                .unwrap_or_default();
            out.push_str(&format!("pub struct {}{} {{\n", safe_struct_name, gen));
            for (fname, fty) in &s.fields {
                let rty = if s.generic.as_deref() == Some(fty.as_str()) {
                    safe_generic.clone().unwrap_or_else(|| "i64".into())
                } else {
                    HoneyType::parse_spec(fty).to_rust_type()
                };
                out.push_str(&format!("    pub {}: {},\n", rust_ident(fname), rty));
            }
            out.push_str("}\n\n");
        }

        // Compile-time `<const>` declarations
        for (rname, rty, rexpr) in &self.consts {
            out.push_str(&format!("const {}: {} = {};\n", rname, rty, rexpr));
        }
        if !self.consts.is_empty() {
            out.push('\n');
        }

        // C ABI `<extern>` declarations (strict C symbol validation prevents arbitrary Rust injection!)
        let valid_externs: Vec<_> = self
            .externs
            .iter()
            .filter(|(fn_name, _, _)| is_valid_c_symbol(fn_name))
            .collect();
        if !valid_externs.is_empty() {
            out.push_str("extern \"C\" {\n");
            for (fn_name, args, ret) in valid_externs {
                let a: Vec<String> = args
                    .iter()
                    .map(|(an, at)| format!("{}: {}", rust_ident(an), HoneyType::parse_spec(at).to_rust_type()))
                    .collect();
                let r = ret
                    .as_ref()
                    .map(|t| format!(" -> {}", HoneyType::parse_spec(t).to_rust_type()))
                    .unwrap_or_default();
                out.push_str(&format!("    fn {}({}){};\n", fn_name, a.join(", "), r));
            }
            out.push_str("}\n\n");
        }

        // RAII `:drop` cleanup guards (C++ deterministic destructors!)
        for (idx, (target, body)) in self.drop_hooks.iter().enumerate() {
            let guard_name = format!("HoneyDropGuard_{}", idx);
            out.push_str(&format!("struct {} {{ _name: &'static str }}\n", guard_name));
            out.push_str(&format!("impl Drop for {} {{\n", guard_name));
            out.push_str("    fn drop(&mut self) {\n");
            for st in body {
                self.emit_rust_stmt(st, 2, &mut out);
            }
            out.push_str(&format!(
                "        let _ = {:?};\n    }}\n}}\n\n",
                target
            ));
        }

        // Emitted `<function>` / `<fn>` helpers
        for (name, params, body, is_unsafe) in &self.fns {
            if name == "main" {
                continue;
            }
            let rname = rust_ident(name);
            let p_sig: Vec<String> = params
                .iter()
                .map(|p| format!("{}: i64", rust_ident(p)))
                .collect();
            let has_ret = body_has_return(body);
            let ret_sig = if has_ret { " -> i64" } else { "" };
            let uns = if *is_unsafe { "unsafe " } else { "" };
            out.push_str(&format!(
                "{}fn {}({}){} {{\n",
                uns,
                rname,
                p_sig.join(", "),
                ret_sig
            ));
            for st in body {
                self.emit_rust_stmt(st, 1, &mut out);
            }
            if has_ret && !matches!(body.last(), Some(Stmt::Return(_))) {
                out.push_str("    0\n");
            }
            out.push_str("}\n\n");
        }

        // `fn main()` entrypoint
        out.push_str("fn main() {\n");
        for (idx, (target, _)) in self.drop_hooks.iter().enumerate() {
            out.push_str(&format!(
                "    let _drop_guard_{} = HoneyDropGuard_{} {{ _name: {:?} }};\n",
                idx, idx, target
            ));
        }
        for (aname, bytes) in &self.arenas {
            out.push_str(&format!(
                "    let mut {}: HoneyArena<{}> = HoneyArena::new();\n",
                aname, bytes
            ));
        }
        for (bname, bytes) in &self.buffers {
            out.push_str(&format!("    let mut {} = [0u8; {}];\n", bname, bytes));
        }
        for v in &self.vars {
            if v.atomic {
                let init = v.val.as_i64();
                let aty = match v.ty {
                    HoneyType::U32 => format!("AtomicU32::new({})", init.max(0)),
                    HoneyType::U64 => format!("AtomicU64::new({})", init.max(0)),
                    _ => format!("AtomicI64::new({})", init),
                };
                out.push_str(&format!("    let {} = {};\n", v.rust_name, aty));
            } else {
                let (rty, rexpr) = val_to_rust(&v.val, &v.ty);
                out.push_str(&format!("    let mut {}: {} = {};\n", v.rust_name, rty, rexpr));
            }
        }
        for (fname, fpath) in &self.files {
            out.push_str(&format!("    let {} = {:?};\n", fname, fpath));
        }
        for (cname, cty) in &self.channels {
            let rty = HoneyType::parse_spec(cty).to_rust_type();
            out.push_str(&format!(
                "    let ({}_tx, {}_rx): (mpsc::Sender<{}>, mpsc::Receiver<{}>) = mpsc::channel();\n",
                cname, cname, rty, rty
            ));
        }
        for (sname, _proto, port) in &self.sockets {
            out.push_str(&format!(
                "    let _{}_listener = TcpListener::bind((\"127.0.0.1\", {}));\n",
                sname, port
            ));
        }
        for (tname, tbody) in &self.threads {
            out.push_str(&format!("    let _thread_{} = thread::spawn(move || {{\n", tname));
            for st in tbody {
                self.emit_rust_stmt(st, 2, &mut out);
            }
            out.push_str("    });\n");
            out.push_str(&format!("    let _ = _thread_{}.join();\n", tname));
        }

        // Inline `<fn name="main">` body if defined
        if let Some((_, _, main_body, _)) = self.fns.iter().find(|(n, _, _, _)| n == "main") {
            for st in main_body {
                self.emit_rust_stmt(st, 1, &mut out);
            }
        }
        // Plus `body:load` statements
        for st in &self.load_stmts {
            self.emit_rust_stmt(st, 1, &mut out);
        }

        out.push_str("}\n");
        out
    }

    fn emit_rust_stmt(&self, stmt: &Stmt, indent: usize, out: &mut String) {
        let pad = "    ".repeat(indent);
        match stmt {
            Stmt::VarAssign { target, value, .. } => {
                let clean = target.trim_start_matches('$');
                let rname = rust_ident(clean);
                let val_rs = self.expr_to_rust(value);
                if self.vars.iter().any(|v| v.name == clean && v.atomic) {
                    out.push_str(&format!(
                        "{}{}.store(({}) as _, Ordering::SeqCst);\n",
                        pad, rname, val_rs
                    ));
                } else if self.vars.iter().any(|v| v.name == clean) {
                    out.push_str(&format!("{}{} = ({}) as _;\n", pad, rname, val_rs));
                } else {
                    out.push_str(&format!("{}let mut {} = {};\n", pad, rname, val_rs));
                }
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                for (i, (cond, body)) in branches.iter().enumerate() {
                    let kw = if i == 0 { "if" } else { "} else if" };
                    out.push_str(&format!(
                        "{}{} {} {{\n",
                        if i == 0 { &pad } else { "" },
                        kw,
                        self.expr_to_rust(cond)
                    ));
                    for s in body {
                        self.emit_rust_stmt(s, indent + 1, out);
                    }
                }
                if !else_body.is_empty() {
                    out.push_str(&format!("{}}} else {{\n", pad));
                    for s in else_body {
                        self.emit_rust_stmt(s, indent + 1, out);
                    }
                }
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::Switch {
                expr,
                cases,
                default_body,
                ..
            } => {
                out.push_str(&format!("{}match {} {{\n", pad, self.expr_to_rust(expr)));
                for (ce, body) in cases {
                    out.push_str(&format!("{}    {} => {{\n", pad, self.expr_to_rust(ce)));
                    for s in body {
                        self.emit_rust_stmt(s, indent + 2, out);
                    }
                    out.push_str(&format!("{}    }}\n", pad));
                }
                out.push_str(&format!("{}    _ => {{\n", pad));
                for s in default_body {
                    self.emit_rust_stmt(s, indent + 2, out);
                }
                out.push_str(&format!("{}    }}\n", pad));
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::ForRange {
                var_name,
                start,
                end,
                inclusive,
                body,
                ..
            } => {
                let op = if *inclusive { "..=" } else { ".." };
                out.push_str(&format!(
                    "{}for {} in ({}) {} ({}) {{\n",
                    pad,
                    rust_ident(var_name),
                    self.expr_to_rust(start),
                    op,
                    self.expr_to_rust(end)
                ));
                for s in body {
                    self.emit_rust_stmt(s, indent + 1, out);
                }
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::While { cond, body, .. } => {
                out.push_str(&format!("{}while {} {{\n", pad, self.expr_to_rust(cond)));
                for s in body {
                    self.emit_rust_stmt(s, indent + 1, out);
                }
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::Return(opt) => {
                if let Some(e) = opt {
                    out.push_str(&format!("{}return ({}) as i64;\n", pad, self.expr_to_rust(e)));
                } else {
                    out.push_str(&format!("{}return;\n", pad));
                }
            }
            Stmt::Call { name, args, .. } => {
                let a: Vec<String> = args.iter().map(|e| format!("({}) as i64", self.expr_to_rust(e))).collect();
                out.push_str(&format!("{}{}({});\n", pad, rust_ident(name), a.join(", ")));
            }
            Stmt::Property { name, value, .. } => {
                let nl = name.to_ascii_lowercase();
                if matches!(
                    nl.as_str(),
                    "content" | "display" | "print" | "log" | "notify" | "say"
                ) {
                    if let Expr::Literal(HoneyValue::Text(s)) = value {
                        emit_rust_interpolated_println(s, &pad, &self.vars, &self.consts, out);
                    } else {
                        out.push_str(&format!("{}println!(\"{{}}\", {});\n", pad, self.expr_to_rust(value)));
                    }
                }
            }
            Stmt::ChannelOp {
                target, op, value, ..
            } => {
                let rname = rust_ident(target);
                let val_rs = self.expr_to_rust(value);
                match op {
                    crate::ast::ChannelOpKind::Write => {
                        out.push_str(&format!(
                            "{}let _ = std::fs::write({}, format!(\"{{}}\", {}));\n",
                            pad, rname, val_rs
                        ));
                    }
                    crate::ast::ChannelOpKind::Append => {
                        out.push_str(&format!(
                            "{}{{ use std::io::Write; if let Ok(mut _f) = std::fs::OpenOptions::new().create(true).append(true).open({}) {{ let _ = write!(_f, \"{{}}\", {}); }} }}\n",
                            pad, rname, val_rs
                        ));
                    }
                    crate::ast::ChannelOpKind::Send => {
                        out.push_str(&format!(
                            "{}let _ = {}_tx.send(({}) as _);\n",
                            pad, rname, val_rs
                        ));
                    }
                }
            }
            Stmt::SelectorBlock { body, .. } => {
                for s in body {
                    self.emit_rust_stmt(s, indent, out);
                }
            }
            _ => {}
        }
    }

    fn expr_to_rust(&self, expr: &Expr) -> String {
        match expr {
            Expr::Literal(HoneyValue::Bool(b)) => b.to_string(),
            Expr::Literal(HoneyValue::Number(n)) => {
                if !n.is_finite() {
                    "0i64".into()
                } else if (n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
                    format!("{}i64", n.round() as i64)
                } else {
                    format!("{}f64", n)
                }
            }
            Expr::Literal(HoneyValue::Text(s)) => format!("{:?}", s),
            Expr::Literal(HoneyValue::Null) => "0i64".into(),
            Expr::Literal(HoneyValue::Unit(n, _)) => {
                if n.is_finite() { format!("{}f64", n) } else { "0.0f64".into() }
            }
            Expr::Var(name) => {
                let clean = name.trim_start_matches('$').trim_start_matches("--");
                let cname = rust_const_ident(clean);
                if self.consts.iter().any(|(n, _, _)| n == &cname) {
                    return format!("({} as i64)", cname);
                }
                let rname = rust_ident(clean);
                if self.vars.iter().any(|v| v.name == clean && v.atomic) {
                    return format!("({}.load(Ordering::SeqCst) as i64)", rname);
                }
                if self.vars.iter().any(|v| v.name == clean && v.ty.is_numeric()) {
                    return format!("({} as i64)", rname);
                }
                rname
            }
            Expr::Unary { op, rhs } => {
                let r = self.expr_to_rust(rhs);
                match op {
                    UnaryOp::Neg => format!("(-({}))", r),
                    UnaryOp::Not => format!("(!({}))", r),
                    UnaryOp::BitNot => format!("(!({}))", r),
                }
            }
            Expr::Binary { lhs, op, rhs } => {
                let l = self.expr_to_rust(lhs);
                let r = self.expr_to_rust(rhs);
                let sym = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Mod => "%",
                    BinOp::BitAnd => "&",
                    BinOp::BitOr => "|",
                    BinOp::BitXor => "^",
                    BinOp::Shl => "<<",
                    BinOp::Shr => ">>",
                    BinOp::Eq => "==",
                    BinOp::Neq => "!=",
                    BinOp::Lt => "<",
                    BinOp::Lte => "<=",
                    BinOp::Gt => ">",
                    BinOp::Gte => ">=",
                    BinOp::And => "&&",
                    BinOp::Or => "||",
                };
                format!("({} {} {})", l, sym, r)
            }
            Expr::Call { name, args } => {
                let a: Vec<String> = args
                    .iter()
                    .map(|e| format!("({}) as i64", self.expr_to_rust(e)))
                    .collect();
                format!("{}({})", rust_ident(name), a.join(", "))
            }
            Expr::Member { object, field } => {
                format!("{}.{}", self.expr_to_rust(object), rust_ident(field))
            }
            _ => "0i64".into(),
        }
    }
}

fn emit_rust_interpolated_println(
    raw: &str,
    pad: &str,
    vars: &[VarDecl],
    consts: &[(String, String, String)],
    out: &mut String,
) {
    let bytes = raw.as_bytes();
    let mut i = 0;
    let mut fmt_str = String::new();
    let mut fmt_args = Vec::new();
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'$' {
            fmt_str.push('$');
            i += 2;
            continue;
        }
        if bytes[i] == b'$'
            && i + 1 < bytes.len()
            && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_')
        {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'-')
            {
                j += 1;
            }
            let ident = &raw[start..j];
            fmt_str.push_str("{}");
            let cname = rust_const_ident(ident);
            if consts.iter().any(|(n, _, _)| n == &cname) {
                fmt_args.push(cname);
            } else if vars.iter().any(|v| v.name == ident && v.atomic) {
                fmt_args.push(format!("{}.load(Ordering::SeqCst)", rust_ident(ident)));
            } else {
                fmt_args.push(rust_ident(ident));
            }
            i = j;
            continue;
        }
        if bytes[i] == b'{' {
            fmt_str.push_str("{{");
            i += 1;
            continue;
        }
        if bytes[i] == b'}' {
            fmt_str.push_str("}}");
            i += 1;
            continue;
        }
        if let Some(ch) = raw[i..].chars().next() {
            fmt_str.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    if fmt_args.is_empty() {
        out.push_str(&format!("{}println!({:?});\n", pad, fmt_str));
    } else {
        out.push_str(&format!(
            "{}println!({:?}, {});\n",
            pad,
            fmt_str,
            fmt_args.join(", ")
        ));
    }
}

fn body_has_return(stmts: &[Stmt]) -> bool {
    for s in stmts {
        match s {
            Stmt::Return(Some(_)) => return true,
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                if branches.iter().any(|(_, b)| body_has_return(b)) || body_has_return(else_body) {
                    return true;
                }
            }
            Stmt::Switch {
                cases,
                default_body,
                ..
            } => {
                if cases.iter().any(|(_, b)| body_has_return(b)) || body_has_return(default_body) {
                    return true;
                }
            }
            Stmt::While { body, .. } | Stmt::ForRange { body, .. } | Stmt::Each { body, .. } => {
                if body_has_return(body) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn const_to_rust(val: &HoneyValue, ty: &HoneyType) -> (String, String) {
    match val {
        HoneyValue::Bool(b) => ("bool".into(), b.to_string()),
        HoneyValue::Number(n) => {
            if matches!(ty, HoneyType::Float | HoneyType::F32 | HoneyType::F64) {
                (ty.to_rust_type(), format!("{:?}", n))
            } else {
                let rty = if ty.is_numeric() {
                    ty.to_rust_type()
                } else {
                    "i64".into()
                };
                (rty, format!("{}", n.round() as i64))
            }
        }
        _ => ("&'static str".into(), format!("{:?}", val.to_display_string())),
    }
}

fn val_to_rust(val: &HoneyValue, ty: &HoneyType) -> (String, String) {
    match ty {
        HoneyType::Simd(_) => {
            if let HoneyValue::List(items) = val {
                let elems: Vec<String> = items
                    .iter()
                    .map(|x| format!("{}f32", x.as_f64()))
                    .collect();
                return (ty.to_rust_type(), format!("[{}]", elems.join(", ")));
            }
            ("[f32; 4]".into(), "[0.0f32; 4]".into())
        }
        HoneyType::Bool => ("bool".into(), val.is_truthy().to_string()),
        t if t.is_numeric() => {
            let rty = t.to_rust_type();
            if matches!(t, HoneyType::Float | HoneyType::F32 | HoneyType::F64) {
                (rty, format!("{:?}", val.as_f64()))
            } else {
                (rty, format!("{}", val.as_i64()))
            }
        }
        _ => (
            "String".into(),
            format!("String::from({:?})", val.to_display_string()),
        ),
    }
}

fn rust_ident(s: &str) -> String {
    sanitize_rust_ident(s)
}

fn rust_const_ident(s: &str) -> String {
    format!("CONST_{}", rust_ident(s).to_ascii_uppercase())
}
