use honeyscript_core::{
    compile_native_binary, compile_to_email_html, compile_to_php_html, compile_to_wasm_bytes,
    compile_to_web_html_with_options, compile_to_zero_js_web_html_with_options, diagnose,
    extract_embedded_bundle, format_honey_source, materialize_bundle, package_standalone_exe,
    pkg_add, pkg_init, pkg_install, run_evals_in_file, run_lsp_stdio, run_tests_in_file,
    serve_honey_app, serve_honey_app_with_options, sha256_hex, sha256_sri, transpile_to_rust,
    HoneyRuntime, SandboxPolicy,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Instant;

fn print_usage() {
    eprintln!("HTML+ (.htmp) & HoneyScript (.hny) v2.5.0 — Don't break the internet or workflows. Extend it.");
    eprintln!("Usage:");
    eprintln!("  honey init  [project-name]                          (Create honey.toml, honey.lock & src/app.hny)");
    eprintln!("  honey add   <name> <url-or-path>                    (Install & SHA-256 SRI-pin a module)");
    eprintln!("  honey install                                       (Verify & restore all packages in honey.lock)");
    eprintln!("  honey bench <file.hny|htmp> <fn> [arg]              (Benchmark AST VM vs Flat Bytecode VM)");
    eprintln!("  honey run   <file.hny|htmp> [--trigger <sel>:<ev>] [--call <fn>] [--signal <name>] [--tick <sec>] [--allow-fs] [--allow-env] [--allow-proc] [--allow-device]");
    eprintln!("  honey check <file.hny|htmp>");
    eprintln!("  honey fmt   <file.hny|htmp> [--check] [--stdout]    (Canonical Auto-Formatter)");
    eprintln!("  honey test  <file-or-dir>                           (Run Declarative <test> Blocks)");
    eprintln!("  honey eval  <file-or-dir>                           (Run HoneyScript AI/ML & GPU <eval> Suites)");
    eprintln!("  honey hash  <file.hny|htmp>                         (Compute SRI integrity=\"sha256-...\")");
    eprintln!("  honey dom   <file.hny|htmp>");
    eprintln!("  honey serve <file.hny|htmp> [--port 8080] [--watch] [--allow-js]");
    eprintln!("  honey build --web    [--zero-js] [--allow-js] <file.hny|htmp> [-o out.html]");
    eprintln!("  honey build --php    [--allow-js] <file.hny|htmp> [-o out.php]");
    eprintln!("  honey build --email  <file.hny|htmp> [-o out_email.html]");
    eprintln!("  honey build --exe    <file.hny|htmp> [-o app.exe]   (Zero-Dependency Standalone .exe)");
    eprintln!("  honey build --wasm   <file.hny|htmp> [-o app.wasm]  (Zero-Dependency Raw .wasm Binary)");
    eprintln!("  honey build --native <file.hny|htmp> [-o app.exe]   (LLVM/Rust AOT Systems Binary)");
    eprintln!("  honey lsp                                           (JSON-RPC 2.0 LSP: Diagnostics, Rename, Definition)");
    eprintln!("  honey --version");
}

fn main() {
    // 0. Check if THIS executable is a self-contained HoneyScript standalone `.exe` (`honey build --exe`)!
    if let Ok(cur_exe) = env::current_exe() {
        if let Some(bundle) = extract_embedded_bundle(&cur_exe) {
            run_embedded_bundle(&bundle);
            return;
        }
    }

    let args: Vec<String> = env::args().collect();
    if args.len() == 2 && (args[1] == "--version" || args[1] == "-v") {
        println!("HTML+ & HoneyScript v2.5.0 — Don't break the internet or workflows. Extend it.");
        return;
    }
    if args.len() >= 2 && args[1] == "lsp" {
        run_lsp_stdio();
        return;
    }
    if args.len() >= 2 && args[1] == "init" {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let name = args.get(2).map(|s| s.as_str()).unwrap_or("honey-app");
        match pkg_init(&cwd, name) {
            Ok(msg) => println!("{}", msg),
            Err(e) => {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        }
        return;
    }
    if args.len() >= 2 && args[1] == "install" {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        match pkg_install(&cwd) {
            Ok(n) => println!("OK: Verified {} SHA-256 SRI-pinned package(s) from honey.lock.", n),
            Err(e) => {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        }
        return;
    }
    if args.len() >= 4 && args[1] == "add" {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        match pkg_add(&cwd, &args[2], &args[3]) {
            Ok(pkg) => {
                println!("Added '{}' -> {} ({})", pkg.name, pkg.local_file, pkg.integrity);
                println!(
                    "Import with:\n  <import from=\"./{}\" as=\"{}\" integrity=\"{}\" />",
                    pkg.local_file, pkg.name, pkg.integrity
                );
            }
            Err(e) => {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        }
        return;
    }
    if args.len() >= 4 && args[1] == "bench" {
        let path = Path::new(&args[2]);
        let fn_name = &args[3];
        let arg_val = args
            .get(4)
            .and_then(|s| s.parse::<f64>().ok())
            .map(honeyscript_core::HoneyValue::Number);
        let call_args: Vec<honeyscript_core::HoneyValue> = arg_val.into_iter().collect();
        let mut rt = match HoneyRuntime::from_file(path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        };
        let t0 = Instant::now();
        let ast_res = rt.call_function(fn_name, call_args.clone());
        let ast_us = t0.elapsed().as_micros().max(1);

        let mut vm_args = vec![honeyscript_core::HoneyValue::Text(fn_name.clone())];
        vm_args.extend(call_args);
        let t1 = Instant::now();
        let bc_res = rt.call_function("vm-run", vm_args);
        let bc_us = t1.elapsed().as_micros().max(1);
        println!(
            "Benchmark '{}' => AST VM: {} us (res={}) | Bytecode VM: {} us (res={}) | Speedup: {:.1}x",
            fn_name,
            ast_us,
            ast_res,
            bc_us,
            bc_res,
            ast_us as f64 / bc_us as f64
        );
        return;
    }
    if args.len() < 3 {
        print_usage();
        process::exit(1);
    }

    let cmd = args[1].as_str();
    match cmd {
        "check" => {
            let path = &args[2];
            let src = read_or_exit(path);
            let diags = diagnose(&src);
            if diags.is_empty() {
                println!("OK: '{}' has 0 errors and 0 hints.", path);
            } else {
                let mut had_error = false;
                for d in &diags {
                    if matches!(d.severity, honeyscript_core::DiagSeverity::Error) {
                        had_error = true;
                    }
                    println!(
                        "[{:?}] Line {}: {} {}",
                        d.severity,
                        d.line,
                        d.message,
                        d.fix_label
                            .as_ref()
                            .map(|f| format!("(Auto-Fix: {})", f))
                            .unwrap_or_default()
                    );
                }
                if had_error {
                    process::exit(1);
                }
            }
        }
        "dom" | "run" => {
            let path = Path::new(&args[2]);
            let allow_fs = args.iter().any(|a| a == "--allow-fs");
            let allow_env = args.iter().any(|a| a == "--allow-env");
            let allow_proc = args.iter().any(|a| a == "--allow-proc");
            let allow_device = args.iter().any(|a| a == "--allow-device");
            let policy = if allow_fs {
                SandboxPolicy::Unrestricted
            } else {
                SandboxPolicy::ProjectConfined { allow_env }
            };
            let mut rt = match HoneyRuntime::from_file_with_policy(path, policy) {
                Ok(mut r) => {
                    r.allow_proc = allow_proc || allow_fs;
                    r.allow_device = allow_device || allow_fs;
                    r
                }
                Err(e) => {
                    eprintln!("Error: {}", e);
                    process::exit(1);
                }
            };

            let mut i = 3;
            let mut called_explicit = false;
            while i < args.len() {
                match args[i].as_str() {
                    "--trigger" if i + 1 < args.len() => {
                        if let Some((sel, ev)) = args[i + 1].split_once(':') {
                            rt.trigger_event(sel, ev);
                        }
                        i += 2;
                    }
                    "--call" if i + 1 < args.len() => {
                        called_explicit = true;
                        let res = rt.call_function(&args[i + 1], Vec::new());
                        if res != honeyscript_core::HoneyValue::Null {
                            println!("=> {}", res);
                        }
                        i += 2;
                    }
                    "--signal" if i + 1 < args.len() => {
                        rt.emit_signal(&args[i + 1]);
                        i += 2;
                    }
                    "--tick" if i + 1 < args.len() => {
                        let dt: f64 = args[i + 1].parse().unwrap_or(0.0);
                        rt.tick(dt);
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            if !called_explicit && cmd == "run" {
                let _ = rt.call_function("main", Vec::new());
            }

            if cmd == "dom" {
                print!("{}", rt.dom.render_tree_text());
            } else {
                for line in &rt.host.logs {
                    println!("{}", line);
                }
                if !rt.errors.is_empty() {
                    for err in &rt.errors {
                        eprintln!("Runtime Error: {}", err);
                    }
                }
                if !rt.state.is_empty() {
                    println!("--- Live State ---");
                    for (k, v) in &rt.state {
                        println!("  ${} = {}", k, v);
                    }
                }
            }
        }
        "build" => {
            let mut target = "--web";
            let mut zero_js = false;
            let mut allow_js = false;
            let mut force_serve: Option<bool> = None;
            let mut input_file: Option<String> = None;
            let mut output_file: Option<String> = None;
            let mut emit_rs = false;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--web" => { target = "--web"; i += 1; }
                    "--php" => { target = "--php"; i += 1; }
                    "--email" => { target = "--email"; i += 1; }
                    "--exe" => { target = "--exe"; i += 1; }
                    "--wasm" => { target = "--wasm"; i += 1; }
                    "--native" => { target = "--native"; i += 1; }
                    "--zero-js" => { zero_js = true; i += 1; }
                    "--allow-js" => { allow_js = true; i += 1; }
                    "--serve" => { force_serve = Some(true); i += 1; }
                    "--cli" => { force_serve = Some(false); i += 1; }
                    "--emit-rs" => { emit_rs = true; i += 1; }
                    "-o" | "--out" if i + 1 < args.len() => {
                        output_file = Some(args[i + 1].clone());
                        i += 2;
                    }
                    arg if !arg.starts_with('-') && input_file.is_none() => {
                        input_file = Some(arg.to_string());
                        i += 1;
                    }
                    _ => i += 1,
                }
            }

            let Some(in_str) = input_file else {
                eprintln!("Missing input .hny file.");
                print_usage();
                process::exit(1);
            };
            let in_path = PathBuf::from(&in_str);
            let src = read_or_exit(&in_str);

            match target {
                "--web" => {
                    let html = if zero_js {
                        compile_to_zero_js_web_html_with_options(&src, in_path.parent(), allow_js)
                    } else {
                        compile_to_web_html_with_options(&src, in_path.parent(), allow_js)
                    };
                    let html = match html {
                        Ok(h) => h,
                        Err(e) => {
                            eprintln!("Web build error: {}", e);
                            process::exit(1);
                        }
                    };
                    let out_path = output_file
                        .map(PathBuf::from)
                        .unwrap_or_else(|| in_path.with_extension("html"));
                    write_or_exit(&out_path, &html);
                    println!(
                        "Built {}{}Web App -> {}",
                        if zero_js { "Zero-JS " } else { "" },
                        if allow_js { "(+ opt-in JS) " } else { "" },
                        out_path.display()
                    );
                }
                "--php" => {
                    let php = match compile_to_php_html(&src, in_path.parent(), allow_js) {
                        Ok(p) => p,
                        Err(e) => {
                            eprintln!("PHP build error: {}", e);
                            process::exit(1);
                        }
                    };
                    let out_path = output_file
                        .map(PathBuf::from)
                        .unwrap_or_else(|| in_path.with_extension("php"));
                    write_or_exit(&out_path, &php);
                    println!(
                        "Built HTML+ PHP Template {}-> {}",
                        if allow_js { "(+ opt-in JS) " } else { "(Zero JS) " },
                        out_path.display()
                    );
                }
                "--email" => {
                    let html = match compile_to_email_html(&src, in_path.parent()) {
                        Ok(h) => h,
                        Err(e) => {
                            eprintln!("Email build error: {}", e);
                            process::exit(1);
                        }
                    };
                    let out_path = output_file
                        .map(PathBuf::from)
                        .unwrap_or_else(|| {
                            let stem = in_path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("email");
                            in_path.with_file_name(format!("{}_email.html", stem))
                        });
                    write_or_exit(&out_path, &html);
                    println!("Built HTML Email (Zero JS) -> {}", out_path.display());
                }
                "--exe" => {
                    let default_ext = if cfg!(windows) { "exe" } else { "bin" };
                    let out_path = output_file
                        .map(PathBuf::from)
                        .unwrap_or_else(|| in_path.with_extension(default_ext));
                    let runner = env::current_exe().unwrap_or_else(|_| PathBuf::from(&args[0]));
                    match package_standalone_exe(&in_path, &runner, &out_path, force_serve) {
                        Ok(bytes) => println!(
                            "Built Zero-Dependency Standalone Executable -> {} ({:.2} MB, 0 external tools)",
                            out_path.display(),
                            bytes as f64 / (1024.0 * 1024.0)
                        ),
                        Err(e) => {
                            eprintln!("Executable build error: {}", e);
                            process::exit(1);
                        }
                    }
                }
                "--wasm" => {
                    let wasm = match compile_to_wasm_bytes(&src) {
                        Ok(b) => b,
                        Err(e) => {
                            eprintln!("WASM build error: {}", e);
                            process::exit(1);
                        }
                    };
                    let out_path = output_file
                        .map(PathBuf::from)
                        .unwrap_or_else(|| in_path.with_extension("wasm"));
                    if let Err(e) = fs::write(&out_path, &wasm) {
                        eprintln!("Error writing '{}': {}", out_path.display(), e);
                        process::exit(1);
                    }
                    println!(
                        "Built Direct WebAssembly Binary -> {} ({} bytes, 0 external tools)",
                        out_path.display(),
                        wasm.len()
                    );
                }
                "--native" => {
                    let default_ext = if cfg!(windows) { "exe" } else { "bin" };
                    let out_path = output_file
                        .map(PathBuf::from)
                        .unwrap_or_else(|| in_path.with_extension(default_ext));
                    if emit_rs {
                        let rs = match transpile_to_rust(&src) {
                            Ok(r) => r,
                            Err(e) => {
                                eprintln!("Transpile error: {}", e);
                                process::exit(1);
                            }
                        };
                        let rs_out = out_path.with_extension("rs");
                        write_or_exit(&rs_out, &rs);
                        println!("Emitted Zero-GC Native Rust -> {}", rs_out.display());
                    }
                    match compile_native_binary(&in_path, &out_path, emit_rs) {
                        Ok(_) => println!("Built Native Binary -> {}", out_path.display()),
                        Err(e) => {
                            eprintln!("{}", e);
                            process::exit(1);
                        }
                    }
                }
                _ => unreachable!(),
            }
        }
        "fmt" => {
            let path = PathBuf::from(&args[2]);
            let check_only = args.iter().any(|a| a == "--check");
            let to_stdout = args.iter().any(|a| a == "--stdout");
            let src = read_or_exit(&args[2]);
            let formatted = format_honey_source(&src);
            if check_only {
                let norm = src.replace("\r\n", "\n");
                if norm == formatted {
                    println!("OK: '{}' is formatted cleanly.", path.display());
                } else {
                    eprintln!("Needs formatting: '{}'", path.display());
                    process::exit(1);
                }
            } else if to_stdout {
                print!("{}", formatted);
            } else {
                write_or_exit(&path, &formatted);
                println!("Formatted -> {}", path.display());
            }
        }
        "test" | "eval" => {
            let is_eval = cmd == "eval";
            let target = PathBuf::from(&args[2]);
            let mut files = Vec::new();
            if target.is_dir() {
                collect_honey_files(&target, &mut files);
            } else {
                files.push(target);
            }
            if files.is_empty() {
                eprintln!("No .hny / .htmp files found to {}.", cmd);
                process::exit(1);
            }
            let mut total_pass = 0usize;
            let mut total_fail = 0usize;
            for f in &files {
                let res = if is_eval {
                    run_evals_in_file(f)
                } else {
                    run_tests_in_file(f)
                };
                match res {
                    Ok(report) => {
                        if report.results.is_empty() {
                            continue;
                        }
                        println!("File: {}", report.file);
                        for r in &report.results {
                            if r.passed {
                                println!("  [PASS] {} ({} ms)", r.name, r.elapsed_ms);
                                total_pass += 1;
                            } else {
                                eprintln!(
                                    "  [FAIL] {} — {}",
                                    r.name,
                                    r.message.as_deref().unwrap_or("failed")
                                );
                                total_fail += 1;
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("{} error in '{}': {}", if is_eval { "Eval" } else { "Test" }, f.display(), e);
                        total_fail += 1;
                    }
                }
            }
            println!("Summary: {} passed, {} failed", total_pass, total_fail);
            if total_fail > 0 {
                process::exit(1);
            }
        }
        "hash" => {
            let bytes = match fs::read(&args[2]) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("Error reading '{}': {}", args[2], e);
                    process::exit(1);
                }
            };
            let sri = sha256_sri(&bytes);
            let hex = sha256_hex(&bytes);
            println!("integrity=\"{}\"", sri);
            println!("sha256-hex: {}", hex);
        }
        "serve" => {
            let path = PathBuf::from(&args[2]);
            let mut port: u16 = 8080;
            let mut watch = false;
            let mut allow_js = false;
            let mut i = 3;
            while i < args.len() {
                if (args[i] == "--port" || args[i] == "-p") && i + 1 < args.len() {
                    port = args[i + 1].parse().unwrap_or(8080);
                    i += 2;
                } else if args[i] == "--watch" || args[i] == "-w" {
                    watch = true;
                    i += 1;
                } else if args[i] == "--allow-js" {
                    allow_js = true;
                    i += 1;
                } else {
                    i += 1;
                }
            }
            if let Err(e) = serve_honey_app_with_options(&path, port, watch, allow_js) {
                eprintln!("Server error: {}", e);
                process::exit(1);
            }
        }
        other => {
            eprintln!(
                "Unknown command '{}'. Try: run, check, fmt, test, hash, dom, build, serve",
                other
            );
            process::exit(1);
        }
    }
}

fn collect_honey_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_honey_files(&p, out);
            } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if matches!(ext.to_ascii_lowercase().as_str(), "hny" | "htmp" | "honey") {
                    out.push(p);
                }
            }
        }
    }
}

fn run_embedded_bundle(bundle: &honeyscript_core::HoneyBundle) {
    let (tmp_dir, entry_path) = match materialize_bundle(bundle) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("HoneyScript runtime error: {}", e);
            process::exit(1);
        }
    };
    if bundle.serve_mode {
        let _ = serve_honey_app(&entry_path, bundle.default_port);
    } else {
        match HoneyRuntime::from_file(&entry_path) {
            Ok(mut rt) => {
                let _ = rt.call_function("main", Vec::new());
                for line in &rt.host.logs {
                    println!("{}", line);
                }
                for err in &rt.errors {
                    eprintln!("Error: {}", err);
                }
            }
            Err(e) => {
                eprintln!("Error: {}", e);
                let _ = fs::remove_dir_all(&tmp_dir);
                process::exit(1);
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp_dir);
}

fn read_or_exit(path: &str) -> String {
    match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading '{}': {}", path, e);
            process::exit(1);
        }
    }
}

fn write_or_exit(path: &Path, content: &str) {
    if let Err(e) = fs::write(path, content) {
        eprintln!("Error writing '{}': {}", path.display(), e);
        process::exit(1);
    }
}
