use crate::parser::parse_honey_document;
use crate::security::{resolve_confined_path, MAX_BUNDLE_BYTES, MAX_INCLUDE_DEPTH};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// 8-byte trailer magic marking a self-contained HoneyScript standalone executable (`honey build --exe`).
pub const HNY_BUNDLE_MAGIC: &[u8; 8] = b"HNYBIN02";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoneyBundle {
    pub entry_name: String,
    pub entry_src: String,
    pub linked_files: BTreeMap<String, String>,
    pub serve_mode: bool,
    pub default_port: u16,
}

/// Packages a `.hny` app (plus all `<link rel="honey">` and `<link rel="stylesheet">` files)
/// into a **100% zero-dependency standalone executable** (`app.exe`) in milliseconds —
/// ZERO `rustc`, ZERO C++, ZERO LLVM, ZERO Node required on the user's machine!
pub fn package_standalone_exe(
    entry_path: &Path,
    runner_exe: &Path,
    out_exe: &Path,
    force_serve: Option<bool>,
) -> Result<usize, String> {
    let entry_src = fs::read_to_string(entry_path)
        .map_err(|e| format!("Failed to read '{}': {}", entry_path.display(), e))?;
    let entry_name = entry_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("app.hny")
        .to_string();

    let base_dir = entry_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    let mut linked_files = BTreeMap::new();
    let mut visited = BTreeSet::new();
    collect_linked_recursive(&entry_src, &base_dir, &mut linked_files, &mut visited);

    let doc = parse_honey_document(&entry_src).map_err(|e| e.to_string())?;
    let auto_serve = !doc.routes.is_empty()
        || doc.roots.iter().any(|r| {
            r.tag.eq_ignore_ascii_case("server")
                || r.tag.eq_ignore_ascii_case("html")
                || r.tag.eq_ignore_ascii_case("button")
        });
    let serve_mode = force_serve.unwrap_or(auto_serve && !has_main_fn(&doc.roots));

    let bundle = HoneyBundle {
        entry_name,
        entry_src,
        linked_files,
        serve_mode,
        default_port: 8080,
    };

    let payload = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
    let runner_raw = fs::read(runner_exe)
        .map_err(|e| format!("Failed to read runner '{}': {}", runner_exe.display(), e))?;
    let runner_clean = strip_existing_bundle(&runner_raw);

    if let Some(parent) = out_exe.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }

    let mut f = fs::File::create(out_exe)
        .map_err(|e| format!("Failed to create '{}': {}", out_exe.display(), e))?;
    f.write_all(runner_clean).map_err(|e| e.to_string())?;
    f.write_all(&payload).map_err(|e| e.to_string())?;
    f.write_all(&(payload.len() as u64).to_le_bytes())
        .map_err(|e| e.to_string())?;
    f.write_all(HNY_BUNDLE_MAGIC).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(out_exe, fs::Permissions::from_mode(0o755));
    }

    Ok(runner_clean.len() + payload.len() + 16)
}

/// Checks if the running executable contains an embedded HoneyScript bundle (self-executing standalone `.exe`!).
pub fn extract_embedded_bundle(exe_path: &Path) -> Option<HoneyBundle> {
    let bytes = fs::read(exe_path).ok()?;
    if bytes.len() < 16 {
        return None;
    }
    let tail = &bytes[bytes.len() - 8..];
    if tail != HNY_BUNDLE_MAGIC {
        return None;
    }
    let len_bytes: [u8; 8] = bytes[bytes.len() - 16..bytes.len() - 8].try_into().ok()?;
    let payload_len = usize::try_from(u64::from_le_bytes(len_bytes)).ok()?;
    let total_trailer = payload_len.checked_add(16)?;
    if payload_len == 0 || payload_len > MAX_BUNDLE_BYTES || total_trailer > bytes.len() {
        return None;
    }
    let start = bytes.len() - total_trailer;
    let payload = &bytes[start..bytes.len() - 16];
    serde_json::from_slice(payload).ok()
}

/// Materializes an embedded bundle into a clean temporary directory, strictly blocking Zip-Slip path escapes!
pub fn materialize_bundle(bundle: &HoneyBundle) -> Result<(PathBuf, PathBuf), String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("honey_app_{}_{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let entry_file = resolve_confined_path(&dir, &bundle.entry_name)?;
    if let Some(p) = entry_file.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::write(&entry_file, &bundle.entry_src).map_err(|e| e.to_string())?;
    for (rel, content) in &bundle.linked_files {
        let target = resolve_confined_path(&dir, rel)?;
        if let Some(p) = target.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&target, content).map_err(|e| e.to_string())?;
    }
    Ok((dir, entry_file))
}

fn strip_existing_bundle(bytes: &[u8]) -> &[u8] {
    if bytes.len() >= 16 && &bytes[bytes.len() - 8..] == HNY_BUNDLE_MAGIC {
        if let Ok(arr) = bytes[bytes.len() - 16..bytes.len() - 8].try_into() {
            if let Ok(plen) = usize::try_from(u64::from_le_bytes(arr)) {
                if let Some(total) = plen.checked_add(16) {
                    if total <= bytes.len() {
                        return &bytes[..bytes.len() - total];
                    }
                }
            }
        }
    }
    bytes
}

fn collect_linked_recursive(
    src: &str,
    base_dir: &Path,
    out: &mut BTreeMap<String, String>,
    visited: &mut BTreeSet<PathBuf>,
) {
    if visited.len() >= MAX_INCLUDE_DEPTH {
        return;
    }
    let Ok(doc) = parse_honey_document(src) else {
        return;
    };
    for link in &doc.links {
        if !matches!(
            link.rel.as_str(),
            "honey" | "include" | "html+" | "htmp" | "stylesheet"
        ) {
            continue;
        }
        let Ok(path) = resolve_confined_path(base_dir, &link.href) else {
            continue;
        };
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if visited.contains(&canon) {
            continue;
        }
        visited.insert(canon);
        if let Ok(content) = fs::read_to_string(&path) {
            let clean_rel = link.href.trim_start_matches("./").to_string();
            out.insert(clean_rel, content.clone());
            if link.rel != "stylesheet" {
                if let Some(sub_base) = path.parent() {
                    collect_linked_recursive(&content, sub_base, out, visited);
                }
            }
        }
    }
}

fn has_main_fn(nodes: &[crate::ast::HtmlNode]) -> bool {
    for n in nodes {
        let tl = n.tag.to_ascii_lowercase();
        if (tl == "fn" || tl == "function")
            && n.attrs.get("name").map(|s| s == "main").unwrap_or(false)
        {
            return true;
        }
        if has_main_fn(&n.children) {
            return true;
        }
    }
    false
}
