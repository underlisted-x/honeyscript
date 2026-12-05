//! **HoneyScript AI & Machine Learning Core (`ml.rs`)**
//!
//! Zero-dependency, pure-Rust dense tensor math, deterministic semantic embeddings,
//! cosine-similarity vector RAG, and `<model>` / `<agent>` / `<tool>` / `<tensor>`
//! runtime primitives for the HoneyScript (`.hny`) superset language.

use crate::value::HoneyValue;
use std::collections::BTreeMap;

pub const MAX_TENSOR_ELEMENTS: usize = 1_000_000;
pub const DEFAULT_EMBED_DIM: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Tensor {
    pub shape: Vec<usize>,
    pub data: Vec<f64>,
}

impl Tensor {
    pub fn from_shape_and_data(shape: Vec<usize>, data: Vec<f64>) -> Result<Self, String> {
        if shape.is_empty() {
            return Err("Tensor shape must have at least 1 dimension.".into());
        }
        let expected: usize = shape
            .iter()
            .try_fold(1usize, |acc, &d| acc.checked_mul(d))
            .ok_or_else(|| "Tensor shape overflow.".to_string())?;
        if expected > MAX_TENSOR_ELEMENTS {
            return Err(format!(
                "Tensor element budget exceeded ({} > {}).",
                expected, MAX_TENSOR_ELEMENTS
            ));
        }
        if expected != data.len() {
            return Err(format!(
                "Tensor shape {:?} expects {} element(s), got {}.",
                shape,
                expected,
                data.len()
            ));
        }
        Ok(Self { shape, data })
    }

    pub fn zeros(shape: Vec<usize>) -> Result<Self, String> {
        let len: usize = shape
            .iter()
            .try_fold(1usize, |acc, &d| acc.checked_mul(d))
            .ok_or_else(|| "Tensor shape overflow.".to_string())?;
        if len > MAX_TENSOR_ELEMENTS {
            return Err(format!("Tensor size exceeds limit ({}).", MAX_TENSOR_ELEMENTS));
        }
        Ok(Self {
            shape,
            data: vec![0.0; len],
        })
    }

    pub fn ones(shape: Vec<usize>) -> Result<Self, String> {
        let len: usize = shape
            .iter()
            .try_fold(1usize, |acc, &d| acc.checked_mul(d))
            .ok_or_else(|| "Tensor shape overflow.".to_string())?;
        if len > MAX_TENSOR_ELEMENTS {
            return Err(format!("Tensor size exceeds limit ({}).", MAX_TENSOR_ELEMENTS));
        }
        Ok(Self {
            shape,
            data: vec![1.0; len],
        })
    }

    pub fn to_honey_value(&self) -> HoneyValue {
        let mut m = BTreeMap::new();
        m.insert("__kind".into(), HoneyValue::Text("tensor".into()));
        m.insert(
            "shape".into(),
            HoneyValue::List(self.shape.iter().map(|&d| HoneyValue::Number(d as f64)).collect()),
        );
        m.insert(
            "data".into(),
            HoneyValue::List(self.data.iter().map(|&x| HoneyValue::Number(x)).collect()),
        );
        m.insert("len".into(), HoneyValue::Number(self.data.len() as f64));
        HoneyValue::Map(m)
    }

    pub fn from_honey_value(v: &HoneyValue) -> Result<Self, String> {
        match v {
            HoneyValue::Map(m) => {
                if let (Some(HoneyValue::List(sh)), Some(HoneyValue::List(dt))) =
                    (m.get("shape"), m.get("data"))
                {
                    let shape: Vec<usize> = sh.iter().map(|x| x.as_f64().max(0.0) as usize).collect();
                    let data: Vec<f64> = dt.iter().map(|x| x.as_f64()).collect();
                    return Self::from_shape_and_data(shape, data);
                }
                Err("Expected a Tensor value or numeric list.".into())
            }
            HoneyValue::List(items) => {
                if items.is_empty() {
                    return Err("Cannot construct tensor from empty list.".into());
                }
                if matches!(items[0], HoneyValue::List(_)) {
                    let rows = items.len();
                    let mut cols = 0usize;
                    let mut data = Vec::new();
                    for row in items {
                        if let HoneyValue::List(r) = row {
                            if cols == 0 {
                                cols = r.len();
                            } else if r.len() != cols {
                                return Err("Ragged 2D list cannot form a Tensor.".into());
                            }
                            for x in r {
                                data.push(x.as_f64());
                            }
                        } else {
                            return Err("Mixed row types in 2D Tensor list.".into());
                        }
                    }
                    Self::from_shape_and_data(vec![rows, cols], data)
                } else {
                    let data: Vec<f64> = items.iter().map(|x| x.as_f64()).collect();
                    Self::from_shape_and_data(vec![data.len()], data)
                }
            }
            HoneyValue::Text(s) => {
                let data = parse_csv_f64(s)?;
                Self::from_shape_and_data(vec![data.len()], data)
            }
            _ => Err("Expected Tensor, numeric list, or comma-separated number string.".into()),
        }
    }

    pub fn matmul(&self, other: &Tensor) -> Result<Tensor, String> {
        if self.shape.len() != 2 || other.shape.len() != 2 {
            return Err(format!(
                "matmul() expects 2D tensors, got {:?} and {:?}.",
                self.shape, other.shape
            ));
        }
        let (m, k1) = (self.shape[0], self.shape[1]);
        let (k2, n) = (other.shape[0], other.shape[1]);
        if k1 != k2 {
            return Err(format!(
                "matmul() inner dimensions mismatch: [{}x{}] vs [{}x{}].",
                m, k1, k2, n
            ));
        }
        if m.saturating_mul(n) > MAX_TENSOR_ELEMENTS {
            return Err("matmul() output exceeds tensor element budget.".into());
        }
        let mut out = vec![0.0; m * n];
        for r in 0..m {
            for k in 0..k1 {
                let a = self.data[r * k1 + k];
                for c in 0..n {
                    out[r * n + c] += a * other.data[k * n + c];
                }
            }
        }
        Tensor::from_shape_and_data(vec![m, n], out)
    }

    pub fn dot(&self, other: &Tensor) -> Result<f64, String> {
        if self.data.len() != other.data.len() {
            return Err(format!(
                "dot() length mismatch: {} vs {}.",
                self.data.len(),
                other.data.len()
            ));
        }
        Ok(self.data.iter().zip(&other.data).map(|(a, b)| a * b).sum())
    }

    pub fn add(&self, other: &Tensor) -> Result<Tensor, String> {
        if self.shape != other.shape {
            return Err(format!(
                "tensor-add() shape mismatch: {:?} vs {:?}.",
                self.shape, other.shape
            ));
        }
        let data = self.data.iter().zip(&other.data).map(|(a, b)| a + b).collect();
        Tensor::from_shape_and_data(self.shape.clone(), data)
    }

    pub fn scale(&self, scalar: f64) -> Tensor {
        Tensor {
            shape: self.shape.clone(),
            data: self.data.iter().map(|&x| x * scalar).collect(),
        }
    }

    pub fn transpose(&self) -> Result<Tensor, String> {
        if self.shape.len() != 2 {
            return Err(format!("transpose() expects a 2D tensor, got {:?}.", self.shape));
        }
        let (r, c) = (self.shape[0], self.shape[1]);
        let mut out = vec![0.0; r * c];
        for i in 0..r {
            for j in 0..c {
                out[j * r + i] = self.data[i * c + j];
            }
        }
        Tensor::from_shape_and_data(vec![c, r], out)
    }

    pub fn relu(&self) -> Tensor {
        Tensor {
            shape: self.shape.clone(),
            data: self.data.iter().map(|&x| x.max(0.0)).collect(),
        }
    }

    pub fn sigmoid(&self) -> Tensor {
        Tensor {
            shape: self.shape.clone(),
            data: self.data.iter().map(|&x| 1.0 / (1.0 + (-x).exp())).collect(),
        }
    }

    pub fn softmax(&self) -> Tensor {
        let max_v = self.data.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let exps: Vec<f64> = self.data.iter().map(|&x| (x - max_v).exp()).collect();
        let sum: f64 = exps.iter().sum::<f64>().max(1e-12);
        Tensor {
            shape: self.shape.clone(),
            data: exps.into_iter().map(|e| e / sum).collect(),
        }
    }

    pub fn argmax(&self) -> usize {
        self.data
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(idx, _)| idx)
            .unwrap_or(0)
    }

    pub fn sum(&self) -> f64 {
        self.data.iter().sum()
    }

    pub fn mean(&self) -> f64 {
        if self.data.is_empty() {
            0.0
        } else {
            self.sum() / (self.data.len() as f64)
        }
    }

    pub fn l2_norm(&self) -> f64 {
        self.data.iter().map(|&x| x * x).sum::<f64>().sqrt()
    }

    pub fn mse_loss(&self, target: &Tensor) -> Result<f64, String> {
        if self.data.len() != target.data.len() {
            return Err(format!(
                "mse-loss() length mismatch: {} vs {}.",
                self.data.len(),
                target.data.len()
            ));
        }
        if self.data.is_empty() {
            return Ok(0.0);
        }
        let s: f64 = self
            .data
            .iter()
            .zip(&target.data)
            .map(|(p, t)| {
                let d = p - t;
                d * d
            })
            .sum();
        Ok(s / (self.data.len() as f64))
    }

    pub fn sgd_step(&self, grad: &Tensor, lr: f64) -> Result<Tensor, String> {
        if self.shape != grad.shape {
            return Err(format!(
                "sgd-step() shape mismatch: weights {:?} vs grad {:?}.",
                self.shape, grad.shape
            ));
        }
        let data = self
            .data
            .iter()
            .zip(&grad.data)
            .map(|(w, g)| w - lr * g)
            .collect();
        Tensor::from_shape_and_data(self.shape.clone(), data)
    }
}

pub fn parse_csv_f64(raw: &str) -> Result<Vec<f64>, String> {
    let mut vals = Vec::new();
    for part in raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let n = t
            .parse::<f64>()
            .map_err(|_| format!("Invalid numeric tensor value '{}'.", t))?;
        vals.push(n);
    }
    if vals.is_empty() {
        return Err("Tensor values cannot be empty.".into());
    }
    Ok(vals)
}

pub fn parse_shape(raw: &str) -> Result<Vec<usize>, String> {
    let mut dims = Vec::new();
    for part in raw.split(|c: char| c == ',' || c == 'x' || c == 'X' || c.is_whitespace()) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let d = t
            .parse::<usize>()
            .map_err(|_| format!("Invalid tensor dimension '{}'.", t))?;
        if d == 0 {
            return Err("Tensor dimensions must be >= 1.".into());
        }
        dims.push(d);
    }
    if dims.is_empty() {
        return Err("Tensor shape cannot be empty.".into());
    }
    Ok(dims)
}

/// Deterministic, zero-dependency pure-Rust semantic embedding (L2-normalized word + 3-gram hash projection).
/// Enables instant local RAG and semantic cosine-similarity search with zero external API keys or C libraries.
pub fn embed_text(text: &str, dim: usize) -> Vec<f64> {
    let d = dim.clamp(8, 512);
    let mut vec = vec![0.0f64; d];
    let lower = text.to_ascii_lowercase();

    for word in lower.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        // Full token feature (higher weight)
        let (idx, sign) = fnv_bucket(word.as_bytes(), d);
        vec[idx] += 2.0 * sign;

        // Character 3-grams for morphological similarity
        let bytes = word.as_bytes();
        if bytes.len() >= 3 {
            for win in bytes.windows(3) {
                let (gi, gs) = fnv_bucket(win, d);
                vec[gi] += 0.65 * gs;
            }
        }
    }

    let norm = vec.iter().map(|&x| x * x).sum::<f64>().sqrt();
    if norm > 1e-12 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

pub fn cosine_similarity_slices(a: &[f64], b: &[f64]) -> Result<f64, String> {
    if a.len() != b.len() {
        return Err(format!("cosine-sim() dimension mismatch: {} vs {}.", a.len(), b.len()));
    }
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= 1e-12 {
        Ok(0.0)
    } else {
        Ok(dot / denom)
    }
}

fn fnv_bucket(bytes: &[u8], dim: usize) -> (usize, f64) {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let idx = (h as usize) % dim;
    let sign = if (h >> 63) == 0 { 1.0 } else { -1.0 };
    (idx, sign)
}

#[derive(Debug, Clone)]
pub struct ModelDecl {
    pub id: String,
    pub provider: String,
    pub name: String,
    pub endpoint: String,
    pub max_tokens: usize,
    pub tokens_used: usize,
}

#[derive(Debug, Clone)]
pub struct ToolDecl {
    pub name: String,
    pub fn_name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct AgentDecl {
    pub id: String,
    pub model_id: String,
    pub tools: Vec<String>,
    pub max_turns: usize,
    pub system: String,
}
