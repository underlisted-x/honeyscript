use crate::ast::{ArrayMutOp, BinOp, Expr, HtmlNode, Stmt, UnaryOp};
use crate::dom::{HoneyDom, NodeId};
use crate::parser::parse_honey_document;
use crate::security::{
    escape_css_for_style_tag, escape_for_script_tag, is_dangerous_html_attr,
    is_dangerous_html_tag, is_safe_url, is_valid_html_ident, resolve_confined_path, SandboxPolicy,
    MAX_INCLUDE_DEPTH,
};
use crate::value::HoneyValue;
use crate::vm::HoneyRuntime;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const SCENE3D_RUNTIME_JS: &str = include_str!("scene3d_runtime.js");

/// Compiles a `.hny` source string (and any linked `.hny` / `.css` files relative to `base_dir`)
/// into a clean, standalone, zero-bundler `index.html` web application.
/// - Default (`allow_js = false`): strips all user `<script>` tags (XSS-safe by default).
/// - Opt-in (`compile_to_web_html_with_options(..., true)`): preserves developer-authored `<script>` tags.
pub fn compile_to_web_html(src: &str, base_dir: Option<&Path>) -> Result<String, String> {
    compile_to_web_html_with_options(src, base_dir, false)
}

/// Compiles a `.hny` / `.htmp` document to standalone HTML, optionally preserving developer `<script>` tags (`--allow-js`).
pub fn compile_to_web_html_with_options(
    src: &str,
    base_dir: Option<&Path>,
    allow_js: bool,
) -> Result<String, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let rt = HoneyRuntime::from_source_with_policy(src, base_dir, SandboxPolicy::Sandboxed)
        .map_err(|e| e.to_string())?;

    let mut css_rules = String::new();
    let mut all_stmts = doc.style_blocks.clone();
    let mut style_visited = BTreeSet::new();
    collect_nested_styles(&doc.roots, base_dir, &mut style_visited, &mut all_stmts);

    // Emit pure visual CSS rules from `<style>` and linked stylesheets
    emit_css_rules(&all_stmts, &mut css_rules);

    // Collect interactive pieces (events, top-level timers, functions, bindings)
    let mut events: Vec<(String, String, Vec<Stmt>)> = Vec::new();
    collect_events(&all_stmts, &mut events);
    let mut top_timers: Vec<Stmt> = all_stmts
        .iter()
        .filter(|s| matches!(s, Stmt::Every { .. } | Stmt::After { .. }))
        .cloned()
        .collect();
    let _ = &mut top_timers;

    let mut fns: Vec<(String, Vec<String>, Vec<Stmt>)> = Vec::new();
    let mut fn_visited = BTreeSet::new();
    collect_functions(&doc.roots, base_dir, &mut fn_visited, &mut fns);
    for st in &all_stmts {
        if let Stmt::FnDef {
            name, params, body, ..
        } = st
        {
            fns.push((name.clone(), params.clone(), body.clone()));
        }
    }

    let mut scenes: Vec<serde_json::Value> = Vec::new();
    collect_scenes_from_ast(&doc.roots, &mut scenes);

    let title = find_title(&rt.dom).unwrap_or_else(|| "HoneyScript App".to_string());
    let mut body_html = String::new();
    let mut if_conds: Vec<String> = Vec::new();
    let mut scene_idx: usize = 0;
    render_body_nodes(&rt.dom, &mut body_html, &mut if_conds, &mut scene_idx);

    let has_thumbstick = rt
        .dom
        .nodes
        .iter()
        .any(|n| !n.removed && n.tag.eq_ignore_ascii_case("thumbstick"));

    let needs_runtime = !events.is_empty()
        || !top_timers.is_empty()
        || !fns.is_empty()
        || !rt.fetches.is_empty()
        || !if_conds.is_empty()
        || !scenes.is_empty()
        || has_thumbstick
        || rt
            .dom
            .nodes
            .iter()
            .any(|n| !n.removed && n.attrs.contains_key("bind"));

    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n");
    out.push_str("  <meta charset=\"utf-8\" />\n");
    out.push_str("  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(&title)));
    if !css_rules.trim().is_empty() || !scenes.is_empty() || has_thumbstick {
        out.push_str("  <style>\n");
        if !scenes.is_empty() {
            out.push_str("    .hny-scene-wrap { position: relative; overflow: hidden; }\n");
            out.push_str("    .hny-scene-canvas { width: 100%; height: 100%; display: block; }\n");
        }
        if has_thumbstick {
            out.push_str("    .hny-thumbstick { position: relative; touch-action: none; user-select: none; -webkit-user-select: none; border-radius: 50%; display: flex; align-items: center; justify-content: center; cursor: grab; }\n");
            out.push_str("    .hny-thumbstick:active { cursor: grabbing; }\n");
            out.push_str("    .hny-thumbstick.hny-thumb-floating { border-radius: 0; background: transparent !important; border: none !important; box-shadow: none !important; backdrop-filter: none !important; display: block; }\n");
            out.push_str("    .hny-thumb-base { position: relative; width: 100%; height: 100%; border-radius: 50%; display: flex; align-items: center; justify-content: center; pointer-events: none; }\n");
            out.push_str("    .hny-thumb-floating .hny-thumb-base { position: absolute; width: 112px; height: 112px; left: 76px; top: calc(100% - 76px); transform: translate(-50%, -50%); background: radial-gradient(circle at 50% 50%, rgba(16,16,20,0.22), rgba(8,8,10,0.44)); border: 1.5px solid rgba(255,255,255,0.28); box-shadow: 0 8px 26px rgba(0,0,0,0.32); backdrop-filter: blur(6px); opacity: 0.26; transition: opacity 0.18s ease; }\n");
            out.push_str("    .hny-thumb-floating.hny-dragging .hny-thumb-base { opacity: 0.76; border-color: rgba(229,184,75,0.58); }\n");
            out.push_str("    .hny-thumb-ring { position: absolute; inset: 10px; border-radius: 50%; border: 1px dashed rgba(255,255,255,0.26); pointer-events: none; }\n");
            out.push_str("    .hny-thumb-knob { width: 42%; height: 42%; border-radius: 50%; background: radial-gradient(circle at 35% 30%, rgba(255,248,220,0.88), rgba(229,184,75,0.72) 58%, rgba(154,109,22,0.76) 100%); box-shadow: 0 4px 14px rgba(0,0,0,0.42), inset 0 1px 2px rgba(255,255,255,0.55); border: 1.5px solid rgba(255,255,255,0.42); pointer-events: none; will-change: transform; transition: transform 0.09s ease-out; }\n");
            out.push_str("    .hny-thumbstick.hny-dragging .hny-thumb-knob { transition: none; }\n");
        }
        out.push_str(&escape_css_for_style_tag(&css_rules));
        out.push_str("  </style>\n");
    }
    out.push_str("</head>\n<body>\n");
    out.push_str(&body_html);

    if !scenes.is_empty() {
        out.push_str("\n<script>\n");
        out.push_str(SCENE3D_RUNTIME_JS);
        out.push_str("\n</script>\n");
    }

    if needs_runtime {
        out.push_str("\n<script>\n// HoneyScript (HTML+) v2.1 Compiled Reactive Runtime (zero dependencies)\n(function(){\n");
        let state_json = escape_for_script_tag(
            &serde_json::to_string(
                &rt.state
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_json()))
                    .collect::<BTreeMap<String, serde_json::Value>>(),
            )
            .unwrap_or_else(|_| "{}".into()),
        );
        let consts_json = escape_for_script_tag(
            &serde_json::to_string(&rt.constants).unwrap_or_else(|_| "[]".into()),
        );
        out.push_str(&format!("  const $S = {};\n", state_json));
        out.push_str(&format!("  const $C = new Set({});\n", consts_json));
        out.push_str("  function $get(k){ if(k.includes('.')){ const [a,b]=k.split('.'); return ($S[a]&&$S[a][b]!==undefined)?$S[a][b]:''; } return $S[k]; }\n");
        out.push_str("  function $set(k,v){ const root=k.split('.')[0]; if($C.has(root)) throw new Error('Cannot reassign constant $'+root); if(k.includes('.')){ const [a,b]=k.split('.'); if(!$S[a]||typeof $S[a]!=='object') $S[a]={}; $S[a][b]=v; } else { $S[k]=v; } $refresh(); }\n");
        out.push_str("  function $interp(s){ return String(s).replace(/\\\\\\$/g,'\\u0000').replace(/\\{\\$?([a-zA-Z0-9_.-]+(?:\\([^}]*\\))?)\\}/g,(_,expr)=>{ if(expr.startsWith('len(')){ const v=expr.slice(4,-1).replace(/^\\$/,'').trim(); const x=$get(v); return x?x.length:0; } const val=$get(expr); return val!==undefined?val:''; }).replace(/\\$([a-zA-Z_][a-zA-Z0-9_.-]*)/g,(_,k)=>{ const val=$get(k); return val!==undefined?val:'$'+k; }).replace(/\\u0000/g,'$'); }\n");
        out.push_str("  function len(x){ return x ? x.length : 0; }\n");
        out.push_str("  function round(x){ return Math.round(Number(x)||0); }\n");
        out.push_str("  function floor(x){ return Math.floor(Number(x)||0); }\n");
        out.push_str("  function ceil(x){ return Math.ceil(Number(x)||0); }\n");
        out.push_str("  function abs(x){ return Math.abs(Number(x)||0); }\n");
        out.push_str("  function min(a,b){ return Math.min(Number(a)||0, Number(b)||0); }\n");
        out.push_str("  function max(a,b){ return Math.max(Number(a)||0, Number(b)||0); }\n");
        out.push_str("  function random(a,b){ return Math.floor(Math.random()*(b-a+1))+a; }\n");
        out.push_str("  function lowercase(s){ return String(s??'').toLowerCase(); }\n");
        out.push_str("  function lower(s){ return String(s??'').toLowerCase(); }\n");
        out.push_str("  function uppercase(s){ return String(s??'').toUpperCase(); }\n");
        out.push_str("  function upper(s){ return String(s??'').toUpperCase(); }\n");
        out.push_str("  function trim(s){ return String(s??'').trim(); }\n");
        out.push_str("  function concat(){ return Array.prototype.slice.call(arguments).map(x=>x===undefined||x===null?'':String(x)).join(''); }\n");
        out.push_str("  function contains(a,b){ return Array.isArray(a)?a.includes(b):String(a??'').includes(String(b??'')); }\n");
        out.push_str("  function $startsWith(s,p){ return String(s??'').startsWith(String(p??'')); }\n");
        out.push_str("  function $endsWith(s,p){ return String(s??'').endsWith(String(p??'')); }\n");
        out.push_str("  function replace(s,a,b){ const f=String(a??''); return f?String(s??'').split(f).join(String(b??'')):String(s??''); }\n");
        out.push_str("  function clamp(v,lo,hi){ const a=Number(lo)||0,b=Number(hi)||0; return Math.min(Math.max(Number(v)||0,Math.min(a,b)),Math.max(a,b)); }\n");
        out.push_str("  function $validEmail(s){ const t=String(s??'').trim(); return /^[^\\s@]+@[^\\s@]+\\.[a-zA-Z]{2,}$/.test(t); }\n");
        out.push_str("  function $validUrl(s){ const t=String(s??'').trim(); return /^https?:\\/\\/[^\\s]+\\.[^\\s]+|^https?:\\/\\/localhost/.test(t); }\n");
        out.push_str("  function $formError(sel){ const f=document.querySelector(sel); if(!f) return 'Form not found.'; const fields=f.querySelectorAll('input,textarea,select'); for(const el of fields){ const label=el.getAttribute('name')||el.id||el.getAttribute('data-hny-bind')||'field'; const v=String(el.value??'').trim(); if(el.hasAttribute('required')&&!v) return label+' is required.'; if(!v) continue; const ty=(el.getAttribute('type')||'').toLowerCase(); if(ty==='email'&&!$validEmail(v)) return label+' must be a valid email address.'; if(ty==='url'&&!$validUrl(v)) return label+' must be a valid http(s) URL.'; if(ty==='number'){ const n=Number(v); if(Number.isNaN(n)) return label+' must be a valid number.'; if(el.hasAttribute('min')&&n<Number(el.getAttribute('min'))) return label+' must be at least '+el.getAttribute('min')+'.'; if(el.hasAttribute('max')&&n>Number(el.getAttribute('max'))) return label+' must be at most '+el.getAttribute('max')+'.'; } const minl=Number(el.getAttribute('minlength')); if(minl>0&&v.length<minl) return label+' must be at least '+minl+' characters.'; const maxl=Number(el.getAttribute('maxlength')); if(maxl>0&&v.length>maxl) return label+' must be at most '+maxl+' characters.'; } return ''; }\n");
        out.push_str("  function $validForm(sel){ return $formError(sel) === ''; }\n");
        out.push_str("  const $IF = [\n");
        for cond_js in &if_conds {
            out.push_str(&format!("    function(){{ try{{ return Boolean({}); }}catch(_){{ return false; }} }},\n", cond_js));
        }
        out.push_str("  ];\n");
        out.push_str("  function $refresh(){\n");
        out.push_str("    document.querySelectorAll('[data-hny-text]').forEach(el=>{ el.textContent = $interp(el.getAttribute('data-hny-text')); });\n");
        out.push_str("    document.querySelectorAll('[data-hny-bind]').forEach(el=>{ const k=el.getAttribute('data-hny-bind'); if(document.activeElement!==el) el.value = $get(k)??''; });\n");
        out.push_str("    document.querySelectorAll('[data-hny-if]').forEach(el=>{ const idx=Number(el.getAttribute('data-hny-if')); const fn=$IF[idx]; if(fn) el.style.display = fn()?'':'none'; });\n");
        out.push_str("  }\n");
        out.push_str("  const $F = {};\n");

        for (fname, params, body) in &fns {
            let js_params: Vec<String> = params.iter().map(|p| sanitize_js_ident(p)).collect();
            out.push_str(&format!(
                "  $F[{}] = function({}) {{\n",
                serde_json::to_string(fname).unwrap_or_else(|_| "\"\"".into()),
                js_params.join(", ")
            ));
            let mut body_js = String::new();
            emit_js_stmts(body, &js_params, 2, &mut body_js);
            out.push_str(&body_js);
            out.push_str("  };\n");
        }

        // Bind `<input bind="...">`
        out.push_str("  document.querySelectorAll('[data-hny-bind]').forEach(el=>{\n");
        out.push_str("    el.addEventListener('input', ()=>{ $set(el.getAttribute('data-hny-bind'), el.value); });\n");
        out.push_str("  });\n");

        // Wire HTSL CSS pseudo-events (`:click`, `:enter`, `:input`, `:load`)
        for (sel, ev, body) in &events {
            let mut body_js = String::new();
            emit_js_stmts(body, &[], 3, &mut body_js);
            let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"body\"".into());
            match ev.as_str() {
                "load" | "start" => {
                    out.push_str(&format!("  try{{\n{}}}catch(e){{ console.error(e); }}\n", body_js));
                }
                "enter" => {
                    out.push_str(&format!(
                        "  document.querySelectorAll({}).forEach(el=>el.addEventListener('keydown', e=>{{\n    if(e.key==='Enter'){{\n{}    }}\n  }}));\n",
                        sel_json, body_js
                    ));
                }
                "submit" => {
                    out.push_str(&format!(
                        "  document.querySelectorAll({}).forEach(el=>el.addEventListener('submit', e=> {{\n    e.preventDefault();\n{}  }}));\n",
                        sel_json, body_js
                    ));
                }
                "click" | "input" | "change" => {
                    out.push_str(&format!(
                        "  document.querySelectorAll({}).forEach(el=>el.addEventListener('{}', ()=> {{\n{}  }}));\n",
                        sel_json, ev, body_js
                    ));
                }
                "press" => {
                    out.push_str(&format!(
                        "  document.querySelectorAll({}).forEach(el=>{{\n    el.style.touchAction='none';\n    el.addEventListener('contextmenu', e=>e.preventDefault());\n    el.addEventListener('pointerdown', e=>{{\n      e.preventDefault();\n      try{{ el.setPointerCapture(e.pointerId); }}catch(_){{}}\n      el.classList.add('hny-pressed');\n{}    }});\n  }});\n",
                        sel_json, body_js
                    ));
                }
                "release" => {
                    out.push_str(&format!(
                        "  document.querySelectorAll({}).forEach(el=>{{\n    const _rel = e=>{{\n      if(!el.classList.contains('hny-pressed')) return;\n      el.classList.remove('hny-pressed');\n{}    }};\n    el.addEventListener('pointerup', _rel);\n    el.addEventListener('pointercancel', _rel);\n    el.addEventListener('lostpointercapture', _rel);\n  }});\n",
                        sel_json, body_js
                    ));
                }
                "keydown" | "keyup" => {
                    let prevent = if ev == "keydown" {
                        "if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown',' '].includes(e.key)) e.preventDefault();\n    "
                    } else {
                        ""
                    };
                    out.push_str(&format!(
                        "  window.addEventListener('{}', e=>{{\n    {}$S['key'] = (e.key === ' ' ? 'Space' : e.key);\n{}  }});\n",
                        ev, prevent, body_js
                    ));
                }
                _ => {}
            }
        }

        // Bind native `<thumbstick mode="fixed|floating" bind-x="$..." bind-y="$..." />` multi-touch analog controls
        if has_thumbstick {
            out.push_str("  document.querySelectorAll('[data-hny-thumbstick]').forEach(el=>{\n");
            out.push_str("    const mode = el.getAttribute('data-hny-thumbstick') || 'fixed';\n");
            out.push_str("    const isFloat = mode === 'floating';\n");
            out.push_str("    const kx = el.getAttribute('data-hny-bind-x') || '';\n");
            out.push_str("    const ky = el.getAttribute('data-hny-bind-y') || '';\n");
            out.push_str("    const base = el.querySelector('.hny-thumb-base');\n");
            out.push_str("    const knob = el.querySelector('.hny-thumb-knob');\n");
            out.push_str("    let pid = null, anchorX = 0, anchorY = 0;\n");
            out.push_str("    function updateStick(clientX, clientY){\n");
            out.push_str("      let cx = anchorX, cy = anchorY, maxR = 44;\n");
            out.push_str("      if(!isFloat){\n");
            out.push_str("        const r = el.getBoundingClientRect();\n");
            out.push_str("        cx = r.left + r.width * 0.5; cy = r.top + r.height * 0.5;\n");
            out.push_str("        maxR = Math.max(12, r.width * 0.36);\n");
            out.push_str("      }\n");
            out.push_str("      let dx = clientX - cx, dy = clientY - cy;\n");
            out.push_str("      const dist = Math.hypot(dx, dy);\n");
            out.push_str("      if(dist > maxR){ dx = (dx / dist) * maxR; dy = (dy / dist) * maxR; }\n");
            out.push_str("      const nx = Math.round((dx / maxR) * 1000) / 1000;\n");
            out.push_str("      const ny = Math.round((-dy / maxR) * 1000) / 1000;\n");
            out.push_str("      if(knob) knob.style.transform = 'translate(' + dx.toFixed(1) + 'px,' + dy.toFixed(1) + 'px)';\n");
            out.push_str("      if(kx) $S[kx] = nx; if(ky) $S[ky] = ny;\n");
            out.push_str("    }\n");
            out.push_str("    function resetStick(){\n");
            out.push_str("      pid = null; el.classList.remove('hny-dragging');\n");
            out.push_str("      if(knob) knob.style.transform = 'translate(0px,0px)';\n");
            out.push_str("      if(isFloat && base){ base.style.left = ''; base.style.top = ''; }\n");
            out.push_str("      if(kx) $S[kx] = 0; if(ky) $S[ky] = 0;\n");
            out.push_str("    }\n");
            out.push_str("    el.addEventListener('contextmenu', e=>e.preventDefault());\n");
            out.push_str("    el.addEventListener('pointerdown', e=>{\n");
            out.push_str("      e.preventDefault(); pid = e.pointerId; el.classList.add('hny-dragging');\n");
            out.push_str("      try{ el.setPointerCapture(pid); }catch(_){}\n");
            out.push_str("      if(isFloat){\n");
            out.push_str("        anchorX = e.clientX; anchorY = e.clientY;\n");
            out.push_str("        const r = el.getBoundingClientRect();\n");
            out.push_str("        if(base){ base.style.left = (e.clientX - r.left).toFixed(1) + 'px'; base.style.top = (e.clientY - r.top).toFixed(1) + 'px'; }\n");
            out.push_str("      }\n");
            out.push_str("      updateStick(e.clientX, e.clientY);\n");
            out.push_str("    });\n");
            out.push_str("    el.addEventListener('pointermove', e=>{ if(e.pointerId === pid){ e.preventDefault(); updateStick(e.clientX, e.clientY); } });\n");
            out.push_str("    el.addEventListener('pointerup', e=>{ if(e.pointerId === pid) resetStick(); });\n");
            out.push_str("    el.addEventListener('pointercancel', e=>{ if(e.pointerId === pid) resetStick(); });\n");
            out.push_str("    el.addEventListener('lostpointercapture', ()=>{ if(pid !== null) resetStick(); });\n");
            out.push_str("  });\n");
        }

        // Start top-level `@every(...)` and `@after(...)` timers
        if !top_timers.is_empty() {
            let mut timer_js = String::new();
            emit_js_stmts(&top_timers, &[], 1, &mut timer_js);
            out.push_str(&timer_js);
        }

        // Mount declarative `<scene>` WebGL2 3D viewports bound to live `$S` state
        if !scenes.is_empty() {
            let scenes_json = escape_for_script_tag(
                &serde_json::to_string(&scenes).unwrap_or_else(|_| "[]".into()),
            );
            out.push_str(&format!("  const $SCENES = {};\n", scenes_json));
            out.push_str("  document.querySelectorAll('canvas[data-hny-scene]').forEach(cv=>{\n");
            out.push_str("    const idx = Number(cv.getAttribute('data-hny-scene'));\n");
            out.push_str("    if(window.__hnyMountScene3D && $SCENES[idx]) window.__hnyMountScene3D(cv, $SCENES[idx], $get);\n");
            out.push_str("  });\n");
        }

        if allow_js {
            out.push_str("  window.$HONEY = { state: $S, refresh: $refresh };\n");
        }
        out.push_str("  $refresh();\n})();\n</script>\n");
    }

    if allow_js {
        let user_scripts = extract_user_script_tags(&doc.roots);
        if !user_scripts.is_empty() {
            out.push_str(&user_scripts);
        }
    }

    out.push_str("</body>\n</html>\n");
    Ok(out)
}

/// Renders developer-authored `<script>` tags from a parsed document ONLY when `--allow-js` is opted in.
pub fn extract_user_script_tags(nodes: &[HtmlNode]) -> String {
    let mut out = String::new();
    fn walk(nodes: &[HtmlNode], out: &mut String) {
        for n in nodes {
            if n.tag.eq_ignore_ascii_case("script") {
                out.push_str("\n<script");
                for k in &n.attr_order {
                    let kl = k.to_ascii_lowercase();
                    if matches!(
                        kl.as_str(),
                        "src" | "type" | "defer" | "async" | "nomodule" | "integrity" | "crossorigin" | "id"
                    ) {
                        if let Some(v) = n.attrs.get(k) {
                            if kl == "src" && !is_safe_url(v) {
                                continue;
                            }
                            if v == "true" && matches!(kl.as_str(), "defer" | "async" | "nomodule") {
                                out.push_str(&format!(" {}", kl));
                            } else {
                                out.push_str(&format!(" {}=\"{}\"", kl, escape_attr(v)));
                            }
                        }
                    }
                }
                out.push('>');
                if !n.text.trim().is_empty() {
                    out.push('\n');
                    // Preserve valid JS operators (`<`, `>`, `=>`) while preventing `</script` breakout
                    let safe_js = n
                        .text
                        .replace("</script", "<\\/script")
                        .replace("</SCRIPT", "<\\/SCRIPT")
                        .replace("</Script", "<\\/Script");
                    out.push_str(&safe_js);
                    out.push('\n');
                }
                out.push_str("</script>\n");
                continue;
            }
            walk(&n.children, out);
        }
    }
    walk(nodes, &mut out);
    out
}

/// Compiles a `.hny` document into **100% pure HTML + CSS with ZERO bytes of JavaScript**!
/// Resolves all `<link rel="honey">` partials, `<define>` custom tags, `<each>`, `if="..."`, and `$var` interpolations.
pub fn compile_to_zero_js_web_html(src: &str, base_dir: Option<&Path>) -> Result<String, String> {
    compile_to_zero_js_web_html_with_options(src, base_dir, false)
}

/// Static HTML+ build with optional opt-in `--allow-js` preserving developer `<script>` tags.
pub fn compile_to_zero_js_web_html_with_options(
    src: &str,
    base_dir: Option<&Path>,
    allow_js: bool,
) -> Result<String, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let rt = HoneyRuntime::from_source_with_policy(src, base_dir, SandboxPolicy::Sandboxed)
        .map_err(|e| e.to_string())?;
    let css_rules = extract_document_css(&doc, base_dir);
    let mut html = render_zero_js_runtime_html(&rt, &css_rules, None);
    if allow_js {
        let user_scripts = extract_user_script_tags(&doc.roots);
        if !user_scripts.is_empty() {
            html = html.replacen("</body>", &format!("{}</body>", user_scripts), 1);
        }
    }
    Ok(html)
}

/// Compiles an `.htmp` / `.hny` document into a ready-to-deploy **`.php` file**!
/// - Resolves `<link rel="include">`, `<define>` custom components, `<each>`, `if="..."`, pure `<style>`, and HTML+ `$var`s.
/// - Preserves every `<?php ... ?>` and `<?= ... ?>` block verbatim (placing leading top-level PHP blocks before `<!DOCTYPE html>` so `session_start()` and `header()` work cleanly).
/// - Ships 0 bytes of JavaScript by default (pass `allow_js = true` for opt-in `<script>` passthrough too).
pub fn compile_to_php_html(
    src: &str,
    base_dir: Option<&Path>,
    allow_js: bool,
) -> Result<String, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let rt = HoneyRuntime::from_source_with_policy(src, base_dir, SandboxPolicy::Sandboxed)
        .map_err(|e| e.to_string())?;
    let css_rules = extract_document_css(&doc, base_dir);

    // Emit any leading top-level `<?php ... ?>` blocks before `<!DOCTYPE html>` (for session_start / headers)
    let mut prologue = String::new();
    let mut prologue_uids: BTreeSet<NodeId> = BTreeSet::new();
    for &r in &rt.dom.roots {
        if let Some(n) = rt.dom.get(r) {
            if n.tag == "__php__" {
                prologue.push_str(&n.text);
                prologue.push('\n');
                prologue_uids.insert(r);
                continue;
            }
            if matches!(n.tag.to_ascii_lowercase().as_str(), "var" | "const" | "array" | "object" | "define" | "type" | "import") {
                continue;
            }
            break;
        }
    }

    let mut html = render_zero_js_runtime_html_opts(&rt, &css_rules, None, true, &prologue_uids);
    if allow_js {
        let user_scripts = extract_user_script_tags(&doc.roots);
        if !user_scripts.is_empty() {
            html = html.replacen("</body>", &format!("{}</body>", user_scripts), 1);
        }
    }
    if prologue.is_empty() {
        Ok(html)
    } else {
        Ok(format!("{}{}", prologue, html))
    }
}

/// Extracts pure visual CSS rules from a parsed `.hny` document and its linked stylesheets.
pub fn extract_document_css(doc: &crate::ast::HoneyDocument, base_dir: Option<&Path>) -> String {
    let mut css_rules = String::new();
    let mut all_stmts = doc.style_blocks.clone();
    let mut visited = BTreeSet::new();
    collect_nested_styles(&doc.roots, base_dir, &mut visited, &mut all_stmts);
    emit_css_rules(&all_stmts, &mut css_rules);
    css_rules
}

/// Renders a live Rust `HoneyRuntime` DOM tree into **100% pure Zero-JS HTML + CSS**.
/// When `form_action` is `Some("/_hny/event")` (used by `honey serve`), every `<button>` and `<input bind="...">`
/// becomes a native HTML form control that POSTs directly to the Rust VM — giving full live DOM manipulation
/// in Chrome/Safari/Firefox with **0 bytes of JavaScript**!
pub fn render_zero_js_runtime_html(
    rt: &HoneyRuntime,
    css_rules: &str,
    form_action: Option<&str>,
) -> String {
    render_zero_js_runtime_html_opts(rt, css_rules, form_action, false, &BTreeSet::new())
}

fn render_zero_js_runtime_html_opts(
    rt: &HoneyRuntime,
    css_rules: &str,
    form_action: Option<&str>,
    allow_php: bool,
    skip_uids: &BTreeSet<NodeId>,
) -> String {
    let title = find_title(&rt.dom).unwrap_or_else(|| "HoneyScript App".to_string());
    let mut body_html = String::new();
    render_zero_js_body_nodes(rt, form_action.is_some(), allow_php, skip_uids, &mut body_html);

    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n");
    out.push_str("  <meta charset=\"utf-8\" />\n");
    out.push_str("  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(&title)));
    if !css_rules.trim().is_empty() {
        out.push_str("  <style>\n");
        out.push_str(&escape_css_for_style_tag(css_rules));
        out.push_str("  </style>\n");
    }
    out.push_str("</head>\n<body>\n");
    if let Some(action) = form_action {
        out.push_str(&format!(
            "  <form method=\"POST\" action=\"{}\" style=\"margin:0;\">\n",
            escape_attr(action)
        ));
        out.push_str(&body_html);
        out.push_str("  </form>\n");
    } else {
        out.push_str(&body_html);
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn render_zero_js_body_nodes(
    rt: &HoneyRuntime,
    server_forms: bool,
    allow_php: bool,
    skip_uids: &BTreeSet<NodeId>,
    out: &mut String,
) {
    if let Some(body_node) = rt
        .dom
        .nodes
        .iter()
        .find(|n| !n.removed && n.tag.eq_ignore_ascii_case("body"))
    {
        for &cid in &body_node.children {
            render_zero_js_node(rt, cid, server_forms, allow_php, skip_uids, None, 2, out);
        }
        return;
    }
    for &r in &rt.dom.roots {
        render_zero_js_node(rt, r, server_forms, allow_php, skip_uids, None, 2, out);
    }
}

fn render_zero_js_node(
    rt: &HoneyRuntime,
    uid: NodeId,
    server_forms: bool,
    allow_php: bool,
    skip_uids: &BTreeSet<NodeId>,
    enclosing_form_uid: Option<NodeId>,
    depth: usize,
    out: &mut String,
) {
    if skip_uids.contains(&uid) {
        return;
    }
    let Some(n) = rt.dom.get(uid) else { return };
    if !n.visible {
        return;
    }
    let tl = n.tag.to_ascii_lowercase();
    if tl == "__php__" {
        if allow_php {
            out.push_str(&"  ".repeat(depth));
            out.push_str(&n.text);
            out.push('\n');
        }
        return;
    }
    if is_dangerous_html_tag(&tl)
        || matches!(
            tl.as_str(),
            "head" | "title" | "meta" | "link" | "style" | "rules" | "function" | "fn" | "define"
                | "route" | "fetch" | "var" | "const" | "array" | "object" | "struct" | "arena"
                | "buffer" | "channel" | "extern" | "asm" | "template" | "file" | "db" | "test"
                | "eval" | "tensor" | "model" | "agent" | "tool" | "shader" | "compute"
                | "socket" | "stream" | "supervisor" | "type" | "schema" | "import" | "import-wasm"
                | "thread" | "unsafe"
        )
    {
        return;
    }
    if tl == "html" || tl == "body" || tl == "each" {
        for &cid in &n.children {
            render_zero_js_node(rt, cid, server_forms, allow_php, skip_uids, enclosing_form_uid, depth, out);
        }
        return;
    }

    let indent = "  ".repeat(depth);
    let next_form_uid = if tl == "form" { Some(uid) } else { enclosing_form_uid };
    let html_tag = if server_forms && tl == "form" {
        "div"
    } else if tl.contains('-') || tl == "ui" || !is_valid_html_ident(&n.tag) {
        "div"
    } else {
        n.tag.as_str()
    };

    out.push_str(&format!("{}<{}", indent, html_tag));
    for (k, v) in &n.attrs {
        let kl = k.to_ascii_lowercase();
        if !is_valid_html_ident(k) || is_dangerous_html_attr(&kl) {
            continue;
        }
        if kl == "bind" {
            if server_forms {
                let var_key = v.trim_start_matches('$');
                let cur_val = rt
                    .get_var(var_key)
                    .map(|hv| hv.to_display_string())
                    .unwrap_or_default();
                out.push_str(&format!(
                    " name=\"_hny_bind_{}\" value=\"{}\"",
                    escape_attr(var_key),
                    escape_attr(&cur_val)
                ));
            }
            continue;
        }
        if kl == "if" || (kl == "style" && v.contains('@')) {
            continue;
        }
        let has_php_attr = allow_php && (v.contains("<?php") || v.contains("<?="));
        if matches!(kl.as_str(), "href" | "src" | "action") && !has_php_attr && !is_safe_url(v) {
            continue;
        }
        if server_forms && tl == "button" && (kl == "type" || kl == "name" || kl == "value") {
            continue;
        }
        if server_forms && tl == "input" && n.attrs.contains_key("bind") && (kl == "name" || kl == "value") {
            continue;
        }
        if has_php_attr {
            out.push_str(&format!(" {}=\"{}\"", k, v));
        } else {
            out.push_str(&format!(" {}=\"{}\"", k, escape_attr(v)));
        }
    }

    if server_forms && tl == "button" {
        let is_submit_btn = enclosing_form_uid.is_some()
            && n.attrs
                .get("type")
                .map(|t| t.eq_ignore_ascii_case("submit"))
                .unwrap_or(false);
        if is_submit_btn {
            if let Some(fuid) = enclosing_form_uid {
                out.push_str(&format!(
                    " type=\"submit\" name=\"_hny_submit\" value=\"uid:{}\"",
                    fuid
                ));
            }
        } else {
            out.push_str(&format!(
                " type=\"submit\" name=\"_hny_click\" value=\"uid:{}\"",
                uid
            ));
        }
    }

    if !n.styles.is_empty() && !n.attrs.contains_key("style") {
        let css: Vec<String> = n
            .styles
            .iter()
            .map(|(sk, sv)| format!("{}: {}", sk, sv.to_display_string()))
            .collect();
        out.push_str(&format!(" style=\"{}\"", escape_attr(&css.join("; "))));
    }

    let is_void = matches!(tl.as_str(), "input" | "img" | "br" | "hr");
    if is_void {
        out.push_str(" />\n");
        return;
    }

    out.push('>');
    if !n.text.is_empty() {
        out.push_str(&escape_html(&n.text));
    }
    if !n.children.is_empty() {
        out.push('\n');
        for &cid in &n.children {
            render_zero_js_node(rt, cid, server_forms, allow_php, skip_uids, next_form_uid, depth + 1, out);
        }
        out.push_str(&indent);
    }
    out.push_str(&format!("</{}>\n", html_tag));
}

fn collect_nested_styles(
    nodes: &[HtmlNode],
    base_dir: Option<&Path>,
    visited: &mut BTreeSet<PathBuf>,
    out: &mut Vec<Stmt>,
) {
    if visited.len() >= MAX_INCLUDE_DEPTH {
        return;
    }
    for n in nodes {
        if n.tag.eq_ignore_ascii_case("style") || n.tag.eq_ignore_ascii_case("rules") {
            out.extend(n.inline_stmts.clone());
        } else if n.tag.eq_ignore_ascii_case("link") {
            if let (Some(rel), Some(href)) = (n.attrs.get("rel"), n.attrs.get("href")) {
                if let Some(dir) = base_dir {
                    if let Ok(path) = resolve_confined_path(dir, href) {
                        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                        if !visited.insert(canon) {
                            continue;
                        }
                        if rel.eq_ignore_ascii_case("stylesheet") {
                            if let Ok(css) = std::fs::read_to_string(&path) {
                                if let Ok(stmts) = crate::parser::parse_style_block(&css, 1) {
                                    out.extend(stmts);
                                }
                            }
                        } else if matches!(
                            rel.to_ascii_lowercase().as_str(),
                            "honey" | "include" | "html+" | "htmp"
                        ) {
                            if let Ok(sub_src) = std::fs::read_to_string(&path) {
                                if let Ok(sub_doc) = parse_honey_document(&sub_src) {
                                    out.extend(sub_doc.style_blocks);
                                    collect_nested_styles(&sub_doc.roots, path.parent(), visited, out);
                                }
                            }
                        }
                    }
                }
            }
        }
        collect_nested_styles(&n.children, base_dir, visited, out);
    }
}

fn collect_functions(
    nodes: &[HtmlNode],
    base_dir: Option<&Path>,
    visited: &mut BTreeSet<PathBuf>,
    out: &mut Vec<(String, Vec<String>, Vec<Stmt>)>,
) {
    if visited.len() >= MAX_INCLUDE_DEPTH {
        return;
    }
    for n in nodes {
        let tl = n.tag.to_ascii_lowercase();
        if tl == "function" || tl == "fn" {
            if let Some(name) = n.attrs.get("name") {
                let params: Vec<String> = n
                    .attrs
                    .get("args")
                    .map(|raw| {
                        raw.split(',')
                            .map(|s| s.trim().trim_start_matches('$').to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                out.push((name.clone(), params, n.inline_stmts.clone()));
            }
        } else if tl == "link" {
            if let (Some(rel), Some(href)) = (n.attrs.get("rel"), n.attrs.get("href")) {
                if matches!(
                    rel.to_ascii_lowercase().as_str(),
                    "honey" | "include" | "html+" | "htmp"
                ) {
                    if let Some(dir) = base_dir {
                        if let Ok(path) = resolve_confined_path(dir, href) {
                            let canon =
                                std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                            if !visited.insert(canon) {
                                continue;
                            }
                            if let Ok(sub_src) = std::fs::read_to_string(&path) {
                                if let Ok(sub_doc) = parse_honey_document(&sub_src) {
                                    collect_functions(&sub_doc.roots, path.parent(), visited, out);
                                }
                            }
                        }
                    }
                }
            }
        }
        if tl != "define" {
            collect_functions(&n.children, base_dir, visited, out);
        }
    }
}

fn collect_events(stmts: &[Stmt], out: &mut Vec<(String, String, Vec<Stmt>)>) {
    for st in stmts {
        if let Stmt::OnEvent {
            target_selector,
            event,
            body,
            ..
        } = st
        {
            out.push((
                target_selector.clone().unwrap_or_else(|| "body".to_string()),
                event.clone(),
                body.clone(),
            ));
        }
    }
}

fn emit_css_rules(stmts: &[Stmt], out: &mut String) {
    for st in stmts {
        match st {
            Stmt::SelectorBlock { selector, body, .. } => {
                let decls = extract_visual_css_decls(body);
                if !decls.is_empty() {
                    out.push_str(&format!("    {} {{ {} }}\n", selector, decls.join(" ")));
                }
            }
            Stmt::OnEvent {
                target_selector: Some(sel),
                event,
                body,
                ..
            } if event.eq_ignore_ascii_case("hover")
                && body.iter().all(|s| matches!(s, Stmt::Property { .. })) =>
            {
                let decls = extract_visual_css_decls(body);
                if !decls.is_empty() {
                    out.push_str(&format!("    {}:hover {{ {} }}\n", sel, decls.join(" ")));
                }
            }
            Stmt::RawCssRule(raw) => {
                out.push_str("    ");
                out.push_str(raw);
                out.push('\n');
            }
            _ => {}
        }
    }
}

fn extract_visual_css_decls(body: &[Stmt]) -> Vec<String> {
    let mut decls = Vec::new();
    for s in body {
        if let Stmt::Property { name, value, .. } = s {
            if !matches!(
                name.to_ascii_lowercase().as_str(),
                "notify" | "say" | "print" | "log" | "emit-signal" | "reply-json"
            ) {
                let v = expr_to_css_val(value);
                if !v.is_empty() {
                    decls.push(format!("{}: {};", name, v));
                }
            }
        }
    }
    decls
}

fn expr_to_css_val(expr: &Expr) -> String {
    match expr {
        Expr::Literal(v) => v.to_display_string(),
        Expr::RawTokens(s) => s.clone(),
        Expr::SelectorRef(s) => s.clone(),
        Expr::Var(s) => s.clone(),
        Expr::Unary {
            op: UnaryOp::Neg,
            rhs,
        } => format!("-{}", expr_to_css_val(rhs)),
        Expr::Call { name, args } => {
            let parts: Vec<String> = args.iter().map(expr_to_css_val).collect();
            format!("{}({})", name, parts.join(", "))
        }
        _ => String::new(),
    }
}

fn find_title(dom: &HoneyDom) -> Option<String> {
    for n in &dom.nodes {
        if !n.removed && n.tag.eq_ignore_ascii_case("title") && !n.text.trim().is_empty() {
            return Some(n.text.trim().to_string());
        }
    }
    None
}

fn collect_scenes_from_ast(nodes: &[HtmlNode], out: &mut Vec<serde_json::Value>) {
    for n in nodes {
        if n.tag.eq_ignore_ascii_case("scene") {
            let mut cfg = serde_json::Map::new();
            for (k, v) in &n.attrs {
                let key = match k.as_str() {
                    "sun-color" => "sunColor",
                    "sun-dir" => "sunDir",
                    other => other,
                };
                cfg.insert(key.into(), serde_json::Value::String(v.clone()));
            }

            let mut scenery = Vec::new();
            let mut models = Vec::new();
            let mut orbs = Vec::new();

            for ch in &n.children {
                let ctl = ch.tag.to_ascii_lowercase();
                let attrs_map = |node: &HtmlNode| -> serde_json::Map<String, serde_json::Value> {
                    let mut m = serde_json::Map::new();
                    for (k, v) in &node.attrs {
                        if matches!(
                            k.as_str(),
                            "src"
                                | "model"
                                | "albedo"
                                | "normal"
                                | "roughness"
                                | "ao"
                                | "sidewalk-albedo"
                                | "sidewalk-normal"
                                | "sidewalk-roughness"
                                | "sidewalk-ao"
                        ) && !is_safe_url(v)
                        {
                            continue;
                        }
                        m.insert(k.clone(), serde_json::Value::String(v.clone()));
                    }
                    m
                };
                match ctl.as_str() {
                    "camera" => {
                        cfg.insert("camera".into(), serde_json::Value::Object(attrs_map(ch)));
                    }
                    "road" => {
                        cfg.insert("road".into(), serde_json::Value::Object(attrs_map(ch)));
                    }
                    "scenery" => {
                        scenery.push(serde_json::Value::Object(attrs_map(ch)));
                    }
                    "model" | "car" => {
                        models.push(serde_json::Value::Object(attrs_map(ch)));
                    }
                    "orb" | "ring" | "checkpoint" => {
                        orbs.push(serde_json::Value::Object(attrs_map(ch)));
                    }
                    _ => {}
                }
            }
            cfg.insert("scenery".into(), serde_json::Value::Array(scenery));
            cfg.insert("models".into(), serde_json::Value::Array(models));
            cfg.insert("orbs".into(), serde_json::Value::Array(orbs));
            out.push(serde_json::Value::Object(cfg));
        } else {
            collect_scenes_from_ast(&n.children, out);
        }
    }
}

fn render_body_nodes(
    dom: &HoneyDom,
    out: &mut String,
    if_conds: &mut Vec<String>,
    scene_idx: &mut usize,
) {
    // If document has an explicit `<body>`, render its children; otherwise render all visual roots!
    if let Some(body_node) = dom
        .nodes
        .iter()
        .find(|n| !n.removed && n.tag.eq_ignore_ascii_case("body"))
    {
        for &cid in &body_node.children {
            render_dom_node(dom, cid, 1, out, if_conds, scene_idx);
        }
        return;
    }
    for &r in &dom.roots {
        render_dom_node(dom, r, 1, out, if_conds, scene_idx);
    }
}

fn render_dom_node(
    dom: &HoneyDom,
    uid: NodeId,
    depth: usize,
    out: &mut String,
    if_conds: &mut Vec<String>,
    scene_idx: &mut usize,
) {
    let Some(n) = dom.get(uid) else { return };
    let tl = n.tag.to_ascii_lowercase();
    if is_dangerous_html_tag(&tl)
        || matches!(
            tl.as_str(),
            "head" | "title" | "meta" | "link" | "style" | "rules" | "function" | "fn" | "define"
                | "route" | "fetch" | "var" | "const" | "array" | "object" | "struct" | "arena"
                | "buffer" | "channel" | "extern" | "asm" | "template" | "file" | "db" | "test"
                | "eval" | "tensor" | "model" | "agent" | "tool" | "shader"
                | "socket" | "thread" | "unsafe" | "__php__"
        )
    {
        return;
    }
    if tl == "thumbstick" {
        let indent = "  ".repeat(depth);
        let mode = n
            .attrs
            .get("mode")
            .map(|m| m.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "fixed".into());
        let is_float = mode == "floating";
        out.push_str(&format!(
            "{}<div data-hny-thumbstick=\"{}\"",
            indent,
            if is_float { "floating" } else { "fixed" }
        ));
        if let Some(id) = n.attrs.get("id") {
            out.push_str(&format!(" id=\"{}\"", escape_attr(id)));
        }
        let base_cls = if is_float {
            "hny-thumbstick hny-thumb-floating"
        } else {
            "hny-thumbstick"
        };
        let cls = match n.attrs.get("class") {
            Some(c) if !c.trim().is_empty() => format!("{} {}", base_cls, c.trim()),
            _ => base_cls.to_string(),
        };
        out.push_str(&format!(" class=\"{}\"", escape_attr(&cls)));
        if let Some(bx) = n.raw_attrs.get("bind-x").or_else(|| n.attrs.get("bind-x")) {
            out.push_str(&format!(" data-hny-bind-x=\"{}\"", escape_attr(bx.trim_start_matches('$'))));
        }
        if let Some(by) = n.raw_attrs.get("bind-y").or_else(|| n.attrs.get("bind-y")) {
            out.push_str(&format!(" data-hny-bind-y=\"{}\"", escape_attr(by.trim_start_matches('$'))));
        }
        if let Some(if_v) = n.attrs.get("if") {
            let idx = if_conds.len();
            if_conds.push(cond_to_js_attr(if_v));
            out.push_str(&format!(" data-hny-if=\"{}\"", idx));
        }
        if !n.visible {
            out.push_str(" style=\"display: none\"");
        }
        out.push_str(" role=\"slider\" aria-label=\"Steering Thumbstick\"><div class=\"hny-thumb-base\"><div class=\"hny-thumb-ring\"></div><div class=\"hny-thumb-knob\"></div></div></div>\n");
        return;
    }
    if tl == "scene" {
        let indent = "  ".repeat(depth);
        let idx = *scene_idx;
        *scene_idx += 1;
        out.push_str(&format!("{}<div", indent));
        if let Some(id) = n.attrs.get("id") {
            out.push_str(&format!(" id=\"{}\"", escape_attr(id)));
        }
        let cls = match n.attrs.get("class") {
            Some(c) if !c.trim().is_empty() => format!("hny-scene-wrap {}", c.trim()),
            _ => "hny-scene-wrap".to_string(),
        };
        out.push_str(&format!(
            " class=\"{}\"><canvas class=\"hny-scene-canvas\" data-hny-scene=\"{}\"></canvas></div>\n",
            escape_attr(&cls),
            idx
        ));
        return;
    }
    if tl == "html" || tl == "body" || tl == "each" {
        for &cid in &n.children {
            render_dom_node(dom, cid, depth, out, if_conds, scene_idx);
        }
        return;
    }

    let indent = "  ".repeat(depth);
    let html_tag = if tl.contains('-') || tl == "ui" || !is_valid_html_ident(&n.tag) {
        "div"
    } else {
        n.tag.as_str()
    };

    out.push_str(&format!("{}<{}", indent, html_tag));
    for (k, v) in &n.attrs {
        let kl = k.to_ascii_lowercase();
        if !is_valid_html_ident(k) || is_dangerous_html_attr(&kl) {
            continue;
        }
        if kl == "bind" {
            out.push_str(&format!(
                " data-hny-bind=\"{}\"",
                escape_attr(v.trim_start_matches('$'))
            ));
            continue;
        }
        if kl == "if" {
            let idx = if_conds.len();
            if_conds.push(cond_to_js_attr(v));
            out.push_str(&format!(" data-hny-if=\"{}\"", idx));
            continue;
        }
        if kl == "style" && v.contains('@') {
            continue;
        }
        if matches!(kl.as_str(), "href" | "src" | "action") && !is_safe_url(v) {
            continue;
        }
        out.push_str(&format!(" {}=\"{}\"", k, escape_attr(v)));
    }

    // Static CSS rules live in `<head><style>...</style></head>` so `:hover` / `@keyframes`
    // keep proper CSS specificity; only hide initially-false `if="..."` nodes inline.
    if !n.visible && !n.attrs.contains_key("style") {
        out.push_str(" style=\"display: none\"");
    }

    if n.raw_text.contains('$') || n.raw_text.contains('{') {
        out.push_str(&format!(" data-hny-text=\"{}\"", escape_attr(&n.raw_text)));
    }

    let is_void = matches!(tl.as_str(), "input" | "img" | "br" | "hr");
    if is_void {
        out.push_str(" />\n");
        return;
    }

    out.push('>');
    if !n.text.is_empty() {
        out.push_str(&escape_html(&n.text));
    }
    if !n.children.is_empty() {
        out.push('\n');
        for &cid in &n.children {
            render_dom_node(dom, cid, depth + 1, out, if_conds, scene_idx);
        }
        out.push_str(&indent);
    }
    out.push_str(&format!("</{}>\n", html_tag));
}

fn cond_to_js_attr(raw: &str) -> String {
    if let Ok(expr) = crate::parser::parse_expr(raw) {
        expr_to_js(&expr, &[])
    } else {
        "true".into()
    }
}

fn sanitize_js_ident(s: &str) -> String {
    let clean: String = s
        .trim_start_matches('$')
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if clean.is_empty() {
        "_v".into()
    } else {
        format!("_p_{}", clean)
    }
}

fn emit_js_stmts(stmts: &[Stmt], params: &[String], indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);
    for st in stmts {
        match st {
            Stmt::VarAssign { target, value, .. } => {
                let k = serde_json::to_string(target.trim_start_matches('$')).unwrap_or_default();
                out.push_str(&format!(
                    "{}$set({}, {});\n",
                    pad,
                    k,
                    expr_to_js(value, params)
                ));
            }
            Stmt::ArrayMut {
                target, op, value, ..
            } => {
                let k = serde_json::to_string(target.trim_start_matches('$')).unwrap_or_default();
                let v = expr_to_js(value, params);
                match op {
                    ArrayMutOp::Add => out.push_str(&format!(
                        "{pad}{{ const _a = Array.isArray($get({k})) ? [...$get({k})] : []; _a.push({v}); $set({k}, _a); }}\n"
                    )),
                    ArrayMutOp::Remove => out.push_str(&format!(
                        "{pad}{{ const _a = Array.isArray($get({k})) ? $get({k}).filter(x => x != {v}) : []; $set({k}, _a); }}\n"
                    )),
                }
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                for (i, (cond, body)) in branches.iter().enumerate() {
                    let kw = if i == 0 { "if" } else { "} else if" };
                    out.push_str(&format!(
                        "{}{} ({}) {{\n",
                        if i == 0 { &pad } else { "" },
                        kw,
                        expr_to_js(cond, params)
                    ));
                    emit_js_stmts(body, params, indent + 1, out);
                }
                if !else_body.is_empty() {
                    out.push_str(&format!("{}}} else {{\n", pad));
                    emit_js_stmts(else_body, params, indent + 1, out);
                }
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::Switch {
                expr,
                cases,
                default_body,
                ..
            } => {
                out.push_str(&format!("{}switch ({}) {{\n", pad, expr_to_js(expr, params)));
                for (ce, body) in cases {
                    out.push_str(&format!("{}  case {}:\n", pad, expr_to_js(ce, params)));
                    emit_js_stmts(body, params, indent + 2, out);
                    out.push_str(&format!("{}    break;\n", pad));
                }
                if !default_body.is_empty() {
                    out.push_str(&format!("{}  default:\n", pad));
                    emit_js_stmts(default_body, params, indent + 2, out);
                }
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::While { cond, body, .. } => {
                out.push_str(&format!("{}while ({}) {{\n", pad, expr_to_js(cond, params)));
                emit_js_stmts(body, params, indent + 1, out);
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::TryCatch {
                try_body,
                err_var,
                catch_body,
                ..
            } => {
                let ev = sanitize_js_ident(err_var);
                out.push_str(&format!("{}try {{\n", pad));
                emit_js_stmts(try_body, params, indent + 1, out);
                out.push_str(&format!(
                    "{}}} catch ({}) {{ $S[{}] = String({}.message || {});\n",
                    pad,
                    ev,
                    serde_json::to_string(err_var).unwrap_or_default(),
                    ev,
                    ev
                ));
                emit_js_stmts(catch_body, params, indent + 1, out);
                out.push_str(&format!("{}}}\n", pad));
            }
            Stmt::Throw { expr, .. } => {
                out.push_str(&format!("{}throw new Error({});\n", pad, expr_to_js(expr, params)));
            }
            Stmt::Return(opt) => {
                if let Some(e) = opt {
                    out.push_str(&format!("{}return {};\n", pad, expr_to_js(e, params)));
                } else {
                    out.push_str(&format!("{}return;\n", pad));
                }
            }
            Stmt::Call { name, args, .. } => {
                let fn_key = serde_json::to_string(name).unwrap_or_default();
                let a: Vec<String> = args.iter().map(|e| expr_to_js(e, params)).collect();
                out.push_str(&format!(
                    "{}if($F[{}]) $F[{}]({});\n",
                    pad,
                    fn_key,
                    fn_key,
                    a.join(", ")
                ));
            }
            Stmt::After { delay, body, .. } => {
                let ms = match delay {
                    Expr::Literal(v) => (v.as_seconds() * 1000.0).round() as u64,
                    _ => 1000,
                };
                out.push_str(&format!("{}setTimeout(()=> {{\n", pad));
                emit_js_stmts(body, params, indent + 1, out);
                out.push_str(&format!("{}}}, {});\n", pad, ms));
            }
            Stmt::Every { interval, body, .. } => {
                let ms = match interval {
                    Expr::Literal(v) => (v.as_seconds() * 1000.0).round().max(10.0) as u64,
                    _ => 1000,
                };
                out.push_str(&format!("{}setInterval(()=> {{\n", pad));
                emit_js_stmts(body, params, indent + 1, out);
                out.push_str(&format!("{}}}, {});\n", pad, ms));
            }
            Stmt::SaveState { slot, .. } => {
                out.push_str(&format!(
                    "{}try{{ localStorage.setItem('hny:' + {}, JSON.stringify($S)); }}catch(_){{}}\n",
                    pad,
                    expr_to_js(slot, params)
                ));
            }
            Stmt::LoadState { slot, .. } => {
                out.push_str(&format!(
                    "{}{{ let _raw = null; try{{ _raw = localStorage.getItem('hny:' + {}); }}catch(_){{}} if(!_raw) throw new Error('Save slot not found'); Object.assign($S, JSON.parse(_raw)); $refresh(); }}\n",
                    pad,
                    expr_to_js(slot, params)
                ));
            }
            Stmt::SelectorBlock { selector, body, .. } => {
                let sel_json = serde_json::to_string(selector).unwrap_or_default();
                out.push_str(&format!(
                    "{}document.querySelectorAll({}).forEach(_el => {{\n",
                    pad, sel_json
                ));
                for sub in body {
                    if let Stmt::Property { name, value, .. } = sub {
                        let nl = name.to_ascii_lowercase();
                        let val_js = expr_to_js(value, params);
                        if (nl == "display" && matches!(value, Expr::Literal(HoneyValue::Text(_))))
                            || nl == "content"
                            || nl == "text"
                        {
                            out.push_str(&format!(
                                "{}  _el.removeAttribute('data-hny-text'); _el.textContent = $interp({});\n",
                                pad, val_js
                            ));
                        } else if nl == "add-class" {
                            out.push_str(&format!("{}  _el.classList.add({});\n", pad, val_js));
                        } else if nl == "remove-class" {
                            out.push_str(&format!("{}  _el.classList.remove({});\n", pad, val_js));
                        } else {
                            let prop_json = serde_json::to_string(name).unwrap_or_default();
                            out.push_str(&format!(
                                "{}  _el.style.setProperty({}, String({}));\n",
                                pad, prop_json, val_js
                            ));
                        }
                    } else if matches!(sub, Stmt::DomRemove { .. }) {
                        out.push_str(&format!("{}  _el.remove();\n", pad));
                    }
                }
                out.push_str(&format!("{}}});\n", pad));
            }
            _ => {}
        }
    }
}

fn expr_to_js(expr: &Expr, params: &[String]) -> String {
    match expr {
        Expr::Literal(HoneyValue::Null) => "null".into(),
        Expr::Literal(HoneyValue::Bool(b)) => b.to_string(),
        Expr::Literal(HoneyValue::Number(n)) => format!("{}", n),
        Expr::Literal(HoneyValue::Unit(n, u)) => escape_for_script_tag(
            &serde_json::to_string(&format!("{}{}", n, u)).unwrap_or_else(|_| "\"\"".into()),
        ),
        Expr::Literal(HoneyValue::Text(s)) => escape_for_script_tag(
            &serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()),
        ),
        Expr::Literal(HoneyValue::List(v)) => {
            let items: Vec<String> = v
                .iter()
                .map(|x| {
                    escape_for_script_tag(
                        &serde_json::to_string(&x.to_json()).unwrap_or_else(|_| "null".into()),
                    )
                })
                .collect();
            format!("[{}]", items.join(", "))
        }
        Expr::Literal(HoneyValue::Map(_)) => "{}".into(),
        Expr::RawTokens(s) | Expr::SelectorRef(s) => escape_for_script_tag(
            &serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()),
        ),
        Expr::Var(name) => {
            let clean = name.trim_start_matches('$').trim_start_matches("--");
            let param_ident = sanitize_js_ident(clean);
            if params.contains(&param_ident) {
                return param_ident;
            }
            if name.starts_with('$') || name.starts_with("--") {
                format!("$get({})", serde_json::to_string(clean).unwrap_or_default())
            } else {
                // CSS keyword or bare var
                serde_json::to_string(clean).unwrap_or_else(|_| "\"\"".into())
            }
        }
        Expr::Unary { op, rhs } => {
            let r = expr_to_js(rhs, params);
            match op {
                UnaryOp::Neg => format!("(-({}))", r),
                UnaryOp::Not => format!("(!({}))", r),
                UnaryOp::BitNot => format!("(~({}))", r),
            }
        }
        Expr::Binary { lhs, op, rhs } => {
            let l = expr_to_js(lhs, params);
            let r = expr_to_js(rhs, params);
            let sym = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Mod => "%",
                BinOp::BitAnd => "&",
                BinOp::BitOr => "|",
                BinOp::BitXor => "^",
                BinOp::Shl => "<<",
                BinOp::Shr => ">>",
                BinOp::Eq => "==",
                BinOp::Neq => "!=",
                BinOp::Lt => "<",
                BinOp::Lte => "<=",
                BinOp::Gt => ">",
                BinOp::Gte => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!("({} {} {})", l, sym, r)
        }
        Expr::Call { name, args } => {
            let a: Vec<String> = args.iter().map(|e| expr_to_js(e, params)).collect();
            match name.as_str() {
                "len" | "round" | "floor" | "ceil" | "abs" | "min" | "max" | "random"
                    | "lowercase" | "lower" | "uppercase" | "upper" | "trim" | "concat"
                    | "contains" | "replace" | "clamp" => {
                    format!("{}({})", name, a.join(", "))
                }
                "starts-with" => format!("$startsWith({})", a.join(", ")),
                "ends-with" => format!("$endsWith({})", a.join(", ")),
                "valid-email" => format!("$validEmail({})", a.join(", ")),
                "valid-url" => format!("$validUrl({})", a.join(", ")),
                "valid-form" => format!("$validForm({})", a.join(", ")),
                "form-error" => format!("$formError({})", a.join(", ")),
                _ => {
                    let k = serde_json::to_string(name).unwrap_or_default();
                    format!("($F[{}]?$F[{}]({}):null)", k, k, a.join(", "))
                }
            }
        }
        Expr::Member { object, field } => {
            if let Expr::Var(root) = object.as_ref() {
                let clean = root.trim_start_matches('$');
                return format!(
                    "$get({})",
                    serde_json::to_string(&format!("{}.{}", clean, field)).unwrap_or_default()
                );
            }
            format!("({})[{}]", expr_to_js(object, params), serde_json::to_string(field).unwrap_or_default())
        }
        Expr::Index { object, index } => {
            format!("({})[{}]", expr_to_js(object, params), expr_to_js(index, params))
        }
        Expr::List(items) => {
            let a: Vec<String> = items.iter().map(|e| expr_to_js(e, params)).collect();
            format!("[{}]", a.join(", "))
        }
        Expr::Map(pairs) => {
            let a: Vec<String> = pairs
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap_or_default(),
                        expr_to_js(v, params)
                    )
                })
                .collect();
            format!("{{{}}}", a.join(", "))
        }
    }
}

pub(crate) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(crate) fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;").replace('\'', "&#39;")
}
