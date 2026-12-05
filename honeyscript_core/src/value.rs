use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Strict HoneyScript (HTSL) v2 type descriptor.
/// Covers core types (`string`, `int`, `float`, `bool`, `array`, `object`)
/// plus opt-in Systems Engineering types (`u8..u64`, `i8..i64`, `usize`, `f32`, `f64`, SIMD, pointers, structs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoneyType {
    Any,
    String,
    Int,
    Float,
    Bool,
    Array,
    Object,
    // Systems Engineering Tier (opt-in)
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Usize,
    F32,
    F64,
    Simd(String),
    Ptr(String),
    Slice(String),
    Struct(String),
    Buffer(usize),
    // v2.5.0 TypeScript / C# Deep Static Types (unions, generics, nullables, literal enums)
    Nullable(Box<HoneyType>),
    Union(Vec<HoneyType>),
    Literal(String),
    ListOf(Box<HoneyType>),
    MapOf(Box<HoneyType>),
}

/// Splits a type spec on top-level `|` characters (ignoring `|` inside `<...>`).
fn split_top_level_union(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            '|' if depth == 0 => {
                parts.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(s[start..].trim());
    parts
}

impl HoneyType {
    pub fn parse_spec(raw: &str) -> Self {
        let s = raw.trim();
        // 1. Top-level Union types (`int|string`, `admin|editor|guest`, `User|null`)
        let union_parts = split_top_level_union(s);
        if union_parts.len() > 1 {
            let mut arms = Vec::new();
            let mut nullable = false;
            for arm in union_parts {
                if arm.eq_ignore_ascii_case("null") || arm.eq_ignore_ascii_case("none") {
                    nullable = true;
                    continue;
                }
                let trimmed = arm.trim_matches('"').trim_matches('\'');
                let lower_arm = trimmed.to_ascii_lowercase();
                let is_builtin = matches!(
                    lower_arm.as_str(),
                    "string" | "str" | "text" | "int" | "integer" | "float" | "number" | "double"
                    | "bool" | "boolean" | "array" | "list" | "object" | "map" | "any"
                    | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize"
                    | "f32" | "f64" | "f32x4" | "f32x8" | "i32x4" | "u8x16" | "f64x2"
                ) || lower_arm.starts_with("list<")
                    || lower_arm.starts_with("array<")
                    || lower_arm.starts_with("map<")
                    || lower_arm.starts_with("dict<")
                    || lower_arm.starts_with("ptr<")
                    || lower_arm.starts_with("slice<");
                if is_builtin {
                    arms.push(Self::parse_spec(trimmed));
                } else if arm.starts_with('"') || arm.starts_with('\'')
                    || trimmed.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false)
                {
                    // String literal enum variant (`admin|editor|guest` or `"idle"|"loading"`)
                    arms.push(HoneyType::Literal(trimmed.to_string()));
                } else {
                    arms.push(HoneyType::Struct(trimmed.to_string()));
                }
            }
            let base = if arms.len() == 1 {
                arms.remove(0)
            } else {
                HoneyType::Union(arms)
            };
            return if nullable {
                HoneyType::Nullable(Box::new(base))
            } else {
                base
            };
        }

        // 2. Nullable suffix (`string?`, `int?`, `list<User>?`)
        if let Some(inner) = s.strip_suffix('?') {
            return HoneyType::Nullable(Box::new(Self::parse_spec(inner)));
        }

        let lower = s.to_ascii_lowercase();
        // 3. Generic collections (`list<int>`, `list<User>`, `array<string>`, `map<int>`)
        if (lower.starts_with("list<") || lower.starts_with("array<")) && s.ends_with('>') {
            let start = s.find('<').unwrap() + 1;
            let inner = &s[start..s.len() - 1];
            return HoneyType::ListOf(Box::new(Self::parse_spec(inner)));
        }
        if (lower.starts_with("map<") || lower.starts_with("dict<")) && s.ends_with('>') {
            let start = s.find('<').unwrap() + 1;
            let inner = &s[start..s.len() - 1];
            return HoneyType::MapOf(Box::new(Self::parse_spec(inner)));
        }
        if let Some(inner) = lower.strip_prefix("ptr<").and_then(|x| x.strip_suffix('>')) {
            return HoneyType::Ptr(inner.trim().to_string());
        }
        if let Some(inner) = lower.strip_prefix("slice<").and_then(|x| x.strip_suffix('>')) {
            return HoneyType::Slice(inner.trim().to_string());
        }
        match lower.as_str() {
            "string" | "str" | "text" => HoneyType::String,
            "int" | "integer" => HoneyType::Int,
            "float" | "number" | "double" => HoneyType::Float,
            "bool" | "boolean" => HoneyType::Bool,
            "array" | "list" => HoneyType::Array,
            "object" | "map" => HoneyType::Object,
            "i8" => HoneyType::I8,
            "i16" => HoneyType::I16,
            "i32" => HoneyType::I32,
            "i64" => HoneyType::I64,
            "u8" => HoneyType::U8,
            "u16" => HoneyType::U16,
            "u32" => HoneyType::U32,
            "u64" => HoneyType::U64,
            "usize" => HoneyType::Usize,
            "f32" => HoneyType::F32,
            "f64" => HoneyType::F64,
            "f32x4" | "f32x8" | "i32x4" | "u8x16" | "f64x2" => HoneyType::Simd(lower),
            "" | "any" => HoneyType::Any,
            _ => HoneyType::Struct(s.to_string()),
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            HoneyType::Int
                | HoneyType::Float
                | HoneyType::I8
                | HoneyType::I16
                | HoneyType::I32
                | HoneyType::I64
                | HoneyType::U8
                | HoneyType::U16
                | HoneyType::U32
                | HoneyType::U64
                | HoneyType::Usize
                | HoneyType::F32
                | HoneyType::F64
        )
    }

    pub fn is_unsigned(&self) -> bool {
        matches!(
            self,
            HoneyType::U8 | HoneyType::U16 | HoneyType::U32 | HoneyType::U64 | HoneyType::Usize
        )
    }

    /// Strict runtime validation so HTSL never silently coerces incompatible types like JS.
    pub fn validate(&self, val: &HoneyValue, var_name: &str) -> Result<(), String> {
        self.validate_with_struct_checker(val, var_name, &|_, _| Ok(()))
    }

    /// Deep TypeScript/C#-grade validation (unions, literal enums, generics `list<T>`/`map<T>`,
    /// nullables `T?`, and recursive `<type>` schema validation).
    pub fn validate_with_struct_checker<F>(
        &self,
        val: &HoneyValue,
        var_name: &str,
        check_struct: &F,
    ) -> Result<(), String>
    where
        F: Fn(&str, &HoneyValue) -> Result<(), String>,
    {
        match (self, val) {
            (HoneyType::Any, _) => Ok(()),
            (HoneyType::Nullable(_), HoneyValue::Null) => Ok(()),
            (HoneyType::Nullable(inner), v) => {
                inner.validate_with_struct_checker(v, var_name, check_struct)
            }
            (_, HoneyValue::Null) => Ok(()),
            (HoneyType::Literal(expected), HoneyValue::Text(actual)) if actual == expected => {
                Ok(())
            }
            (HoneyType::Literal(expected), other) => Err(format!(
                "Type mismatch for '${}': expected literal '{}', got '{}'.",
                var_name,
                expected,
                other.to_display_string()
            )),
            (HoneyType::Union(arms), v) => {
                for arm in arms {
                    if arm.validate_with_struct_checker(v, var_name, check_struct).is_ok() {
                        return Ok(());
                    }
                }
                Err(format!(
                    "Type mismatch for '${}': expected {}, got '{}'.",
                    var_name,
                    self.display_name(),
                    v.to_display_string()
                ))
            }
            (HoneyType::ListOf(elem_ty), HoneyValue::List(items)) => {
                for (i, item) in items.iter().enumerate() {
                    elem_ty.validate_with_struct_checker(
                        item,
                        &format!("{}[{}]", var_name, i),
                        check_struct,
                    )?;
                }
                Ok(())
            }
            (HoneyType::ListOf(_), other) => Err(format!(
                "Type mismatch for '${}': expected {}, got '{}'.",
                var_name,
                self.display_name(),
                other.to_display_string()
            )),
            (HoneyType::MapOf(val_ty), HoneyValue::Map(map)) => {
                for (k, v) in map {
                    val_ty.validate_with_struct_checker(
                        v,
                        &format!("{}.{}", var_name, k),
                        check_struct,
                    )?;
                }
                Ok(())
            }
            (HoneyType::MapOf(_), other) => Err(format!(
                "Type mismatch for '${}': expected {}, got '{}'.",
                var_name,
                self.display_name(),
                other.to_display_string()
            )),
            (HoneyType::Struct(sname), v @ HoneyValue::Map(_)) => check_struct(sname, v),
            (HoneyType::Struct(sname), other) => Err(format!(
                "Type mismatch for '${}': expected {}, got '{}'.",
                var_name,
                sname,
                other.to_display_string()
            )),
            (HoneyType::Bool, HoneyValue::Bool(_)) => Ok(()),
            (HoneyType::Bool, other) => Err(format!(
                "Type mismatch for '${}': expected bool (true/false), got '{}'.",
                var_name,
                other.to_display_string()
            )),
            (HoneyType::String, HoneyValue::Text(_)) => Ok(()),
            (HoneyType::String, other) => Err(format!(
                "Type mismatch for '${}': expected string, got '{}'.",
                var_name,
                other.to_display_string()
            )),
            (HoneyType::Array, HoneyValue::List(_)) => Ok(()),
            (HoneyType::Array, other) => Err(format!(
                "Type mismatch for '${}': expected array, got '{}'.",
                var_name,
                other.to_display_string()
            )),
            (HoneyType::Object, HoneyValue::Map(_)) => Ok(()),
            (HoneyType::Object, other) => Err(format!(
                "Type mismatch for '${}': expected object, got '{}'.",
                var_name,
                other.to_display_string()
            )),
            (t, HoneyValue::Number(n)) if t.is_numeric() => {
                if !n.is_finite() {
                    return Err(format!(
                        "Invalid numeric value for '${}' ({}): NaN and Infinity are not allowed.",
                        var_name,
                        t.display_name()
                    ));
                }
                if t.is_unsigned() && *n < 0.0 {
                    return Err(format!(
                        "Range error for '${}' ({}): unsigned integer cannot be negative ({}).",
                        var_name,
                        t.display_name(),
                        n
                    ));
                }
                let out_of_range = match t {
                    HoneyType::I8 => *n < i8::MIN as f64 || *n > i8::MAX as f64,
                    HoneyType::I16 => *n < i16::MIN as f64 || *n > i16::MAX as f64,
                    HoneyType::I32 => *n < i32::MIN as f64 || *n > i32::MAX as f64,
                    HoneyType::U8 => *n > u8::MAX as f64,
                    HoneyType::U16 => *n > u16::MAX as f64,
                    HoneyType::U32 => *n > u32::MAX as f64,
                    _ => false,
                };
                if out_of_range {
                    return Err(format!(
                        "Range error for '${}' ({}): value {} exceeds type bounds.",
                        var_name,
                        t.display_name(),
                        n
                    ));
                }
                Ok(())
            }
            (t, HoneyValue::Unit(_, _)) if t.is_numeric() => Ok(()),
            (t, other) if t.is_numeric() => Err(format!(
                "Type mismatch for '${}': expected {}, got '{}'.",
                var_name,
                t.display_name(),
                other.to_display_string()
            )),
            _ => Ok(()),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            HoneyType::Any => "any".into(),
            HoneyType::String => "string".into(),
            HoneyType::Int => "int".into(),
            HoneyType::Float => "float".into(),
            HoneyType::Bool => "bool".into(),
            HoneyType::Array => "array".into(),
            HoneyType::Object => "object".into(),
            HoneyType::I8 => "i8".into(),
            HoneyType::I16 => "i16".into(),
            HoneyType::I32 => "i32".into(),
            HoneyType::I64 => "i64".into(),
            HoneyType::U8 => "u8".into(),
            HoneyType::U16 => "u16".into(),
            HoneyType::U32 => "u32".into(),
            HoneyType::U64 => "u64".into(),
            HoneyType::Usize => "usize".into(),
            HoneyType::F32 => "f32".into(),
            HoneyType::F64 => "f64".into(),
            HoneyType::Simd(s) => s.clone(),
            HoneyType::Ptr(t) => format!("ptr<{}>", t),
            HoneyType::Slice(t) => format!("slice<{}>", t),
            HoneyType::Struct(s) => s.clone(),
            HoneyType::Buffer(b) => format!("buffer<{}>", b),
            HoneyType::Nullable(inner) => format!("{}?", inner.display_name()),
            HoneyType::Union(arms) => arms
                .iter()
                .map(|a| a.display_name())
                .collect::<Vec<_>>()
                .join("|"),
            HoneyType::Literal(lit) => format!("\"{}\"", lit),
            HoneyType::ListOf(inner) => format!("list<{}>", inner.display_name()),
            HoneyType::MapOf(inner) => format!("map<{}>", inner.display_name()),
        }
    }

    pub fn to_rust_type(&self) -> String {
        match self {
            HoneyType::Any | HoneyType::String => "String".into(),
            HoneyType::Int => "i64".into(),
            HoneyType::Float => "f64".into(),
            HoneyType::Bool => "bool".into(),
            HoneyType::Array => "Vec<String>".into(),
            HoneyType::Object => "std::collections::BTreeMap<String, String>".into(),
            HoneyType::I8 => "i8".into(),
            HoneyType::I16 => "i16".into(),
            HoneyType::I32 => "i32".into(),
            HoneyType::I64 => "i64".into(),
            HoneyType::U8 => "u8".into(),
            HoneyType::U16 => "u16".into(),
            HoneyType::U32 => "u32".into(),
            HoneyType::U64 => "u64".into(),
            HoneyType::Usize => "usize".into(),
            HoneyType::F32 => "f32".into(),
            HoneyType::F64 => "f64".into(),
            HoneyType::Simd(s) => match s.as_str() {
                "f32x4" => "[f32; 4]".into(),
                "f32x8" => "[f32; 8]".into(),
                "i32x4" => "[i32; 4]".into(),
                "f64x2" => "[f64; 2]".into(),
                "u8x16" => "[u8; 16]".into(),
                _ => "[f32; 4]".into(),
            },
            HoneyType::Ptr(t) => format!("*mut {}", HoneyType::parse_spec(t).to_rust_type()),
            HoneyType::Slice(t) => format!("&[{}]", HoneyType::parse_spec(t).to_rust_type()),
            HoneyType::Struct(name) => crate::security::sanitize_rust_ident(name),
            HoneyType::Buffer(sz) => format!("[u8; {}]", (*sz).min(crate::security::MAX_NATIVE_STACK_BYTES)),
            HoneyType::Nullable(inner) => format!("Option<{}>", inner.to_rust_type()),
            HoneyType::ListOf(inner) => format!("Vec<{}>", inner.to_rust_type()),
            HoneyType::MapOf(inner) => format!("std::collections::BTreeMap<String, {}>", inner.to_rust_type()),
            HoneyType::Union(_) | HoneyType::Literal(_) => "String".into(),
        }
    }
}

/// Runtime value in HoneyScript (HTSL, `.hny`).
/// Supports strict core types (`string`, `int`, `float`, `bool`), physical/CSS units (`2s`, `5m`, `80%`, `12px`),
/// arrays (`List`), objects/structs (`Map`), and `Null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HoneyValue {
    Null,
    Bool(bool),
    Number(f64),
    Unit(f64, String),
    Text(String),
    List(Vec<HoneyValue>),
    Map(BTreeMap<String, HoneyValue>),
}

impl HoneyValue {
    /// Parses a `<var>` or `<const>` HTML attribute value with strict core type inference
    /// (`bool`, `int` including `0x` hex, `float`, or `string`), or explicit `type="..."`.
    pub fn parse_typed_attr(raw: &str, explicit_type: Option<&str>) -> (HoneyValue, HoneyType) {
        let trimmed = raw.trim();
        if let Some(tspec) = explicit_type {
            let ty = HoneyType::parse_spec(tspec);
            let val = match &ty {
                HoneyType::Bool => HoneyValue::Bool(trimmed.eq_ignore_ascii_case("true")),
                HoneyType::String => HoneyValue::Text(raw.to_string()),
                t if t.is_numeric() => {
                    let n = parse_numeric_literal(trimmed).unwrap_or(0.0);
                    HoneyValue::Number(n)
                }
                HoneyType::Simd(_) => {
                    let items = trimmed
                        .split(',')
                        .map(|s| HoneyValue::Number(s.trim().parse::<f64>().unwrap_or(0.0)))
                        .collect();
                    HoneyValue::List(items)
                }
                HoneyType::Array => Self::parse_array_attr(raw),
                _ => HoneyValue::Text(raw.to_string()),
            };
            return (val, ty);
        }

        if trimmed.eq_ignore_ascii_case("true") {
            return (HoneyValue::Bool(true), HoneyType::Bool);
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return (HoneyValue::Bool(false), HoneyType::Bool);
        }
        if trimmed.eq_ignore_ascii_case("null") {
            return (HoneyValue::Null, HoneyType::Any);
        }
        // Hex integer literal (e.g. `0x484E`, `0xFF`)
        if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
            if !hex.is_empty() {
                if let Ok(n) = i64::from_str_radix(hex, 16) {
                    return (HoneyValue::Number(n as f64), HoneyType::Int);
                }
            }
        }
        // Strict integer vs float distinction
        if !trimmed.is_empty() {
            if let Ok(i) = trimmed.parse::<i64>() {
                return (HoneyValue::Number(i as f64), HoneyType::Int);
            }
            if trimmed.contains('.') {
                if let Ok(f) = trimmed.parse::<f64>() {
                    return (HoneyValue::Number(f), HoneyType::Float);
                }
            }
        }
        (HoneyValue::Text(raw.to_string()), HoneyType::String)
    }

    /// Parses `<array crew="Veronica, Leon, Bryce" />` into a typed list.
    pub fn parse_array_attr(raw: &str) -> HoneyValue {
        let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']').trim();
        if trimmed.is_empty() {
            return HoneyValue::List(Vec::new());
        }
        let items = trimmed
            .split(',')
            .map(|part| {
                let p = part.trim().trim_matches('"').trim_matches('\'');
                Self::parse_typed_attr(p, None).0
            })
            .collect();
        HoneyValue::List(items)
    }

    pub fn inferred_type(&self) -> HoneyType {
        match self {
            HoneyValue::Null => HoneyType::Any,
            HoneyValue::Bool(_) => HoneyType::Bool,
            HoneyValue::Number(n) => {
                if (n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
                    HoneyType::Int
                } else {
                    HoneyType::Float
                }
            }
            HoneyValue::Unit(_, _) => HoneyType::Float,
            HoneyValue::Text(_) => HoneyType::String,
            HoneyValue::List(_) => HoneyType::Array,
            HoneyValue::Map(_) => HoneyType::Object,
        }
    }

    pub fn as_f64(&self) -> f64 {
        match self {
            HoneyValue::Number(n) => *n,
            HoneyValue::Unit(n, _) => *n,
            HoneyValue::Bool(b) => if *b { 1.0 } else { 0.0 },
            HoneyValue::Text(s) => parse_numeric_literal(s.trim()).unwrap_or(0.0),
            HoneyValue::List(v) => v.len() as f64,
            HoneyValue::Map(m) => m.len() as f64,
            HoneyValue::Null => 0.0,
        }
    }

    pub fn as_i64(&self) -> i64 {
        self.as_f64().trunc() as i64
    }

    /// Converts duration values like `1.5s` or `500ms` into seconds.
    pub fn as_seconds(&self) -> f64 {
        match self {
            HoneyValue::Unit(n, u) => match u.to_ascii_lowercase().as_str() {
                "ms" => *n / 1000.0,
                "m" | "min" => *n * 60.0,
                "h" | "hr" => *n * 3600.0,
                _ => *n, // "s" or default
            },
            HoneyValue::Number(n) => *n,
            HoneyValue::Text(s) => {
                let s = s.trim();
                if let Some(ms) = s.strip_suffix("ms") {
                    ms.trim().parse::<f64>().unwrap_or(0.0) / 1000.0
                } else if let Some(sec) = s.strip_suffix('s') {
                    sec.trim().parse::<f64>().unwrap_or(0.0)
                } else {
                    s.parse::<f64>().unwrap_or(0.0)
                }
            }
            _ => 0.0,
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            HoneyValue::Null => false,
            HoneyValue::Bool(b) => *b,
            HoneyValue::Number(n) | HoneyValue::Unit(n, _) => *n != 0.0,
            HoneyValue::Text(s) => !s.is_empty() && s != "false" && s != "0",
            HoneyValue::List(v) => !v.is_empty(),
            HoneyValue::Map(m) => !m.is_empty(),
        }
    }

    pub fn to_display_string(&self) -> String {
        match self {
            HoneyValue::Null => "null".to_string(),
            HoneyValue::Bool(b) => b.to_string(),
            HoneyValue::Number(n) => format_num(*n),
            HoneyValue::Unit(n, u) => format!("{}{}", format_num(*n), u),
            HoneyValue::Text(s) => s.clone(),
            HoneyValue::List(items) => {
                let inner: Vec<String> = items.iter().map(|i| i.to_display_string()).collect();
                format!("[{}]", inner.join(", "))
            }
            HoneyValue::Map(map) => {
                let inner: Vec<String> = map
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v.to_display_string()))
                    .collect();
                format!("{{ {} }}", inner.join(", "))
            }
        }
    }

    pub fn add(&self, other: &HoneyValue) -> HoneyValue {
        match (self, other) {
            (HoneyValue::Text(a), b) => HoneyValue::Text(format!("{}{}", a, b.to_display_string())),
            (a, HoneyValue::Text(b)) => HoneyValue::Text(format!("{}{}", a.to_display_string(), b)),
            (HoneyValue::Unit(a, ua), HoneyValue::Unit(b, _)) => HoneyValue::Unit(a + b, ua.clone()),
            (HoneyValue::Unit(a, ua), b) => HoneyValue::Unit(a + b.as_f64(), ua.clone()),
            (a, HoneyValue::Unit(b, ub)) => HoneyValue::Unit(a.as_f64() + b, ub.clone()),
            (a, b) => HoneyValue::Number(a.as_f64() + b.as_f64()),
        }
    }

    pub fn sub(&self, other: &HoneyValue) -> HoneyValue {
        match (self, other) {
            (HoneyValue::Unit(a, ua), b) => HoneyValue::Unit(a - b.as_f64(), ua.clone()),
            (a, HoneyValue::Unit(b, ub)) => HoneyValue::Unit(a.as_f64() - b, ub.clone()),
            (a, b) => HoneyValue::Number(a.as_f64() - b.as_f64()),
        }
    }

    pub fn mul(&self, other: &HoneyValue) -> HoneyValue {
        match (self, other) {
            (HoneyValue::Unit(a, ua), b) => HoneyValue::Unit(a * b.as_f64(), ua.clone()),
            (a, HoneyValue::Unit(b, ub)) => HoneyValue::Unit(a.as_f64() * b, ub.clone()),
            (a, b) => HoneyValue::Number(a.as_f64() * b.as_f64()),
        }
    }

    pub fn div(&self, other: &HoneyValue) -> HoneyValue {
        let d = other.as_f64();
        if d.abs() < 1e-12 {
            return HoneyValue::Number(0.0);
        }
        match self {
            HoneyValue::Unit(a, ua) => HoneyValue::Unit(a / d, ua.clone()),
            a => HoneyValue::Number(a.as_f64() / d),
        }
    }

    pub fn div_checked(&self, other: &HoneyValue) -> Result<HoneyValue, String> {
        let d = other.as_f64();
        if d.abs() < 1e-12 {
            return Err("Division by zero".into());
        }
        Ok(match self {
            HoneyValue::Unit(a, ua) => HoneyValue::Unit(a / d, ua.clone()),
            a => HoneyValue::Number(a.as_f64() / d),
        })
    }

    pub fn bit_and(&self, other: &HoneyValue) -> HoneyValue {
        HoneyValue::Number((self.as_i64() & other.as_i64()) as f64)
    }

    pub fn bit_or(&self, other: &HoneyValue) -> HoneyValue {
        HoneyValue::Number((self.as_i64() | other.as_i64()) as f64)
    }

    pub fn bit_xor(&self, other: &HoneyValue) -> HoneyValue {
        HoneyValue::Number((self.as_i64() ^ other.as_i64()) as f64)
    }

    pub fn bit_not(&self) -> HoneyValue {
        HoneyValue::Number((!self.as_i64()) as f64)
    }

    pub fn shl(&self, other: &HoneyValue) -> HoneyValue {
        let shift = (other.as_i64().clamp(0, 63)) as u32;
        HoneyValue::Number((self.as_i64().wrapping_shl(shift)) as f64)
    }

    pub fn shr(&self, other: &HoneyValue) -> HoneyValue {
        let shift = (other.as_i64().clamp(0, 63)) as u32;
        HoneyValue::Number((self.as_i64().wrapping_shr(shift)) as f64)
    }

    pub fn eq_loose(&self, other: &HoneyValue) -> bool {
        match (self, other) {
            (HoneyValue::Number(a), HoneyValue::Number(b))
            | (HoneyValue::Unit(a, _), HoneyValue::Number(b))
            | (HoneyValue::Number(a), HoneyValue::Unit(b, _))
            | (HoneyValue::Unit(a, _), HoneyValue::Unit(b, _)) => (a - b).abs() < 1e-9,
            (HoneyValue::Bool(a), HoneyValue::Bool(b)) => a == b,
            (HoneyValue::Text(a), HoneyValue::Text(b)) => a == b,
            (HoneyValue::Null, HoneyValue::Null) => true,
            (HoneyValue::List(a), HoneyValue::List(b)) => a == b,
            (HoneyValue::Map(a), HoneyValue::Map(b)) => a == b,
            _ => self.to_display_string() == other.to_display_string(),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        match self {
            HoneyValue::Null => serde_json::Value::Null,
            HoneyValue::Bool(b) => serde_json::Value::Bool(*b),
            HoneyValue::Number(n) => serde_json::json!(n),
            HoneyValue::Unit(n, u) => serde_json::Value::String(format!("{}{}", format_num(*n), u)),
            HoneyValue::Text(s) => serde_json::Value::String(s.clone()),
            HoneyValue::List(v) => {
                serde_json::Value::Array(v.iter().map(|x| x.to_json()).collect())
            }
            HoneyValue::Map(m) => {
                let mut obj = serde_json::Map::new();
                for (k, v) in m {
                    obj.insert(k.clone(), v.to_json());
                }
                serde_json::Value::Object(obj)
            }
        }
    }

    pub fn from_json(v: &serde_json::Value) -> HoneyValue {
        match v {
            serde_json::Value::Null => HoneyValue::Null,
            serde_json::Value::Bool(b) => HoneyValue::Bool(*b),
            serde_json::Value::Number(n) => HoneyValue::Number(n.as_f64().unwrap_or(0.0)),
            serde_json::Value::String(s) => HoneyValue::Text(s.clone()),
            serde_json::Value::Array(arr) => {
                HoneyValue::List(arr.iter().map(Self::from_json).collect())
            }
            serde_json::Value::Object(obj) => {
                let mut m = BTreeMap::new();
                for (k, val) in obj {
                    m.insert(k.clone(), Self::from_json(val));
                }
                HoneyValue::Map(m)
            }
        }
    }
}

pub fn parse_numeric_literal(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok().map(|v| v as f64);
    }
    if let Some(bin) = trimmed.strip_prefix("0b").or_else(|| trimmed.strip_prefix("0B")) {
        return i64::from_str_radix(bin, 2).ok().map(|v| v as f64);
    }
    trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub fn format_num(n: f64) -> String {
    if (n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
        format!("{}", n.round() as i64)
    } else {
        let s = format!("{:.4}", n);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl fmt::Display for HoneyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_display_string())
    }
}
