use crate::codegen_web::{
    compile_to_zero_js_web_html, extract_document_css, extract_user_script_tags,
    render_zero_js_runtime_html,
};
use crate::parser::parse_honey_document;
use crate::realtime::{
    format_sse_event, parse_multipart_form_data, ws_encode_frame, ws_handshake_response,
    ws_read_frame, ws_send_text, WsFrame,
};
use crate::security::{resolve_confined_path, SandboxPolicy};
use crate::value::HoneyValue;
use crate::vm::HoneyRuntime;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const ZERO_JS_SECURITY_HEADERS: &str = "Content-Security-Policy: default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n";
const DEV_WATCH_SECURITY_HEADERS: &str = "Content-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'self' 'unsafe-inline'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n";
const ALLOW_JS_SECURITY_HEADERS: &str = "Content-Security-Policy: default-src 'self' https:; script-src 'self' 'unsafe-inline' https:; style-src 'self' 'unsafe-inline' https:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n";

/// Zero-JavaScript, Zero-Dependency Live HTTP Server (`honey serve app.hny [--port 8080]`).
pub fn serve_honey_app(entry_path: &Path, port: u16) -> Result<(), String> {
    serve_honey_app_with_options(entry_path, port, false, false)
}

/// Live HTTP Server with optional `--watch` hot-reload across entry + all `<link>` files.
/// Production mode (`watch = false`) strictly enforces `Content-Security-Policy: script-src 'none'`.
pub fn serve_honey_app_with_watch(entry_path: &Path, port: u16, watch: bool) -> Result<(), String> {
    serve_honey_app_with_options(entry_path, port, watch, false)
}

/// Live HTTP Server with optional `--watch` and opt-in `--allow-js` (preserves user `<script>` tags).
pub fn serve_honey_app_with_options(
    entry_path: &Path,
    port: u16,
    watch: bool,
    allow_js: bool,
) -> Result<(), String> {
    let base_dir = entry_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    let (mut rt, mut entry_css, mut entry_scripts) = load_server_runtime(entry_path, &base_dir)?;
    let mut watched_mtimes = snapshot_mtimes(entry_path, &rt.watched_files);
    let mut reload_version: u64 = 1;

    let addr = format!("127.0.0.1:{}", port);
    let listener =
        TcpListener::bind(&addr).map_err(|e| format!("Failed to bind {}: {}", addr, e))?;

    println!(
        "HoneyScript (HTML+ v2.5) Live Server running at http://{}",
        addr
    );
    if allow_js {
        println!("Mode: Opt-in --allow-js active (user <script> tags preserved · Sandboxed)");
    } else if watch {
        println!(
            "Mode: Dev Watch Hot-Reload active ({} watched file(s)) · Sandboxed",
            watched_mtimes.len()
        );
    } else {
        println!("Mode: 100% Native Rust DOM (0 bytes JS · CSP script-src 'none' · Sandboxed)");
    }
    if !rt.routes.is_empty() {
        println!("Registered routes:");
        for r in &rt.routes {
            println!(
                "  {} -> {}",
                r.path,
                r.href
                    .as_deref()
                    .or(r.id.as_deref())
                    .unwrap_or("(inline)")
            );
        }
    }

    for stream in listener.incoming().flatten() {
        if watch && has_watched_change(&watched_mtimes) {
            match load_server_runtime(entry_path, &base_dir) {
                Ok((new_rt, new_css, new_scripts)) => {
                    rt = new_rt;
                    entry_css = new_css;
                    entry_scripts = new_scripts;
                    watched_mtimes = snapshot_mtimes(entry_path, &rt.watched_files);
                    reload_version += 1;
                    println!(
                        "[watch] Reloaded {} (v{}, {} file(s) watched)",
                        entry_path.display(),
                        reload_version,
                        watched_mtimes.len()
                    );
                }
                Err(e) => {
                    watched_mtimes = snapshot_mtimes(entry_path, &rt.watched_files);
                    eprintln!("[watch] Reload skipped due to error: {}", e);
                }
            }
        }

        let mut s = stream;
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(5)));

        let Some((method, req_path, headers, req_body)) = read_http_request(&mut s) else {
            continue;
        };

        let sec_headers = if allow_js {
            ALLOW_JS_SECURITY_HEADERS
        } else if watch {
            DEV_WATCH_SECURITY_HEADERS
        } else {
            ZERO_JS_SECURITY_HEADERS
        };

        // 0a. Native RFC 6455 WebSocket upgrade (`<socket path="/ws" id="chat" />`)
        let is_ws_upgrade = headers
            .iter()
            .any(|(k, v)| k == "upgrade" && v.eq_ignore_ascii_case("websocket"));
        if is_ws_upgrade {
            if let Some((_, sock_id)) = rt.socket_routes.iter().find(|(p, _)| p == &req_path).cloned() {
                if let Some((_, ws_key)) = headers.iter().find(|(k, _)| k == "sec-websocket-key") {
                    let _ = handle_websocket_connection(&mut rt, &mut s, &sock_id, ws_key);
                    continue;
                }
            }
        }

        // 0b. Native Server-Sent Events stream (`<stream path="/events" id="feed" />`)
        if method.eq_ignore_ascii_case("GET") {
            if let Some((_, stream_id)) = rt.stream_routes.iter().find(|(p, _)| p == &req_path).cloned() {
                rt.sse_outbox.clear();
                rt.trigger_event(&format!("#{}", stream_id), "connect");
                let mut payload = String::new();
                for (idx, (ev, data)) in rt.sse_outbox.drain(..).enumerate() {
                    payload.push_str(&format_sse_event(
                        ev.as_deref(),
                        &data,
                        Some(&(idx + 1).to_string()),
                    ));
                }
                let resp = format!(
                    "HTTP/1.1 200 OK\r\n{}Content-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    sec_headers,
                    payload.len(),
                    payload
                );
                let _ = s.write_all(resp.as_bytes());
                continue;
            }
        }

        // 0c. RFC 7578 Multipart File Upload parsing (`multipart/form-data`)
        if method.eq_ignore_ascii_case("POST") {
            if let Some((_, ct_val)) = headers.iter().find(|(k, _)| k == "content-type") {
                if ct_val.to_ascii_lowercase().contains("multipart/form-data") {
                    let (fields, files) = parse_multipart_form_data(ct_val, req_body.as_bytes());
                    rt.uploaded_files = files;
                    for (k, v) in fields {
                        if let Some(var_name) = k.strip_prefix("_hny_bind_") {
                            if rt.is_visible_bound_var(var_name) {
                                let _ = rt.set_var_checked(var_name, HoneyValue::Text(v));
                            }
                        }
                    }
                }
            }
        }

        // Dev hot-reload version check endpoint (`GET /_hny/watch`)
        if watch && method.eq_ignore_ascii_case("GET") && req_path == "/_hny/watch" {
            let body = reload_version.to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\n{}Cache-Control: no-store\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sec_headers,
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
            continue;
        }

        // Same-origin CSRF check on state-mutating POST requests
        if method.eq_ignore_ascii_case("POST") && !is_same_origin_post(&headers, port) {
            let body = "403 Forbidden: Cross-site POST blocked by HoneyScript CSRF guard.";
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\n{}Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sec_headers,
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
            continue;
        }

        let (status, content_type, extra_hdr, mut body) = handle_http_request(
            &mut rt,
            &entry_css,
            entry_path,
            &base_dir,
            &method,
            &req_path,
            &req_body,
        );
        if allow_js && content_type == "text/html" && !entry_scripts.is_empty() {
            body = body.replacen("</body>", &format!("{}</body>", entry_scripts), 1);
        }
        if watch && content_type == "text/html" {
            let snippet = format!(
                "<script>(function(){{let v={};setInterval(()=>{{fetch('/_hny/watch',{{cache:'no-store'}}).then(r=>r.text()).then(t=>{{if(Number(t)>v)location.reload();}}).catch(()=>{{}});}},750);}})();</script></body>",
                reload_version
            );
            body = body.replacen("</body>", &snippet, 1);
        }
        let resp = format!(
            "HTTP/1.1 {}\r\n{}{}Content-Type: {}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            status,
            sec_headers,
            extra_hdr,
            content_type,
            body.len(),
            body
        );
        let _ = s.write_all(resp.as_bytes());
    }
    Ok(())
}

fn load_server_runtime(entry_path: &Path, base_dir: &Path) -> Result<(HoneyRuntime, String, String), String> {
    let entry_src = std::fs::read_to_string(entry_path)
        .map_err(|e| format!("Failed to read '{}': {}", entry_path.display(), e))?;
    let entry_doc = parse_honey_document(&entry_src).map_err(|e| e.to_string())?;
    let entry_css = extract_document_css(&entry_doc, Some(base_dir));
    let entry_scripts = extract_user_script_tags(&entry_doc.roots);
    let rt = HoneyRuntime::from_file_with_policy(entry_path, SandboxPolicy::Sandboxed)?;
    Ok((rt, entry_css, entry_scripts))
}

fn snapshot_mtimes(entry_path: &Path, extra: &[PathBuf]) -> BTreeMap<PathBuf, Option<SystemTime>> {
    let mut map = BTreeMap::new();
    let entry_canon = std::fs::canonicalize(entry_path).unwrap_or_else(|_| entry_path.to_path_buf());
    map.insert(
        entry_canon.clone(),
        std::fs::metadata(&entry_canon).and_then(|m| m.modified()).ok(),
    );
    for p in extra {
        map.insert(
            p.clone(),
            std::fs::metadata(p).and_then(|m| m.modified()).ok(),
        );
    }
    map
}

fn has_watched_change(snapshot: &BTreeMap<PathBuf, Option<SystemTime>>) -> bool {
    for (p, old_t) in snapshot {
        let cur_t = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        if &cur_t != old_t {
            return true;
        }
    }
    false
}

fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, Vec<(String, String)>, String)> {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut header_end: Option<(usize, usize)> = None; // (end_of_headers, body_start)

    while header_end.is_none() {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        raw.extend_from_slice(&chunk[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = Some((pos, pos + 4));
        } else if let Some(pos) = raw.windows(2).position(|w| w == b"\n\n") {
            header_end = Some((pos, pos + 2));
        } else if raw.len() > MAX_HTTP_HEADER_BYTES {
            return None;
        }
    }

    let (hdr_end, body_start) = header_end?;
    let hdr_str = String::from_utf8_lossy(&raw[..hdr_end]).into_owned();
    let mut lines = hdr_str.lines();
    let first_line = lines.next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_target = parts.next().unwrap_or("/");
    let req_path = raw_target.split('?').next().unwrap_or("/").to_string();

    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim().to_string();
            if kl == "content-length" {
                content_length = vt.parse::<usize>().unwrap_or(0);
                if content_length > MAX_HTTP_BODY_BYTES {
                    return None;
                }
            }
            headers.push((kl, vt));
        }
    }

    // Read remaining POST body bytes if TCP split headers & body across packets
    while raw.len().saturating_sub(body_start) < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
        if raw.len().saturating_sub(body_start) > MAX_HTTP_BODY_BYTES {
            return None;
        }
    }

    let body_slice = if content_length > 0 {
        let end = (body_start + content_length).min(raw.len());
        &raw[body_start..end]
    } else {
        &raw[body_start..]
    };
    let req_body = String::from_utf8_lossy(body_slice).into_owned();
    Some((method, req_path, headers, req_body))
}

fn is_same_origin_post(headers: &[(String, String)], port: u16) -> bool {
    for (k, v) in headers {
        if k == "sec-fetch-site" {
            let vl = v.to_ascii_lowercase();
            if vl == "cross-site" {
                return false;
            }
        }
        if k == "origin" {
            let vl = v.to_ascii_lowercase();
            let ok = vl == format!("http://127.0.0.1:{}", port)
                || vl == format!("http://localhost:{}", port)
                || vl == "http://127.0.0.1"
                || vl == "http://localhost";
            if !ok {
                return false;
            }
        }
    }
    true
}

/// Pure HTTP request handler (supports GET + Zero-JS POST `/_hny/event` — unit-testable without sockets!).
pub fn handle_http_request(
    rt: &mut HoneyRuntime,
    entry_css: &str,
    entry_path: &Path,
    base_dir: &Path,
    method: &str,
    req_path: &str,
    req_body: &str,
) -> (&'static str, &'static str, String, String) {
    // 0. Zero-JS Server-Driven DOM Event Handler (`POST /_hny/event`)!
    if method.eq_ignore_ascii_case("POST") && req_path == "/_hny/event" {
        let form = parse_form_urlencoded(req_body);
        let mut click_uid: Option<usize> = None;
        let mut submit_uid: Option<usize> = None;

        // Security (C5): ONLY allow mutating variables explicitly bound to a currently visible `<input bind="...">`!
        for (k, v) in &form {
            if let Some(var_name) = k.strip_prefix("_hny_bind_") {
                if rt.is_visible_bound_var(var_name) {
                    let _ = rt.set_var_checked(var_name, HoneyValue::Text(v.clone()));
                }
            } else if k == "_hny_click" {
                if let Some(uid_str) = v.strip_prefix("uid:") {
                    if let Ok(uid) = uid_str.parse::<usize>() {
                        // Security (C5): ONLY allow clicking currently visible `<button>` UIDs!
                        if rt.is_visible_button_uid(uid) {
                            click_uid = Some(uid);
                        }
                    }
                }
            } else if k == "_hny_submit" {
                if let Some(uid_str) = v.strip_prefix("uid:") {
                    if let Ok(uid) = uid_str.parse::<usize>() {
                        if rt.is_visible_form_uid(uid) {
                            submit_uid = Some(uid);
                        }
                    }
                }
            }
        }
        if let Some(fuid) = submit_uid {
            rt.trigger_event_on_node(fuid, "submit");
        } else if let Some(uid) = click_uid {
            rt.trigger_event_on_node(uid, "click");
        } else if !form.iter().any(|(k, _)| k == "_hny_click" || k == "_hny_submit") {
            // Form submitted via Enter key inside an `<input>` (no forged `_hny_click` present)
            rt.trigger_global_event("enter");
        }
        rt.refresh_reactive_dom();
        return (
            "303 See Other",
            "text/plain",
            "Location: /\r\n".to_string(),
            String::new(),
        );
    }

    // 1. Check declared `<route path="..." guard="..." ... />`
    if let Some(route) = rt.routes.iter().find(|r| r.path == req_path).cloned() {
        // v2.5.0 Middleware / Auth Guard (`guard="require-auth"`)
        if let Some(ref guard_fn) = route.guard {
            let allowed = rt.call_function(guard_fn, Vec::new()).is_truthy();
            if !allowed {
                return (
                    "401 Unauthorized",
                    "application/json",
                    String::new(),
                    format!(r#"{{"ok":false,"error":"Blocked by route guard '{}'"}}"#, guard_fn),
                );
            }
        }
        if let Some(href) = route.href {
            if let Ok(target) = resolve_confined_path(base_dir, &href) {
                if let Ok(sub_src) = std::fs::read_to_string(&target) {
                    if let Ok(html) = compile_to_zero_js_web_html(&sub_src, target.parent()) {
                        return ("200 OK", "text/html", String::new(), html);
                    }
                }
            }
            return (
                "404 Not Found",
                "text/plain",
                String::new(),
                "Route target not found.".to_string(),
            );
        }
        if let Some(id) = route.id {
            rt.host.last_json_reply = None;
            rt.trigger_event(&format!("#{}", id), "get");
            if rt.host.last_json_reply.is_none() {
                rt.trigger_event(&format!("#{}", id), "request");
            }
            if let Some(json) = rt.host.last_json_reply.clone() {
                return ("200 OK", "application/json", String::new(), json.to_string());
            }
        }
    }

    // 2. Serve live Rust HoneyDom at `/` as 100% Zero-JS Interactive HTML!
    if req_path == "/" || req_path == "/index.html" {
        let html = render_zero_js_runtime_html(rt, entry_css, Some("/_hny/event"));
        return ("200 OK", "text/html", String::new(), html);
    }

    // 3. Confined static `.css` file alongside the `.hny` / `.htmp` app (blocks `../` traversal!)
    if req_path.ends_with(".css") {
        let rel = req_path.trim_start_matches('/');
        if let Ok(file) = resolve_confined_path(base_dir, rel) {
            if let Ok(css) = std::fs::read_to_string(&file) {
                return ("200 OK", "text/css", String::new(), css);
            }
        }
        return (
            "403 Forbidden",
            "text/plain",
            String::new(),
            "Forbidden stylesheet path.".to_string(),
        );
    }

    let _ = entry_path;
    (
        "404 Not Found",
        "text/plain",
        String::new(),
        "HoneyScript 404: Not Found".to_string(),
    )
}

/// Handles a live RFC 6455 WebSocket session for `<socket path="..." id="..." />`.
pub fn handle_websocket_connection(
    rt: &mut HoneyRuntime,
    stream: &mut TcpStream,
    sock_id: &str,
    sec_ws_key: &str,
) -> Result<(), String> {
    let handshake = ws_handshake_response(sec_ws_key);
    stream
        .write_all(handshake.as_bytes())
        .map_err(|e| format!("WebSocket handshake write error: {}", e))?;
    let _ = stream.flush();

    let sel = format!("#{}", sock_id);
    rt.ws_outbox.clear();
    rt.trigger_event(&sel, "connect");
    for msg in rt.ws_outbox.drain(..) {
        ws_send_text(stream, &msg)?;
    }

    loop {
        match ws_read_frame(stream)? {
            Some(WsFrame::Text(txt)) => {
                rt.state.insert("ws_message".into(), HoneyValue::Text(txt));
                rt.ws_outbox.clear();
                rt.trigger_event(&sel, "message");
                for msg in rt.ws_outbox.drain(..) {
                    ws_send_text(stream, &msg)?;
                }
            }
            Some(WsFrame::Ping(data)) => {
                let pong = ws_encode_frame(0xA, &data, None);
                let _ = stream.write_all(&pong);
            }
            Some(WsFrame::Close) | None => {
                rt.trigger_event(&sel, "disconnect");
                let close = ws_encode_frame(0x8, &[], None);
                let _ = stream.write_all(&close);
                break;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Backward-compatible GET helper.
pub fn handle_request(
    rt: &mut HoneyRuntime,
    entry_path: &Path,
    base_dir: &Path,
    req_path: &str,
) -> (&'static str, &'static str, String) {
    let (status, ct, _hdr, body) =
        handle_http_request(rt, "", entry_path, base_dir, "GET", req_path, "");
    (status, ct, body)
}

pub fn parse_form_urlencoded(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for pair in body.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            out.push((url_decode(k), url_decode(v)));
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex_str, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
            out.push(b'%');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
