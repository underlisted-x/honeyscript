//! Pure-Rust RFC 6455 WebSockets, Server-Sent Events (SSE), and RFC 7578 Multipart Uploads (`v2.5.0`).
//!
//! Zero external crates — implements FIPS 180-4 SHA-1 (for WebSocket `Sec-WebSocket-Accept`),
//! masked/unmasked RFC 6455 framing, SSE event streaming, and multipart/form-data file extraction.

use crate::crypto::base64_encode;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;

const WS_MAGIC_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_WS_FRAME_BYTES: usize = 1024 * 1024; // 1 MB DoS cap

/// Pure-Rust FIPS 180-4 SHA-1 (used strictly for RFC 6455 WebSocket handshake compliance).
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

/// Computes the exact RFC 6455 `Sec-WebSocket-Accept` response header for a client key.
pub fn ws_accept_key(sec_websocket_key: &str) -> String {
    let combined = format!("{}{}", sec_websocket_key.trim(), WS_MAGIC_GUID);
    let digest = sha1(combined.as_bytes());
    base64_encode(&digest)
}

/// Builds the HTTP 101 Switching Protocols WebSocket upgrade response.
pub fn ws_handshake_response(sec_websocket_key: &str) -> String {
    let accept = ws_accept_key(sec_websocket_key);
    format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsFrame {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close,
}

/// Encodes a server-to-client (unmasked) or client-to-server (masked) RFC 6455 frame.
pub fn ws_encode_frame(opcode: u8, payload: &[u8], mask_key: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0F));
    let mask_bit = if mask_key.is_some() { 0x80u8 } else { 0x00u8 };
    let len = payload.len();
    if len <= 125 {
        out.push(mask_bit | (len as u8));
    } else if len <= 65_535 {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(mask_bit | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    if let Some(mk) = mask_key {
        out.extend_from_slice(&mk);
        for (i, &b) in payload.iter().enumerate() {
            out.push(b ^ mk[i % 4]);
        }
    } else {
        out.extend_from_slice(payload);
    }
    out
}

pub fn ws_send_text(stream: &mut TcpStream, text: &str) -> Result<(), String> {
    let frame = ws_encode_frame(0x1, text.as_bytes(), None);
    stream
        .write_all(&frame)
        .map_err(|e| format!("WebSocket write error: {}", e))?;
    let _ = stream.flush();
    Ok(())
}

/// Reads one RFC 6455 WebSocket frame from a TCP stream.
pub fn ws_read_frame(stream: &mut TcpStream) -> Result<Option<WsFrame>, String> {
    let mut hdr = [0u8; 2];
    match stream.read_exact(&mut hdr) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(None)
        }
        Err(e) => return Err(format!("WebSocket read error: {}", e)),
    }
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7F) as usize;
    if len == 126 {
        let mut b2 = [0u8; 2];
        stream
            .read_exact(&mut b2)
            .map_err(|e| format!("WebSocket len16 error: {}", e))?;
        len = u16::from_be_bytes(b2) as usize;
    } else if len == 127 {
        let mut b8 = [0u8; 8];
        stream
            .read_exact(&mut b8)
            .map_err(|e| format!("WebSocket len64 error: {}", e))?;
        len = u64::from_be_bytes(b8) as usize;
    }
    if len > MAX_WS_FRAME_BYTES {
        return Err(format!("WebSocket frame exceeds {} byte limit.", MAX_WS_FRAME_BYTES));
    }
    let mask_key = if masked {
        let mut mk = [0u8; 4];
        stream
            .read_exact(&mut mk)
            .map_err(|e| format!("WebSocket mask error: {}", e))?;
        Some(mk)
    } else {
        None
    };
    let mut payload = vec![0u8; len];
    if len > 0 {
        stream
            .read_exact(&mut payload)
            .map_err(|e| format!("WebSocket payload error: {}", e))?;
    }
    if let Some(mk) = mask_key {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mk[i % 4];
        }
    }
    match opcode {
        0x1 => Ok(Some(WsFrame::Text(
            String::from_utf8_lossy(&payload).into_owned(),
        ))),
        0x2 => Ok(Some(WsFrame::Binary(payload))),
        0x8 => Ok(Some(WsFrame::Close)),
        0x9 => Ok(Some(WsFrame::Ping(payload))),
        0xA => Ok(Some(WsFrame::Pong(payload))),
        _ => Ok(Some(WsFrame::Binary(payload))),
    }
}

/// Formats a Server-Sent Event (SSE) frame per WHATWG EventSource spec.
pub fn format_sse_event(event: Option<&str>, data: &str, id: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(i) = id {
        if !i.is_empty() {
            out.push_str(&format!("id: {}\n", i.replace(['\r', '\n'], "")));
        }
    }
    if let Some(ev) = event {
        if !ev.is_empty() {
            out.push_str(&format!("event: {}\n", ev.replace(['\r', '\n'], "")));
        }
    }
    for line in data.lines() {
        out.push_str(&format!("data: {}\n", line));
    }
    if data.is_empty() {
        out.push_str("data: \n");
    }
    out.push('\n');
    out
}

/// Parsed multipart file upload (`RFC 7578 multipart/form-data`).
#[derive(Debug, Clone)]
pub struct UploadedFile {
    pub field_name: String,
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Parses `multipart/form-data` request body into text fields and uploaded files.
pub fn parse_multipart_form_data(
    content_type_header: &str,
    body: &[u8],
) -> (BTreeMap<String, String>, Vec<UploadedFile>) {
    let mut fields = BTreeMap::new();
    let mut files = Vec::new();

    let boundary = content_type_header
        .split(';')
        .find_map(|part| {
            let trimmed = part.trim();
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("boundary=") {
                Some(trimmed[9..].trim().trim_matches('"').to_string())
            } else {
                None
            }
        });
    let Some(boundary) = boundary else {
        return (fields, files);
    };
    let delim = format!("--{}", boundary).into_bytes();

    // Locate all boundary offsets
    let mut positions = Vec::new();
    let mut idx = 0;
    while idx + delim.len() <= body.len() {
        if &body[idx..idx + delim.len()] == delim.as_slice() {
            positions.push(idx);
            idx += delim.len();
        } else {
            idx += 1;
        }
    }

    for win in positions.windows(2) {
        let mut start = win[0] + delim.len();
        let mut end = win[1];
        if start + 2 <= body.len() && &body[start..start + 2] == b"--" {
            break;
        }
        if start + 2 <= end && &body[start..start + 2] == b"\r\n" {
            start += 2;
        } else if start + 1 <= end && body[start] == b'\n' {
            start += 1;
        }
        if end >= 2 && &body[end - 2..end] == b"\r\n" {
            end -= 2;
        } else if end >= 1 && body[end - 1] == b'\n' {
            end -= 1;
        }
        if start >= end {
            continue;
        }
        let part = &body[start..end];
        let sep_pos = part
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|p| (p, 4))
            .or_else(|| part.windows(2).position(|w| w == b"\n\n").map(|p| (p, 2)));
        let Some((h_end, sep_len)) = sep_pos else {
            continue;
        };
        let hdr_str = String::from_utf8_lossy(&part[..h_end]);
        let content = &part[h_end + sep_len..];

        let mut field_name = String::new();
        let mut filename: Option<String> = None;
        let mut part_ct = "application/octet-stream".to_string();

        for line in hdr_str.lines() {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("content-disposition:") {
                for seg in line.split(';') {
                    let s = seg.trim();
                    let sl = s.to_ascii_lowercase();
                    if sl.starts_with("name=") {
                        field_name = s[5..].trim().trim_matches('"').to_string();
                    } else if sl.starts_with("filename=") {
                        // Sanitize filename to basename only (prevent traversal!)
                        let raw_fn = s[9..].trim().trim_matches('"');
                        let base = raw_fn
                            .rsplit(['/', '\\'])
                            .next()
                            .unwrap_or("upload.bin")
                            .to_string();
                        filename = Some(base);
                    }
                }
            } else if lower.starts_with("content-type:") {
                if let Some((_, v)) = line.split_once(':') {
                    part_ct = v.trim().to_string();
                }
            }
        }

        if let Some(fname) = filename {
            files.push(UploadedFile {
                field_name,
                filename: fname,
                content_type: part_ct,
                bytes: content.to_vec(),
            });
        } else if !field_name.is_empty() {
            fields.insert(field_name, String::from_utf8_lossy(content).into_owned());
        }
    }

    (fields, files)
}
