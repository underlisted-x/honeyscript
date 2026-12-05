use crate::ast::{BinOp, Expr, HoneyDocument, HtmlNode, Stmt, UnaryOp};
use crate::parser::parse_honey_document;
use crate::security::MAX_WASM_PAGES;
use crate::value::HoneyValue;
use std::collections::{BTreeMap, BTreeSet};

/// Direct, Zero-Dependency WebAssembly v1 Binary Compiler (`honey build --wasm app.hny`):
/// Emits valid raw `.wasm` binary bytecode (`\0asm\x01\x00\x00\x00`) straight from HoneyScript AST!
/// - ZERO `rustc`, ZERO `wasm-pack`, ZERO LLVM, ZERO JavaScript required!
/// - Exports `"memory"` (sized from `<arena>` or 1 page = 64 KB) + every `<fn>` / `<function>` by name.
/// - Compiles `<const>`, numeric `<var>`, bitwise `calc()`, `@if`/`@else`, `@while`, `@for`, `call()`, and `return:`.
pub fn compile_to_wasm_bytes(src: &str) -> Result<Vec<u8>, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let mut c = WasmCompiler::default();
    c.collect(&doc);
    Ok(c.emit())
}

#[derive(Default)]
struct WasmCompiler {
    /// (name, initial_i64, is_mutable)
    globals: Vec<(String, i64, bool)>,
    global_idx: BTreeMap<String, u32>,
    /// (name, params, body)
    fns: Vec<(String, Vec<String>, Vec<Stmt>)>,
    fn_idx: BTreeMap<String, u32>,
    memory_pages: u32,
}

impl WasmCompiler {
    fn collect(&mut self, doc: &HoneyDocument) {
        self.memory_pages = 1;
        for r in &doc.roots {
            self.walk_html(r);
        }
        for st in &doc.style_blocks {
            if let Stmt::FnDef {
                name, params, body, ..
            } = st
            {
                let idx = self.fns.len() as u32;
                self.fn_idx.insert(name.clone(), idx);
                self.fns.push((name.clone(), params.clone(), body.clone()));
            }
        }
    }

    fn walk_html(&mut self, node: &HtmlNode) {
        let tl = node.tag.to_ascii_lowercase();
        match tl.as_str() {
            "const" | "var" => {
                let is_mut = tl == "var" && !node.attrs.contains_key("readonly");
                let explicit = node.attrs.get("type").map(|s| s.as_str());
                for k in &node.attr_order {
                    if matches!(
                        k.as_str(),
                        "type" | "scope" | "atomic" | "simd" | "id" | "class" | "readonly"
                    ) {
                        continue;
                    }
                    if let Some(raw) = node.attrs.get(k) {
                        let (val, _) = HoneyValue::parse_typed_attr(raw, explicit);
                        let init = val.as_i64();
                        let key = k.trim_start_matches('$').to_string();
                        if !self.global_idx.contains_key(&key) {
                            let idx = self.globals.len() as u32;
                            self.global_idx.insert(key.clone(), idx);
                            self.globals.push((key, init, is_mut));
                        }
                    }
                }
            }
            "arena" | "buffer" => {
                if let Some(b) = node.attrs.get("bytes").and_then(|s| s.parse::<u64>().ok()) {
                    let pages = (b.saturating_add(65535) / 65536).clamp(1, MAX_WASM_PAGES as u64) as u32;
                    if pages > self.memory_pages {
                        self.memory_pages = pages;
                    }
                }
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
                    let idx = self.fns.len() as u32;
                    self.fn_idx.insert(name.clone(), idx);
                    self.fns
                        .push((name.clone(), params, node.inline_stmts.clone()));
                }
            }
            _ => {}
        }
        for ch in &node.children {
            self.walk_html(ch);
        }
    }

    fn emit(&self) -> Vec<u8> {
        let mut wasm = Vec::new();
        // Magic `\0asm` + Version 1
        wasm.extend_from_slice(&[0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00]);

        // 1. Type Section (id = 1): one signature per function: (i64, ...) -> i64
        if !self.fns.is_empty() {
            let mut sec = Vec::new();
            write_uleb(&mut sec, self.fns.len() as u64);
            for (_, params, _) in &self.fns {
                sec.push(0x60); // func type
                write_uleb(&mut sec, params.len() as u64);
                for _ in params {
                    sec.push(0x7E); // i64
                }
                write_uleb(&mut sec, 1); // 1 result
                sec.push(0x7E); // i64
            }
            write_section(&mut wasm, 1, &sec);
        }

        // 2. Function Section (id = 3)
        if !self.fns.is_empty() {
            let mut sec = Vec::new();
            write_uleb(&mut sec, self.fns.len() as u64);
            for i in 0..self.fns.len() {
                write_uleb(&mut sec, i as u64);
            }
            write_section(&mut wasm, 3, &sec);
        }

        // 3. Memory Section (id = 5)
        {
            let mut sec = Vec::new();
            write_uleb(&mut sec, 1); // 1 memory
            sec.push(0x00); // min only
            write_uleb(&mut sec, self.memory_pages as u64);
            write_section(&mut wasm, 5, &sec);
        }

        // 4. Global Section (id = 6)
        if !self.globals.is_empty() {
            let mut sec = Vec::new();
            write_uleb(&mut sec, self.globals.len() as u64);
            for (_, init, is_mut) in &self.globals {
                sec.push(0x7E); // i64
                sec.push(if *is_mut { 0x01 } else { 0x00 });
                sec.push(0x42); // i64.const
                write_sleb(&mut sec, *init);
                sec.push(0x0B); // end
            }
            write_section(&mut wasm, 6, &sec);
        }

        // 5. Export Section (id = 7): memory + deduplicated functions + deduplicated globals
        {
            let mut exported: Vec<(String, u8, u32)> = Vec::new();
            let mut seen = BTreeSet::new();
            seen.insert("memory".to_string());
            exported.push(("memory".to_string(), 0x02, 0));

            for (i, (name, _, _)) in self.fns.iter().enumerate() {
                if seen.insert(name.clone()) {
                    exported.push((name.clone(), 0x00, i as u32));
                }
            }
            for (i, (name, _, _)) in self.globals.iter().enumerate() {
                if seen.insert(name.clone()) {
                    exported.push((name.clone(), 0x03, i as u32));
                }
            }

            let mut sec = Vec::new();
            write_uleb(&mut sec, exported.len() as u64);
            for (name, kind, idx) in exported {
                write_str(&mut sec, &name);
                sec.push(kind);
                write_uleb(&mut sec, idx as u64);
            }
            write_section(&mut wasm, 7, &sec);
        }

        // 6. Code Section (id = 10)
        if !self.fns.is_empty() {
            let mut sec = Vec::new();
            write_uleb(&mut sec, self.fns.len() as u64);
            for (_, params, body) in &self.fns {
                let func_bytes = self.emit_function_body(params, body);
                write_uleb(&mut sec, func_bytes.len() as u64);
                sec.extend_from_slice(&func_bytes);
            }
            write_section(&mut wasm, 10, &sec);
        }

        wasm
    }

    fn emit_function_body(&self, params: &[String], body: &[Stmt]) -> Vec<u8> {
        let mut locals: BTreeMap<String, u32> = BTreeMap::new();
        for (i, p) in params.iter().enumerate() {
            locals.insert(p.clone(), i as u32);
        }
        let mut extra_locals = 0u32;
        self.collect_extra_locals(body, &mut locals, &mut extra_locals);

        let mut code = Vec::new();
        // Local declarations header
        if extra_locals == 0 {
            write_uleb(&mut code, 0);
        } else {
            write_uleb(&mut code, 1); // 1 local group
            write_uleb(&mut code, extra_locals as u64);
            code.push(0x7E); // i64
        }

        for st in body {
            self.emit_stmt(st, &locals, &mut code);
        }
        // Default return 0i64 if function falls through
        code.push(0x42);
        write_sleb(&mut code, 0);
        code.push(0x0B); // end function
        code
    }

    fn collect_extra_locals(
        &self,
        stmts: &[Stmt],
        locals: &mut BTreeMap<String, u32>,
        extra: &mut u32,
    ) {
        for s in stmts {
            match s {
                Stmt::VarAssign { target, .. } => {
                    let key = target.trim_start_matches('$').to_string();
                    if !locals.contains_key(&key) && !self.global_idx.contains_key(&key) {
                        let idx = locals.len() as u32;
                        locals.insert(key, idx);
                        *extra += 1;
                    }
                }
                Stmt::ForRange { var_name, body, .. } => {
                    if !locals.contains_key(var_name) && !self.global_idx.contains_key(var_name) {
                        let idx = locals.len() as u32;
                        locals.insert(var_name.clone(), idx);
                        *extra += 1;
                    }
                    self.collect_extra_locals(body, locals, extra);
                }
                Stmt::If {
                    branches,
                    else_body,
                    ..
                } => {
                    for (_, b) in branches {
                        self.collect_extra_locals(b, locals, extra);
                    }
                    self.collect_extra_locals(else_body, locals, extra);
                }
                Stmt::While { body, .. } => self.collect_extra_locals(body, locals, extra),
                _ => {}
            }
        }
    }

    fn emit_stmt(&self, stmt: &Stmt, locals: &BTreeMap<String, u32>, code: &mut Vec<u8>) {
        match stmt {
            Stmt::VarAssign { target, value, .. } => {
                let key = target.trim_start_matches('$');
                self.emit_expr(value, locals, code);
                if let Some(&lidx) = locals.get(key) {
                    code.push(0x21); // local.set
                    write_uleb(code, lidx as u64);
                } else if let Some(&gidx) = self.global_idx.get(key) {
                    // Never emit `global.set` on an immutable `<const>` global (invalid WASM!)
                    if self.globals.get(gidx as usize).map(|g| g.2).unwrap_or(false) {
                        code.push(0x24); // global.set
                        write_uleb(code, gidx as u64);
                    } else {
                        code.push(0x1A); // drop
                    }
                } else {
                    code.push(0x1A); // drop
                }
            }
            Stmt::Return(opt) => {
                if let Some(e) = opt {
                    self.emit_expr(e, locals, code);
                } else {
                    code.push(0x42);
                    write_sleb(code, 0);
                }
                code.push(0x0F); // return
            }
            Stmt::Call { name, args, .. } => {
                if let Some(&fidx) = self.fn_idx.get(name) {
                    let expected = self.fns.get(fidx as usize).map(|f| f.1.len()).unwrap_or(0);
                    for i in 0..expected {
                        if let Some(a) = args.get(i) {
                            self.emit_expr(a, locals, code);
                        } else {
                            code.push(0x42);
                            write_sleb(code, 0);
                        }
                    }
                    code.push(0x10); // call
                    write_uleb(code, fidx as u64);
                    code.push(0x1A); // drop return value
                }
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                self.emit_if_chain(branches, else_body, locals, code);
            }
            Stmt::While { cond, body, .. } => {
                // block $exit (0x02 0x40) { loop $top (0x03 0x40) { br_if $exit (!cond); body; br $top; } }
                code.push(0x02);
                code.push(0x40);
                code.push(0x03);
                code.push(0x40);
                self.emit_cond_i32(cond, locals, code);
                code.push(0x45); // i32.eqz
                code.push(0x0D); // br_if 1 (break outer block)
                write_uleb(code, 1);
                for s in body {
                    self.emit_stmt(s, locals, code);
                }
                code.push(0x0C); // br 0 (continue loop)
                write_uleb(code, 0);
                code.push(0x0B); // end loop
                code.push(0x0B); // end block
            }
            Stmt::ForRange {
                var_name,
                start,
                end,
                inclusive,
                body,
                ..
            } => {
                let Some(&vidx) = locals.get(var_name) else {
                    return;
                };
                // var = start
                self.emit_expr(start, locals, code);
                code.push(0x21);
                write_uleb(code, vidx as u64);

                code.push(0x02); // block
                code.push(0x40);
                code.push(0x03); // loop
                code.push(0x40);
                // if var > end (inclusive) or var >= end (exclusive) -> break
                code.push(0x20); // local.get var
                write_uleb(code, vidx as u64);
                self.emit_expr(end, locals, code);
                code.push(if *inclusive { 0x55 } else { 0x59 }); // i64.gt_s / i64.ge_s
                code.push(0x0D); // br_if 1
                write_uleb(code, 1);

                for s in body {
                    self.emit_stmt(s, locals, code);
                }
                // var = var + 1
                code.push(0x20);
                write_uleb(code, vidx as u64);
                code.push(0x42);
                write_sleb(code, 1);
                code.push(0x7C); // i64.add
                code.push(0x21);
                write_uleb(code, vidx as u64);

                code.push(0x0C); // br 0
                write_uleb(code, 0);
                code.push(0x0B); // end loop
                code.push(0x0B); // end block
            }
            _ => {}
        }
    }

    fn emit_if_chain(
        &self,
        branches: &[(Expr, Vec<Stmt>)],
        else_body: &[Stmt],
        locals: &BTreeMap<String, u32>,
        code: &mut Vec<u8>,
    ) {
        if branches.is_empty() {
            for s in else_body {
                self.emit_stmt(s, locals, code);
            }
            return;
        }
        let (cond, then_body) = &branches[0];
        self.emit_cond_i32(cond, locals, code);
        code.push(0x04); // if
        code.push(0x40); // void block type
        for s in then_body {
            self.emit_stmt(s, locals, code);
        }
        if branches.len() > 1 || !else_body.is_empty() {
            code.push(0x05); // else
            self.emit_if_chain(&branches[1..], else_body, locals, code);
        }
        code.push(0x0B); // end if
    }

    fn emit_cond_i32(&self, expr: &Expr, locals: &BTreeMap<String, u32>, code: &mut Vec<u8>) {
        self.emit_expr(expr, locals, code);
        code.push(0x42); // i64.const 0
        write_sleb(code, 0);
        code.push(0x52); // i64.ne -> i32 (0 or 1)
    }

    fn emit_expr(&self, expr: &Expr, locals: &BTreeMap<String, u32>, code: &mut Vec<u8>) {
        match expr {
            Expr::Literal(v) => {
                code.push(0x42); // i64.const
                write_sleb(code, v.as_i64());
            }
            Expr::Var(name) => {
                let key = name.trim_start_matches('$').trim_start_matches("--");
                if let Some(&lidx) = locals.get(key) {
                    code.push(0x20); // local.get
                    write_uleb(code, lidx as u64);
                } else if let Some(&gidx) = self.global_idx.get(key) {
                    code.push(0x23); // global.get
                    write_uleb(code, gidx as u64);
                } else {
                    code.push(0x42);
                    write_sleb(code, 0);
                }
            }
            Expr::Unary { op, rhs } => match op {
                UnaryOp::Neg => {
                    code.push(0x42);
                    write_sleb(code, 0);
                    self.emit_expr(rhs, locals, code);
                    code.push(0x7D); // i64.sub
                }
                UnaryOp::Not => {
                    self.emit_expr(rhs, locals, code);
                    code.push(0x50); // i64.eqz -> i32
                    code.push(0xAC); // i64.extend_i32_s
                }
                UnaryOp::BitNot => {
                    self.emit_expr(rhs, locals, code);
                    code.push(0x42);
                    write_sleb(code, -1);
                    code.push(0x85); // i64.xor
                }
            },
            Expr::Binary { lhs, op, rhs } => {
                if matches!(op, BinOp::And | BinOp::Or) {
                    // Boolean truthiness: normalize both operands to i32 (0/1) before AND/OR!
                    self.emit_cond_i32(lhs, locals, code);
                    self.emit_cond_i32(rhs, locals, code);
                    code.push(if matches!(op, BinOp::And) { 0x71 } else { 0x72 }); // i32.and / i32.or
                    code.push(0xAD); // i64.extend_i32_u
                    return;
                }
                self.emit_expr(lhs, locals, code);
                self.emit_expr(rhs, locals, code);
                match op {
                    BinOp::Add => code.push(0x7C), // i64.add
                    BinOp::Sub => code.push(0x7D), // i64.sub
                    BinOp::Mul => code.push(0x7E), // i64.mul
                    BinOp::Div => code.push(0x7F), // i64.div_s
                    BinOp::Mod => code.push(0x81), // i64.rem_s
                    BinOp::BitAnd => code.push(0x83), // i64.and
                    BinOp::BitOr => code.push(0x84),  // i64.or
                    BinOp::BitXor => code.push(0x85), // i64.xor
                    BinOp::Shl => code.push(0x86),    // i64.shl
                    BinOp::Shr => code.push(0x87),    // i64.shr_s
                    BinOp::Eq => { code.push(0x51); code.push(0xAD); }  // i64.eq + extend_u
                    BinOp::Neq => { code.push(0x52); code.push(0xAD); } // i64.ne
                    BinOp::Lt => { code.push(0x53); code.push(0xAD); }  // i64.lt_s
                    BinOp::Gt => { code.push(0x55); code.push(0xAD); }  // i64.gt_s
                    BinOp::Lte => { code.push(0x57); code.push(0xAD); } // i64.le_s
                    BinOp::Gte => { code.push(0x59); code.push(0xAD); } // i64.ge_s
                    BinOp::And | BinOp::Or => unreachable!(),
                }
            }
            Expr::Call { name, args } => {
                if let Some(&fidx) = self.fn_idx.get(name) {
                    let expected = self.fns.get(fidx as usize).map(|f| f.1.len()).unwrap_or(0);
                    for i in 0..expected {
                        if let Some(a) = args.get(i) {
                            self.emit_expr(a, locals, code);
                        } else {
                            code.push(0x42);
                            write_sleb(code, 0);
                        }
                    }
                    code.push(0x10); // call
                    write_uleb(code, fidx as u64);
                } else {
                    code.push(0x42);
                    write_sleb(code, 0);
                }
            }
            _ => {
                code.push(0x42);
                write_sleb(code, 0);
            }
        }
    }
}

fn write_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    write_uleb(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    write_uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn write_uleb(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

fn write_sleb(out: &mut Vec<u8>, mut val: i64) {
    loop {
        let byte = (val & 0x7F) as u8;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if done {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}
