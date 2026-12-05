use std::path::{Component, Path, PathBuf};

/// Execution sandbox policy for `HoneyRuntime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxPolicy {
    /// Strictest sandbox (default for `honey serve`, Web/Email builds, Android IDE preview):
    /// - `<link>` reads only confined inside `base_dir`
    /// - `<file>` write/append/read/exists denied
    /// - `env()` denied
    Sandboxed,
    /// Project-confined mode (default for `honey run` and standalone `--exe`):
    /// - `<link>` and `<file>` I/O allowed strictly inside `base_dir` (no `..`, no absolute escapes, no symlink escapes)
    /// - `env()` denied unless `allow_env == true`
    ProjectConfined { allow_env: bool },
    /// Explicit CLI opt-in (`--allow-fs` / `--allow-env`): unrestricted local host I/O.
    Unrestricted,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        SandboxPolicy::ProjectConfined { allow_env: false }
    }
}

/// Hard safety limits preventing CPU, stack, and memory DoS attacks.
pub const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024; // 4 MB
pub const MAX_PARSE_DEPTH: usize = 128;
pub const MAX_MOUNT_DEPTH: usize = 64;
pub const MAX_INCLUDE_DEPTH: usize = 32;
pub const MAX_CALL_DEPTH: usize = 64;
pub const MAX_SIGNAL_DEPTH: usize = 16;
pub const MAX_DOM_NODES: usize = 10_000;
pub const MAX_LOOP_ITERS: usize = 10_000;
pub const MAX_TIMERS: usize = 256;
pub const MAX_VM_STEPS: usize = 250_000;
pub const MAX_BUNDLE_BYTES: usize = 64 * 1024 * 1024; // 64 MB
pub const MAX_NATIVE_STACK_BYTES: usize = 16 * 1024 * 1024; // 16 MB
pub const MAX_WASM_PAGES: u32 = 256; // 16 MiB

/// Resolves `rel` strictly inside `base_dir`, blocking absolute paths, `..` traversal,
/// NUL bytes, Windows drive/UNC prefixes, and symlink escapes.
pub fn resolve_confined_path(base_dir: &Path, rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err("Empty path is not allowed.".into());
    }
    if trimmed.contains('\0') {
        return Err("NUL byte in path is not allowed.".into());
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains("://")
        || (trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':')
    {
        return Err(format!(
            "Security error: absolute or external path '{}' is blocked outside project root.",
            rel
        ));
    }

    let normalized = trimmed.replace('\\', "/");
    let rel_path = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for comp in rel_path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => clean.push(part),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Security error: path traversal '{}' is not allowed.",
                    rel
                ));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Invalid empty relative path.".into());
    }

    let canon_base = std::fs::canonicalize(base_dir)
        .map_err(|e| format!("Invalid base directory '{}': {}", base_dir.display(), e))?;
    let candidate = canon_base.join(&clean);

    // If the path already exists on disk, canonicalize it directly to catch symlink escapes!
    if candidate.exists() {
        let canon_target = std::fs::canonicalize(&candidate)
            .map_err(|e| format!("Failed to resolve '{}': {}", rel, e))?;
        if !canon_target.starts_with(&canon_base) {
            return Err(format!(
                "Security error: '{}' resolves outside project root.",
                rel
            ));
        }
        return Ok(canon_target);
    }

    // If creating a new file, verify the nearest existing ancestor stays inside `canon_base`.
    let mut ancestor = candidate.parent();
    while let Some(anc) = ancestor {
        if anc.exists() {
            let canon_anc = std::fs::canonicalize(anc)
                .map_err(|e| format!("Failed to resolve parent '{}': {}", anc.display(), e))?;
            if !canon_anc.starts_with(&canon_base) {
                return Err(format!(
                    "Security error: parent of '{}' escapes project root.",
                    rel
                ));
            }
            break;
        }
        ancestor = anc.parent();
    }

    Ok(candidate)
}

/// Validates a `save:` / `load:` slot name so it can never traverse directories.
pub fn validate_slot_name(slot: &str) -> Result<String, String> {
    let trimmed = slot.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Save slot name must be 1..64 characters.".into());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "Security error: invalid save slot '{}' (only letters, digits, '-' and '_' are allowed).",
            slot
        ));
    }
    Ok(trimmed.to_string())
}

/// Returns true only for safe URLs (`http:`, `https:`, `mailto:`, `#`, or relative paths).
/// Blocks `javascript:`, `vbscript:`, `data:`, `blob:`, `file:`, and control-character bypasses.
pub fn is_safe_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    // Strip ASCII whitespace when checking scheme to defeat `java\tscript:` tricks
    let compact: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if compact.starts_with('#') || compact.starts_with('/') || compact.starts_with("./") {
        // Reject protocol-relative `//evil.com`? Wait: `//` is allowed or safer to keep relative `/` only when not `//`
        return !compact.starts_with("//");
    }
    if compact.starts_with("http://")
        || compact.starts_with("https://")
        || compact.starts_with("mailto:")
    {
        return true;
    }
    // Relative path with no scheme colon before the first `/` or `?` or `#`
    let scheme_part = compact.split(&['/', '?', '#'][..]).next().unwrap_or("");
    !scheme_part.contains(':')
}

/// Validates HTML tag and attribute names to prevent markup/attribute breakout.
pub fn is_valid_html_ident(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    bytes[0].is_ascii_alphabetic()
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Returns true for HTML tags that can execute script or hijack document origin.
pub fn is_dangerous_html_tag(tag_lower: &str) -> bool {
    matches!(
        tag_lower,
        "script" | "iframe" | "frame" | "frameset" | "object" | "embed" | "applet" | "base" | "portal"
    )
}

/// Returns true for HTML attributes that can execute JS or override form targets.
pub fn is_dangerous_html_attr(attr_lower: &str) -> bool {
    attr_lower.starts_with("on")
        || matches!(attr_lower, "srcdoc" | "formaction" | "xlink:href" | "xmlns")
}

/// Neutralizes `</` (including `</style>` / `</script>`), `<script`, and `<!--`
/// (case-insensitive) inside `<style>...</style>` blocks while preserving valid CSS
/// such as `@media (width < 600px)`.
pub fn escape_css_for_style_tag(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 2 <= bytes.len() && &bytes[i..i + 2] == b"</" {
            out.push_str("\\3c /");
            i += 2;
        } else if i + 7 <= bytes.len() && bytes[i..i + 7].eq_ignore_ascii_case(b"<script") {
            out.push_str("\\3c script");
            i += 7;
        } else if i + 4 <= bytes.len() && &bytes[i..i + 4] == b"<!--" {
            out.push_str("\\3c !--");
            i += 4;
        } else if let Some(ch) = css[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Safely escapes JSON or JS strings placed inside an inline `<script>` tag
/// so `</script>` and `<!--` can never break out.
pub fn escape_for_script_tag(s: &str) -> String {
    s.replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Validates a C ABI symbol name for `<extern fn="...">`.
pub fn is_valid_c_symbol(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return false;
    }
    (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Sanitizes any HoneyScript identifier into a 100% valid, injection-proof Rust identifier.
pub fn sanitize_rust_ident(s: &str) -> String {
    let clean: String = s
        .trim_start_matches('$')
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() || clean.as_bytes()[0].is_ascii_digit() {
        return format!("h_{}", clean);
    }
    if matches!(
        clean.as_str(),
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    ) {
        format!("h_{}", clean)
    } else {
        clean
    }
}
