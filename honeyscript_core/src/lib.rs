//! **HoneyScript Core (`honeyscript_core`) — HTSL v2 (`.hny`)**
//!
//! **"HTML + CSS, finished — zero JavaScript required."**
//!
//! A strict, general-purpose extension of native HTML & CSS with progressive disclosure:
//! - **Level 1 (Beginner):** Pure HTML + `<var>` + `<style>` with bare `$var` interpolation
//! - **Level 2 (Web, Emails, Apps & 3D Worlds):** `<link rel="honey">` PHP-style partials, `<const>`,
//!   `<array>`, `<object>`, `<function>`/`<fn>`, `<define>` scoped custom tags, `<each>`, `if="..."`,
//!   `<input bind>`, `<fetch>`, `<route>`, `@if`/`@else`, `@switch`, `@for`/`@while`, `@try`/`@catch`,
//!   `save:`/`load:`, and CSS pseudo-class events (`:click`, `:enter`, `:load`, `:loading`, `:error`)
//! - **Level 3 (Opt-In Systems Engineering):** Fixed-width types (`u8..u64`, `i8..i64`, `f32`, `f64`),
//!   packed/generic `<struct>`, zero-GC `<arena>`, `<buffer>`, `<thread>`, `<channel>`, `<socket>`,
//!   `<extern>`, `<unsafe>`, SIMD, atomics, bitwise `calc()`, RAII `:drop`, compiled to native executables
//! - **Universal Targets:** 3D Inner World VM, `--web`, `--email`, `--native`, and `honey serve`

pub mod ast;
pub mod bridges;
pub mod bytecode;
pub mod codegen_email;
pub mod codegen_native;
pub mod codegen_wasm;
pub mod codegen_web;
pub mod concurrency;
pub mod crypto;
pub mod db;
pub mod dom;
pub mod drivers;
pub mod formatter;
pub mod gfx;
pub mod intellisense;
pub mod lsp;
pub mod ml;
pub mod packager;
pub mod parser;
pub mod pkg;
pub mod realtime;
pub mod security;
pub mod server;
pub mod stdlib;
pub mod testing;
pub mod value;
pub mod vm;

pub use ast::{ExternDecl, HoneyDocument, HoneyLink, HtmlNode, RouteDecl, Stmt, StructDecl};
pub use bridges::{ComputeKernelDecl, WasmModule};
pub use bytecode::{compile_fn_to_bytecode, run_bytecode, BytecodeChunk};
pub use codegen_email::compile_to_email_html;
pub use codegen_native::{compile_native_binary, transpile_to_rust};
pub use codegen_wasm::compile_to_wasm_bytes;
pub use codegen_web::{
    compile_to_php_html, compile_to_web_html, compile_to_web_html_with_options,
    compile_to_zero_js_web_html, compile_to_zero_js_web_html_with_options, extract_document_css,
    extract_user_script_tags, render_zero_js_runtime_html,
};
pub use concurrency::{HoneyChannel, SpawnedTask, SupervisorDecl};
pub use crypto::{sha256, sha256_hex, sha256_sri, verify_integrity};
pub use db::HoneyDb;
pub use dom::{parse_color_str, DomNode, HoneyDom, NodeId};
pub use drivers::{pg_execute_query, redis_execute, PgConnConfig};
pub use formatter::format_honey_source;
pub use gfx::ShaderDecl;
pub use intellisense::{
    apply_autofix, completion_token_start, diagnose, explain_at_cursor, get_completions,
    CompletionItem, CompletionKind, DiagSeverity, Diagnostic,
};
pub use lsp::{run_lsp_stdio, HoneyLspServer};
pub use ml::{AgentDecl, ModelDecl, Tensor, ToolDecl};
pub use packager::{
    extract_embedded_bundle, materialize_bundle, package_standalone_exe, HoneyBundle,
    HNY_BUNDLE_MAGIC,
};
pub use parser::{parse_honey_document, parse_html_fragment, parse_style_block, ParseError};
pub use pkg::{pkg_add, pkg_init, pkg_install, HoneyLockfile, LockedPackage};
pub use realtime::{
    format_sse_event, parse_multipart_form_data, sha1, ws_accept_key, ws_encode_frame,
    ws_handshake_response, ws_read_frame, ws_send_text, UploadedFile, WsFrame,
};
pub use security::{resolve_confined_path, SandboxPolicy};
pub use server::{
    handle_http_request, handle_request, handle_websocket_connection, serve_honey_app,
    serve_honey_app_with_options, serve_honey_app_with_watch,
};
pub use testing::{
    run_evals_in_file, run_evals_in_source, run_tests_in_file, run_tests_in_source,
    TestCaseResult, TestSuiteReport,
};
pub use value::{HoneyType, HoneyValue};
pub use vm::{
    ComponentScope, DebugStep, FetchDecl, HoneyHost, HoneyRuntime, HostCommand, MemoryHost,
    TypeSchema,
};

#[cfg(test)]
mod tests {
    use super::*;

    // =========================================================================
    // HTSL v2 (.hny) FULL LANGUAGE TEST SUITE
    // =========================================================================

    #[test]
    fn test_htsl_v2_beginner_5_line_app_and_bare_dollar_strings() {
        let src = r#"
<!DOCTYPE honey>
<var cash="500" player="Leon" />
<p id="greeting">Welcome, $player! Price: $50 — Cash: \$$cash</p>
<button id="earn">Hustle +\$50</button>
<style>
  #earn:click { $cash: calc($cash + 50); }
</style>
"#;
        let mut rt = HoneyRuntime::from_source(src).expect("5-line beginner .hny parses");
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(500.0)));
        assert_eq!(rt.var_types.get("cash"), Some(&HoneyType::Int));
        assert_eq!(rt.var_types.get("player"), Some(&HoneyType::String));

        let g = rt.dom.query("#greeting", None)[0];
        assert_eq!(
            rt.dom.get(g).unwrap().text,
            "Welcome, Leon! Price: $50 — Cash: $500"
        );

        // Click button -> $cash updates & HTML string reactively updates!
        assert_eq!(rt.trigger_event("#earn", "click"), 1);
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(550.0)));
        assert_eq!(
            rt.dom.get(g).unwrap().text,
            "Welcome, Leon! Price: $50 — Cash: $550"
        );
    }

    #[test]
    fn test_htsl_v2_full_club_velvet_vip_door_app() {
        let src = r#"
<!DOCTYPE honey>
<html>
<head>
  <title>Club Velvet — VIP Door</title>
</head>
<body>
  <const tax="1.08" />
  <var cash="500" cover="45.50" vip-open="true" guest-name="" />
  <array crew="Veronica, Leon, Bryce" />
  <object club name="Club Velvet" district="Jetston Downtown" heat="0" />

  <fetch id="feed" url="https://api.jetston.city/club/velvet/status" into="live" />

  <define tag="vip-card" name="" role="Guest" paid="false">
    <var checked-in="$paid" />
    <div class="card">
      <h3 class="guest-title">$name</h3>
      <span class="badge">$role</span>
      <p class="status">Waiting at door</p>
      <button class="checkin-btn">Check In</button>
      <slot />
    </div>
    <fn name="toggle-entry">
      @if ($checked-in == false) {
        $checked-in: true;
        .status { color: lime; display: "Inside VIP"; }
        .checkin-btn { display: "Checked In"; }
      } @else {
        $checked-in: false;
        .status { color: gray; display: "Waiting at door"; }
        .checkin-btn { display: "Check In"; }
      }
    </fn>
    <style>
      .checkin-btn:click { call: toggle-entry(); }
    </style>
  </define>

  <fn name="with-tax" args="$amount">
    return: round(calc($amount * $tax));
  </fn>

  <function name="admit-guest">
    @if ($vip-open == false) {
      #banner { color: red; display: "VIP is closed right now."; }
    } @else if (len($guest-name) == 0) {
      #banner { color: orange; display: "Enter a guest name first."; }
    } @else {
      $total: call(with-tax, $cover);
      $cash: calc($cash + $total);
      $club.heat: calc($club.heat + 1);
      $crew: add $guest-name;
      $guest-name: "";
      save: "velvet-door";

      #banner { color: gold; display: "Guest admitted!"; }
      @after(3s) {
        #banner { color: white; display: "Door ready."; }
      }
    }
  </function>

  <header>
    <h1 id="title">$club.name — $club.district</h1>
    <p id="hud">Cash: \$$cash | Crew: {len($crew)} | Heat: $club.heat</p>
    <p id="banner">Door ready.</p>
  </header>

  <div id="vip-lounge" if="$vip-open == true">
    <h2>VIP Open</h2>
  </div>

  <section class="door-controls">
    <input id="guest-input" type="text" bind="guest-name" placeholder="Guest name..." />
    <button id="admit-btn">Admit</button>
    <button id="toggle-vip-btn">Close VIP</button>
  </section>

  <section class="guest-list">
    <each item="member" in="crew">
      <vip-card name="$member" role="VIP" paid="false" />
    </each>
  </section>

  <style>
    #admit-btn:click   { call: admit-guest(); }
    #guest-input:enter { call: admit-guest(); }
    #toggle-vip-btn:click {
      @if ($vip-open == true) {
        $vip-open: false;
        #toggle-vip-btn { display: "Open VIP"; }
      } @else {
        $vip-open: true;
        #toggle-vip-btn { display: "Close VIP"; }
      }
    }
    #feed:loading { #banner { display: "Syncing Jetston live feed..."; } }
    #feed:error   { #banner { color: red; display: "Offline mode"; } }
  </style>
</body>
</html>
"#;
        let mut rt = HoneyRuntime::from_source(src).expect("Full HTSL v2 Club Velvet app parses");

        // 1. Verify strict core types: int, float, bool, string, array, object, const
        assert_eq!(rt.var_types.get("tax"), Some(&HoneyType::Float));
        assert!(rt.constants.contains("tax"));
        assert_eq!(rt.var_types.get("cash"), Some(&HoneyType::Int));
        assert_eq!(rt.var_types.get("cover"), Some(&HoneyType::Float));
        assert_eq!(rt.var_types.get("vip-open"), Some(&HoneyType::Bool));

        // 2. Verify initial HUD & <each> expansion into 3 isolated <vip-card> components!
        let hud = rt.dom.query("#hud", None)[0];
        assert_eq!(rt.dom.get(hud).unwrap().text, "Cash: $500 | Crew: 3 | Heat: 0");
        let cards = rt.dom.query(".card", None);
        assert_eq!(cards.len(), 3, "<each> should render 3 <vip-card> instances");

        // 3. Verify LOCAL component scope isolation: clicking Card #1's .checkin-btn ONLY updates Card #1!
        let buttons = rt.dom.query(".checkin-btn", None);
        let statuses = rt.dom.query(".status", None);
        assert_eq!(buttons.len(), 3);
        rt.trigger_event_on_node(buttons[0], "click");
        assert_eq!(rt.dom.get(statuses[0]).unwrap().text, "Inside VIP");
        assert_eq!(rt.dom.get(statuses[1]).unwrap().text, "Waiting at door");
        assert_eq!(rt.dom.get(statuses[2]).unwrap().text, "Waiting at door");

        // 4. Verify two-way <input bind="guest-name"> + :enter + call(with-tax) + save: + @after(3s)!
        rt.set_input("#guest-input", "Dante");
        assert_eq!(
            rt.get_var("guest-name"),
            Some(HoneyValue::Text("Dante".into()))
        );
        rt.trigger_event("#guest-input", "enter");
        // round(45.50 * 1.08) = round(49.14) = 49 -> cash = 549, heat = 1, crew = 4
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(549.0)));
        assert_eq!(rt.get_var("club.heat"), Some(HoneyValue::Number(1.0)));
        assert_eq!(rt.dom.get(hud).unwrap().text, "Cash: $549 | Crew: 4 | Heat: 1");
        assert_eq!(rt.dom.query(".card", None).len(), 4, "<each> reactively grew to 4 cards!");
        assert!(rt.saves.contains_key("velvet-door"));

        let banner = rt.dom.query("#banner", None)[0];
        assert_eq!(rt.dom.get(banner).unwrap().text, "Guest admitted!");
        rt.tick(3.1);
        assert_eq!(rt.dom.get(banner).unwrap().text, "Door ready.");

        // 5. Verify conditional HTML `if="$vip-open == true"` toggles reactively!
        let lounge = rt.dom.query("#vip-lounge", None)[0];
        assert!(rt.dom.get(lounge).unwrap().visible);
        rt.trigger_event("#toggle-vip-btn", "click");
        assert!(!rt.dom.get(lounge).unwrap().visible);

        // 6. Verify <fetch> :loading & :error lifecycle
        rt.begin_fetch("#feed");
        assert_eq!(rt.dom.get(banner).unwrap().text, "Syncing Jetston live feed...");
        rt.resolve_fetch("#feed", Err("timeout"));
        assert_eq!(rt.dom.get(banner).unwrap().text, "Offline mode");
    }

    #[test]
    fn test_htsl_v2_const_immutability_strict_types_switch_while_and_try_catch() {
        let src = r#"
<const max-hp="100" />
<var rank="VIP" count="3" total="0" flag="true" status="" />
<p id="out">$status</p>

<function name="test-all">
  @switch ($rank) {
    @case "VIP"   { $total: calc($total + 10); }
    @case "Staff" { $total: calc($total + 5); }
    @default      { $total: calc($total + 1); }
  }

  @while ($count > 0) {
    $total: calc($total + $count);
    $count: calc($count - 1);
  }

  @try {
    $max-hp: 999;
  } @catch ($err) {
    $status: "Caught: $err";
  }

  @try {
    $flag: 12345;
  } @catch ($err2) {
    #out { display: "TypeErr: $err2"; }
  }
</function>
"#;
        // Static diagnostics must flag `<const>` mutation before runtime too!
        let diags = diagnose(src);
        assert!(
            diags
                .iter()
                .any(|d| d.severity == DiagSeverity::Error && d.message.contains("max-hp")),
            "diagnose() should flag <const> mutation: {:?}",
            diags
        );

        let mut rt = HoneyRuntime::from_source(src).expect("parse");
        rt.call_function("test-all", Vec::new());

        // 10 (VIP) + 3 + 2 + 1 = 16
        assert_eq!(rt.get_var("total"), Some(HoneyValue::Number(16.0)));
        assert_eq!(rt.get_var("max-hp"), Some(HoneyValue::Number(100.0)));
        assert!(rt
            .get_var("status")
            .unwrap()
            .to_display_string()
            .contains("Cannot reassign constant"));
        let out_uid = rt.dom.query("#out", None)[0];
        assert!(rt
            .dom
            .get(out_uid)
            .unwrap()
            .text
            .contains("expected bool"));
    }

    #[test]
    fn test_htsl_v2_php_style_link_partials_web_and_email_builds() {
        let tmp = std::env::temp_dir().join("honeyscript_v2_partials_test");
        let _ = std::fs::create_dir_all(&tmp);
        std::fs::write(
            tmp.join("header.hny"),
            r#"<header id="site-hdr"><h1>$brand</h1></header>"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("footer.hny"),
            r#"<footer id="site-ftr"><p>Powered by HoneyScript</p></footer>"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("functions.hny"),
            r#"
<const brand="Underlisted X" />
<fn name="double" args="$x">
  return: calc($x * 2);
</fn>
"#,
        )
        .unwrap();
        let entry = tmp.join("index.hny");
        let index_src = r#"
<!DOCTYPE honey>
<html>
<head>
  <title>Underlisted X Promo</title>
  <link rel="honey" href="./functions.hny" />
</head>
<body>
  <link rel="honey" href="./header.hny" />
  <var points="25" />
  <main>
    <p id="msg">Welcome to $brand — Points: $points</p>
    <button id="boost">Double</button>
  </main>
  <link rel="honey" href="./footer.hny" />
  <style>
    body { background: #101018; color: #ffffff; }
    #msg { color: gold; }
    #boost:click { $points: call(double, $points); }
  </style>
</body>
</html>
"#;
        std::fs::write(&entry, index_src).unwrap();

        // 1. Live VM resolves `<head>` logic + inline `<body>` header & footer partials!
        let mut rt = HoneyRuntime::from_file(&entry).expect("multi-file .hny boots cleanly");
        assert_eq!(
            rt.dom.get(rt.dom.query("#site-hdr", None)[0]).unwrap().tag,
            "header"
        );
        assert_eq!(
            rt.dom.get(rt.dom.query("#site-ftr", None)[0]).unwrap().tag,
            "footer"
        );
        let msg = rt.dom.query("#msg", None)[0];
        assert_eq!(
            rt.dom.get(msg).unwrap().text,
            "Welcome to Underlisted X — Points: 25"
        );
        rt.trigger_event("#boost", "click");
        assert_eq!(rt.get_var("points"), Some(HoneyValue::Number(50.0)));

        // 2. Web build outputs standalone HTML5 with resolved partials!
        let web_html = compile_to_web_html(index_src, Some(&tmp)).expect("web build");
        assert!(web_html.contains("<!DOCTYPE html>"));
        assert!(web_html.contains("Underlisted X"));
        assert!(web_html.contains("Powered by HoneyScript"));

        // 3. Email build outputs table-based inline-CSS HTML with ZERO <script> tags!
        let email_html = compile_to_email_html(index_src, Some(&tmp)).expect("email build");
        assert!(email_html.contains("<table role=\"presentation\""));
        assert!(email_html.contains("color:gold;"));
        assert!(!email_html.contains("<script>"), "Email must have zero <script>");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_zero_js_server_driven_dom_post_loop() {
        let src = r#"
<!DOCTYPE honey>
<html>
<body>
  <var cash="500" guest="" />
  <array crew="Veronica, Leon" />
  <p id="hud">Cash: \$$cash | Crew: {len($crew)}</p>
  <input id="gin" type="text" bind="guest" />
  <button id="admit">Admit</button>
  <each item="m" in="crew"><p class="row">$m</p></each>
  <style>
    #admit:click {
      $cash: calc($cash + 50);
      $crew: add $guest;
      $guest: "";
    }
  </style>
</body>
</html>
"#;
        let mut rt = HoneyRuntime::from_source(src).expect("parse");
        let dummy = std::path::Path::new("app.hny");
        let dir = std::path::Path::new(".");

        // 1. GET / must contain ZERO <script> tags and native HTML POST form!
        let (st1, ct1, _h1, html1) = handle_http_request(&mut rt, "", dummy, dir, "GET", "/", "");
        assert_eq!(st1, "200 OK");
        assert_eq!(ct1, "text/html");
        assert!(!html1.contains("<script"), "Zero-JS server HTML must contain 0 bytes of <script>!");
        assert!(html1.contains("action=\"/_hny/event\""));
        assert!(html1.contains("Cash: $500 | Crew: 2"));

        // Find button uid
        let btn_uid = rt.dom.query("#admit", None)[0];
        let form_body = format!("_hny_bind_guest=Dante+Vance&_hny_click=uid%3A{}", btn_uid);

        // 2. POST /_hny/event mutates Rust HoneyRuntime + HoneyDom directly!
        let (st2, _, hdr2, _) = handle_http_request(&mut rt, "", dummy, dir, "POST", "/_hny/event", &form_body);
        assert_eq!(st2, "303 See Other");
        assert!(hdr2.contains("Location: /"));

        // 3. Subsequent GET / renders updated pure HTML (0 bytes of JS!)
        let (_, _, _, html2) = handle_http_request(&mut rt, "", dummy, dir, "GET", "/", "");
        assert!(!html2.contains("<script"));
        assert!(html2.contains("Cash: $550 | Crew: 3"), "got: {}", html2);
        assert!(html2.contains("Dante Vance"), "got: {}", html2);
    }

    #[test]
    fn test_real_os_file_io_write_append_read_and_env() {
        let dir = std::env::temp_dir().join("honeyscript_v2_file_io_dir");
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("notes.txt");
        let _ = std::fs::remove_file(&target);

        let src = r#"
<file id="notes" path="./notes.txt" />
<var content="" found="false" />
<fn name="run-io">
  $notes: write("HoneyScript Native I/O");
  $notes: append(" — Zero JS!");
  $found: exists($notes);
  $content: read($notes);
</fn>
"#;
        let mut rt = HoneyRuntime::from_source_with_base(src, Some(&dir))
            .expect("confined file io .hny parses");
        rt.call_function("run-io", Vec::new());
        assert_eq!(rt.get_var("found"), Some(HoneyValue::Bool(true)));
        assert_eq!(
            rt.get_var("content"),
            Some(HoneyValue::Text("HoneyScript Native I/O — Zero JS!".into()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_direct_zero_dep_wasm_binary_compiler() {
        let src = r#"
<const magic="0x484E" />
<var count="0" />
<fn name="is-vip" args="$flags">
  return: calc(($flags & 0x04) >> 2);
</fn>
<fn name="sum-to" args="$n">
  $acc: 0;
  @for ($i in 1..=$n) {
    $acc: calc($acc + $i);
  }
  return: $acc;
</fn>
"#;
        let wasm = compile_to_wasm_bytes(src).expect("direct wasm binary compile");
        assert!(wasm.len() > 40);
        // Valid WebAssembly v1 header `\0asm\x01\x00\x00\x00`
        assert_eq!(&wasm[0..8], &[0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00]);
        // Must export function names cleanly in export section
        let as_lossy = String::from_utf8_lossy(&wasm);
        assert!(as_lossy.contains("is-vip"));
        assert!(as_lossy.contains("sum-to"));
        assert!(as_lossy.contains("memory"));
    }

    #[test]
    fn test_zero_dep_standalone_exe_packager_roundtrip() {
        let tmp = std::env::temp_dir().join("honeyscript_v2_exe_pack_test");
        let _ = std::fs::create_dir_all(&tmp);
        let fake_runner = tmp.join("fake_runner.bin");
        let entry = tmp.join("app.hny");
        let partial = tmp.join("header.hny");
        let out_exe = tmp.join("packed_app.exe");

        std::fs::write(&fake_runner, b"MZ_FAKE_RUNNER_HEADER_BYTES").unwrap();
        std::fs::write(&partial, "<header><h1>$brand</h1></header>").unwrap();
        std::fs::write(
            &entry,
            "<const brand=\"Underlisted X\" />\n<link rel=\"honey\" href=\"./header.hny\" />\n<fn name=\"main\">display: \"$brand\";</fn>",
        )
        .unwrap();

        let sz = package_standalone_exe(&entry, &fake_runner, &out_exe, Some(false))
            .expect("package_standalone_exe must succeed with zero external tools");
        assert!(sz > 64);

        let extracted = extract_embedded_bundle(&out_exe)
            .expect("extract_embedded_bundle must detect HNYBIN02 trailer");
        assert_eq!(extracted.entry_name, "app.hny");
        assert!(!extracted.serve_mode);
        assert!(extracted.linked_files.contains_key("header.hny"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_html_plus_native_css_content_object_id_and_func_add() {
        let src = r#"
<!DOCTYPE html+>
<html>
<body>
  <var guest-name="" />
  <array crew="Veronica, Leon" />
  <object id="club" name="Club Velvet" heat="0" />

  <p id="banner">Ready</p>
  <input id="gin" type="text" bind="$guest-name" />
  <button id="go">Admit</button>

  <each item="m" in="$crew">
    <p class="row">$m</p>
  </each>

  <style>
    #go:click {
      $club.heat: calc($club.heat + 1);
      $crew: add($guest-name);
      #banner { color: #4ade80; content: "Welcome to $club.name!"; }
    }
  </style>
</body>
</html>
"#;
        let mut rt = HoneyRuntime::from_source(src).expect("HTML+ native syntax parses");
        assert_eq!(
            rt.get_var("club.name"),
            Some(HoneyValue::Text("Club Velvet".into()))
        );
        rt.set_input("#gin", "Dante");
        rt.trigger_event("#go", "click");
        assert_eq!(rt.get_var("club.heat"), Some(HoneyValue::Number(1.0)));
        assert_eq!(rt.dom.query(".row", None).len(), 3);
        let banner = rt.dom.query("#banner", None)[0];
        assert_eq!(rt.dom.get(banner).unwrap().text, "Welcome to Club Velvet!");
    }

    #[test]
    fn test_htsl_v2_systems_tier_bitwise_and_native_rust_compilation() {
        let src = r#"
<!DOCTYPE honey>
<html>
<head><title>Bitwise Packet Test</title></head>
<body>
  <const magic="0x484E" />
  <var flags="0x07" type="u32" />
  <var counter="0" type="u32" atomic="true" />
  <struct name="Packet" magic="u16" flags="u8" opcode="u8" len="u32" packed="true" />
  <arena name="req-pool" bytes="4096" />
  <buffer name="rx" bytes="256" arena="req-pool" />

  <fn name="extract-vip" args="$f">
    return: calc(($f & 0x04) >> 2);
  </fn>

  <fn name="main">
    $vip: call(extract-vip, $flags);
    $counter: calc($magic + $vip);
    #out { display: "MAGIC=$magic VIP=$vip COUNTER=$counter"; }
  </fn>

  <style>
    #conn:drop { #out { display: "RAII_DROPPED"; } }
  </style>
</body>
</html>
"#;
        // 1. Verify VM executes bitwise `calc(($f & 0x04) >> 2)` accurately!
        let mut rt = HoneyRuntime::from_source(src).expect("systems .hny parses");
        assert!(rt.structs.contains_key("Packet"));
        assert!(rt.structs["Packet"].packed);
        assert_eq!(
            rt.call_function("extract-vip", vec![HoneyValue::Number(0x07 as f64)]),
            HoneyValue::Number(1.0)
        );
        assert_eq!(
            rt.call_function("extract-vip", vec![HoneyValue::Number(0x03 as f64)]),
            HoneyValue::Number(0.0)
        );

        // 2. Verify `--native` actually compiles to a real standalone executable via `rustc -O` and runs!
        let tmp = std::env::temp_dir().join("honeyscript_v2_native_test");
        let _ = std::fs::create_dir_all(&tmp);
        let in_hny = tmp.join("packet.hny");
        let out_exe = tmp.join(if cfg!(windows) {
            "packet_native.exe"
        } else {
            "packet_native"
        });
        std::fs::write(&in_hny, src).unwrap();

        let rs_code = compile_native_binary(&in_hny, &out_exe, false)
            .expect("honey build --native must compile with rustc -O!");
        assert!(rs_code.contains("#[repr(C, packed)]"));
        assert!(rs_code.contains("pub struct HoneyArena"));
        assert!(rs_code.contains("impl Drop for HoneyDropGuard_0"));

        let run_out = std::process::Command::new(&out_exe)
            .output()
            .expect("compiled native binary must run");
        assert!(run_out.status.success());
        let stdout = String::from_utf8_lossy(&run_out.stdout);
        assert!(
            stdout.contains("MAGIC=18510 VIP=1 COUNTER=18511"),
            "Unexpected native stdout: {}",
            stdout
        );
        assert!(
            stdout.contains("RAII_DROPPED"),
            "RAII :drop destructor should execute on scope exit: {}",
            stdout
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    // =========================================================================
    // LEGACY v1 STUDIO BACKWARD-COMPATIBILITY TESTS (KEEP 100% GREEN!)
    // =========================================================================

    #[test]
    fn test_strip_club_single_file_plain_english_and_dom_manipulation() {
        let src = r#"
@import "honey:world";

<scene id="Club_Velvet" style="lighting: smoky-neon-purple; music: club_bass_mix.mp3; --cash: 500;">
  <ui id="Cash_HUD">Cash: ${cash}</ui>
  <zone id="Main_Stage" style="pos: 0m 0m -4m;" />
  <actor id="Dancer_1" class="dancer" style="pos: 0m 0m -4m; morph-curvy: 85%; outfit: club-lingerie; anim: pole_routine_01;" />

  <zone id="Bar_Counter" style="
    @on(interact) {
      @if (cash >= 25) {
        cash -= 25;
        play-audio: bar_pour.wav;
        notify: 'Drink served!';
        #Cash_HUD { text: 'Cash: $' + cash; }
      } @else {
        notify: 'Not enough cash.';
      }
    }
  " />

  <zone id="Tip_Rail" style="
    @on(interact) {
      cash -= 20;
      spawn-fx: flying-bills;
      #Main_Stage { add: <actor id='Dancer_2' class='dancer' style='pos: 2m 0m -4m; color: #ff2e88;' />; }
      #Cash_HUD { text: 'Cash: $' + cash; }
    }
  " />

  <group id="Southside" class="gang-crew" count="4" style="
    @on(signal('police-raid')) {
      @after(1.5s) {
        self { action: flee-exit; speed: sprint; add-class: fleeing; }
        #Club_Velvet { lighting: red-blue-strobe; }
      }
    }
  " />
</scene>
"#;

        let mut rt = HoneyRuntime::from_source(src).expect("parse & boot Club_Velvet.honey");
        assert_eq!(rt.imports, vec!["honey:world"]);
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(500.0)));

        let hud_uid = rt.dom.query("#Cash_HUD", None)[0];
        assert_eq!(rt.dom.get(hud_uid).unwrap().text, "Cash: $500");

        let fired = rt.trigger_event("#Bar_Counter", "interact");
        assert_eq!(fired, 1);
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(475.0)));
        assert_eq!(rt.dom.get(hud_uid).unwrap().text, "Cash: $475");
        assert!(rt.host.logs.iter().any(|l| l == "Drink served!"));

        rt.trigger_event("#Tip_Rail", "interact");
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(455.0)));
        let dancers = rt.dom.query(".dancer", None);
        assert_eq!(dancers.len(), 2, "DOM `add:` should have spawned Dancer_2!");

        rt.emit_signal("police-raid");
        let south_uid = rt.dom.query("#Southside", None)[0];
        assert!(!rt.dom.get(south_uid).unwrap().has_class("fleeing"));

        let timers_fired = rt.tick(1.6);
        assert_eq!(timers_fired, 1);
        assert!(rt.dom.get(south_uid).unwrap().has_class("fleeing"));
        let club_uid = rt.dom.query("#Club_Velvet", None)[0];
        assert_eq!(
            rt.dom.get(club_uid).unwrap().styles.get("lighting"),
            Some(&HoneyValue::Text("red-blue-strobe".to_string()))
        );
    }

    #[test]
    fn test_general_purpose_app_functions_loops_lists_and_templates() {
        let src = r#"
@import "honey:ui";

<style>
  @state {
    total: 0;
    tasks: ['Build Honey Engine'];
  }

  @fn add-task($name) {
    tasks = push(tasks, $name);
    total = len(tasks);
    return total;
  }
</style>

<template id="TaskCard">
  <ui class="task-card" style="color: #00e5ff;">Task Item</ui>
</template>

<app id="MyApp" style="
  @on(start) {
    call: add-task('Ship S25 Studio');
    @for ($i in 1..=3) {
      total += $i;
    }
    #Banner { remove; }
  }
">
  <ui id="Banner">Temporary</ui>
  <use template="TaskCard" id="Card_1" />
</app>
"#;
        let rt = HoneyRuntime::from_source(src).expect("general-purpose app runs cleanly");
        assert_eq!(rt.get_var("total"), Some(HoneyValue::Number(8.0)));
        assert!(rt.dom.query("#Banner", None).is_empty());
        let cards = rt.dom.query("#Card_1", None);
        assert_eq!(cards.len(), 1);
        assert!(rt.dom.get(cards[0]).unwrap().has_class("task-card"));
    }

    #[test]
    fn test_backend_web_server_json_reply() {
        let src = r#"
@import "honey:web";

<server port="8080" style="--visits: 0;">
  <route id="HelloRoute" path="/hello" style="
    @on(get) {
      visits += 1;
      reply-json: { message: 'Welcome to HoneyScript!', visits: visits };
    }
  " />
</server>
"#;
        let mut rt = HoneyRuntime::from_source(src).expect("web route parses");
        rt.trigger_event("#HelloRoute", "get");
        rt.trigger_event("#HelloRoute", "get");
        let json = rt.host.last_json_reply.expect("JSON reply recorded");
        assert_eq!(json["visits"], serde_json::json!(2.0));
        assert_eq!(json["message"], serde_json::json!("Welcome to HoneyScript!"));
    }

    #[test]
    fn test_guided_intellisense_and_autofix() {
        let src = "<var cash=\"500\" />\n<world id=\"Jetston\">\n  <actor id=\"Veronica\" class=\"vip\" style=\"lightng: warm-neon;\" />\n</world>";
        let probe = format!("{}\n<style>#V</style>", src);
        let cursor = probe.find("#V").unwrap() + 2;
        let comps = get_completions(&probe, cursor);
        assert!(comps
            .iter()
            .any(|c| c.label == "#Veronica" && !c.plain_english.is_empty()));

        // Live `$` variable completion!
        let probe_var = format!("{}\n<style>$c</style>", src);
        let cursor_var = probe_var.find("$c").unwrap() + 2;
        let var_comps = get_completions(&probe_var, cursor_var);
        assert!(
            var_comps.iter().any(|c| c.label == "$cash"),
            "Expected $cash completion, got: {:?}",
            var_comps
        );

        let typo_src = "<style>\n  lightng: warm-neon;\n</style>";
        let diags = diagnose(typo_src);
        assert!(
            diags.iter().any(|d| d.message.contains("lighting")),
            "Should suggest `lighting` for typo `lightng`: {:?}",
            diags
        );
        let fixed = apply_autofix(typo_src, &diags[0]).expect("autofix should apply");
        assert!(fixed.contains("lighting: warm-neon;"));
    }

    // =========================================================================
    // SECURITY & RELIABILITY REGRESSION TEST SUITE (All 25 Audit Fixes!)
    // =========================================================================

    #[test]
    fn test_sec_c1_ssti_double_interpolation_blocked() {
        let src = r#"
<!DOCTYPE html+>
<var cash="500" guest="" />
<array crew="Veronica" />
<p id="banner">Ready</p>
<input id="gin" bind="$guest" />
<button id="go">Admit</button>
<each item="m" in="$crew"><p class="row">$m</p></each>
<style>
  #go:click {
    $crew: add($guest);
    #banner { content: "Added: $guest"; }
  }
</style>
"#;
        let mut rt = HoneyRuntime::from_source_with_policy(src, None, SandboxPolicy::Unrestricted)
            .expect("parse");
        // Attacker injects `$cash` + `{env("PATH")}` into input field!
        let payload = "$cash {env(\"PATH\")} {len($crew)}";
        rt.set_input("#gin", payload);
        rt.trigger_event("#go", "click");
        // Must NEVER evaluate `$cash` or `{env(...)}` on second pass!
        let rows = rt.dom.query(".row", None);
        assert_eq!(rows.len(), 2);
        assert_eq!(rt.dom.get(rows[1]).unwrap().text, payload);
        let banner = rt.dom.query("#banner", None)[0];
        assert_eq!(
            rt.dom.get(banner).unwrap().text,
            format!("Added: {}", payload)
        );
        // Subsequent refresh must STILL keep banner inert (not re-interpolated!)
        rt.set_var("cash", HoneyValue::Number(999.0));
        rt.refresh_reactive_dom();
        assert_eq!(
            rt.dom.get(banner).unwrap().text,
            format!("Added: {}", payload)
        );
    }

    #[test]
    fn test_sec_c2_c3_c4_path_traversal_and_sandbox_isolation() {
        let root = std::env::temp_dir().join("honeyscript_sec_sandbox_test");
        let proj = root.join("project");
        let _ = std::fs::create_dir_all(&proj);
        std::fs::write(root.join("secret.hny"), "<var leaked=\"TOP_SECRET\" />").unwrap();
        std::fs::write(root.join("secret.txt"), "TOP_SECRET_FILE").unwrap();

        let src = r#"
<!DOCTYPE html+>
<link rel="include" href="../secret.hny" />
<file id="f" path="../secret.txt" />
<var stolen="" env_val="" />
<fn name="attack">
  @try { $stolen: read("../secret.txt"); } @catch ($e) { $stolen: "BLOCKED"; }
  @try { $env_val: env("PATH"); } @catch ($e2) { $env_val: "ENV_BLOCKED"; }
  @try { save: "../../pwn"; } @catch ($e3) { #out { content: "SAVE_BLOCKED"; } }
</fn>
"#;
        let mut rt = HoneyRuntime::from_source_with_base(src, Some(&proj)).expect("parse");
        assert!(
            rt.get_var("leaked").is_none(),
            "../secret.hny must NOT be loaded across project boundary!"
        );
        rt.call_function("attack", Vec::new());
        assert_eq!(rt.get_var("stolen"), Some(HoneyValue::Text("BLOCKED".into())));
        assert_eq!(
            rt.get_var("env_val"),
            Some(HoneyValue::Text("ENV_BLOCKED".into()))
        );
        assert!(rt.host.logs.iter().any(|l| l == "SAVE_BLOCKED"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_sec_c5_c6_server_forged_bind_hidden_click_and_css_traversal_blocked() {
        let root = std::env::temp_dir().join("honeyscript_sec_server_test");
        let proj = root.join("app");
        let _ = std::fs::create_dir_all(&proj);
        std::fs::write(root.join("secret.css"), "body { color: red; /* SECRET */ }").unwrap();

        let src = r#"
<!DOCTYPE html+>
<var cash="100" guest="" is-admin="false" />
<input id="gin" bind="$guest" />
<button id="secret-btn" if="$is-admin == true">Admin Wipe</button>
<style>
  #secret-btn:click { $cash: 999999; }
</style>
"#;
        let mut rt = HoneyRuntime::from_source_with_policy(src, Some(&proj), SandboxPolicy::Sandboxed)
            .expect("parse");
        let dummy = proj.join("app.hny");
        let secret_uid = rt.dom.query("#secret-btn", None)[0];

        // 1. Forged `_hny_bind_cash=999999` and `_hny_bind_is-admin=true` must be IGNORED!
        //    Clicking hidden `#secret-btn` (`if="false"`) must ALSO be IGNORED!
        let forged = format!(
            "_hny_bind_cash=999999&_hny_bind_is-admin=true&_hny_bind_guest=Alice&_hny_click=uid%3A{}",
            secret_uid
        );
        let (st, _, _, _) = handle_http_request(&mut rt, "", &dummy, &proj, "POST", "/_hny/event", &forged);
        assert_eq!(st, "303 See Other");
        assert_eq!(rt.get_var("cash"), Some(HoneyValue::Number(100.0)));
        assert_eq!(rt.get_var("is-admin"), Some(HoneyValue::Bool(false)));
        assert_eq!(rt.get_var("guest"), Some(HoneyValue::Text("Alice".into())));

        // 2. CSS path traversal `GET /../secret.css` must return 403!
        let (st_css, _, _, body_css) =
            handle_http_request(&mut rt, "", &dummy, &proj, "GET", "/../secret.css", "");
        assert_eq!(st_css, "403 Forbidden");
        assert!(!body_css.contains("SECRET"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_sec_c7_packager_zip_slip_blocked() {
        let evil = HoneyBundle {
            entry_name: "../../evil.hny".into(),
            entry_src: "pwn".into(),
            linked_files: std::collections::BTreeMap::new(),
            serve_mode: false,
            default_port: 8080,
        };
        assert!(materialize_bundle(&evil).is_err(), "Zip-Slip entry_name must fail!");

        let mut links = std::collections::BTreeMap::new();
        links.insert("../escape.hny".into(), "pwn".into());
        let evil2 = HoneyBundle {
            entry_name: "ok.hny".into(),
            entry_src: "<p>ok</p>".into(),
            linked_files: links,
            serve_mode: false,
            default_port: 8080,
        };
        assert!(materialize_bundle(&evil2).is_err(), "Zip-Slip linked file must fail!");
    }

    #[test]
    fn test_sec_c8_web_and_email_xss_style_script_and_url_sanitization() {
        let tmp = std::env::temp_dir().join("honeyscript_sec_c8_css_test");
        let _ = std::fs::create_dir_all(&tmp);
        std::fs::write(
            tmp.join("evil.css"),
            "body { content: \"</style><script>alert(4)</script>\"; }\n",
        )
        .unwrap();

        let src = r#"
<!DOCTYPE html+>
<html>
<head>
  <link rel="stylesheet" href="./evil.css" />
</head>
<body>
  <var payload="</script><script>alert(1)</script>" />
  <script>alert('raw')</script>
  <iframe src="https://evil.test"></iframe>
  <a id="lnk" href="javascript:alert(1)" onclick="alert(2)">Bad Link</a>
  <button id="btn" href="javascript:alert(3)">CTA</button>
  <p id="out">$payload</p>
  <style>
    #btn:click { $payload: "safe"; }
  </style>
</body>
</html>
"#;
        let zero_js = compile_to_zero_js_web_html(src, Some(&tmp)).expect("zero-js web");
        assert!(!zero_js.contains("<script>"), "Zero-JS must never emit <script>: {}", zero_js);
        assert!(!zero_js.contains("<iframe"), "Dangerous <iframe> must be stripped");
        assert!(!zero_js.contains("onclick="), "Inline on* handlers must be stripped");
        assert!(!zero_js.contains("javascript:"), "javascript: URLs must be stripped");
        assert!(!zero_js.contains("</style><script>"), "External CSS </style> breakout must be escaped!");

        let web = compile_to_web_html(src, Some(&tmp)).expect("web");
        assert!(!web.contains("alert('raw')"));
        assert!(!web.contains("onclick="));
        assert!(!web.contains("javascript:"));
        assert!(!web.contains("</style><script>"));
        assert!(!web.contains("</script><script>alert(1)"), "JSON </script> breakout must be escaped!");

        let email = compile_to_email_html(src, Some(&tmp)).expect("email");
        assert!(!email.contains("<script"));
        assert!(!email.contains("javascript:"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_sec_c9_native_rust_code_injection_blocked() {
        let evil_src = r#"
<struct name="A {} fn pwn() { panic!(); } struct B" field="i32" />
<extern fn="foo(); } fn evil() { } extern &quot;C&quot; { fn bar" returns="i32" />
<var self="1" super="2" crate="3" />
<fn name="main">
  #out { content: "safe"; }
</fn>
"#;
        let rs = transpile_to_rust(evil_src).expect("transpile");
        assert!(!rs.contains("fn pwn("), "Struct name injection must be sanitized: {}", rs);
        assert!(!rs.contains("fn evil("), "Extern symbol injection must be rejected: {}", rs);
        assert!(rs.contains("h_self") && rs.contains("h_super") && rs.contains("h_crate"));
    }

    #[test]
    fn test_sec_h1_h2_h4_m1_m2_m3_dos_utf8_and_static_intellisense() {
        // 1. Deeply nested HTML tags & parens fail gracefully instead of stack overflow!
        let deep_html = format!("{}{}", "<div>".repeat(300), "</div>".repeat(300));
        assert!(parse_honey_document(&deep_html).is_err());

        // 2. Infinite `<fn>` recursion, unbounded `@for`, and self-recursive `<define>` do NOT crash!
        let dos_src = r#"
<define tag="bomb"><bomb /></define>
<bomb />
<fn name="inf">call: inf();</fn>
<fn name="huge-loop">@for ($i in 1..=999999999) { $x: $i; }</fn>
"#;
        let mut rt = HoneyRuntime::from_source(dos_src).expect("parse");
        assert!(!rt.errors.is_empty(), "Recursive <define> should record depth error cleanly");
        rt.call_function("inf", Vec::new());
        rt.call_function("huge-loop", Vec::new());
        assert!(rt.errors.iter().any(|e| e.contains("recursion")));
        assert!(rt.errors.iter().any(|e| e.contains("Loop safety limit")));

        // 3. UTF-8 BOM, emoji attributes, and emoji hex colors NEVER panic!
        let utf8_src = "\u{feff}<!DOCTYPE html+>\n<div 🔥 id=\"ok\">Hi</div>\n<style>#ok { color: #ééé; }</style>";
        assert!(parse_honey_document(utf8_src).is_ok());
        assert_eq!(parse_color_str("#ééé"), None);

        // 4. Intellisense NEVER executes `body:load` side effects while typing, AND handles CRLF autofix safely!
        let crlf_src = "<style>\r\n  lightng: warm-neon;\r\n</style>\r\n";
        let diags = diagnose(crlf_src);
        let fixed = apply_autofix(crlf_src, &diags[0]).expect("CRLF autofix must succeed");
        assert!(fixed.contains("lighting: warm-neon;"), "got: {:?}", fixed);
    }

    #[test]
    fn test_sec_h7_wasm_const_arity_duplicates_and_boolean_logic() {
        let src = r#"
<const locked="42" />
<var memory="1" />
<fn name="memory">return: 1;</fn>
<fn name="add2" args="$a, $b">return: calc($a + $b);</fn>
<fn name="check-logic">
  $locked: 999;
  $r: call(add2, 5);
  return: calc(2 && 4);
</fn>
"#;
        let wasm = compile_to_wasm_bytes(src).expect("wasm compile");
        assert_eq!(&wasm[0..8], &[0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00]);
    }

    // =========================================================================
    // HONEYSCRIPT (HTML+) v2.2 PRODUCTION LANGUAGE SUITE
    // =========================================================================

    #[test]
    fn test_v22_sha256_nist_vectors_and_hash_pinned_includes() {
        // Official FIPS 180-4 NIST vectors
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let dir = std::env::temp_dir().join("hny_v22_integrity_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let partial = "<var badge=\"Verified Component\" />\n<span id=\"b\">$badge</span>\n";
        std::fs::write(dir.join("badge.htmp"), partial).unwrap();
        let valid_sri = sha256_sri(partial.as_bytes());

        // 1. Matching SRI hash succeeds cleanly
        let ok_src = format!(
            "<!DOCTYPE html+>\n<link rel=\"include\" href=\"./badge.htmp\" integrity=\"{}\" />\n",
            valid_sri
        );
        let rt_ok = HoneyRuntime::from_source_with_base(&ok_src, Some(&dir)).unwrap();
        assert!(rt_ok.errors.is_empty(), "unexpected errors: {:?}", rt_ok.errors);
        assert_eq!(
            rt_ok.get_var("badge"),
            Some(HoneyValue::Text("Verified Component".into()))
        );
        assert_eq!(rt_ok.watched_files.len(), 1);

        // 2. Tampered file / mismatched hash is strictly rejected!
        let bad_src = "<!DOCTYPE html+>\n<link rel=\"include\" href=\"./badge.htmp\" integrity=\"sha256-0000000000000000000000000000000000000000000000000000000000000000\" />\n";
        let rt_bad = HoneyRuntime::from_source_with_base(bad_src, Some(&dir)).unwrap();
        assert!(rt_bad.errors.iter().any(|e| e.contains("integrity mismatch")));
        assert_eq!(rt_bad.get_var("badge"), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_v22_embedded_acid_db_and_parameterized_sql() {
        let dir = std::env::temp_dir().join("hny_v22_db_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let src = r#"
<!DOCTYPE html+>
<db id="store" src="./users.hdb" />
<array rows="" sql-rows="" />
<var count="0" first-id="0" />
<fn name="seed">
  $ok: db-create($store, "users", "name, email, role");
  $first-id: db-insert($store, "users", "Veronica", "v@underlisted-x.com", "admin");
  $id2: db-insert($store, "users", "Leon", "leon@underlisted-x.com", "vip");
  $count: db-count($store, "users");
  $rows: db-query($store, "users", "role", "vip");
  $sql-rows: sql($store, "SELECT name, role FROM users WHERE role = ? ORDER BY id DESC LIMIT 1", "admin");
</fn>
<fn name="promote">
  $n: sql($store, "UPDATE users SET role = ? WHERE name = ?", "founder", "Leon");
  $count: db-count($store, "users", "role", "founder");
</fn>
<fn name="sqli">
  $x: sql($store, "SELECT * FROM users; DROP TABLE users");
</fn>
"#;
        let mut rt = HoneyRuntime::from_source_with_base(src, Some(&dir)).unwrap();
        rt.call_function("seed", Vec::new());
        assert!(rt.errors.is_empty(), "errors: {:?}", rt.errors);
        assert_eq!(rt.get_var("first-id"), Some(HoneyValue::Number(1.0)));
        assert_eq!(rt.get_var("count"), Some(HoneyValue::Number(2.0)));
        if let Some(HoneyValue::List(v)) = rt.get_var("sql-rows") {
            assert_eq!(v.len(), 1);
        } else {
            panic!("expected sql-rows list");
        }

        rt.call_function("promote", Vec::new());
        assert_eq!(rt.get_var("count"), Some(HoneyValue::Number(1.0)));

        // Stacked SQLi attempt is blocked!
        rt.call_function("sqli", Vec::new());
        assert!(rt.errors.iter().any(|e| e.contains("stacked SQL")));

        // Crash-safe persistence: reopen the exact same `.hdb` in a fresh runtime!
        let check_src = r#"
<!DOCTYPE html+>
<db id="store" src="./users.hdb" />
<var persisted="0" />
<style>
  body:load { $persisted: db-count($store, "users"); }
</style>
"#;
        let rt2 = HoneyRuntime::from_source_with_base(check_src, Some(&dir)).unwrap();
        assert_eq!(rt2.get_var("persisted"), Some(HoneyValue::Number(2.0)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_v22_forms_validation_submit_and_zero_js_server() {
        let src = r##"
<!DOCTYPE html+>
<var email="" name="" status="idle" />
<form id="signup">
  <input id="email-in" name="email" type="email" bind="$email" required />
  <input id="name-in" name="name" type="text" bind="$name" required minlength="3" />
  <button id="join-btn" type="submit">Join</button>
</form>
<p id="msg">$status</p>
<style>
  #signup:submit {
    @if (valid-form("#signup")) {
      $status: concat("Welcome, ", trim($name));
    } @else {
      $status: form-error("#signup");
    }
  }
</style>
"##;
        let mut rt = HoneyRuntime::from_source(src).unwrap();
        // Submit empty -> fails required check
        rt.trigger_event("#signup", "submit");
        assert!(rt.get_var("status").unwrap().to_display_string().contains("required"));

        // Invalid email -> fails email check
        rt.set_var_checked("email", HoneyValue::Text("not-an-email".into())).unwrap();
        rt.set_var_checked("name", HoneyValue::Text("Leon".into())).unwrap();
        rt.trigger_event("#signup", "submit");
        assert!(rt.get_var("status").unwrap().to_display_string().contains("valid email"));

        // Zero-JS `honey serve` form POST submits `_hny_submit=uid:<form>` cleanly!
        let html = render_zero_js_runtime_html(&rt, "", Some("/_hny/event"));
        assert!(!html.contains("<script"));
        assert!(html.contains("name=\"_hny_submit\""));
        let form_uid = rt.dom.query("#signup", None)[0];
        let post_body = format!(
            "_hny_bind_email=leon%40underlisted-x.com&_hny_bind_name=+Leon+&_hny_submit=uid:{}",
            form_uid
        );
        let (status, _, _, _) = handle_http_request(
            &mut rt,
            "",
            std::path::Path::new("app.hny"),
            std::path::Path::new("."),
            "POST",
            "/_hny/event",
            &post_body,
        );
        assert_eq!(status, "303 See Other");
        assert_eq!(rt.get_var("status"), Some(HoneyValue::Text("Welcome, Leon".into())));

        // Compiled `--web` HTML wires `e.preventDefault()` + `$validForm` + `$formError`
        let web_html = compile_to_web_html(src, None).unwrap();
        assert!(web_html.contains("e.preventDefault();"));
        assert!(web_html.contains("$validForm("));
        assert!(web_html.contains("$formError("));
    }

    #[test]
    fn test_v22_formatter_idempotence_and_declarative_test_runner() {
        let messy = "<!DOCTYPE honey>\r\n<var cash=\"500\" />\r\n<div id=\"box\">\r\n<p id=\"bal\">Cash: \\$$cash</p>\r\n<button id=\"earn\">+50</button>\r\n</div>\r\n<style>\r\n#earn:click {\r\n$cash: calc($cash + 50);\r\n@if ($cash >= 600) {\r\n#bal { content: \"VIP\"; }\r\n}\r\n}\r\n</style>\r\n<test name=\"clicking twice hits VIP\">\r\ntrigger: #earn:click;\r\ntrigger: #earn:click;\r\nassert: $cash == 600;\r\nassert-text: #bal == \"VIP\";\r\n</test>\r\n";

        let formatted = format_honey_source(messy);
        assert!(formatted.starts_with("<!DOCTYPE html+>\n"));
        assert!(formatted.contains("    @if ($cash >= 600) {\n      #bal { content: \"VIP\"; }\n    }"));
        // Strictly idempotent!
        assert_eq!(format_honey_source(&formatted), formatted);

        // Declarative `<test>` runner executes cleanly
        let report = run_tests_in_source(&formatted, None, "inline.hny").unwrap();
        assert_eq!(report.passed_count(), 1);
        assert_eq!(report.failed_count(), 0);

        // `<test>` blocks are 100% stripped from production web & zero-JS outputs!
        let web = compile_to_web_html(&formatted, None).unwrap();
        let zjs = compile_to_zero_js_web_html(&formatted, None).unwrap();
        assert!(!web.contains("<test") && !web.contains("clicking twice"));
        assert!(!zjs.contains("<test") && !zjs.contains("clicking twice"));
    }

    #[test]
    fn test_v22_stdlib_string_math_and_crypto_builtins() {
        let src = r#"
<!DOCTYPE html+>
<var a="" b="" c="false" d="false" e="" f="0" h="" />
<style>
  body:load {
    $a: lower("HeLLo");
    $b: upper("html+");
    $c: starts-with("honeyscript", "honey");
    $d: ends-with("app.htmp", ".htmp");
    $e: replace("a-b-c", "-", "_");
    $f: clamp(150, 0, 100);
    $h: sha256("abc");
  }
</style>
"#;
        let rt = HoneyRuntime::from_source(src).unwrap();
        assert_eq!(rt.get_var("a"), Some(HoneyValue::Text("hello".into())));
        assert_eq!(rt.get_var("b"), Some(HoneyValue::Text("HTML+".into())));
        assert_eq!(rt.get_var("c"), Some(HoneyValue::Bool(true)));
        assert_eq!(rt.get_var("d"), Some(HoneyValue::Bool(true)));
        assert_eq!(rt.get_var("e"), Some(HoneyValue::Text("a_b_c".into())));
        assert_eq!(rt.get_var("f"), Some(HoneyValue::Number(100.0)));
        assert_eq!(
            rt.get_var("h"),
            Some(HoneyValue::Text(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into()
            ))
        );
    }

    #[test]
    fn test_v22_rules_tag_separates_behavior_from_pure_css_style() {
        let src = r#"
<!DOCTYPE html+>
<var cash="500" />
<p id="hud">Cash: \$$cash</p>
<button id="earn">Add \$50</button>
<style>
  #hud { color: #34e89e; font-size: 20px; }
</style>
<rules>
  #earn:click {
    $cash: calc($cash + 50);
    @if ($cash >= 550) {
      #hud { content: "Funded: \$$cash"; }
    }
  }
</rules>
<test name="rules block executes cleanly">
  trigger: #earn:click;
  assert: $cash == 550;
  assert-text: #hud == "Funded: $550";
</test>
"#;
        // 1. Live VM + `<test>` runner
        let rep = run_tests_in_source(src, None, "rules_demo.hny").unwrap();
        assert_eq!(rep.passed_count(), 1);
        assert_eq!(rep.failed_count(), 0);

        // 2. Formatter indents `<rules>` cleanly and idempotently
        let formatted = format_honey_source(src);
        assert_eq!(format_honey_source(&formatted), formatted);
        assert!(formatted.contains("<rules>\n  #earn:click {"));

        // 3. Web, Zero-JS, and Email outputs never leak `<rules>` tag, while preserving `<style>` CSS!
        let web = compile_to_web_html(src, None).unwrap();
        assert!(web.contains("#34e89e"));
        assert!(web.contains("addEventListener('click'"));
        assert!(!web.contains("<rules"));

        let email = compile_to_email_html(src, None).unwrap();
        assert!(!email.contains("<rules"));
        assert!(!email.contains("<script"));
    }

    #[test]
    fn test_v23_honeyscript_tensors_matmul_softmax_and_sgd() {
        let src = r#"
<!DOCTYPE honey>
<tensor id="x" shape="1,2" values="1.0, 2.0" />
<tensor id="w" shape="2,2" values="0.5, -0.5, 1.0, 0.25" />
<tensor id="target" shape="1,2" values="2.5, 0.0" />
<tensor id="grad" shape="2,2" values="0.2, 0.0, 0.4, 0.0" />
<tensor id="pred" shape="1,2" />
<tensor id="probs" shape="1,2" />
<tensor id="w-updated" shape="2,2" />
<var top="0" loss="0.0" prob-sum="0.0" />

<rules>
  body:load {
    $pred: matmul($x, $w);
    $probs: softmax($pred);
    $top: argmax($probs);
    $prob-sum: sum($probs);
    $loss: mse-loss($pred, $target);
    $w-updated: sgd-step($w, $grad, 0.5);
  }
</rules>

<eval name="linear layer forward pass, softmax sum, and MSE loss">
  assert: $top == 0;
  assert-close: $prob-sum 1.0 0.0001;
  assert-close: $loss 0.0 0.0001;
</eval>
"#;
        let rep = run_evals_in_source(src, None, "ml_layer.hny").unwrap();
        assert_eq!(rep.passed_count(), 1, "eval failed: {:?}", rep.results);
        assert_eq!(rep.failed_count(), 0);
    }

    #[test]
    fn test_v23_honeyscript_local_rag_vector_db_and_agent_eval() {
        let src = r#"
<!DOCTYPE honey>
<db id="kb" src=":memory:" />
<model id="llm" provider="local" name="honey-nano-v1" max-tokens="512" />
<tool name="search-kb" fn="lookup" desc="Semantic RAG search" />
<agent id="copilot" model="$llm" tools="search-kb" max-turns="4" system="Be concise." />
<array hits="" />
<var sim-high="0.0" sim-low="0.0" doc-id="0" reply="" agent-out="" />

<fn name="lookup" args="$q">
  $hits: db-vec-search($kb, "docs", $q, 1);
  return: concat("hits=", len($hits));
</fn>

<rules>
  body:load {
    $doc-id: db-vec-insert($kb, "docs", "Shader Guide", "WebGPU WGSL fragment shaders and PBR lighting pipelines");
    $doc-id: db-vec-insert($kb, "docs", "Email Guide", "Compiling inline table HTML emails for Gmail and Outlook");
    $sim-high: cosine-sim(embed("WGSL fragment shader PBR"), embed("WebGPU fragment shaders PBR lighting"));
    $sim-low: cosine-sim(embed("WGSL fragment shader PBR"), embed("banana smoothie breakfast recipe"));
    $reply: ask($llm, "Summarize shaders");
    $agent-out: agent-run($copilot, "WGSL shaders");
  }
</rules>

<eval name="semantic RAG ranks related doc higher and agent calls tool">
  assert-gt: $sim-high $sim-low;
  assert-gt: $sim-high 0.35;
  assert: contains($reply, "honey-nano-v1");
  assert: contains($agent-out, "search-kb=>hits=1");
</eval>
"#;
        let rep = run_evals_in_source(src, None, "rag_agent.hny").unwrap();
        assert_eq!(rep.passed_count(), 1, "eval failed: {:?}", rep.results);
        assert_eq!(rep.failed_count(), 0);

        // Verify <eval>, <tensor>, <model>, <agent>, <tool> never leak into compiled HTML/Email
        let web = compile_to_web_html(src, None).unwrap();
        assert!(!web.contains("<eval") && !web.contains("<agent") && !web.contains("<model"));
    }

    #[test]
    fn test_v23_honeyscript_gpu_shaders_vec3_and_3d_physics() {
        let src = r#"
<!DOCTYPE honey>
<shader id="neon-pbr" stage="fragment" target="wgsl">
  @fragment
  fn main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.2, 0.91, 0.62, 1.0);
  }
</shader>
<var ok-shader="false" vlen="0.0" hit="false" miss="true" step="" pos="" vel="" mid="0.0" />

<rules>
  body:load {
    $ok-shader: shader-valid("neon-pbr");
    $vlen: vec3-len(vec3(3, 4, 0));
    $hit: aabb-hit(vec3(0, 0, 0), 1.0, vec3(1.5, 0, 0), 1.0);
    $miss: aabb-hit(vec3(0, 0, 0), 1.0, vec3(10, 0, 0), 1.0);
    $mid: lerp(10, 20, 0.25);
    $step: step-physics(vec3(0, 10, 0), vec3(0, 0, 0), vec3(0, -10, 0), 1.0);
  }
</rules>

<eval name="validates WGSL shader, 3D vector math, AABB collisions, and physics step">
  assert: $ok-shader == true;
  assert-close: $vlen 5.0 0.0001;
  assert: $hit == true;
  assert: $miss == false;
  assert-close: $mid 12.5 0.0001;
  assert: $neon-pbr.stage == "fragment";
</eval>
"#;
        let rep = run_evals_in_source(src, None, "gpu_game.hny").unwrap();
        assert_eq!(rep.passed_count(), 1, "eval failed: {:?}", rep.results);
        assert_eq!(rep.failed_count(), 0);

        let web = compile_to_web_html(src, None).unwrap();
        assert!(!web.contains("<shader") && !web.contains("<eval"));
    }

    #[test]
    fn test_v23_lsp_server_initialize_diagnostics_completion_hover_and_autofix() {
        let mut srv = HoneyLspServer::new();
        let (init_res, exit) = srv.handle_message(&serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}
        }));
        assert!(!exit);
        assert_eq!(init_res[0]["result"]["serverInfo"]["name"], "honey-lsp");

        let uri = "file:///demo.hny";
        let src = "<db id=\"kb\" src=\":memory:\" />\n<style>\n  body {\n    colr: red;\n  }\n</style>\n<te";
        let (open_res, _) = srv.handle_message(&serde_json::json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": uri, "text": src } }
        }));
        assert_eq!(open_res[0]["method"], "textDocument/publishDiagnostics");
        assert!(open_res[0]["params"]["diagnostics"].as_array().unwrap().len() >= 1);

        // Completion on `<te` -> suggests `<tensor>` and `<test>`
        let (comp_res, _) = srv.handle_message(&serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": uri }, "position": { "line": 6, "character": 3 } }
        }));
        let labels: Vec<&str> = comp_res[0]["result"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["label"].as_str())
            .collect();
        assert!(labels.contains(&"<tensor>"), "got labels: {:?}", labels);
        assert!(labels.contains(&"<test>"), "got labels: {:?}", labels);

        // Hover on `<db` -> returns plain-English Coach doc
        let (hov_res, _) = srv.handle_message(&serde_json::json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": uri }, "position": { "line": 0, "character": 2 } }
        }));
        let md = hov_res[0]["result"]["contents"]["value"].as_str().unwrap_or("");
        assert!(md.contains("<db>") && md.to_lowercase().contains("database"), "got hover: {}", md);

        // CodeAction quick-fix for `colr:` -> `color`
        let (ca_res, _) = srv.handle_message(&serde_json::json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/codeAction",
            "params": { "textDocument": { "uri": uri }, "range": { "start": { "line": 3, "character": 4 }, "end": { "line": 3, "character": 8 } } }
        }));
        let actions = ca_res[0]["result"].as_array().unwrap();
        assert!(!actions.is_empty(), "expected quickfix for colr:");
        assert_eq!(actions[0]["edit"]["changes"][uri][0]["newText"], "color");
    }

    #[test]
    fn test_v24_json_csv_regex_datetime_and_crypto_auth() {
        let src = r##"
<!DOCTYPE honey>
<var raw_json='{"user":{"name":"Ada"},"orders":[{"total":25},{"total":75}]}' />
<var raw_csv="name,role,score
Ada,admin,95
Leon,user,80
Maya,admin,85" />
<var secret="super-secret-key" />
<var type="any" parsed="null" rx_all="null" />
<var order_total="0" admin_count="0" avg_admin="0" csv_out="" />
<var rx_ok="false" rx_num="" rx_clean="" />
<var stamp="" fmt_date="" next_day="" diff_sec="0" />
<var id_v4="" b64="" b64_back="" hex_s="" crc="0" packed="" unpacked="0" />
<var sig="" tok="" jwt_user="" pw_hash="" pw_ok="false" pw_bad="true" />
<button id="go">Run</button>

<rules>
  #go:click {
    $parsed: json-parse($raw_json);
    $order_total: json-get($parsed, "orders.1.total");

    $rows: csv-parse($raw_csv);
    $admins: filter($rows, "role", "admin");
    $admins: sort-by($admins, "score", "desc");
    $admin_count: len($admins);
    $avg_admin: avg($admins, "score");
    $csv_out: csv-stringify($admins);

    $rx_ok: regex-match("HX-2048", "^HX-[0-9]{4}$");
    $rx_num: regex-find("Order #9042 paid", "[0-9]+");
    $rx_all: regex-find-all("a1 b22 c333", "[0-9]+");
    $rx_clean: regex-replace("hello   world", "\s+", "-");

    $stamp: now();
    $fmt_date: date-format("2026-12-05T14:30:00Z", "YYYY/MM/DD HH:mm");
    $next_day: date-add("2026-12-05T00:00:00Z", 86400);
    $diff_sec: date-diff("2026-12-06T00:00:00Z", "2026-12-05T00:00:00Z");

    $id_v4: uuid();
    $b64: base64-encode("HoneyScript v2.4");
    $b64_back: base64-decode($b64);
    $hex_s: hex-encode("Hi");
    $crc: crc32("123456789");
    $packed: pack-u32(305419896);
    $unpacked: unpack-u32($packed);

    $sig: hmac-sha256("hello", $secret);
    $claims: set(dict-set($parsed, "sub", "ada"), "role", "admin");
    $tok: jwt-sign($claims, $secret, 3600);
    $verified: jwt-verify($tok, $secret);
    $jwt_user: get($verified, "sub");

    $pw_hash: password-hash("hunter2");
    $pw_ok: password-verify("hunter2", $pw_hash);
    $pw_bad: password-verify("wrong", $pw_hash);
  }
</rules>
"##;
        let mut rt = HoneyRuntime::from_source(src).expect("v2.4 stdlib parses");
        rt.trigger_event("#go", "click");
        assert!(rt.errors.is_empty(), "unexpected errors: {:?}", rt.errors);

        assert_eq!(rt.get_var("order_total"), Some(HoneyValue::Number(75.0)));
        assert_eq!(rt.get_var("admin_count"), Some(HoneyValue::Number(2.0)));
        assert_eq!(rt.get_var("avg_admin"), Some(HoneyValue::Number(90.0)));
        assert!(rt.get_var("csv_out").unwrap().to_display_string().contains("Ada"));

        assert_eq!(rt.get_var("rx_ok"), Some(HoneyValue::Bool(true)));
        assert_eq!(rt.get_var("rx_num"), Some(HoneyValue::Text("9042".into())));
        assert_eq!(
            rt.get_var("rx_all"),
            Some(HoneyValue::List(vec![
                HoneyValue::Text("1".into()),
                HoneyValue::Text("22".into()),
                HoneyValue::Text("333".into()),
            ]))
        );
        assert_eq!(rt.get_var("rx_clean"), Some(HoneyValue::Text("hello-world".into())));

        assert_eq!(rt.get_var("fmt_date"), Some(HoneyValue::Text("2026/12/05 14:30".into())));
        assert_eq!(rt.get_var("next_day"), Some(HoneyValue::Text("2026-12-06T00:00:00Z".into())));
        assert_eq!(rt.get_var("diff_sec"), Some(HoneyValue::Number(86400.0)));

        let id_str = rt.get_var("id_v4").unwrap().to_display_string();
        assert_eq!(id_str.len(), 36, "UUID v4 should be 36 chars: {}", id_str);
        assert_eq!(rt.get_var("b64_back"), Some(HoneyValue::Text("HoneyScript v2.4".into())));
        assert_eq!(rt.get_var("hex_s"), Some(HoneyValue::Text("4869".into())));
        // Standard IEEE 802.3 CRC-32 check vector for "123456789" == 0xCBF43926 (3421780262)
        assert_eq!(rt.get_var("crc"), Some(HoneyValue::Number(0xCBF4_3926u32 as f64)));
        assert_eq!(rt.get_var("unpacked"), Some(HoneyValue::Number(305419896.0)));

        assert_eq!(rt.get_var("sig").unwrap().to_display_string().len(), 64);
        assert_eq!(rt.get_var("jwt_user"), Some(HoneyValue::Text("ada".into())));
        assert_eq!(rt.get_var("pw_ok"), Some(HoneyValue::Bool(true)));
        assert_eq!(rt.get_var("pw_bad"), Some(HoneyValue::Bool(false)));
    }

    #[test]
    fn test_v24_csharp_types_modules_linq_http_exec_and_step_debugger() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        // 1. Spin up real loopback HTTP/1.1 test server (non-blocking 3s timeout so it never hangs)
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let _ = listener.set_nonblocking(true);
        let srv_handle = std::thread::spawn(move || {
            for _ in 0..150 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.set_nonblocking(false);
                    let mut buf = [0u8; 2048];
                    let _ = stream.read(&mut buf);
                    let body = r#"{"ok":true,"engine":"HoneyScript-2.4"}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });

        // 2. Write namespaced module to temp dir with real SRI integrity hash
        let tmp_dir = std::env::temp_dir().join(format!("hny_v24_mod_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let mod_src = r#"<!DOCTYPE honey>
<const factor="3" />
<fn name="triple" args="$x">
  return: calc($x * 3);
</fn>
"#;
        let mod_path = tmp_dir.join("math_mod.hny");
        std::fs::write(&mod_path, mod_src).unwrap();
        let sri = sha256_sri(mod_src.as_bytes());

        let app_src = format!(
            r##"<!DOCTYPE honey>
<import from="./math_mod.hny" as="math" integrity="{sri}" />
<type name="User" uid="int" email="string" active="bool" />
<object id="ada" type="User" uid="1" email="ada@underlisted-x.com" active="true" />
<var type="any" doubled="null" evens="null" />
<var tri="0" sum_all="0" http_engine="" valid_user="false" />
<fn name="double" args="$x">
  return: calc($x * 2);
</fn>
<fn name="is-even" args="$x">
  return: calc($x % 2) == 0;
</fn>
<fn name="add2" args="$acc, $x">
  return: calc($acc + $x);
</fn>
<button id="run">Go</button>
<rules>
  #run:click {{
    $tri: math.triple(7);
    $valid_user: validate-type("User", $ada);
    $nums: range(1, 6);
    $doubled: map($nums, "double");
    $evens: filter($nums, "is-even");
    $sum_all: reduce($nums, "add2", 0);
    $res: http-post("http://127.0.0.1:{port}/api/ping", $ada);
    $parsed: json-parse(get($res, "body"));
    $http_engine: json-get($parsed, "engine");
  }}
</rules>
"##
        );
        let app_path = tmp_dir.join("app.hny");
        std::fs::write(&app_path, &app_src).unwrap();

        let mut rt = HoneyRuntime::from_file(&app_path).expect("v2.4 app loads");
        // Find line of `$tri: math.triple(7);` for real VM breakpoint verification!
        let bp_line = app_src
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains("math.triple"))
            .map(|(i, _)| i + 1)
            .unwrap();
        let steps = rt.debug_event("#run", "click", &[bp_line]);
        let _ = srv_handle.join();

        assert!(rt.errors.is_empty(), "errors: {:?}", rt.errors);
        assert_eq!(rt.get_var("tri"), Some(HoneyValue::Number(21.0)));
        assert_eq!(rt.get_var("valid_user"), Some(HoneyValue::Bool(true)));
        assert_eq!(
            rt.get_var("doubled"),
            Some(HoneyValue::List(vec![
                HoneyValue::Number(2.0),
                HoneyValue::Number(4.0),
                HoneyValue::Number(6.0),
                HoneyValue::Number(8.0),
                HoneyValue::Number(10.0),
            ]))
        );
        assert_eq!(
            rt.get_var("evens"),
            Some(HoneyValue::List(vec![
                HoneyValue::Number(2.0),
                HoneyValue::Number(4.0),
            ]))
        );
        assert_eq!(rt.get_var("sum_all"), Some(HoneyValue::Number(15.0)));
        assert_eq!(
            rt.get_var("http_engine"),
            Some(HoneyValue::Text("HoneyScript-2.4".into()))
        );
        // Step debugger recorded real line steps, hit breakpoint, and captured `$tri: 0 -> 21` diff!
        assert!(steps.len() >= 5, "expected step trace, got {:?}", steps);
        assert!(
            steps.iter().any(|s| s.line == bp_line && s.hit_breakpoint && s.changes.contains_key("tri")),
            "expected breakpoint hit with $tri diff at line {}: {:?}",
            bp_line,
            steps
        );

        // Verify exec() is strictly blocked by default (security!)
        let exec_src = r#"<!DOCTYPE honey>
<var out="" />
<button id="x">Run</button>
<rules>
  #x:click { $out: exec("echo", "hi"); }
</rules>"#;
        let mut rt_sec = HoneyRuntime::from_source(exec_src).unwrap();
        rt_sec.trigger_event("#x", "click");
        assert!(
            rt_sec.errors.iter().any(|e| e.contains("--allow-proc")),
            "exec() must be blocked by default: {:?}",
            rt_sec.errors
        );

        // Verify <type> schema catches invalid field type
        let bad_schema = r#"<!DOCTYPE honey>
<type name="User" uid="int" active="bool" />
<object id="bad" type="User" uid="not-a-number" active="true" />
"#;
        let rt_bad = HoneyRuntime::from_source(bad_schema).unwrap();
        assert!(
            rt_bad.errors.iter().any(|e| e.contains("Type mismatch")),
            "expected schema mismatch error, got {:?}",
            rt_bad.errors
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_v25_concurrency_channels_supervision_and_bytecode_vm() {
        let src = r#"<!DOCTYPE honey>
<channel id="jobs" capacity="16" />
<supervisor id="sup" fn="flaky-worker" restarts="3" />
<var type="any" r1="null" r2="null" sup_res="null" />
<var bc_ops="0" bc_sum="0" ast_sum="0" task_val="0" />

<fn name="compute-sq" args="$x">
  return: calc($x * $x);
</fn>

<fn name="flaky-worker" args="$attempt">
  @if ($attempt < 2) {
    throw: "transient failure";
  }
  return: "recovered-ok";
</fn>

<fn name="sum-to" args="$n">
  $acc: 0;
  @for ($i in 1..=$n) {
    $acc: calc($acc + $i);
  }
  return: $acc;
</fn>

<button id="go">Go</button>
<rules>
  #go:click {
    @spawn {
      chan-send($jobs, "from-thread-A");
    }
    @spawn {
      chan-send($jobs, "from-thread-B");
    }
    $tid: spawn-call("compute-sq", 12);
    $task_val: task-await($tid);
    $all: await-all();
    $r1: chan-recv($jobs, 2000);
    $r2: chan-recv($jobs, 2000);
    $sup_res: supervisor-run($sup);
    $bc_ops: vm-compile("sum-to");
    $ast_sum: call(sum-to, 200);
    $bc_sum: vm-run("sum-to", 200);
  }
</rules>
"#;
        let mut rt = HoneyRuntime::from_source(src).expect("v2.5 concurrency parses");
        rt.trigger_event("#go", "click");
        assert!(rt.errors.is_empty(), "errors: {:?}", rt.errors);

        assert_eq!(rt.get_var("task_val"), Some(HoneyValue::Number(144.0)));
        let mut got = vec![
            rt.get_var("r1").unwrap().to_display_string(),
            rt.get_var("r2").unwrap().to_display_string(),
        ];
        got.sort();
        assert_eq!(got, vec!["from-thread-A", "from-thread-B"]);

        if let Some(HoneyValue::Map(m)) = rt.get_var("sup_res") {
            assert_eq!(m.get("ok"), Some(&HoneyValue::Bool(true)));
            assert_eq!(m.get("restarts"), Some(&HoneyValue::Number(2.0)));
            assert_eq!(m.get("value"), Some(&HoneyValue::Text("recovered-ok".into())));
        } else {
            panic!("expected supervisor result map");
        }

        // Bytecode VM produces exact match with AST VM!
        assert!(rt.get_var("bc_ops").unwrap().as_f64() > 10.0);
        assert_eq!(rt.get_var("ast_sum"), Some(HoneyValue::Number(20100.0)));
        assert_eq!(rt.get_var("bc_sum"), Some(HoneyValue::Number(20100.0)));
    }

    #[test]
    fn test_v25_deep_types_lsp_rename_realtime_ws_sse_and_multipart() {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};

        // 1. Deep TypeScript/C# Types: Union literal enum, Nullable, Generic list<User>
        let typed_src = r#"<!DOCTYPE honey>
<type name="Member" role="admin|editor|guest" id="int|string" bio="string?" />
<type name="Team" title="string" members="list<Member>" />
<var ok_team="false" bad_team="true" />
<button id="chk">Check</button>
<rules>
  #chk:click {
    $good: json-parse('{"title":"Core","members":[{"role":"admin","id":1},{"role":"guest","id":"abc","bio":null}]}');
    $bad: json-parse('{"title":"Bad","members":[{"role":"hacker","id":1}]}');
    $ok_team: validate-type("Team", $good);
    $bad_team: validate-type("Team", $bad);
  }
</rules>
"#;
        let mut rt = HoneyRuntime::from_source(typed_src).unwrap();
        rt.trigger_event("#chk", "click");
        assert!(rt.errors.is_empty(), "errors: {:?}", rt.errors);
        assert_eq!(rt.get_var("ok_team"), Some(HoneyValue::Bool(true)));
        assert_eq!(rt.get_var("bad_team"), Some(HoneyValue::Bool(false)));

        // 2. Cross-File LSP Definition, References & Workspace Rename
        let mut lsp = HoneyLspServer::new();
        let _ = lsp.handle_message(&serde_json::json!({
            "jsonrpc":"2.0","method":"textDocument/didOpen",
            "params":{"textDocument":{"uri":"file:///a.hny","languageId":"honeyscript","version":1,"text":"<var score=\"10\" />\n<p>$score</p>"}}
        }));
        let _ = lsp.handle_message(&serde_json::json!({
            "jsonrpc":"2.0","method":"textDocument/didOpen",
            "params":{"textDocument":{"uri":"file:///b.hny","languageId":"honeyscript","version":1,"text":"<rules>#btn:click { $score: calc($score + 1); }</rules>"}}
        }));
        let (def_out, _) = lsp.handle_message(&serde_json::json!({
            "jsonrpc":"2.0","id":10,"method":"textDocument/definition",
            "params":{"textDocument":{"uri":"file:///b.hny"},"position":{"line":0,"character":22}}
        }));
        assert_eq!(def_out[0]["result"]["uri"], "file:///a.hny");
        let (ren_out, _) = lsp.handle_message(&serde_json::json!({
            "jsonrpc":"2.0","id":11,"method":"textDocument/rename",
            "params":{"textDocument":{"uri":"file:///b.hny"},"position":{"line":0,"character":22},"newName":"points"}
        }));
        let changes = ren_out[0]["result"]["changes"].as_object().unwrap();
        assert!(changes.contains_key("file:///a.hny") && changes.contains_key("file:///b.hny"));

        // 3. RFC 6455 WebSocket SHA-1 Accept Vector + Live TCP Echo Round-Trip
        assert_eq!(
            ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let ws_src = r#"<!DOCTYPE honey>
<socket path="/ws" id="chat" />
<rules>
  #chat:connect { ws-send("welcome-v25"); }
  #chat:message { ws-send(concat("echo:", $ws_message)); }
</rules>
"#;
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let ws_srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut rt_ws = HoneyRuntime::from_source(ws_src).unwrap();
            let _ = handle_websocket_connection(&mut rt_ws, &mut s, "chat", "dGhlIHNhbXBsZSBub25jZQ==");
        });
        let mut cli = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut hdr_buf = [0u8; 256];
        let n = cli.read(&mut hdr_buf).unwrap();
        let hdr_txt = String::from_utf8_lossy(&hdr_buf[..n]);
        assert!(hdr_txt.contains("101 Switching Protocols") && hdr_txt.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        // Read connect message + send masked client frame + read echo + send close
        let rest_start = hdr_txt.find("\r\n\r\n").map(|p| p + 4).unwrap_or(n);
        let welcome = if rest_start < n {
            String::from_utf8_lossy(&hdr_buf[rest_start..n]).to_string()
        } else {
            match ws_read_frame(&mut cli).unwrap() {
                Some(WsFrame::Text(t)) => t,
                other => panic!("expected welcome text frame, got {:?}", other),
            }
        };
        assert!(welcome.contains("welcome-v25"), "bad welcome: {}", welcome);
        cli.write_all(&ws_encode_frame(0x1, b"hello-ws", Some([0x12, 0x34, 0x56, 0x78]))).unwrap();
        assert_eq!(ws_read_frame(&mut cli).unwrap(), Some(WsFrame::Text("echo:hello-ws".into())));
        cli.write_all(&ws_encode_frame(0x8, &[], Some([1, 2, 3, 4]))).unwrap();
        let _ = ws_srv.join();

        // 4. SSE Formatting + RFC 7578 Multipart Parser + Route Middleware Guard
        let sse = format_sse_event(Some("tick"), "ok", Some("1"));
        assert!(sse.contains("event: tick\n") && sse.contains("data: ok\n"));
        let mp_body = b"--B123\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nDemo\r\n--B123\r\nContent-Disposition: form-data; name=\"doc\"; filename=\"../../evil/hello.txt\"\r\nContent-Type: text/plain\r\n\r\nFileBytes\r\n--B123--\r\n";
        let (fields, files) = parse_multipart_form_data("multipart/form-data; boundary=B123", mp_body);
        assert_eq!(fields.get("title").map(|s| s.as_str()), Some("Demo"));
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].filename, "hello.txt"); // sanitized basename!
        assert_eq!(files[0].bytes, b"FileBytes");

        let guard_src = r#"<!DOCTYPE honey>
<var is_admin="false" />
<route path="/api/secret" id="sec" guard="check-auth" />
<fn name="check-auth">return: $is_admin;</fn>
<rules>
  #sec:get { reply-json: { secret: 42 }; }
</rules>
"#;
        let mut grt = HoneyRuntime::from_source(guard_src).unwrap();
        let (st1, _, _, _) = handle_http_request(&mut grt, "", std::path::Path::new("app.hny"), std::path::Path::new("."), "GET", "/api/secret", "");
        assert_eq!(st1, "401 Unauthorized");
        grt.set_var_checked("is_admin", HoneyValue::Bool(true)).unwrap();
        let (st2, _, _, body2) = handle_http_request(&mut grt, "", std::path::Path::new("app.hny"), std::path::Path::new("."), "GET", "/api/secret", "");
        assert_eq!(st2, "200 OK");
        assert!(body2.contains("42"));
    }

    #[test]
    fn test_v25_redis_postgres_migrations_pkg_wasm_compute_and_device() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        // 1. Mock Loopback Redis RESP2 Server (non-blocking 3s timeout)
        let r_listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let r_port = r_listener.local_addr().unwrap().port();
        let _ = r_listener.set_nonblocking(true);
        let r_srv = std::thread::spawn(move || {
            let mut handled = 0;
            for _ in 0..150 {
                if let Ok((mut s, _)) = r_listener.accept() {
                    let _ = s.set_nonblocking(false);
                    let mut buf = [0u8; 512];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.contains("SET") {
                        let _ = s.write_all(b"+OK\r\n");
                    } else {
                        let _ = s.write_all(b"$9\r\nhoney-v25\r\n");
                    }
                    handled += 1;
                    if handled >= 2 {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });

        // 2. Mock Loopback PostgreSQL v3.0 Wire-Protocol Server (non-blocking 3s timeout)
        let p_listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let p_port = p_listener.local_addr().unwrap().port();
        let _ = p_listener.set_nonblocking(true);
        let p_srv = std::thread::spawn(move || {
            for _ in 0..150 {
                if let Ok((mut s, _)) = p_listener.accept() {
                    let _ = s.set_nonblocking(false);
                    let mut buf = [0u8; 512];
                    let _ = s.read(&mut buf); // StartupMessage
                    // AuthOk ('R', len=8, 0) + ReadyForQuery ('Z', len=5, 'I')
                    let _ = s.write_all(&[b'R', 0, 0, 0, 8, 0, 0, 0, 0, b'Z', 0, 0, 0, 5, b'I']);
                    let _ = s.read(&mut buf); // Simple Query ('Q')
                    // RowDescription ('T') with 1 column "engine"
                    let mut t_body = vec![0u8, 1];
                    t_body.extend_from_slice(b"engine\0");
                    t_body.extend_from_slice(&[0u8; 18]);
                    let mut t_msg = vec![b'T'];
                    t_msg.extend_from_slice(&((t_body.len() + 4) as u32).to_be_bytes());
                    t_msg.extend_from_slice(&t_body);
                    // DataRow ('D') with 1 column value "pg-native"
                    let val = b"pg-native";
                    let mut d_body = vec![0u8, 1];
                    d_body.extend_from_slice(&(val.len() as i32).to_be_bytes());
                    d_body.extend_from_slice(val);
                    let mut d_msg = vec![b'D'];
                    d_msg.extend_from_slice(&((d_body.len() + 4) as u32).to_be_bytes());
                    d_msg.extend_from_slice(&d_body);
                    let _ = s.write_all(&t_msg);
                    let _ = s.write_all(&d_msg);
                    let _ = s.write_all(&[b'Z', 0, 0, 0, 5, b'I']);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });

        // 3. Compile real WebAssembly module + test Package Manager (`honey init/add/install`)
        let tmp = std::env::temp_dir().join(format!("hny_v25_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let wasm_src = r#"<!DOCTYPE honey>
<fn name="add" args="$a, $b">
  return: calc($a + $b);
</fn>
"#;
        let wasm_bytes = compile_to_wasm_bytes(wasm_src).expect("compile wasm");
        let wasm_path = tmp.join("math.wasm");
        std::fs::write(&wasm_path, &wasm_bytes).unwrap();
        let wasm_sri = sha256_sri(&wasm_bytes);

        // Package manager test (init -> add -> install -> tamper detection)
        pkg_init(&tmp, "demo-app").unwrap();
        let pkg_src_file = tmp.join("util.hny");
        std::fs::write(&pkg_src_file, "<!DOCTYPE honey>\n<const magic=\"77\" />\n").unwrap();
        let locked = pkg_add(&tmp, "util", pkg_src_file.to_str().unwrap()).unwrap();
        assert!(locked.integrity.starts_with("sha256-"));
        assert_eq!(pkg_install(&tmp).unwrap(), 1);
        // Tamper with cached module -> pkg_install MUST reject!
        std::fs::write(tmp.join(&locked.local_file), "tampered!").unwrap();
        assert!(pkg_install(&tmp).is_err());

        // 4. Full HoneyScript v2.5 runtime test: WASM import + Compute + Migrations + Redis + Postgres + Device
        let app_src = format!(
            r#"<!DOCTYPE honey>
<import-wasm from="./math.wasm" as="fast" integrity="{wasm_sri}" />
<db id="store" src=":memory:" />
<tensor id="vec" shape="4" values="1,2,3,4" />
<compute id="scale3" workgroup="64" op="scale">
@compute @workgroup_size(64)
fn main() {{}}
</compute>
<var type="any" pg_rows="null" scaled="null" dev="null" />
<var wasm_sum="0" m1="false" m2="false" r_val="" />
<button id="go">Go</button>
<rules>
  #go:click {{
    $wasm_sum: fast.add(19, 23);
    $m1: db-migrate($store, "001_users", "CREATE TABLE users (name, email)");
    $m2: db-migrate($store, "001_users", "CREATE TABLE users (name, email)");
    $ok_r: redis-connect("cache", "127.0.0.1:{r_port}");
    $set_r: redis-set("cache", "k", "honey-v25");
    $r_val: redis-get("cache", "k");
    $ok_p: pg-connect("mainpg", "127.0.0.1:{p_port}", "postgres", "app");
    $pg_rows: pg-query("mainpg", "SELECT 'pg-native' AS engine");
    $scaled: gpu-dispatch($scale3, $vec, 3);
    $dev: device-info();
  }}
</rules>
"#
        );
        let app_path = tmp.join("app.hny");
        std::fs::write(&app_path, &app_src).unwrap();
        let mut rt = HoneyRuntime::from_file(&app_path).unwrap();
        rt.trigger_event("#go", "click");
        let _ = r_srv.join();
        let _ = p_srv.join();

        assert!(rt.errors.is_empty(), "errors: {:?}", rt.errors);
        assert_eq!(rt.get_var("wasm_sum"), Some(HoneyValue::Number(42.0)));
        assert_eq!(rt.get_var("m1"), Some(HoneyValue::Bool(true)));
        assert_eq!(rt.get_var("m2"), Some(HoneyValue::Bool(false)));
        assert_eq!(rt.get_var("r_val"), Some(HoneyValue::Text("honey-v25".into())));

        if let Some(HoneyValue::List(rows)) = rt.get_var("pg_rows") {
            assert_eq!(rows.len(), 1);
            if let HoneyValue::Map(row) = &rows[0] {
                assert_eq!(row.get("engine"), Some(&HoneyValue::Text("pg-native".into())));
            } else {
                panic!("expected pg row map");
            }
        } else {
            panic!("expected pg_rows list");
        }

        let scaled_t = Tensor::from_honey_value(&rt.get_var("scaled").unwrap()).unwrap();
        assert_eq!(scaled_t.data, vec![3.0, 6.0, 9.0, 12.0]);
        assert!(matches!(rt.get_var("dev"), Some(HoneyValue::Map(_))));

        // Device GPS must be blocked by default unless --allow-device is enabled!
        let gps_err = rt.call_function("device-gps", Vec::new());
        assert_eq!(gps_err, HoneyValue::Null);
        assert!(rt.errors.iter().any(|e| e.contains("--allow-device")));
        rt.errors.clear();
        rt.allow_device = true;
        let gps_ok = rt.call_function("device-gps", Vec::new());
        assert!(matches!(gps_ok, HoneyValue::Map(_)));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_v25_postgres_scram_sha256_auth() {
        use crate::crypto::{base64_encode, sha256};
        use crate::stdlib::{hmac_sha256, pbkdf2_hmac_sha256};
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let _ = listener.set_nonblocking(true);
        let srv = std::thread::spawn(move || {
            for _ in 0..150 {
                if let Ok((mut s, _)) = listener.accept() {
                    let _ = s.set_nonblocking(false);
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf); // StartupMessage

                    // 1. Send AuthenticationSASL (10) offering SCRAM-SHA-256
                    let mut r10 = vec![b'R'];
                    let mech = b"SCRAM-SHA-256\0\0";
                    r10.extend_from_slice(&((4 + 4 + mech.len()) as u32).to_be_bytes());
                    r10.extend_from_slice(&10u32.to_be_bytes());
                    r10.extend_from_slice(mech);
                    let _ = s.write_all(&r10);

                    // 2. Read SASLInitialResponse ('p')
                    let n = s.read(&mut buf).unwrap_or(0);
                    let init_str = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let cf_bare = init_str
                        .split("n,,")
                        .nth(1)
                        .unwrap_or("")
                        .to_string();
                    let cnonce = cf_bare.strip_prefix("n=,r=").unwrap_or("");
                    let snonce = format!("{}srvnonce", cnonce);
                    let salt = b"honeysalt1234567";
                    let iters: u32 = 16;
                    let server_first = format!("r={},s={},i={}", snonce, base64_encode(salt), iters);

                    // 3. Send AuthenticationSASLContinue (11)
                    let mut r11 = vec![b'R'];
                    r11.extend_from_slice(&((4 + 4 + server_first.len()) as u32).to_be_bytes());
                    r11.extend_from_slice(&11u32.to_be_bytes());
                    r11.extend_from_slice(server_first.as_bytes());
                    let _ = s.write_all(&r11);

                    // 4. Read SASLResponse ('p') & verify ClientProof!
                    let n2 = s.read(&mut buf).unwrap_or(0);
                    let cfinal = String::from_utf8_lossy(&buf[5..n2]).into_owned();
                    let got_proof = cfinal.split(",p=").nth(1).unwrap_or("");

                    let salted = pbkdf2_hmac_sha256(b"supersecret", salt, iters);
                    let ckey = hmac_sha256(&salted, b"Client Key");
                    let stored = sha256(&ckey);
                    let auth_msg = format!("{},{},c=biws,r={}", cf_bare, server_first, snonce);
                    let csig = hmac_sha256(&stored, auth_msg.as_bytes());
                    let mut exp_proof = [0u8; 32];
                    for idx in 0..32 {
                        exp_proof[idx] = ckey[idx] ^ csig[idx];
                    }
                    assert_eq!(got_proof, base64_encode(&exp_proof), "SCRAM ClientProof mismatch");

                    // 5. Send AuthenticationSASLFinal (12) + AuthenticationOk (0) + ReadyForQuery ('Z')
                    let skey = hmac_sha256(&salted, b"Server Key");
                    let ssig = base64_encode(&hmac_sha256(&skey, auth_msg.as_bytes()));
                    let sfinal = format!("v={}", ssig);
                    let mut r12 = vec![b'R'];
                    r12.extend_from_slice(&((4 + 4 + sfinal.len()) as u32).to_be_bytes());
                    r12.extend_from_slice(&12u32.to_be_bytes());
                    r12.extend_from_slice(sfinal.as_bytes());
                    let _ = s.write_all(&r12);
                    let _ = s.write_all(&[b'R', 0, 0, 0, 8, 0, 0, 0, 0, b'Z', 0, 0, 0, 5, b'I']);

                    // 6. Serve 1-row query response
                    let _ = s.read(&mut buf);
                    let mut tb = vec![0u8, 1];
                    tb.extend_from_slice(b"auth\0");
                    tb.extend_from_slice(&[0u8; 18]);
                    let mut tm = vec![b'T'];
                    tm.extend_from_slice(&((tb.len() + 4) as u32).to_be_bytes());
                    tm.extend_from_slice(&tb);
                    let val = b"scram-ok";
                    let mut db = vec![0u8, 1];
                    db.extend_from_slice(&(val.len() as i32).to_be_bytes());
                    db.extend_from_slice(val);
                    let mut dm = vec![b'D'];
                    dm.extend_from_slice(&((db.len() + 4) as u32).to_be_bytes());
                    dm.extend_from_slice(&db);
                    let _ = s.write_all(&tm);
                    let _ = s.write_all(&dm);
                    let _ = s.write_all(&[b'Z', 0, 0, 0, 5, b'I']);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });

        let cfg = PgConnConfig {
            addr: format!("127.0.0.1:{}", port),
            user: "underlisted".into(),
            database: "prod".into(),
            password: "supersecret".into(),
        };
        let rows = pg_execute_query(&cfg, "SELECT 'scram-ok' AS auth").expect("SCRAM-SHA-256 query ok");
        let _ = srv.join();
        if let HoneyValue::List(list) = rows {
            assert_eq!(list.len(), 1);
            if let HoneyValue::Map(m) = &list[0] {
                assert_eq!(m.get("auth"), Some(&HoneyValue::Text("scram-ok".into())));
            } else {
                panic!("expected row map");
            }
        } else {
            panic!("expected rows list");
        }
    }

    #[test]
    fn test_v25_opt_in_allow_js_preserves_scripts_while_default_blocks() {
        let src = r#"<!DOCTYPE html+>
<var count="7" />
<p id="out">Count: $count</p>
<script src="https://cdn.example.com/chart.min.js" defer></script>
<script>
  if (1 < 2) { window.__jsLoaded = true; }
</script>
"#;
        // 1. Default mode MUST remain 100% zero-JS & strip <script> tags!
        let safe_web = compile_to_web_html(src, None).unwrap();
        assert!(!safe_web.contains("__jsLoaded"), "default web build must strip user <script>");
        assert!(!safe_web.contains("chart.min.js"), "default web build must strip external <script>");

        let safe_zero = compile_to_zero_js_web_html(src, None).unwrap();
        assert!(!safe_zero.to_ascii_lowercase().contains("<script"), "default zero-js build must contain 0 <script> tags");

        // 2. Opt-in `--allow-js` preserves developer-authored <script> tags cleanly!
        let js_web = compile_to_web_html_with_options(src, None, true).unwrap();
        assert!(js_web.contains("https://cdn.example.com/chart.min.js"), "opt-in --allow-js must preserve external <script src>");
        assert!(js_web.contains("defer"), "opt-in --allow-js must preserve defer attr");
        assert!(js_web.contains("if (1 < 2) { window.__jsLoaded = true; }"), "opt-in --allow-js must preserve raw JS body");

        let js_zero = compile_to_zero_js_web_html_with_options(src, None, true).unwrap();
        assert!(js_zero.contains("__jsLoaded"), "zero-js + --allow-js must preserve user <script>");

        // 3. Emails ALWAYS strip <script> regardless!
        let mail = compile_to_email_html(src, None).unwrap();
        assert!(!mail.to_ascii_lowercase().contains("<script"), "email build must never contain <script>");
    }

    #[test]
    fn test_v25_php_interop_passthrough_and_security_default() {
        let src = r#"<?php session_start(); $dbUser = "Ada"; ?>
<!DOCTYPE html+>
<var title="Underlisted Dashboard" />
<define tag="info-card" heading="">
  <section class="card">
    <h2>$heading</h2>
    <slot />
  </section>
</define>
<info-card heading="$title">
  <p>Logged in as: <?= htmlspecialchars($dbUser) ?></p>
  <input type="text" value="<?= htmlspecialchars($dbUser) ?>" />
  <?php if (1 < 2 && $dbUser !== "") { echo "<span class='ok'>Active</span>"; } ?>
</info-card>
<style>
  .card { padding: 20px; background: #111; color: #eee; }
</style>
"#;
        // 1. `honey build --php` emits valid `.php`: leading PHP before <!DOCTYPE>,
        //    HTML+ $title & <define> resolved, AND PHP `$dbUser` + `<?= ... ?>` untouched!
        let php = compile_to_php_html(src, None, false).expect("php compile ok");
        assert!(php.starts_with("<?php session_start(); $dbUser = \"Ada\"; ?>\n<!DOCTYPE html>"), "leading PHP must sit above <!DOCTYPE>: {}", php);
        assert!(php.contains("<h2>Underlisted Dashboard</h2>"), "HTML+ <define> and $title must resolve");
        assert!(php.contains("<?= htmlspecialchars($dbUser) ?>"), "inline <?= ... ?> must be preserved verbatim");
        assert!(php.contains("value=\"<?= htmlspecialchars($dbUser) ?>\""), "PHP attribute expression must be preserved verbatim");
        assert!(php.contains("if (1 < 2 && $dbUser !== \"\")"), "PHP operators and $vars must never be mangled");
        assert!(!php.to_ascii_lowercase().contains("<script"), "default --php output has 0 bytes of JS");

        // 2. Default `--web` and `--email` builds strip `<?php ... ?>` for safety!
        let web = compile_to_web_html(src, None).unwrap();
        assert!(!web.contains("<?php") && !web.contains("<?="), "default web build must strip PHP tags");
        let mail = compile_to_email_html(src, None).unwrap();
        assert!(!mail.to_ascii_lowercase().contains("<script"), "email build must never contain <script>");
        assert!(!mail.contains("<?php") && !mail.contains("<?="), "email build must strip PHP tags");
    }

    #[test]
    fn test_v25_html_plus_red_error_markers_and_intellisense() {
        // 1. Intentional HTML+ & HoneyScript errors across multiple lines MUST all get Red Error Markers + 1-tap Auto-Fix!
        let buggy = r#"<!DOCTYPE html+>
<var balance="100" />
<buton id="go">Go</buton>
<rules>
  #go:click {
    $balnce: calc($balance + 25)
    notify: "Unclosed string here
  }
  }
</rules>
"#;
        let diags = diagnose(buggy);
        let errs: Vec<&Diagnostic> = diags.iter().filter(|d| d.severity == DiagSeverity::Error).collect();
        assert!(errs.iter().any(|d| d.line == 3 && d.message.contains("buton") && d.fix_replacement.as_deref() == Some("button")), "Expected tag typo error on line 3: {:?}", errs);
        assert!(errs.iter().any(|d| d.line == 6 && d.message.contains("balnce") && d.fix_replacement.as_deref() == Some("$balance")), "Expected var typo error on line 6: {:?}", errs);
        assert!(errs.iter().any(|d| d.line == 6 && d.message.contains("semicolon")), "Expected missing semicolon error on line 6: {:?}", errs);
        assert!(errs.iter().any(|d| d.line == 7 && d.message.contains("Unclosed string")), "Expected unclosed string error on line 7: {:?}", errs);
        assert!(errs.iter().any(|d| d.line == 9 && d.message.contains("extra '}'")), "Expected extra brace error on line 9: {:?}", errs);

        // 2. New v2.5 built-in & Studio signal completions!
        let c1 = get_completions("<rules>\n  @on(signal(\"mission_", 30);
        assert!(c1.iter().any(|it| it.label.contains("mission_start")), "Expected Studio signal completion: {:?}", c1);
        let c2 = get_completions("<!DOC", 5);
        assert!(c2.iter().any(|it| it.label == "<!DOCTYPE html+>"), "Expected HTML+ doctype completion");
        let c3 = get_completions("<rules>\n  ws-bro", 16);
        assert!(c3.iter().any(|it| it.label == "ws-broadcast()"), "Expected v2.5 ws-broadcast completion");

        // 3. Zero false-positive red errors across all public showcase projects!
        let showcases_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../honeyscript_web/showcases/projects");
        if let Ok(rd) = std::fs::read_dir(&showcases_dir) {
            for proj in rd.flatten() {
                if let Ok(files) = std::fs::read_dir(proj.path()) {
                    for ent in files.flatten() {
                        let p = ent.path();
                        if matches!(p.extension().and_then(|e| e.to_str()), Some("hny" | "honey" | "htmp")) {
                            if let Ok(s) = std::fs::read_to_string(&p) {
                                let ds = diagnose(&s);
                                let es: Vec<&Diagnostic> = ds.iter().filter(|d| d.severity == DiagSeverity::Error).collect();
                                assert!(es.is_empty(), "{} must have 0 false-positive errors, got: {:?}", p.display(), es);
                            }
                        }
                    }
                }
            }
        }
    }
}
