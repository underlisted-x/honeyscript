//! Native Zero-Dependency Wire-Protocol Database Drivers: Redis (RESP2) & PostgreSQL (v3.0) (`v2.5.0`).
//!
//! Speaks real TCP wire protocols directly over `std::net::TcpStream` with zero external C or Rust crates.

use crate::crypto::{base64_encode, sha256};
use crate::stdlib::{base64_decode, hmac_sha256, pbkdf2_hmac_sha256};
use crate::value::HoneyValue;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// =========================================================================
// 1. NATIVE REDIS RESP2 WIRE-PROTOCOL CLIENT
// =========================================================================

pub fn redis_execute(addr: &str, args: &[String], password: Option<&str>) -> Result<HoneyValue, String> {
    let mut stream = TcpStream::connect(addr)
        .map_err(|e| format!("Redis connect '{}' failed: {}", addr, e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|e| format!("Redis stream clone failed: {}", e))?,
    );

    if let Some(pw) = password {
        if !pw.is_empty() {
            let auth_cmd = vec!["AUTH".to_string(), pw.to_string()];
            write_resp_array(&mut stream, &auth_cmd)?;
            let _ = read_resp_value(&mut reader)?;
        }
    }

    write_resp_array(&mut stream, args)?;
    read_resp_value(&mut reader)
}

fn write_resp_array(stream: &mut TcpStream, args: &[String]) -> Result<(), String> {
    let mut buf = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        let b = a.as_bytes();
        buf.extend_from_slice(format!("${}\r\n", b.len()).as_bytes());
        buf.extend_from_slice(b);
        buf.extend_from_slice(b"\r\n");
    }
    stream
        .write_all(&buf)
        .map_err(|e| format!("Redis write error: {}", e))?;
    let _ = stream.flush();
    Ok(())
}

fn read_crlf_line(reader: &mut BufReader<TcpStream>) -> Result<String, String> {
    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .map_err(|e| format!("Redis read error: {}", e))?;
    if n == 0 {
        return Err("Redis connection closed unexpectedly.".into());
    }
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    Ok(line)
}

fn read_resp_value(reader: &mut BufReader<TcpStream>) -> Result<HoneyValue, String> {
    let line = read_crlf_line(reader)?;
    let mut chars = line.chars();
    let Some(prefix) = chars.next() else {
        return Ok(HoneyValue::Null);
    };
    let rest = chars.as_str();
    match prefix {
        '+' => Ok(HoneyValue::Text(rest.to_string())),
        '-' => Err(format!("Redis error: {}", rest)),
        ':' => {
            let n = rest.parse::<i64>().unwrap_or(0);
            Ok(HoneyValue::Number(n as f64))
        }
        '$' => {
            let len: isize = rest.parse().unwrap_or(-1);
            if len < 0 {
                return Ok(HoneyValue::Null);
            }
            let len = len as usize;
            let mut data = vec![0u8; len + 2];
            reader
                .read_exact(&mut data)
                .map_err(|e| format!("Redis bulk read error: {}", e))?;
            data.truncate(len);
            Ok(HoneyValue::Text(
                String::from_utf8_lossy(&data).into_owned(),
            ))
        }
        '*' => {
            let count: isize = rest.parse().unwrap_or(-1);
            if count < 0 {
                return Ok(HoneyValue::Null);
            }
            let mut items = Vec::with_capacity(count as usize);
            for _ in 0..count {
                items.push(read_resp_value(reader)?);
            }
            Ok(HoneyValue::List(items))
        }
        _ => Ok(HoneyValue::Text(line)),
    }
}

// =========================================================================
// 2. NATIVE POSTGRESQL v3.0 WIRE-PROTOCOL CLIENT
// =========================================================================

#[derive(Debug, Clone)]
pub struct PgConnConfig {
    pub addr: String,
    pub user: String,
    pub database: String,
    pub password: String,
}

fn pg_read_msg(stream: &mut TcpStream) -> Result<(u8, Vec<u8>), String> {
    let mut hdr = [0u8; 5];
    stream
        .read_exact(&mut hdr)
        .map_err(|e| format!("PostgreSQL read header failed: {}", e))?;
    let tag = hdr[0];
    let len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
    if len < 4 || len > 16 * 1024 * 1024 {
        return Err(format!("PostgreSQL invalid message length: {}", len));
    }
    let mut body = vec![0u8; len - 4];
    if !body.is_empty() {
        stream
            .read_exact(&mut body)
            .map_err(|e| format!("PostgreSQL read body failed: {}", e))?;
    }
    Ok((tag, body))
}

fn pg_parse_error(body: &[u8]) -> String {
    let mut i = 0;
    while i < body.len() {
        let code = body[i];
        if code == 0 {
            break;
        }
        i += 1;
        let start = i;
        while i < body.len() && body[i] != 0 {
            i += 1;
        }
        if code == b'M' {
            return String::from_utf8_lossy(&body[start..i]).into_owned();
        }
        i += 1;
    }
    "Unknown PostgreSQL server error".to_string()
}

/// Connects using PostgreSQL v3.0 StartupMessage and executes a Simple Query (`'Q'`),
/// returning rows as `HoneyValue::List(Vec<HoneyValue::Map>)`.
pub fn pg_execute_query(cfg: &PgConnConfig, sql: &str) -> Result<HoneyValue, String> {
    let mut stream = TcpStream::connect(&cfg.addr)
        .map_err(|e| format!("PostgreSQL connect '{}' failed: {}", cfg.addr, e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    // 1. StartupMessage (protocol 3.0 = 196608)
    let mut payload = Vec::new();
    payload.extend_from_slice(&196608u32.to_be_bytes());
    payload.extend_from_slice(b"user\0");
    payload.extend_from_slice(cfg.user.as_bytes());
    payload.push(0);
    payload.extend_from_slice(b"database\0");
    payload.extend_from_slice(cfg.database.as_bytes());
    payload.push(0);
    payload.push(0);

    let total_len = (payload.len() + 4) as u32;
    let mut startup = Vec::with_capacity(payload.len() + 4);
    startup.extend_from_slice(&total_len.to_be_bytes());
    startup.extend_from_slice(&payload);
    stream
        .write_all(&startup)
        .map_err(|e| format!("PostgreSQL startup write error: {}", e))?;

    // 2. Authentication & ReadyForQuery loop (supports Trust=0, Cleartext=3, SCRAM-SHA-256 SASL=10/11/12)
    let mut scram_client_nonce = String::new();
    let mut scram_client_first_bare = String::new();
    let mut scram_expected_server_sig = String::new();

    loop {
        let (tag, body) = pg_read_msg(&mut stream)?;
        match tag {
            b'R' => {
                if body.len() >= 4 {
                    let auth_code = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                    match auth_code {
                        0 => {} // AuthenticationOk
                        3 => {
                            // CleartextPassword
                            let mut pw = Vec::new();
                            pw.push(b'p');
                            let plen = (cfg.password.len() + 1 + 4) as u32;
                            pw.extend_from_slice(&plen.to_be_bytes());
                            pw.extend_from_slice(cfg.password.as_bytes());
                            pw.push(0);
                            stream
                                .write_all(&pw)
                                .map_err(|e| format!("PostgreSQL auth write error: {}", e))?;
                        }
                        10 => {
                            // AuthenticationSASL: check for SCRAM-SHA-256 and send SASLInitialResponse
                            let mechs = String::from_utf8_lossy(&body[4..]);
                            if !mechs.contains("SCRAM-SHA-256") {
                                return Err(format!(
                                    "PostgreSQL SASL mechanisms {:?} do not offer SCRAM-SHA-256.",
                                    mechs
                                ));
                            }
                            let nanos = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_nanos())
                                .unwrap_or(0x55AA_1234);
                            let seed = sha256(&format!("hny-scram-{}-{}", nanos, cfg.user).into_bytes());
                            scram_client_nonce = base64_encode(&seed[..18]);
                            scram_client_first_bare = format!("n=,r={}", scram_client_nonce);
                            let client_first = format!("n,,{}", scram_client_first_bare);

                            let mech_name = b"SCRAM-SHA-256\0";
                            let cf_bytes = client_first.as_bytes();
                            let msg_len = (4 + mech_name.len() + 4 + cf_bytes.len()) as u32;
                            let mut msg = Vec::with_capacity(1 + msg_len as usize);
                            msg.push(b'p');
                            msg.extend_from_slice(&msg_len.to_be_bytes());
                            msg.extend_from_slice(mech_name);
                            msg.extend_from_slice(&(cf_bytes.len() as u32).to_be_bytes());
                            msg.extend_from_slice(cf_bytes);
                            stream
                                .write_all(&msg)
                                .map_err(|e| format!("PostgreSQL SCRAM init write error: {}", e))?;
                        }
                        11 => {
                            // AuthenticationSASLContinue (RFC 5802 / RFC 7677 SCRAM-SHA-256)
                            let server_first = String::from_utf8_lossy(&body[4..]).into_owned();
                            let mut r_val = String::new();
                            let mut s_val = String::new();
                            let mut i_val: u32 = 4096;
                            for part in server_first.split(',') {
                                if let Some(v) = part.strip_prefix("r=") {
                                    r_val = v.to_string();
                                } else if let Some(v) = part.strip_prefix("s=") {
                                    s_val = v.to_string();
                                } else if let Some(v) = part.strip_prefix("i=") {
                                    i_val = v.parse::<u32>().unwrap_or(4096);
                                }
                            }
                            if !r_val.starts_with(&scram_client_nonce) || s_val.is_empty() || i_val == 0 || i_val > 1_000_000 {
                                return Err("PostgreSQL SCRAM-SHA-256 server challenge invalid.".into());
                            }
                            let salt = base64_decode(&s_val)?;
                            let salted_pw = pbkdf2_hmac_sha256(cfg.password.as_bytes(), &salt, i_val);
                            let client_key = hmac_sha256(&salted_pw, b"Client Key");
                            let stored_key = sha256(&client_key);
                            let client_final_no_proof = format!("c=biws,r={}", r_val);
                            let auth_msg = format!(
                                "{},{},{}",
                                scram_client_first_bare, server_first, client_final_no_proof
                            );
                            let client_sig = hmac_sha256(&stored_key, auth_msg.as_bytes());
                            let mut proof = [0u8; 32];
                            for idx in 0..32 {
                                proof[idx] = client_key[idx] ^ client_sig[idx];
                            }
                            let server_key = hmac_sha256(&salted_pw, b"Server Key");
                            let server_sig = hmac_sha256(&server_key, auth_msg.as_bytes());
                            scram_expected_server_sig = base64_encode(&server_sig);

                            let client_final = format!("{},p={}", client_final_no_proof, base64_encode(&proof));
                            let cf_bytes = client_final.as_bytes();
                            let msg_len = (4 + cf_bytes.len()) as u32;
                            let mut msg = Vec::with_capacity(1 + msg_len as usize);
                            msg.push(b'p');
                            msg.extend_from_slice(&msg_len.to_be_bytes());
                            msg.extend_from_slice(cf_bytes);
                            stream
                                .write_all(&msg)
                                .map_err(|e| format!("PostgreSQL SCRAM final write error: {}", e))?;
                        }
                        12 => {
                            // AuthenticationSASLFinal: verify ServerSignature in constant time
                            let server_final = String::from_utf8_lossy(&body[4..]);
                            let got_v = server_final
                                .split(',')
                                .find_map(|p| p.strip_prefix("v="))
                                .unwrap_or("");
                            let exp = scram_expected_server_sig.as_bytes();
                            let got = got_v.as_bytes();
                            let mut diff = exp.len() ^ got.len();
                            for (a, b) in exp.iter().zip(got.iter()) {
                                diff |= (a ^ b) as usize;
                            }
                            if diff != 0 {
                                return Err("PostgreSQL SCRAM-SHA-256 server signature mismatch.".into());
                            }
                        }
                        other => {
                            return Err(format!(
                                "PostgreSQL server requested auth method {} (supported: trust=0, cleartext=3, SCRAM-SHA-256=10).",
                                other
                            ));
                        }
                    }
                }
            }
            b'E' => return Err(format!("PostgreSQL error: {}", pg_parse_error(&body))),
            b'Z' => break, // ReadyForQuery
            _ => {}
        }
    }

    // 3. Send Simple Query ('Q')
    let mut qmsg = Vec::with_capacity(sql.len() + 6);
    qmsg.push(b'Q');
    let qlen = (sql.len() + 1 + 4) as u32;
    qmsg.extend_from_slice(&qlen.to_be_bytes());
    qmsg.extend_from_slice(sql.as_bytes());
    qmsg.push(0);
    stream
        .write_all(&qmsg)
        .map_err(|e| format!("PostgreSQL query write error: {}", e))?;

    // 4. Collect RowDescription ('T') + DataRow ('D') until ReadyForQuery ('Z')
    let mut col_names: Vec<String> = Vec::new();
    let mut rows: Vec<HoneyValue> = Vec::new();

    loop {
        let (tag, body) = pg_read_msg(&mut stream)?;
        match tag {
            b'T' => {
                col_names.clear();
                if body.len() >= 2 {
                    let count = u16::from_be_bytes([body[0], body[1]]) as usize;
                    let mut i = 2;
                    for _ in 0..count {
                        let start = i;
                        while i < body.len() && body[i] != 0 {
                            i += 1;
                        }
                        col_names.push(String::from_utf8_lossy(&body[start..i]).into_owned());
                        i = (i + 1 + 18).min(body.len()); // skip 18 bytes of column metadata
                    }
                }
            }
            b'D' => {
                if body.len() >= 2 {
                    let count = u16::from_be_bytes([body[0], body[1]]) as usize;
                    let mut i = 2;
                    let mut row = BTreeMap::new();
                    for c_idx in 0..count {
                        if i + 4 > body.len() {
                            break;
                        }
                        let flen = i32::from_be_bytes([body[i], body[i + 1], body[i + 2], body[i + 3]]);
                        i += 4;
                        let cname = col_names
                            .get(c_idx)
                            .cloned()
                            .unwrap_or_else(|| format!("col_{}", c_idx));
                        if flen < 0 {
                            row.insert(cname, HoneyValue::Null);
                        } else {
                            let end = (i + flen as usize).min(body.len());
                            let raw = String::from_utf8_lossy(&body[i..end]).into_owned();
                            i = end;
                            let val = if let Ok(n) = raw.parse::<f64>() {
                                HoneyValue::Number(n)
                            } else if raw == "t" || raw == "true" {
                                HoneyValue::Bool(true)
                            } else if raw == "f" || raw == "false" {
                                HoneyValue::Bool(false)
                            } else {
                                HoneyValue::Text(raw)
                            };
                            row.insert(cname, val);
                        }
                    }
                    rows.push(HoneyValue::Map(row));
                }
            }
            b'E' => return Err(format!("PostgreSQL query error: {}", pg_parse_error(&body))),
            b'Z' => break,
            _ => {}
        }
    }

    // Graceful Terminate ('X')
    let _ = stream.write_all(&[b'X', 0, 0, 0, 4]);
    Ok(HoneyValue::List(rows))
}
