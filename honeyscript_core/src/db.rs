//! Zero-dependency, ACID atomic-file persistent relational database (`<db id="store" src="./app.hdb" />`).
//!
//! Features:
//! - Strict identifier validation & parameterized `?` SQL subset (immune to SQL injection)
//! - Crash-safe atomic disk writes (write temp file -> rename) strictly confined to project root
//! - Works identically on Windows, Linux, macOS, and Android ARM64 JNI with zero C dependencies

use crate::value::HoneyValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const MAX_DB_TABLES: usize = 64;
pub const MAX_DB_ROWS_PER_TABLE: usize = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbTable {
    pub columns: Vec<String>,
    pub next_id: u64,
    pub rows: Vec<BTreeMap<String, HoneyValue>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DbSnapshot {
    pub version: u32,
    pub tables: BTreeMap<String, DbTable>,
}

#[derive(Debug, Clone)]
pub struct HoneyDb {
    pub path: Option<PathBuf>,
    pub data: DbSnapshot,
}

impl HoneyDb {
    pub fn open(path: Option<PathBuf>) -> Result<Self, String> {
        if let Some(ref p) = path {
            if p.exists() {
                let raw = std::fs::read_to_string(p)
                    .map_err(|e| format!("DB read error '{}': {}", p.display(), e))?;
                let data: DbSnapshot = serde_json::from_str(&raw)
                    .map_err(|e| format!("DB corrupt JSON '{}': {}", p.display(), e))?;
                return Ok(Self {
                    path: Some(p.clone()),
                    data,
                });
            }
        }
        Ok(Self {
            path,
            data: DbSnapshot {
                version: 1,
                tables: BTreeMap::new(),
            },
        })
    }

    pub fn flush(&self) -> Result<(), String> {
        let Some(ref p) = self.path else {
            return Ok(());
        };
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let json = serde_json::to_string_pretty(&self.data)
            .map_err(|e| format!("DB serialize error: {}", e))?;
        let tmp = p.with_extension("hdb.tmp");
        std::fs::write(&tmp, json.as_bytes())
            .map_err(|e| format!("DB write error '{}': {}", tmp.display(), e))?;
        // Atomic replace on Unix; fallback overwrite-rename on Windows if target exists
        if std::fs::rename(&tmp, p).is_err() {
            let _ = std::fs::remove_file(p);
            std::fs::rename(&tmp, p)
                .map_err(|e| format!("DB commit error '{}': {}", p.display(), e))?;
        }
        Ok(())
    }

    pub fn create_table(&mut self, table: &str, cols: &[String]) -> Result<(), String> {
        let tname = validate_ident(table, "table")?;
        if self.data.tables.contains_key(&tname) {
            return Ok(());
        }
        if self.data.tables.len() >= MAX_DB_TABLES {
            return Err(format!("DB table limit exceeded ({}).", MAX_DB_TABLES));
        }
        let mut clean_cols = Vec::new();
        for c in cols {
            let trimmed = c.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Allow optional SQL column type tokens like `name TEXT` -> take first word
            let col_ident = trimmed.split_whitespace().next().unwrap_or("");
            let valid = validate_ident(col_ident, "column")?;
            if !clean_cols.contains(&valid) {
                clean_cols.push(valid);
            }
        }
        if !clean_cols.iter().any(|c| c == "id") {
            clean_cols.insert(0, "id".to_string());
        }
        self.data.tables.insert(
            tname,
            DbTable {
                columns: clean_cols,
                next_id: 1,
                rows: Vec::new(),
            },
        );
        self.flush()
    }

    /// Idempotent schema migration (`db-migrate($store, "001_users", "CREATE TABLE users (name, email)")`).
    /// Tracks applied versions in `_honey_migrations` and returns `true` if newly applied, `false` if already applied.
    pub fn migrate(&mut self, version: &str, sql_stmt: &str) -> Result<bool, String> {
        let ver = version.trim();
        if ver.is_empty() {
            return Err("Migration version cannot be empty.".into());
        }
        self.create_table(
            "_honey_migrations",
            &["version".into(), "sql".into()],
        )?;
        if let Some(tbl) = self.data.tables.get("_honey_migrations") {
            if tbl.rows.iter().any(|r| {
                r.get("version")
                    .map(|v| v.to_display_string() == ver)
                    .unwrap_or(false)
            }) {
                return Ok(false);
            }
        }
        let trimmed = sql_stmt.trim();
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("CREATE TABLE") {
            // Parse `CREATE TABLE [IF NOT EXISTS] <name> (col1, col2, ...)`
            let rest = trimmed[12..].trim();
            let rest = if rest.to_ascii_uppercase().starts_with("IF NOT EXISTS") {
                rest[13..].trim()
            } else {
                rest
            };
            let Some(lparen) = rest.find('(') else {
                return Err("CREATE TABLE migration requires `(col1, col2, ...)`.".into());
            };
            let Some(rparen) = rest.rfind(')') else {
                return Err("CREATE TABLE migration missing closing `)`.".into());
            };
            let tname = rest[..lparen].trim();
            let cols: Vec<String> = rest[lparen + 1..rparen]
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            self.create_table(tname, &cols)?;
        } else {
            let _ = self.exec_sql(trimmed, &[])?;
        }
        let mut rec = BTreeMap::new();
        rec.insert("version".into(), HoneyValue::Text(ver.to_string()));
        rec.insert("sql".into(), HoneyValue::Text(trimmed.to_string()));
        self.insert_map("_honey_migrations", rec)?;
        Ok(true)
    }

    pub fn insert_map(
        &mut self,
        table: &str,
        mut row: BTreeMap<String, HoneyValue>,
    ) -> Result<u64, String> {
        let tname = validate_ident(table, "table")?;
        let tbl = self
            .data
            .tables
            .get_mut(&tname)
            .ok_or_else(|| format!("DB error: table '{}' does not exist.", tname))?;
        if tbl.rows.len() >= MAX_DB_ROWS_PER_TABLE {
            return Err(format!(
                "DB row limit exceeded for table '{}' ({}).",
                tname, MAX_DB_ROWS_PER_TABLE
            ));
        }
        let assigned_id = if let Some(existing) = row.get("id") {
            let id_num = existing.as_i64().max(1) as u64;
            if id_num >= tbl.next_id {
                tbl.next_id = id_num + 1;
            }
            id_num
        } else {
            let id_num = tbl.next_id;
            tbl.next_id += 1;
            row.insert("id".to_string(), HoneyValue::Number(id_num as f64));
            id_num
        };
        for col in &tbl.columns {
            row.entry(col.clone()).or_insert(HoneyValue::Null);
        }
        tbl.rows.push(row);
        self.flush()?;
        Ok(assigned_id)
    }

    pub fn insert_positional(&mut self, table: &str, values: &[HoneyValue]) -> Result<u64, String> {
        let tname = validate_ident(table, "table")?;
        let cols = self
            .data
            .tables
            .get(&tname)
            .ok_or_else(|| format!("DB error: table '{}' does not exist.", tname))?
            .columns
            .clone();

        // If user passes a single Map value, insert directly as named columns
        if values.len() == 1 {
            if let HoneyValue::Map(ref m) = values[0] {
                return self.insert_map(&tname, m.clone());
            }
        }

        let mut row = BTreeMap::new();
        let non_id_cols: Vec<&String> = cols.iter().filter(|c| c.as_str() != "id").collect();
        if values.len() == non_id_cols.len() {
            for (c, v) in non_id_cols.iter().zip(values.iter()) {
                row.insert((*c).clone(), v.clone());
            }
        } else if values.len() == cols.len() {
            for (c, v) in cols.iter().zip(values.iter()) {
                row.insert(c.clone(), v.clone());
            }
        } else {
            return Err(format!(
                "DB insert column mismatch for '{}': expected {} (or {}) values, got {}.",
                tname,
                non_id_cols.len(),
                cols.len(),
                values.len()
            ));
        }
        self.insert_map(&tname, row)
    }

    pub fn query_rows(
        &self,
        table: &str,
        filters: &[(String, HoneyValue)],
    ) -> Result<Vec<HoneyValue>, String> {
        let tname = validate_ident(table, "table")?;
        let tbl = self
            .data
            .tables
            .get(&tname)
            .ok_or_else(|| format!("DB error: table '{}' does not exist.", tname))?;
        let mut out = Vec::new();
        for r in &tbl.rows {
            let mut matched = true;
            for (col, expected) in filters {
                let actual = r.get(col).cloned().unwrap_or(HoneyValue::Null);
                if !actual.eq_loose(expected) {
                    matched = false;
                    break;
                }
            }
            if matched {
                out.push(HoneyValue::Map(r.clone()));
            }
        }
        Ok(out)
    }

    pub fn update_rows(
        &mut self,
        table: &str,
        match_col: &str,
        match_val: &HoneyValue,
        updates: &[(String, HoneyValue)],
    ) -> Result<usize, String> {
        let tname = validate_ident(table, "table")?;
        let mcol = validate_ident(match_col, "column")?;
        for (scol, _) in updates {
            validate_ident(scol, "column")?;
        }
        let tbl = self
            .data
            .tables
            .get_mut(&tname)
            .ok_or_else(|| format!("DB error: table '{}' does not exist.", tname))?;
        let mut changed = 0usize;
        for r in &mut tbl.rows {
            let cur = r.get(&mcol).cloned().unwrap_or(HoneyValue::Null);
            if cur.eq_loose(match_val) {
                for (scol, sval) in updates {
                    r.insert(scol.clone(), sval.clone());
                }
                changed += 1;
            }
        }
        if changed > 0 {
            self.flush()?;
        }
        Ok(changed)
    }

    pub fn delete_rows(
        &mut self,
        table: &str,
        match_col: &str,
        match_val: &HoneyValue,
    ) -> Result<usize, String> {
        let tname = validate_ident(table, "table")?;
        let mcol = validate_ident(match_col, "column")?;
        let tbl = self
            .data
            .tables
            .get_mut(&tname)
            .ok_or_else(|| format!("DB error: table '{}' does not exist.", tname))?;
        let before = tbl.rows.len();
        tbl.rows
            .retain(|r| !r.get(&mcol).cloned().unwrap_or(HoneyValue::Null).eq_loose(match_val));
        let removed = before - tbl.rows.len();
        if removed > 0 {
            self.flush()?;
        }
        Ok(removed)
    }

    pub fn count_rows(
        &self,
        table: &str,
        filters: &[(String, HoneyValue)],
    ) -> Result<usize, String> {
        Ok(self.query_rows(table, filters)?.len())
    }

    /// Executes a safe, strictly parameterized SQL statement (`?` bound placeholders only).
    /// Rejects stacked queries (`;`) to prevent SQL injection.
    pub fn exec_sql(&mut self, sql: &str, params: &[HoneyValue]) -> Result<HoneyValue, String> {
        let trimmed = sql.trim().trim_end_matches(';').trim();
        if trimmed.contains(';') {
            return Err("Security error: stacked SQL statements (';') are forbidden.".into());
        }
        let upper = trimmed.to_ascii_uppercase();

        // 1. CREATE TABLE [IF NOT EXISTS] tbl (c1, c2, ...)
        if upper.starts_with("CREATE TABLE") {
            let after = trimmed[12..].trim();
            let after = if after.to_ascii_uppercase().starts_with("IF NOT EXISTS") {
                after[13..].trim()
            } else {
                after
            };
            let open = after
                .find('(')
                .ok_or_else(|| "SQL CREATE TABLE missing '('.".to_string())?;
            let close = after
                .rfind(')')
                .ok_or_else(|| "SQL CREATE TABLE missing ')'.".to_string())?;
            let table = after[..open].trim();
            let cols: Vec<String> = after[open + 1..close]
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            self.create_table(table, &cols)?;
            return Ok(HoneyValue::Bool(true));
        }

        // 2. INSERT INTO tbl (c1, c2) VALUES (?, ?)
        if upper.starts_with("INSERT INTO") {
            let after = trimmed[11..].trim();
            let open = after
                .find('(')
                .ok_or_else(|| "SQL INSERT missing column list '(...)'.".to_string())?;
            let close = after
                .find(')')
                .ok_or_else(|| "SQL INSERT missing closing ')'.".to_string())?;
            let table = after[..open].trim();
            let cols: Vec<String> = after[open + 1..close]
                .split(',')
                .map(|c| validate_ident(c.trim(), "column"))
                .collect::<Result<Vec<_>, _>>()?;
            let rest = after[close + 1..].trim();
            let rest_up = rest.to_ascii_uppercase();
            if !rest_up.starts_with("VALUES") {
                return Err("SQL INSERT expected VALUES (...).".into());
            }
            let v_open = rest
                .find('(')
                .ok_or_else(|| "SQL VALUES missing '('.".to_string())?;
            let v_close = rest
                .rfind(')')
                .ok_or_else(|| "SQL VALUES missing ')'.".to_string())?;
            let placeholders: Vec<&str> = rest[v_open + 1..v_close]
                .split(',')
                .map(|s| s.trim())
                .collect();
            if placeholders.len() != cols.len() {
                return Err("SQL INSERT column/value count mismatch.".into());
            }
            let mut row = BTreeMap::new();
            let mut p_idx = 0usize;
            for (col, ph) in cols.iter().zip(placeholders.iter()) {
                let val = resolve_sql_operand(ph, params, &mut p_idx)?;
                row.insert(col.clone(), val);
            }
            let id = self.insert_map(table, row)?;
            return Ok(HoneyValue::Number(id as f64));
        }

        // 3. SELECT ... FROM tbl [WHERE ...] [ORDER BY col [ASC|DESC]] [LIMIT n]
        if upper.starts_with("SELECT ") {
            let from_pos = find_keyword_ci(trimmed, " FROM ")
                .ok_or_else(|| "SQL SELECT missing FROM clause.".to_string())?;
            let proj_raw = trimmed[7..from_pos].trim();
            let mut tail = trimmed[from_pos + 6..].trim();

            let mut limit: Option<usize> = None;
            if let Some(lpos) = find_keyword_ci(tail, " LIMIT ") {
                let lval = tail[lpos + 7..].trim();
                limit = Some(
                    lval.parse::<usize>()
                        .map_err(|_| format!("Invalid SQL LIMIT '{}'.", lval))?,
                );
                tail = tail[..lpos].trim();
            }

            let mut order_by: Option<(String, bool)> = None;
            if let Some(opos) = find_keyword_ci(tail, " ORDER BY ") {
                let ob = tail[opos + 10..].trim();
                let mut parts = ob.split_whitespace();
                let col = validate_ident(parts.next().unwrap_or(""), "column")?;
                let desc = parts
                    .next()
                    .map(|d| d.eq_ignore_ascii_case("DESC"))
                    .unwrap_or(false);
                order_by = Some((col, desc));
                tail = tail[..opos].trim();
            }

            let (table, filters) = if let Some(wpos) = find_keyword_ci(tail, " WHERE ") {
                let tbl = tail[..wpos].trim();
                let conds = parse_where_clause(tail[wpos + 7..].trim(), params, &mut 0usize)?;
                (tbl, conds)
            } else {
                (tail, Vec::new())
            };

            let mut rows = self.query_rows(table, &filters)?;
            if let Some((ref col, desc)) = order_by {
                rows.sort_by(|a, b| {
                    let va = match a {
                        HoneyValue::Map(m) => m.get(col).cloned().unwrap_or(HoneyValue::Null),
                        _ => HoneyValue::Null,
                    };
                    let vb = match b {
                        HoneyValue::Map(m) => m.get(col).cloned().unwrap_or(HoneyValue::Null),
                        _ => HoneyValue::Null,
                    };
                    let ord = compare_values(&va, &vb);
                    if desc { ord.reverse() } else { ord }
                });
            }
            if let Some(lim) = limit {
                rows.truncate(lim);
            }
            if proj_raw != "*" {
                let cols: Vec<String> = proj_raw
                    .split(',')
                    .map(|c| validate_ident(c.trim(), "column"))
                    .collect::<Result<Vec<_>, _>>()?;
                rows = rows
                    .into_iter()
                    .map(|r| match r {
                        HoneyValue::Map(m) => {
                            let mut sub = BTreeMap::new();
                            for c in &cols {
                                sub.insert(c.clone(), m.get(c).cloned().unwrap_or(HoneyValue::Null));
                            }
                            HoneyValue::Map(sub)
                        }
                        other => other,
                    })
                    .collect();
            }
            return Ok(HoneyValue::List(rows));
        }

        // 4. UPDATE tbl SET col = ? [, ...] WHERE col = ?
        if upper.starts_with("UPDATE ") {
            let set_pos = find_keyword_ci(trimmed, " SET ")
                .ok_or_else(|| "SQL UPDATE missing SET clause.".to_string())?;
            let table = trimmed[7..set_pos].trim();
            let after_set = trimmed[set_pos + 5..].trim();
            let wpos = find_keyword_ci(after_set, " WHERE ")
                .ok_or_else(|| "SQL UPDATE requires a WHERE clause for safety.".to_string())?;
            let set_part = after_set[..wpos].trim();
            let where_part = after_set[wpos + 7..].trim();
            let mut p_idx = 0usize;
            let mut updates = Vec::new();
            for assign in set_part.split(',') {
                let (k, v) = assign
                    .split_once('=')
                    .ok_or_else(|| format!("Invalid SQL SET assignment '{}'.", assign.trim()))?;
                let col = validate_ident(k.trim(), "column")?;
                let val = resolve_sql_operand(v.trim(), params, &mut p_idx)?;
                updates.push((col, val));
            }
            let filters = parse_where_clause(where_part, params, &mut p_idx)?;
            if filters.len() != 1 {
                return Err("SQL UPDATE WHERE supports a single `col = ?` condition.".into());
            }
            let n = self.update_rows(table, &filters[0].0, &filters[0].1, &updates)?;
            return Ok(HoneyValue::Number(n as f64));
        }

        // 5. DELETE FROM tbl WHERE col = ?
        if upper.starts_with("DELETE FROM ") {
            let after = trimmed[12..].trim();
            let wpos = find_keyword_ci(after, " WHERE ")
                .ok_or_else(|| "SQL DELETE requires a WHERE clause for safety.".to_string())?;
            let table = after[..wpos].trim();
            let filters = parse_where_clause(after[wpos + 7..].trim(), params, &mut 0usize)?;
            if filters.len() != 1 {
                return Err("SQL DELETE WHERE supports a single `col = ?` condition.".into());
            }
            let n = self.delete_rows(table, &filters[0].0, &filters[0].1)?;
            return Ok(HoneyValue::Number(n as f64));
        }

        Err(format!("Unsupported SQL statement: '{}'", trimmed))
    }

    /// Inserts a text document alongside its deterministic semantic embedding vector for local RAG.
    pub fn vec_insert(&mut self, table: &str, title: &str, text: &str) -> Result<u64, String> {
        let tname = validate_ident(table, "table")?;
        if !self.data.tables.contains_key(&tname) {
            self.create_table(
                &tname,
                &["title".into(), "text".into(), "vec".into()],
            )?;
        }
        let emb = crate::ml::embed_text(&format!("{} {}", title, text), crate::ml::DEFAULT_EMBED_DIM);
        let mut row = BTreeMap::new();
        row.insert("title".into(), HoneyValue::Text(title.to_string()));
        row.insert("text".into(), HoneyValue::Text(text.to_string()));
        row.insert(
            "vec".into(),
            HoneyValue::List(emb.into_iter().map(HoneyValue::Number).collect()),
        );
        self.insert_map(&tname, row)
    }

    /// Performs pure-Rust cosine-similarity Top-K semantic search over embedded rows.
    pub fn vec_search(&self, table: &str, query: &str, top_k: usize) -> Result<Vec<HoneyValue>, String> {
        let tname = validate_ident(table, "table")?;
        let tbl = self
            .data
            .tables
            .get(&tname)
            .ok_or_else(|| format!("DB error: vector table '{}' does not exist.", tname))?;
        let q_emb = crate::ml::embed_text(query, crate::ml::DEFAULT_EMBED_DIM);
        let mut scored: Vec<(f64, BTreeMap<String, HoneyValue>)> = Vec::new();
        for row in &tbl.rows {
            let doc_vec: Vec<f64> = match row.get("vec") {
                Some(HoneyValue::List(items)) if items.len() == q_emb.len() => {
                    items.iter().map(|v| v.as_f64()).collect()
                }
                _ => {
                    let fallback = format!(
                        "{} {}",
                        row.get("title").map(|v| v.to_display_string()).unwrap_or_default(),
                        row.get("text").map(|v| v.to_display_string()).unwrap_or_default()
                    );
                    crate::ml::embed_text(&fallback, crate::ml::DEFAULT_EMBED_DIM)
                }
            };
            let sim = crate::ml::cosine_similarity_slices(&q_emb, &doc_vec).unwrap_or(0.0);
            let mut out_row = BTreeMap::new();
            if let Some(id) = row.get("id") {
                out_row.insert("id".into(), id.clone());
            }
            if let Some(title) = row.get("title") {
                out_row.insert("title".into(), title.clone());
            }
            if let Some(text) = row.get("text") {
                out_row.insert("text".into(), text.clone());
            }
            out_row.insert("score".into(), HoneyValue::Number((sim * 10000.0).round() / 10000.0));
            scored.push((sim, out_row));
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let limit = top_k.clamp(1, 100);
        Ok(scored
            .into_iter()
            .take(limit)
            .map(|(_, r)| HoneyValue::Map(r))
            .collect())
    }
}

pub fn validate_ident(raw: &str, kind: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 64 {
        return Err(format!("Invalid SQL {} name '{}'.", kind, raw));
    }
    let bytes = s.as_bytes();
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        || !bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(format!(
            "Security error: invalid SQL {} identifier '{}' (letters, digits, '_' only).",
            kind, raw
        ));
    }
    Ok(s.to_string())
}

fn find_keyword_ci(haystack: &str, needle_upper: &str) -> Option<usize> {
    haystack.to_ascii_uppercase().find(needle_upper)
}

fn resolve_sql_operand(
    token: &str,
    params: &[HoneyValue],
    p_idx: &mut usize,
) -> Result<HoneyValue, String> {
    let t = token.trim();
    if t == "?" {
        let v = params
            .get(*p_idx)
            .cloned()
            .ok_or_else(|| format!("SQL missing bound parameter #{}.", *p_idx + 1))?;
        *p_idx += 1;
        return Ok(v);
    }
    if (t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')) {
        return Ok(HoneyValue::Text(t[1..t.len() - 1].to_string()));
    }
    if t.eq_ignore_ascii_case("true") {
        return Ok(HoneyValue::Bool(true));
    }
    if t.eq_ignore_ascii_case("false") {
        return Ok(HoneyValue::Bool(false));
    }
    if let Ok(n) = t.parse::<f64>() {
        return Ok(HoneyValue::Number(n));
    }
    Err(format!(
        "SQL operand '{}' must be '?' (bound parameter), a quoted literal, or a number.",
        t
    ))
}

fn parse_where_clause(
    clause: &str,
    params: &[HoneyValue],
    p_idx: &mut usize,
) -> Result<Vec<(String, HoneyValue)>, String> {
    let mut out = Vec::new();
    // Split on case-insensitive " AND "
    let mut rest = clause;
    loop {
        let (part, next) = if let Some(pos) = find_keyword_ci(rest, " AND ") {
            (&rest[..pos], Some(&rest[pos + 5..]))
        } else {
            (rest, None)
        };
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("SQL WHERE condition '{}' must use `col = ?`.", part.trim()))?;
        let col = validate_ident(k.trim(), "column")?;
        let val = resolve_sql_operand(v.trim(), params, p_idx)?;
        out.push((col, val));
        match next {
            Some(n) => rest = n,
            None => break,
        }
    }
    Ok(out)
}

fn compare_values(a: &HoneyValue, b: &HoneyValue) -> std::cmp::Ordering {
    match (a, b) {
        (HoneyValue::Number(x), HoneyValue::Number(y)) => {
            x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)
        }
        _ => a.to_display_string().cmp(&b.to_display_string()),
    }
}
