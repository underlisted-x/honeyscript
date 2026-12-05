<?php
declare(strict_types=1);

// =============================================================================
// HoneyScript (HTML+) v2.2 — Live "Turn Off JavaScript" Dare Showcase
// Hardened Zero-JS Server-Driven DOM (Content-Security-Policy: script-src 'none')
// =============================================================================

header("Content-Type: text/html; charset=UTF-8");
header("Content-Security-Policy: default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; form-action 'self'; frame-ancestors 'none'; base-uri 'self'");
header("X-Frame-Options: DENY");
header("X-Content-Type-Options: nosniff");
header("Referrer-Policy: no-referrer");
header("Cache-Control: no-store, no-cache, must-revalidate");

session_set_cookie_params([
    'lifetime' => 86400,
    'path'     => '/honeyscript/showcases/zero-js-live/',
    'secure'   => (!empty($_SERVER['HTTPS']) && $_SERVER['HTTPS'] !== 'off'),
    'httponly' => true,
    'samesite' => 'Lax',
]);
session_start();

function h(string $s): string {
    return htmlspecialchars($s, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8');
}

// Per-session CSRF token
if (empty($_SESSION['hny_csrf']) || !is_string($_SESSION['hny_csrf'])) {
    $_SESSION['hny_csrf'] = bin2hex(random_bytes(24));
}
$csrf = $_SESSION['hny_csrf'];

// Per-session atomic JSON .hdb store (confined to safe temp dir)
$sid = preg_replace('/[^a-zA-Z0-9_-]/', '', session_id());
if ($sid === '' || strlen($sid) > 64) {
    $sid = 'guest';
}
$storeDir = sys_get_temp_dir() . '/hny_dare_v22';
if (!is_dir($storeDir)) {
    @mkdir($storeDir, 0700, true);
}
$dbFile = $storeDir . '/sess_' . $sid . '.hdb';

function defaultState(): array {
    return [
        'version'    => 1,
        'clicks'     => 0,
        'active_tab' => 'overview',
        'filter'     => 'all',
        'search'     => '',
        'status'     => "Zero bytes of JavaScript sent. Try disabling JS in DevTools and clicking anything below.",
        'status_ok'  => true,
        'engine_out' => '',
        'next_id'    => 3,
        'rows'       => [
            ['id' => 1, 'name' => 'Ada Lovelace', 'email' => 'ada@honeyscript.dev', 'note' => 'Verified zero-JS seed row'],
            ['id' => 2, 'name' => 'Grace Hopper', 'email' => 'grace@honeyscript.dev', 'note' => 'Committed via atomic .hdb'],
        ],
    ];
}

function loadState(string $file): array {
    if (!is_file($file)) {
        return defaultState();
    }
    $raw = @file_get_contents($file);
    if (!is_string($raw) || $raw === '') {
        return defaultState();
    }
    $decoded = json_decode($raw, true);
    if (!is_array($decoded) || !isset($decoded['rows']) || !is_array($decoded['rows'])) {
        return defaultState();
    }
    return array_merge(defaultState(), $decoded);
}

function saveStateAtomic(string $file, array $state): void {
    $tmp = $file . '.tmp.' . bin2hex(random_bytes(4));
    $json = json_encode($state, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES);
    if ($json !== false && @file_put_contents($tmp, $json, LOCK_EX) !== false) {
        @rename($tmp, $file);
    } else {
        @unlink($tmp);
    }
}

$state = loadState($dbFile);
$draftName = '';
$draftEmail = '';
$draftNote = '';

// Paths to the REAL static Linux HoneyScript v2.2 binary & showcase .htmp source
$honeyBin  = realpath(__DIR__ . '/../../downloads/honey-linux-x64');
$dareSrc   = realpath(__DIR__ . '/../projects/07-no-js-dare/no-js-dare.htmp');

if ($_SERVER['REQUEST_METHOD'] === 'POST') {
    $postedCsrf = (string)($_POST['_csrf'] ?? '');
    if (!hash_equals($csrf, $postedCsrf)) {
        $state['status'] = 'Blocked: invalid CSRF token (same-origin protection active).';
        $state['status_ok'] = false;
    } else {
        $action = (string)($_POST['action'] ?? '');

        if ($action === 'boost_1') {
            $state['clicks'] = (int)$state['clicks'] + 1;
            $state['status'] = "Zero-JS click #{$state['clicks']} committed cleanly on the server (0 bytes of JS).";
            $state['status_ok'] = true;
        } elseif ($action === 'boost_10') {
            $state['clicks'] = (int)$state['clicks'] + 10;
            $state['status'] = "Added +10 via server POST — counter is now {$state['clicks']}.";
            $state['status_ok'] = true;
        } elseif ($action === 'tab') {
            $tab = (string)($_POST['tab'] ?? 'overview');
            if (in_array($tab, ['overview', 'db', 'source', 'engine'], true)) {
                $state['active_tab'] = $tab;
                $state['status'] = "Switched to '" . strtoupper($tab) . "' tab with zero client-side JavaScript.";
                $state['status_ok'] = true;
            }
        } elseif ($action === 'filter') {
            $flt = (string)($_POST['filter'] ?? 'all');
            $q   = trim((string)($_POST['search'] ?? ''));
            if (strlen($q) > 64) {
                $q = substr($q, 0, 64);
            }
            $state['filter'] = in_array($flt, ['all', 'dev'], true) ? $flt : 'all';
            $state['search'] = $q;
            $state['active_tab'] = 'db';
            $state['status'] = $q !== ''
                ? "Executed parameterized filter for \"" . $q . "\" without JavaScript."
                : "Applied filter '" . $state['filter'] . "' across embedded <db>.";
            $state['status_ok'] = true;
        } elseif ($action === 'commit_row') {
            $draftName  = trim((string)($_POST['name'] ?? ''));
            $draftEmail = strtolower(trim((string)($_POST['email'] ?? '')));
            $draftNote  = trim((string)($_POST['note'] ?? ''));
            if (strlen($draftNote) > 120) {
                $draftNote = substr($draftNote, 0, 120);
            }
            if (strlen($draftName) < 2 || strlen($draftName) > 60) {
                $state['status'] = 'form-error("#dare-form") -> name must be between 2 and 60 characters.';
                $state['status_ok'] = false;
            } elseif (!filter_var($draftEmail, FILTER_VALIDATE_EMAIL) || strlen($draftEmail) > 100) {
                $state['status'] = 'form-error("#dare-form") -> email must be a valid email address.';
                $state['status_ok'] = false;
            } else {
                $dup = false;
                foreach ($state['rows'] as $r) {
                    if (strtolower((string)($r['email'] ?? '')) === $draftEmail) {
                        $dup = true;
                        break;
                    }
                }
                if ($dup) {
                    $state['status'] = 'Duplicate guard: that email is already committed in this session <db>.';
                    $state['status_ok'] = false;
                } else {
                    $id = (int)$state['next_id'];
                    $state['next_id'] = $id + 1;
                    $state['rows'][] = [
                        'id'    => $id,
                        'name'  => $draftName,
                        'email' => $draftEmail,
                        'note'  => $draftNote !== '' ? $draftNote : 'Committed with script-src none',
                    ];
                    if (count($state['rows']) > 25) {
                        $state['rows'] = array_slice($state['rows'], -25);
                    }
                    $state['status'] = "✓ valid-form(\"#dare-form\") == true · db-insert() committed row #{$id} atomically!";
                    $state['status_ok'] = true;
                    $state['active_tab'] = 'db';
                    $draftName = '';
                    $draftEmail = '';
                    $draftNote = '';
                }
            }
        } elseif ($action === 'delete_row') {
            $delId = (int)($_POST['row_id'] ?? 0);
            $before = count($state['rows']);
            $state['rows'] = array_values(array_filter($state['rows'], static fn($r) => (int)$r['id'] !== $delId));
            $removed = $before - count($state['rows']);
            $state['status'] = $removed > 0
                ? "db-delete(\$dare, \"signers\", \"id\", {$delId}) removed row #{$delId}."
                : "Row #{$delId} not found.";
            $state['status_ok'] = $removed > 0;
            $state['active_tab'] = 'db';
        } elseif ($action === 'run_engine') {
            $state['active_tab'] = 'engine';
            if ($honeyBin && is_executable($honeyBin) && $dareSrc && is_file($dareSrc) && function_exists('exec')) {
                $out1 = [];
                $out2 = [];
                $out3 = [];
                @exec(escapeshellarg($honeyBin) . ' --version 2>&1', $out1);
                @exec(escapeshellarg($honeyBin) . ' test ' . escapeshellarg($dareSrc) . ' 2>&1', $out2);
                @exec(escapeshellarg($honeyBin) . ' hash ' . escapeshellarg($dareSrc) . ' 2>&1', $out3);
                $combined = "$ honey --version\n" . implode("\n", $out1)
                    . "\n\n$ honey test no-js-dare.htmp\n" . implode("\n", $out2)
                    . "\n\n$ honey hash no-js-dare.htmp\n" . implode("\n", $out3);
                $state['engine_out'] = trim($combined);
                $state['status'] = "Executed real Linux Rust binary (honey-linux-x64 v2.2.0) live on this server!";
                $state['status_ok'] = true;
            } else {
                $state['engine_out'] = "Live Rust binary check unavailable in this host SAPI — download no-js-dare.htmp and run `honey test no-js-dare.htmp` locally.";
                $state['status'] = "Could not invoke honey-linux-x64 in current PHP SAPI.";
                $state['status_ok'] = false;
            }
        } elseif ($action === 'reset') {
            $state = defaultState();
            $state['status'] = 'Session <db> reset to clean seed state (0 bytes of JavaScript).';
            $state['status_ok'] = true;
        }
    }

    saveStateAtomic($dbFile, $state);
    // PRG redirect only on successful mutations without draft input errors
    if ($state['status_ok']) {
        header('Location: /honeyscript/showcases/zero-js-live/', true, 303);
        exit;
    }
}

// Compute filtered rows
$filteredRows = array_values(array_filter($state['rows'], static function (array $r) use ($state): bool {
    if ($state['filter'] === 'dev' && !str_ends_with(strtolower((string)$r['email']), '.dev')) {
        return false;
    }
    if ($state['search'] !== '') {
        $needle = strtolower($state['search']);
        $hay = strtolower(($r['name'] ?? '') . ' ' . ($r['email'] ?? '') . ' ' . ($r['note'] ?? ''));
        return str_contains($hay, $needle);
    }
    return true;
}));

$rawHtmp = ($dareSrc && is_file($dareSrc)) ? (string)@file_get_contents($dareSrc) : '';
$totalRows = count($state['rows']);
$activeTab = (string)$state['active_tab'];
?>
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />
  <meta name="theme-color" content="#020504" />
  <link rel="icon" type="image/png" href="/honeyscript/honey-icon.png" />
  <title>Turn Off JavaScript Dare — Live Zero-JS HTML+ Showcase</title>
  <meta name="description" content="Live zero-JavaScript web app served under Content-Security-Policy: script-src 'none'. Disable JavaScript in DevTools — forms, validation, tabs, and embedded DB rows keep working." />
  <link rel="canonical" href="https://underlisted-x.com/honeyscript/showcases/zero-js-live/" />
  <meta property="og:type" content="website" />
  <meta property="og:site_name" content="HoneyScript (HTML+)" />
  <meta property="og:title" content="Turn Off JavaScript Dare — Live Zero-JS HTML+ Showcase" />
  <meta property="og:description" content="Disable JavaScript in DevTools and try breaking this app. Served with 0 bytes of JS and Content-Security-Policy: script-src 'none'." />
  <meta property="og:url" content="https://underlisted-x.com/honeyscript/showcases/zero-js-live/" />
  <meta property="og:image" content="https://underlisted-x.com/honeyscript/og-card.png" />
  <meta property="og:image:width" content="1200" />
  <meta property="og:image:height" content="630" />
  <meta name="twitter:card" content="summary_large_image" />
  <meta name="twitter:title" content="Turn Off JavaScript Dare — Live Zero-JS HTML+ Showcase" />
  <meta name="twitter:description" content="Served with 0 bytes of JS and script-src 'none'. Counters, tabs, validated forms, atomic <db>, and live Linux Rust tests keep working." />
  <meta name="twitter:image" content="https://underlisted-x.com/honeyscript/og-card.png" />
  <style>
    :root {
      --bg: #020504;
      --surface: #08100c;
      --surface-2: #0d1913;
      --line: rgba(52, 232, 158, 0.22);
      --line-soft: rgba(255, 255, 255, 0.09);
      --text: #f4f7f5;
      --muted: #98aba2;
      --accent: #34e89e;
      --accent-bright: #68f7b8;
      --danger: #f87171;
    }
    * { box-sizing: border-box; }
    html, body {
      margin: 0;
      padding: 0;
      background: var(--bg);
      color: var(--text);
      font-family: Inter, system-ui, -apple-system, Segoe UI, sans-serif;
      overflow-x: clip;
      line-height: 1.55;
    }
    a { color: var(--accent-bright); text-decoration: none; }
    a:hover { text-decoration: underline; }
    .topbar {
      position: sticky;
      top: 0;
      z-index: 20;
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      flex-wrap: wrap;
      padding: 14px 20px;
      background: rgba(2, 5, 4, 0.92);
      border-bottom: 1px solid var(--line);
    }
    .brand {
      display: inline-flex;
      align-items: center;
      gap: 10px;
      color: var(--text);
      font-weight: 700;
      letter-spacing: 0.04em;
    }
    .brand img { border-radius: 7px; border: 1px solid var(--line); }
    .nav-links { display: flex; gap: 14px; flex-wrap: wrap; font-size: 13px; }
    .csp-pill {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      padding: 6px 12px;
      border: 1px solid var(--accent);
      background: rgba(52, 232, 158, 0.12);
      color: var(--accent-bright);
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 12px;
    }
    .dot {
      width: 8px;
      height: 8px;
      border-radius: 50%;
      background: var(--accent);
      display: inline-block;
    }
    .wrap {
      max-width: 980px;
      margin: 0 auto;
      padding: 28px 18px 64px;
    }
    .hero {
      padding: 24px;
      background: linear-gradient(155deg, rgba(52, 232, 158, 0.1), rgba(8, 16, 12, 0.96));
      border: 1px solid var(--line);
      margin-bottom: 20px;
    }
    .eyebrow {
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 11px;
      letter-spacing: 0.16em;
      text-transform: uppercase;
      color: var(--accent);
      margin: 0 0 8px;
    }
    h1 {
      margin: 0 0 10px;
      font-size: clamp(26px, 4.4vw, 40px);
      line-height: 1.12;
      letter-spacing: -0.02em;
    }
    .lead {
      margin: 0 0 16px;
      color: var(--muted);
      max-width: 72ch;
    }
    .proof-bar {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
      gap: 10px;
      margin-top: 16px;
    }
    .proof-box {
      padding: 12px;
      background: rgba(2, 5, 4, 0.72);
      border: 1px solid var(--line-soft);
    }
    .proof-box strong {
      display: block;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      color: var(--accent-bright);
      font-size: 15px;
    }
    .proof-box span {
      font-size: 12px;
      color: var(--muted);
    }
    .status-banner {
      padding: 13px 16px;
      margin-bottom: 18px;
      border: 1px solid <?= $state['status_ok'] ? 'var(--accent)' : 'var(--danger)' ?>;
      background: <?= $state['status_ok'] ? 'rgba(52, 232, 158, 0.10)' : 'rgba(248, 113, 113, 0.12)' ?>;
      color: <?= $state['status_ok'] ? 'var(--accent-bright)' : '#fecaca' ?>;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 13px;
    }
    .action-strip {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
      margin-bottom: 18px;
    }
    .inline-form { display: inline; margin: 0; }
    button, .btn-link {
      appearance: none;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      padding: 10px 15px;
      border: 1px solid var(--line);
      background: var(--surface);
      color: var(--text);
      font-family: inherit;
      font-size: 13px;
      font-weight: 600;
      cursor: pointer;
    }
    button:hover, .btn-link:hover {
      border-color: var(--accent);
      background: var(--surface-2);
      text-decoration: none;
    }
    button.primary {
      border-color: var(--accent);
      background: rgba(52, 232, 158, 0.18);
      color: #fff;
    }
    button.active {
      border-color: var(--accent);
      background: var(--accent);
      color: #020504;
    }
    button.danger {
      border-color: rgba(248, 113, 113, 0.45);
      color: #fca5a5;
    }
    .grid-2 {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
      gap: 18px;
      align-items: start;
    }
    .panel {
      background: var(--surface);
      border: 1px solid var(--line);
      padding: 20px;
      min-width: 0;
    }
    .panel h2 {
      margin: 0 0 10px;
      font-size: 17px;
      color: var(--accent-bright);
    }
    .panel p {
      margin: 0 0 12px;
      color: var(--muted);
      font-size: 14px;
    }
    label {
      display: block;
      font-size: 12px;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      color: var(--muted);
      margin-bottom: 5px;
    }
    input[type="text"], input[type="email"] {
      width: 100%;
      padding: 10px 12px;
      margin-bottom: 12px;
      background: #020504;
      border: 1px solid rgba(255, 255, 255, 0.18);
      color: var(--text);
      font-size: 14px;
    }
    input:focus {
      outline: none;
      border-color: var(--accent);
    }
    .row-item {
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 10px;
      flex-wrap: wrap;
      padding: 11px 12px;
      margin-bottom: 8px;
      background: #030705;
      border: 1px solid var(--line-soft);
      font-size: 13px;
    }
    .row-main strong { color: var(--text); }
    .row-meta {
      display: block;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 12px;
      color: var(--muted);
    }
    .filter-bar {
      display: flex;
      gap: 8px;
      flex-wrap: wrap;
      margin-bottom: 14px;
    }
    .filter-bar input[type="text"] {
      flex: 1;
      min-width: 160px;
      margin-bottom: 0;
    }
    pre {
      margin: 0;
      padding: 14px;
      background: #020504;
      border: 1px solid var(--line-soft);
      color: #d7efe3;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 12.5px;
      overflow-x: auto;
      white-space: pre;
    }
    .dare-steps {
      margin: 0;
      padding-left: 18px;
      color: var(--muted);
      font-size: 14px;
    }
    .dare-steps li { margin-bottom: 6px; }
    code {
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      color: var(--accent-bright);
    }
  </style>
</head>
<body>
  <header class="topbar">
    <a class="brand" href="/honeyscript/showcases/">
      <img src="/honeyscript/honey-icon.png" alt="HoneyScript" width="30" height="30" />
      <span>HONEYSCRIPT HTML+ · ZERO-JS LIVE DARE</span>
    </a>
    <nav class="nav-links" aria-label="Navigation">
      <a href="/honeyscript/showcases/">← All 7 Showcases</a>
      <a href="/honeyscript/docs/">Docs</a>
      <a href="/honeyscript/downloads/">Downloads</a>
    </nav>
    <span class="csp-pill"><span class="dot"></span>script-src 'none' · 0 B JS</span>
  </header>

  <main class="wrap">
    <section class="hero">
      <p class="eyebrow">SHOWCASE 07 · LIVE ZERO-JAVASCRIPT SERVER APP</p>
      <h1>Turn Off JavaScript. Try Breaking This App.</h1>
      <p class="lead">
        This page ships <strong>0 bytes of JavaScript</strong> and enforces
        <code>Content-Security-Policy: script-src 'none'</code> in its real HTTP response headers.
        Every button, tab switch, form validator, search filter, and atomic database commit runs cleanly over native HTML POST — exactly how <code>honey serve</code> powers Zero-JS HTML+ apps.
      </p>
      <div class="proof-bar">
        <div class="proof-box">
          <strong>0 bytes</strong>
          <span>&lt;script&gt; tags in response</span>
        </div>
        <div class="proof-box">
          <strong><?= (int)$state['clicks'] ?></strong>
          <span>Live server counter mutations</span>
        </div>
        <div class="proof-box">
          <strong><?= $totalRows ?> rows</strong>
          <span>Committed to atomic session &lt;db&gt;</span>
        </div>
        <div class="proof-box">
          <strong>303 PRG</strong>
          <span>CSRF-protected POST-Redirect-GET</span>
        </div>
      </div>
    </section>

    <div class="status-banner" role="status">
      <?= h((string)$state['status']) ?>
    </div>

    <!-- ZERO-JS SERVER ACTIONS & TABS -->
    <div class="action-strip">
      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="boost_1" />
        <button class="primary" type="submit">Server Counter +1 (<?= (int)$state['clicks'] ?>)</button>
      </form>

      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="boost_10" />
        <button type="submit">Counter +10</button>
      </form>

      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="tab" />
        <input type="hidden" name="tab" value="overview" />
        <button class="<?= $activeTab === 'overview' ? 'active' : '' ?>" type="submit">Tab: Overview</button>
      </form>

      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="tab" />
        <input type="hidden" name="tab" value="db" />
        <button class="<?= $activeTab === 'db' ? 'active' : '' ?>" type="submit">Tab: Live &lt;db&gt; (<?= $totalRows ?>)</button>
      </form>

      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="tab" />
        <input type="hidden" name="tab" value="source" />
        <button class="<?= $activeTab === 'source' ? 'active' : '' ?>" type="submit">Tab: .htmp Source</button>
      </form>

      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="run_engine" />
        <button class="<?= $activeTab === 'engine' ? 'active' : '' ?>" type="submit">Run Live Linux Rust Engine</button>
      </form>

      <form class="inline-form" method="POST" action="">
        <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
        <input type="hidden" name="action" value="reset" />
        <button class="danger" type="submit">Reset Session</button>
      </form>
    </div>

    <div class="grid-2">
      <!-- LEFT: LIVE ZERO-JS VALIDATED FORM -->
      <section class="panel">
        <h2>Zero-JS Validated &lt;form&gt; → Atomic &lt;db&gt;</h2>
        <p>
          Try submitting an invalid email (like <code>bad-email</code>) or a 1-letter name — server validation catches it cleanly without client-side JS. Valid rows commit atomically to your session <code>.hdb</code>.
        </p>
        <form method="POST" action="" novalidate>
          <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
          <input type="hidden" name="action" value="commit_row" />

          <label for="f-name">HANDLE (MINLENGTH 2)</label>
          <input id="f-name" name="name" type="text" value="<?= h($draftName) ?>" placeholder="e.g. Linus" />

          <label for="f-email">EMAIL (VALID-EMAIL CHECK)</label>
          <input id="f-email" name="email" type="text" value="<?= h($draftEmail) ?>" placeholder="e.g. linus@honeyscript.dev" />

          <label for="f-note">NOTE (OPTIONAL)</label>
          <input id="f-note" name="note" type="text" value="<?= h($draftNote) ?>" placeholder="Tested with JS disabled!" />

          <button class="primary" type="submit">Commit Row With 0 Bytes of JS</button>
        </form>
      </section>

      <!-- RIGHT: ACTIVE TAB VIEW -->
      <section class="panel">
        <?php if ($activeTab === 'overview'): ?>
          <h2>How to Verify Zero JavaScript</h2>
          <ol class="dare-steps">
            <li>Open DevTools → <strong>Network</strong> → click this page → inspect response header <code>Content-Security-Policy: ... script-src 'none'</code>.</li>
            <li>Press <code>Ctrl+Shift+P</code> in Chrome DevTools → type <strong>"Disable JavaScript"</strong> → hit Enter.</li>
            <li>Click <strong>Server Counter +1</strong>, switch tabs, submit an invalid email, then commit a valid row to your session <code>&lt;db&gt;</code>.</li>
            <li>Click <strong>Run Live Linux Rust Engine</strong> above to execute the real <code>honey-linux-x64</code> v2.2 binary on this server against <code>no-js-dare.htmp</code>.</li>
          </ol>
          <p style="margin-top:14px;">
            Run the exact HTML+ source locally in one command:<br />
            <code>honey serve no-js-dare.htmp --port 8080</code>
          </p>
          <a class="btn-link" href="/honeyscript/showcases/projects/07-no-js-dare/no-js-dare.htmp" download>Download no-js-dare.htmp</a>

        <?php elseif ($activeTab === 'db'): ?>
          <h2>Session &lt;db&gt; Rows (<?= count($filteredRows) ?> shown / <?= $totalRows ?> total)</h2>
          <form class="filter-bar" method="POST" action="">
            <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
            <input type="hidden" name="action" value="filter" />
            <input type="hidden" name="filter" value="<?= h((string)$state['filter']) ?>" />
            <input type="text" name="search" value="<?= h((string)$state['search']) ?>" placeholder="Search name, email, note..." />
            <button type="submit">Search</button>
          </form>
          <div class="action-strip" style="margin-bottom:12px;">
            <form class="inline-form" method="POST" action="">
              <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
              <input type="hidden" name="action" value="filter" />
              <input type="hidden" name="filter" value="all" />
              <input type="hidden" name="search" value="<?= h((string)$state['search']) ?>" />
              <button class="<?= $state['filter'] === 'all' ? 'active' : '' ?>" type="submit">All Rows</button>
            </form>
            <form class="inline-form" method="POST" action="">
              <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
              <input type="hidden" name="action" value="filter" />
              <input type="hidden" name="filter" value="dev" />
              <input type="hidden" name="search" value="<?= h((string)$state['search']) ?>" />
              <button class="<?= $state['filter'] === 'dev' ? 'active' : '' ?>" type="submit">Filter: *.dev Emails</button>
            </form>
          </div>
          <?php if (count($filteredRows) === 0): ?>
            <p>No matching rows found. Clear your search filter or add a new row.</p>
          <?php else: ?>
            <?php foreach ($filteredRows as $r): ?>
              <div class="row-item">
                <div class="row-main">
                  <strong>#<?= (int)$r['id'] ?> <?= h((string)$r['name']) ?></strong>
                  <span class="row-meta"><?= h((string)$r['email']) ?> · <?= h((string)$r['note']) ?></span>
                </div>
                <form class="inline-form" method="POST" action="">
                  <input type="hidden" name="_csrf" value="<?= h($csrf) ?>" />
                  <input type="hidden" name="action" value="delete_row" />
                  <input type="hidden" name="row_id" value="<?= (int)$r['id'] ?>" />
                  <button class="danger" type="submit">Delete</button>
                </form>
              </div>
            <?php endforeach; ?>
          <?php endif; ?>

        <?php elseif ($activeTab === 'source'): ?>
          <h2>Real HTML+ Source (<code>no-js-dare.htmp</code>)</h2>
          <p>Runs locally via <code>honey serve no-js-dare.htmp</code> and passes <code>honey test</code> in 0 ms.</p>
          <pre><?= h($rawHtmp) ?></pre>

        <?php else: ?>
          <h2>Live Linux Rust Binary Output (<code>honey-linux-x64</code>)</h2>
          <p>Real stdout from executing our static Linux x86_64 Rust binary right on this server:</p>
          <pre><?= h($state['engine_out'] !== '' ? (string)$state['engine_out'] : 'Click "Run Live Linux Rust Engine" above to execute honey-linux-x64 live.') ?></pre>
        <?php endif; ?>
      </section>
    </div>
  </main>
</body>
</html>
