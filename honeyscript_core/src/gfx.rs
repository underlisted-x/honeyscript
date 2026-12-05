//! **HoneyScript Hardware Graphics, Shader & 3D Game Core (`gfx.rs`)**
//!
//! First-class `.hny` graphics & game primitives:
//! - `<shader id="..." stage="vertex|fragment|compute" target="wgsl|glsl">` static validation
//! - Pure-Rust 3D vector algebra (`vec3`, `vec3-add`, `vec3-sub`, `vec3-scale`, `vec3-dot`,
//!   `vec3-cross`, `vec3-len`, `vec3-norm`, `vec3-dist`)
//! - Interpolation & math (`lerp`, `smoothstep`, `sin`, `cos`, `sqrt`, `atan2`)
//! - Deterministic 3D collision (`aabb-hit`) & symplectic Euler integration (`step-physics`)

use crate::value::HoneyValue;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct ShaderDecl {
    pub id: String,
    pub stage: String,
    pub target: String,
    pub source: String,
}

impl ShaderDecl {
    pub fn validate(&self) -> Result<(), String> {
        let stage = self.stage.to_ascii_lowercase();
        if !matches!(stage.as_str(), "vertex" | "fragment" | "compute") {
            return Err(format!(
                "Shader '{}' has invalid stage '{}' (expected vertex, fragment, or compute).",
                self.id, self.stage
            ));
        }
        let target = self.target.to_ascii_lowercase();
        if !matches!(target.as_str(), "wgsl" | "glsl") {
            return Err(format!(
                "Shader '{}' has invalid target '{}' (expected wgsl or glsl).",
                self.id, self.target
            ));
        }
        let src = self.source.trim();
        if src.is_empty() {
            return Err(format!("Shader '{}' source body cannot be empty.", self.id));
        }
        let mut depth: i32 = 0;
        for ch in src.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth < 0 {
                    return Err(format!("Shader '{}' has unexpected closing '}}'.", self.id));
                }
            }
        }
        if depth != 0 {
            return Err(format!("Shader '{}' has unbalanced '{{' / '}}' braces.", self.id));
        }
        let has_entry = if target == "wgsl" {
            src.contains("@vertex") || src.contains("@fragment") || src.contains("@compute") || src.contains("fn ")
        } else {
            src.contains("void main")
        };
        if !has_entry {
            return Err(format!(
                "Shader '{}' ({}) is missing an entry point (e.g., `@{}` / `fn main` or `void main()`).",
                self.id, target, stage
            ));
        }
        Ok(())
    }

    pub fn to_honey_value(&self) -> HoneyValue {
        let mut m = BTreeMap::new();
        m.insert("__kind".into(), HoneyValue::Text("shader".into()));
        m.insert("id".into(), HoneyValue::Text(self.id.clone()));
        m.insert("stage".into(), HoneyValue::Text(self.stage.clone()));
        m.insert("target".into(), HoneyValue::Text(self.target.clone()));
        m.insert("lines".into(), HoneyValue::Number(self.source.lines().count() as f64));
        m.insert("bytes".into(), HoneyValue::Number(self.source.len() as f64));
        HoneyValue::Map(m)
    }
}

pub fn make_vec3(x: f64, y: f64, z: f64) -> HoneyValue {
    HoneyValue::List(vec![
        HoneyValue::Number(x),
        HoneyValue::Number(y),
        HoneyValue::Number(z),
    ])
}

pub fn parse_vec3(v: &HoneyValue) -> Result<[f64; 3], String> {
    match v {
        HoneyValue::List(items) if items.len() == 3 => {
            Ok([items[0].as_f64(), items[1].as_f64(), items[2].as_f64()])
        }
        HoneyValue::Map(m) => {
            let x = m.get("x").map(|v| v.as_f64()).unwrap_or(0.0);
            let y = m.get("y").map(|v| v.as_f64()).unwrap_or(0.0);
            let z = m.get("z").map(|v| v.as_f64()).unwrap_or(0.0);
            Ok([x, y, z])
        }
        _ => Err("Expected a 3D vector (`vec3(x, y, z)`).".into()),
    }
}

pub fn vec3_add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn vec3_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn vec3_scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn vec3_len(a: [f64; 3]) -> f64 {
    vec3_dot(a, a).sqrt()
}

pub fn vec3_norm(a: [f64; 3]) -> [f64; 3] {
    let l = vec3_len(a);
    if l <= 1e-12 {
        [0.0, 0.0, 0.0]
    } else {
        [a[0] / l, a[1] / l, a[2] / l]
    }
}

pub fn vec3_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    vec3_len(vec3_sub(a, b))
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if (edge1 - edge0).abs() <= 1e-12 {
        return 0.0;
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn aabb_hit(a: [f64; 3], ar: f64, b: [f64; 3], br: f64) -> bool {
    let r = ar.abs() + br.abs();
    (a[0] - b[0]).abs() <= r && (a[1] - b[1]).abs() <= r && (a[2] - b[2]).abs() <= r
}

/// Symplectic Euler integration step returning `{ pos: [x,y,z], vel: [vx,vy,vz] }`.
pub fn step_physics(pos: [f64; 3], vel: [f64; 3], accel: [f64; 3], dt: f64) -> HoneyValue {
    let new_vel = vec3_add(vel, vec3_scale(accel, dt));
    let new_pos = vec3_add(pos, vec3_scale(new_vel, dt));
    let mut m = BTreeMap::new();
    m.insert("pos".into(), make_vec3(new_pos[0], new_pos[1], new_pos[2]));
    m.insert("vel".into(), make_vec3(new_vel[0], new_vel[1], new_vel[2]));
    HoneyValue::Map(m)
}
