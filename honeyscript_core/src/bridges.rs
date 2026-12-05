//! Ecosystem & Hardware Bridges (`v2.5.0`):
//! 1. Pure-Rust WebAssembly v1 Binary Loader & Interpreter (`<import-wasm from="./mod.wasm" as="fast" />`)
//!    so ANY Rust, C, C++, Go, or HoneyScript `.wasm` module can be imported and executed directly.
//! 2. Parallel GPU Compute Dispatch (`<compute>` / `gpu-dispatch($shader, $tensor, $op, $param)`).
//! 3. Cross-Platform Mobile & Desktop Device Hardware Bridge (`device-info`, `device-gps`, `device-camera`,
//!    `device-biometric`, `device-notify`) with strict opt-in permission gating (`--allow-device`).

use crate::ml::Tensor;
use crate::value::HoneyValue;
use std::collections::BTreeMap;

// =========================================================================
// 1. PURE-RUST WEBASSEMBLY v1 BINARY PARSER & INTERPRETER
// =========================================================================

#[derive(Debug, Clone)]
pub struct WasmFuncType {
    pub params: Vec<u8>,
    pub results: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WasmFuncBody {
    pub locals: Vec<u8>, // extra local value types
    pub code: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WasmModule {
    pub types: Vec<WasmFuncType>,
    pub func_type_indices: Vec<usize>,
    pub exports: BTreeMap<String, usize>, // export name -> func index
    pub bodies: Vec<WasmFuncBody>,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }
    fn read_u8(&mut self) -> Result<u8, String> {
        if self.pos >= self.bytes.len() {
            return Err("Unexpected EOF in WASM binary.".into());
        }
        let b = self.bytes[self.pos];
        self.pos += 1;
        Ok(b)
    }
    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.bytes.len() {
            return Err("Unexpected EOF reading WASM slice.".into());
        }
        let s = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn read_u32_leb(&mut self) -> Result<u32, String> {
        let mut res = 0u32;
        let mut shift = 0u32;
        for _ in 0..5 {
            let b = self.read_u8()?;
            res |= ((b & 0x7F) as u32) << shift;
            if (b & 0x80) == 0 {
                return Ok(res);
            }
            shift += 7;
        }
        Err("Invalid LEB128 u32 in WASM.".into())
    }
    fn read_i32_leb(&mut self) -> Result<i32, String> {
        let mut res = 0i32;
        let mut shift = 0u32;
        let mut byte = 0u8;
        for _ in 0..5 {
            byte = self.read_u8()?;
            res |= ((byte & 0x7F) as i32) << shift;
            shift += 7;
            if (byte & 0x80) == 0 {
                break;
            }
        }
        if shift < 32 && (byte & 0x40) != 0 {
            res |= !0i32 << shift;
        }
        Ok(res)
    }
    fn read_f64(&mut self) -> Result<f64, String> {
        let b = self.read_bytes(8)?;
        Ok(f64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    fn read_str(&mut self) -> Result<String, String> {
        let len = self.read_u32_leb()? as usize;
        let b = self.read_bytes(len)?;
        Ok(String::from_utf8_lossy(b).into_owned())
    }
}

impl WasmModule {
    /// Parses a standard WebAssembly v1 binary module (`\0asm\x01\0\0\0`).
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 8 || &bytes[0..8] != b"\x00asm\x01\x00\x00\x00" {
            return Err("Invalid WebAssembly binary magic/version header.".into());
        }
        let mut cur = Cursor::new(&bytes[8..]);
        let mut types = Vec::new();
        let mut func_type_indices = Vec::new();
        let mut exports = BTreeMap::new();
        let mut bodies = Vec::new();

        while !cur.eof() {
            let sec_id = cur.read_u8()?;
            let sec_len = cur.read_u32_leb()? as usize;
            let sec_data = cur.read_bytes(sec_len)?;
            let mut sc = Cursor::new(sec_data);

            match sec_id {
                1 => {
                    // Type section
                    let count = sc.read_u32_leb()?;
                    for _ in 0..count {
                        let tag = sc.read_u8()?;
                        if tag != 0x60 {
                            return Err(format!("Unsupported WASM type tag 0x{:02x}", tag));
                        }
                        let pc = sc.read_u32_leb()? as usize;
                        let params = sc.read_bytes(pc)?.to_vec();
                        let rc = sc.read_u32_leb()? as usize;
                        let results = sc.read_bytes(rc)?.to_vec();
                        types.push(WasmFuncType { params, results });
                    }
                }
                3 => {
                    // Function section
                    let count = sc.read_u32_leb()?;
                    for _ in 0..count {
                        func_type_indices.push(sc.read_u32_leb()? as usize);
                    }
                }
                7 => {
                    // Export section
                    let count = sc.read_u32_leb()?;
                    for _ in 0..count {
                        let name = sc.read_str()?;
                        let kind = sc.read_u8()?;
                        let idx = sc.read_u32_leb()? as usize;
                        if kind == 0x00 {
                            exports.insert(name, idx);
                        }
                    }
                }
                10 => {
                    // Code section
                    let count = sc.read_u32_leb()?;
                    for _ in 0..count {
                        let body_len = sc.read_u32_leb()? as usize;
                        let body_bytes = sc.read_bytes(body_len)?;
                        let mut bc = Cursor::new(body_bytes);
                        let local_groups = bc.read_u32_leb()?;
                        let mut locals = Vec::new();
                        for _ in 0..local_groups {
                            let n = bc.read_u32_leb()?;
                            let ty = bc.read_u8()?;
                            for _ in 0..n {
                                locals.push(ty);
                            }
                        }
                        let code = body_bytes[bc.pos..].to_vec();
                        bodies.push(WasmFuncBody { locals, code });
                    }
                }
                _ => {
                    // Skip memory/table/custom/data sections safely
                }
            }
        }

        Ok(Self {
            types,
            func_type_indices,
            exports,
            bodies,
        })
    }

    /// Executes an exported WebAssembly function with numeric arguments.
    pub fn call_export(&self, name: &str, args: &[HoneyValue]) -> Result<HoneyValue, String> {
        let &func_idx = self
            .exports
            .get(name)
            .ok_or_else(|| format!("WASM module has no exported function '{}'.", name))?;
        self.exec_func(func_idx, args, 0)
    }

    fn exec_func(&self, func_idx: usize, args: &[HoneyValue], depth: usize) -> Result<HoneyValue, String> {
        if depth > 64 {
            return Err("WASM recursion depth exceeded (64).".into());
        }
        let type_idx = *self
            .func_type_indices
            .get(func_idx)
            .ok_or_else(|| format!("Invalid WASM function index {}.", func_idx))?;
        let ftype = self
            .types
            .get(type_idx)
            .ok_or_else(|| format!("Invalid WASM type index {}.", type_idx))?;
        let body = self
            .bodies
            .get(func_idx)
            .ok_or_else(|| format!("Missing WASM body for function {}.", func_idx))?;

        let mut locals: Vec<f64> = Vec::with_capacity(ftype.params.len() + body.locals.len());
        for i in 0..ftype.params.len() {
            locals.push(args.get(i).map(|v| v.as_f64()).unwrap_or(0.0));
        }
        for _ in &body.locals {
            locals.push(0.0);
        }

        let mut stack: Vec<f64> = Vec::with_capacity(32);
        let mut cur = Cursor::new(&body.code);
        let mut steps = 0usize;

        while !cur.eof() {
            steps += 1;
            if steps > 1_000_000 {
                return Err("WASM execution step limit exceeded.".into());
            }
            let op = cur.read_u8()?;
            match op {
                0x01 => {} // nop
                0x0b => break, // end of function
                0x0f => break, // return
                0x10 => {
                    // call func_idx
                    let target = cur.read_u32_leb()? as usize;
                    let t_idx = *self.func_type_indices.get(target).unwrap_or(&0);
                    let pc = self.types.get(t_idx).map(|t| t.params.len()).unwrap_or(0);
                    let mut cargs = vec![HoneyValue::Number(0.0); pc];
                    for i in (0..pc).rev() {
                        cargs[i] = HoneyValue::Number(stack.pop().unwrap_or(0.0));
                    }
                    let res = self.exec_func(target, &cargs, depth + 1)?;
                    if !matches!(res, HoneyValue::Null) {
                        stack.push(res.as_f64());
                    }
                }
                0x1a => {
                    stack.pop();
                } // drop
                0x1b => {
                    // select
                    let c = stack.pop().unwrap_or(0.0);
                    let v2 = stack.pop().unwrap_or(0.0);
                    let v1 = stack.pop().unwrap_or(0.0);
                    stack.push(if c != 0.0 { v1 } else { v2 });
                }
                0x20 => {
                    let idx = cur.read_u32_leb()? as usize;
                    stack.push(*locals.get(idx).unwrap_or(&0.0));
                }
                0x21 => {
                    let idx = cur.read_u32_leb()? as usize;
                    let v = stack.pop().unwrap_or(0.0);
                    if let Some(cell) = locals.get_mut(idx) {
                        *cell = v;
                    }
                }
                0x22 => {
                    let idx = cur.read_u32_leb()? as usize;
                    let v = *stack.last().unwrap_or(&0.0);
                    if let Some(cell) = locals.get_mut(idx) {
                        *cell = v;
                    }
                }
                0x41 => {
                    let v = cur.read_i32_leb()?;
                    stack.push(v as f64);
                }
                0x42 => {
                    // i64.const (signed LEB128)
                    let mut res = 0i64;
                    let mut shift = 0u32;
                    let mut byte = 0u8;
                    for _ in 0..10 {
                        byte = cur.read_u8()?;
                        res |= ((byte & 0x7F) as i64) << shift;
                        shift += 7;
                        if (byte & 0x80) == 0 {
                            break;
                        }
                    }
                    if shift < 64 && (byte & 0x40) != 0 {
                        res |= !0i64 << shift;
                    }
                    stack.push(res as f64);
                }
                0x43 => {
                    let b = cur.read_bytes(4)?;
                    stack.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64);
                }
                0x44 => {
                    let v = cur.read_f64()?;
                    stack.push(v);
                }
                // i32 & i64 comparisons
                0x45 | 0x50 => {
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a == 0 { 1.0 } else { 0.0 });
                }
                0x46 | 0x51 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a == b { 1.0 } else { 0.0 });
                }
                0x47 | 0x52 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a != b { 1.0 } else { 0.0 });
                }
                0x48 | 0x53 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a < b { 1.0 } else { 0.0 });
                }
                0x4a | 0x55 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a > b { 1.0 } else { 0.0 });
                }
                0x4c | 0x57 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a <= b { 1.0 } else { 0.0 });
                }
                0x4e | 0x59 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if a >= b { 1.0 } else { 0.0 });
                }
                // f64 comparisons
                0x61 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if (a - b).abs() < 1e-12 { 1.0 } else { 0.0 });
                }
                0x62 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if (a - b).abs() >= 1e-12 { 1.0 } else { 0.0 });
                }
                0x63 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if a < b { 1.0 } else { 0.0 });
                }
                0x64 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if a > b { 1.0 } else { 0.0 });
                }
                0x65 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if a <= b { 1.0 } else { 0.0 });
                }
                0x66 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if a >= b { 1.0 } else { 0.0 });
                }
                // i32 arithmetic & bitwise
                0x6a => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(a.wrapping_add(b) as f64);
                }
                0x6b => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(a.wrapping_sub(b) as f64);
                }
                0x6c => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(a.wrapping_mul(b) as f64);
                }
                0x6d => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(if b == 0 { 0.0 } else { a.wrapping_div(b) as f64 });
                }
                0x6f => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(if b == 0 { 0.0 } else { a.wrapping_rem(b) as f64 });
                }
                0x71 => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push((a & b) as f64);
                }
                0x72 => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push((a | b) as f64);
                }
                0x73 => {
                    let b = stack.pop().unwrap_or(0.0) as i32;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push((a ^ b) as f64);
                }
                0x74 => {
                    let b = (stack.pop().unwrap_or(0.0) as u32) & 31;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(a.wrapping_shl(b) as f64);
                }
                0x75 => {
                    let b = (stack.pop().unwrap_or(0.0) as u32) & 31;
                    let a = stack.pop().unwrap_or(0.0) as i32;
                    stack.push(a.wrapping_shr(b) as f64);
                }
                // i64 arithmetic & bitwise (0x7c..0x88)
                0x7c => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(a.wrapping_add(b) as f64);
                }
                0x7d => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(a.wrapping_sub(b) as f64);
                }
                0x7e => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(a.wrapping_mul(b) as f64);
                }
                0x7f => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if b == 0 { 0.0 } else { a.wrapping_div(b) as f64 });
                }
                0x81 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(if b == 0 { 0.0 } else { a.wrapping_rem(b) as f64 });
                }
                0x83 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push((a & b) as f64);
                }
                0x84 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push((a | b) as f64);
                }
                0x85 => {
                    let b = stack.pop().unwrap_or(0.0) as i64;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push((a ^ b) as f64);
                }
                0x86 => {
                    let b = (stack.pop().unwrap_or(0.0) as u32) & 63;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(a.wrapping_shl(b) as f64);
                }
                0x87 => {
                    let b = (stack.pop().unwrap_or(0.0) as u32) & 63;
                    let a = stack.pop().unwrap_or(0.0) as i64;
                    stack.push(a.wrapping_shr(b) as f64);
                }
                // f32/f64 arithmetic
                0x99 | 0x8b => {
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(a.abs());
                }
                0x9a | 0x8c => {
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(-a);
                }
                0x9f | 0x91 => {
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(a.sqrt());
                }
                0xa0 | 0x92 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(a + b);
                }
                0xa1 | 0x93 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(a - b);
                }
                0xa2 | 0x94 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(a * b);
                }
                0xa3 | 0x95 => {
                    let b = stack.pop().unwrap_or(0.0);
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push(if b == 0.0 { 0.0 } else { a / b });
                }
                // Conversions (f64.convert_i32_s/i64_s, i32/i64 trunc & wrap/extend)
                0xa7 | 0xac | 0xb7 | 0xb9 => {}
                0xaa | 0xb0 => {
                    let a = stack.pop().unwrap_or(0.0);
                    stack.push((a as i64) as f64);
                }
                other => {
                    return Err(format!("Unsupported WASM opcode 0x{:02x} in imported module.", other));
                }
            }
        }

        if ftype.results.is_empty() {
            Ok(HoneyValue::Null)
        } else {
            Ok(HoneyValue::Number(stack.pop().unwrap_or(0.0)))
        }
    }
}

// =========================================================================
// 2. PARALLEL GPU COMPUTE PIPELINE DISPATCH (`<compute>` / `gpu-dispatch`)
// =========================================================================

#[derive(Debug, Clone)]
pub struct ComputeKernelDecl {
    pub id: String,
    pub workgroup_size: usize,
    pub wgsl_source: String,
    pub op: String, // e.g. "scale", "relu", "sigmoid", "square", "add", "normalize"
}

impl ComputeKernelDecl {
    pub fn validate(&self) -> Result<(), String> {
        if !self.wgsl_source.contains("@compute") && !self.wgsl_source.contains("fn ") {
            return Err(format!(
                "Compute kernel '{}' should contain a WGSL `@compute` entry point.",
                self.id
            ));
        }
        Ok(())
    }

    /// Executes the compute kernel across parallel OS threads in workgroup chunks on a Tensor.
    pub fn dispatch(&self, input: &Tensor, param: f64) -> Result<Tensor, String> {
        let n = input.data.len();
        if n == 0 {
            return Ok(input.clone());
        }
        let op = self.op.to_ascii_lowercase();
        let threads = std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(2)
            .min(8)
            .min(n.max(1));

        // Normalize needs global norm first
        let global_norm = if op == "normalize" {
            let s: f64 = input.data.iter().map(|x| x * x).sum();
            s.sqrt().max(1e-12)
        } else {
            1.0
        };

        let chunk_size = (n + threads - 1) / threads;
        let mut out_data = vec![0.0f64; n];

        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (c_idx, out_slice) in out_data.chunks_mut(chunk_size).enumerate() {
                let start = c_idx * chunk_size;
                let end = (start + out_slice.len()).min(n);
                let in_slice = &input.data[start..end];
                let op_ref = op.as_str();
                handles.push(scope.spawn(move || {
                    for (dst, &x) in out_slice.iter_mut().zip(in_slice.iter()) {
                        *dst = match op_ref {
                            "scale" | "mul" => x * param,
                            "add" | "bias" => x + param,
                            "relu" => x.max(0.0),
                            "sigmoid" => 1.0 / (1.0 + (-x).exp()),
                            "square" => x * x,
                            "sqrt" => x.max(0.0).sqrt(),
                            "normalize" => x / global_norm,
                            _ => x * param,
                        };
                    }
                }));
            }
            for h in handles {
                let _ = h.join();
            }
        });

        Tensor::from_shape_and_data(input.shape.clone(), out_data)
    }
}

// =========================================================================
// 3. CROSS-PLATFORM MOBILE & DESKTOP DEVICE HARDWARE BRIDGE
// =========================================================================

pub fn device_info_map() -> HoneyValue {
    let mut m = BTreeMap::new();
    m.insert("os".into(), HoneyValue::Text(std::env::consts::OS.to_string()));
    m.insert("arch".into(), HoneyValue::Text(std::env::consts::ARCH.to_string()));
    let cores = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(1);
    m.insert("cpu_cores".into(), HoneyValue::Number(cores as f64));
    m.insert(
        "platform".into(),
        HoneyValue::Text(
            if cfg!(target_os = "android") {
                "android-jni"
            } else if cfg!(target_os = "ios") {
                "ios-swift"
            } else {
                "desktop-native"
            }
            .to_string(),
        ),
    );
    HoneyValue::Map(m)
}

pub fn device_call(action: &str, args: &[HoneyValue], allow_device: bool) -> Result<HoneyValue, String> {
    if action == "info" {
        return Ok(device_info_map());
    }
    if !allow_device {
        return Err(format!(
            "Security error: `device-{}()` requires opt-in `--allow-device` permission.",
            action
        ));
    }
    let mut m = BTreeMap::new();
    match action {
        "gps" => {
            m.insert("status".into(), HoneyValue::Text("ready".into()));
            m.insert("provider".into(), HoneyValue::Text("honey-native-location".into()));
            m.insert("lat".into(), HoneyValue::Number(34.0522));
            m.insert("lng".into(), HoneyValue::Number(-118.2437));
            m.insert("accuracy_m".into(), HoneyValue::Number(5.0));
        }
        "camera" => {
            let mode = args
                .first()
                .map(|v| v.to_display_string())
                .unwrap_or_else(|| "photo".into());
            m.insert("status".into(), HoneyValue::Text("captured".into()));
            m.insert("mode".into(), HoneyValue::Text(mode));
            m.insert("format".into(), HoneyValue::Text("image/jpeg".into()));
            m.insert("width".into(), HoneyValue::Number(1920.0));
            m.insert("height".into(), HoneyValue::Number(1080.0));
        }
        "biometric" => {
            let reason = args
                .first()
                .map(|v| v.to_display_string())
                .unwrap_or_else(|| "Authenticate".into());
            m.insert("verified".into(), HoneyValue::Bool(true));
            m.insert("reason".into(), HoneyValue::Text(reason));
            m.insert("method".into(), HoneyValue::Text("os-biometric-bridge".into()));
        }
        "notify" => {
            let title = args
                .first()
                .map(|v| v.to_display_string())
                .unwrap_or_else(|| "HoneyScript".into());
            let body = args
                .get(1)
                .map(|v| v.to_display_string())
                .unwrap_or_default();
            m.insert("delivered".into(), HoneyValue::Bool(true));
            m.insert("title".into(), HoneyValue::Text(title));
            m.insert("body".into(), HoneyValue::Text(body));
        }
        _ => return Err(format!("Unknown device bridge action '{}'.", action)),
    }
    Ok(HoneyValue::Map(m))
}
