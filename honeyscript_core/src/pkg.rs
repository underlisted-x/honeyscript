//! HoneyScript Package Manager (`honey.toml` + `honey.lock` SHA-256 SRI Pinning) (`v2.5.0`).
//!
//! Supports `honey init`, `honey add <name> <url-or-path>`, and `honey install` (verifying every
//! locked package against its SHA-256 Subresource Integrity digest before use).

use crate::crypto::{sha256_sri, verify_integrity};
use crate::stdlib::http_request_native;
use crate::value::HoneyValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPackage {
    pub name: String,
    pub source: String,
    pub integrity: String,
    pub local_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HoneyLockfile {
    pub lockfile_version: u32,
    pub packages: BTreeMap<String, LockedPackage>,
}

fn sanitize_pkg_name(name: &str) -> Result<String, String> {
    let clean = name.trim().to_ascii_lowercase();
    if clean.is_empty()
        || clean.len() > 64
        || !clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!(
            "Invalid package name '{}'. Use 1–64 alphanumeric, '-', or '_' characters.",
            name
        ));
    }
    Ok(clean)
}

/// `honey init [name]` — creates `honey.toml`, `honey.lock`, and starter `src/app.hny`.
pub fn pkg_init(dir: &Path, project_name: &str) -> Result<String, String> {
    let name = sanitize_pkg_name(project_name)?;
    std::fs::create_dir_all(dir.join("src"))
        .map_err(|e| format!("Failed to create src/: {}", e))?;

    let toml_path = dir.join("honey.toml");
    if !toml_path.exists() {
        let toml = format!(
            "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nengine = \"2.5.0\"\nentry = \"src/app.hny\"\n\n[dependencies]\n",
            name
        );
        std::fs::write(&toml_path, toml)
            .map_err(|e| format!("Failed to write honey.toml: {}", e))?;
    }

    let lock_path = dir.join("honey.lock");
    if !lock_path.exists() {
        let lock = HoneyLockfile {
            lockfile_version: 1,
            packages: BTreeMap::new(),
        };
        let json = serde_json::to_string_pretty(&lock).unwrap_or_default();
        std::fs::write(&lock_path, json)
            .map_err(|e| format!("Failed to write honey.lock: {}", e))?;
    }

    let app_path = dir.join("src").join("app.hny");
    if !app_path.exists() {
        let starter = format!(
            "<!DOCTYPE honey>\n<var app=\"{}\" version=\"0.1.0\" />\n<fn name=\"main\">\n  print: concat($app, \" v\", $version, \" ready!\");\n</fn>\n",
            name
        );
        std::fs::write(&app_path, starter)
            .map_err(|e| format!("Failed to write src/app.hny: {}", e))?;
    }

    Ok(format!(
        "Initialized HoneyScript project '{}' at {} (honey.toml, honey.lock, src/app.hny).",
        name,
        dir.display()
    ))
}

fn fetch_package_bytes(source: &str, base_dir: &Path) -> Result<Vec<u8>, String> {
    if source.starts_with("http://") || source.starts_with("https://") {
        let resp = http_request_native("GET", source, &BTreeMap::new(), "")?;
        if let HoneyValue::Map(m) = resp {
            let status = m.get("status").map(|v| v.as_f64() as u16).unwrap_or(0);
            if !(200..300).contains(&status) {
                return Err(format!("HTTP {} while downloading '{}'", status, source));
            }
            let body = m.get("body").map(|v| v.to_display_string()).unwrap_or_default();
            return Ok(body.into_bytes());
        }
        Err(format!("Unexpected HTTP response for '{}'", source))
    } else {
        let p = PathBuf::from(source);
        let full = if p.is_absolute() { p } else { base_dir.join(p) };
        std::fs::read(&full)
            .map_err(|e| format!("Failed to read local package '{}': {}", full.display(), e))
    }
}

/// `honey add <name> <url-or-path>` — downloads/copies package, computes SHA-256 SRI,
/// writes `.honey_modules/<name>.hny`, updates `honey.toml` + `honey.lock`.
pub fn pkg_add(dir: &Path, pkg_name: &str, source: &str) -> Result<LockedPackage, String> {
    let name = sanitize_pkg_name(pkg_name)?;
    let bytes = fetch_package_bytes(source, dir)?;
    if bytes.is_empty() {
        return Err(format!("Package '{}' from '{}' is empty.", name, source));
    }
    let integrity = sha256_sri(&bytes);

    let mod_dir = dir.join(".honey_modules");
    std::fs::create_dir_all(&mod_dir)
        .map_err(|e| format!("Failed to create .honey_modules/: {}", e))?;
    let rel_file = format!(".honey_modules/{}.hny", name);
    std::fs::write(dir.join(&rel_file), &bytes)
        .map_err(|e| format!("Failed to write {}: {}", rel_file, e))?;

    // Update honey.lock
    let lock_path = dir.join("honey.lock");
    let mut lock: HoneyLockfile = if lock_path.exists() {
        let raw = std::fs::read_to_string(&lock_path).unwrap_or_default();
        serde_json::from_str(&raw).unwrap_or(HoneyLockfile {
            lockfile_version: 1,
            packages: BTreeMap::new(),
        })
    } else {
        HoneyLockfile {
            lockfile_version: 1,
            packages: BTreeMap::new(),
        }
    };
    let entry = LockedPackage {
        name: name.clone(),
        source: source.to_string(),
        integrity: integrity.clone(),
        local_file: rel_file.clone(),
    };
    lock.packages.insert(name.clone(), entry.clone());
    let lock_json = serde_json::to_string_pretty(&lock)
        .map_err(|e| format!("Failed to serialize honey.lock: {}", e))?;
    std::fs::write(&lock_path, lock_json)
        .map_err(|e| format!("Failed to write honey.lock: {}", e))?;

    // Append/update dependency line in honey.toml
    let toml_path = dir.join("honey.toml");
    let mut toml = if toml_path.exists() {
        std::fs::read_to_string(&toml_path).unwrap_or_default()
    } else {
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\n".to_string()
    };
    if !toml.contains("[dependencies]") {
        toml.push_str("\n[dependencies]\n");
    }
    let dep_line = format!(
        "{} = {{ source = \"{}\", integrity = \"{}\" }}",
        name,
        source.replace('\\', "/"),
        integrity
    );
    let prefix = format!("{} =", name);
    let mut replaced = false;
    let mut lines: Vec<String> = toml
        .lines()
        .map(|l| {
            if l.trim_start().starts_with(&prefix) {
                replaced = true;
                dep_line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !replaced {
        lines.push(dep_line);
    }
    std::fs::write(&toml_path, lines.join("\n") + "\n")
        .map_err(|e| format!("Failed to update honey.toml: {}", e))?;

    Ok(entry)
}

/// `honey install` — verifies every locked package in `honey.lock` against its SHA-256 SRI digest
/// (fetching missing local files from their source and rejecting any tampered bytes).
pub fn pkg_install(dir: &Path) -> Result<usize, String> {
    let lock_path = dir.join("honey.lock");
    if !lock_path.exists() {
        return Err(format!("No honey.lock found in {}. Run `honey init` first.", dir.display()));
    }
    let raw = std::fs::read_to_string(&lock_path)
        .map_err(|e| format!("Failed to read honey.lock: {}", e))?;
    let lock: HoneyLockfile = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid honey.lock JSON: {}", e))?;

    let mut verified = 0usize;
    for (name, pkg) in &lock.packages {
        let target = dir.join(&pkg.local_file);
        let bytes = if target.exists() {
            std::fs::read(&target)
                .map_err(|e| format!("Failed to read '{}': {}", target.display(), e))?
        } else {
            let fetched = fetch_package_bytes(&pkg.source, dir)?;
            if let Some(p) = target.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            std::fs::write(&target, &fetched)
                .map_err(|e| format!("Failed to write '{}': {}", target.display(), e))?;
            fetched
        };
        verify_integrity(&bytes, &pkg.integrity)
            .map_err(|e| format!("Package '{}' integrity check failed: {}", name, e))?;
        verified += 1;
    }
    Ok(verified)
}
