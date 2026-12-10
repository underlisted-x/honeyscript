use crate::ast::{HtmlNode, Stmt};
use crate::parser::parse_honey_document;
use crate::value::{HoneyType, HoneyValue};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompletionKind {
    Tag,
    Property,
    AtRule,
    Event,
    NodeId,
    Class,
    StateVar,
    Preset,
    Snippet,
}

/// Beginner-friendly completion item with plain-English explanation and 1-tap working example.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionItem {
    pub label: String,
    pub insert_text: String,
    pub kind: CompletionKind,
    pub plain_english: String,
    pub example: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagSeverity {
    Error,
    Hint,
}

/// Friendly diagnostic with an optional 1-tap Auto-Fix patch!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub line: usize,
    pub col: usize,
    pub severity: DiagSeverity,
    pub message: String,
    pub fix_label: Option<String>,
    pub fix_start: Option<usize>,
    pub fix_end: Option<usize>,
    pub fix_replacement: Option<String>,
}

const CORE_TAGS: &[(&str, &str, &str, &str)] = &[
    // HTSL v2 Core General-Purpose Tags
    (
        "var",
        "<var cash=\"500\" vip=\"true\" player=\"Leon\" />",
        "Declares reactive variables with strict core types (int, float, bool, string).",
        "<var cash=\"500\" cover=\"45.50\" vip-open=\"true\" />",
    ),
    (
        "const",
        "<const max-hp=\"100\" tax=\"1.08\" />",
        "Declares strict compile-time constants that cannot be overwritten.",
        "<const tax=\"1.08\" api=\"https://api.jetston.city\" />",
    ),
    (
        "array",
        "<array crew=\"Veronica, Leon, Bryce\" />",
        "Declares a reactive list/array (add/remove with `$crew: add ...;`).",
        "<array crew=\"Veronica, Leon, Bryce\" />",
    ),
    (
        "object",
        "<object profile name=\"Leon\" rank=\"VIP\" trust=\"50\" />",
        "Declares a structured object readable/writable via `$profile.name`.",
        "<object club name=\"Club Velvet\" heat=\"0\" />",
    ),
    (
        "function",
        "<function name=\"my-action\" args=\"$amount\">\n  $cash: calc($cash + $amount);\n</function>",
        "Declares a reusable function whose logic is written in pure CSS.",
        "<function name=\"hustle\" args=\"$bonus\">\n  $cash: calc($cash + $bonus);\n</function>",
    ),
    (
        "fn",
        "<fn name=\"with-tax\" args=\"$price\">\n  return: round(calc($price * $tax));\n</fn>",
        "Short alias for `<function>` — ideal for helpers with `return:` values.",
        "<fn name=\"double\" args=\"$x\">\n  return: calc($x * 2);\n</fn>",
    ),
    (
        "define",
        "<define tag=\"vip-card\" name=\"\" role=\"Guest\">\n  <div class=\"card\">\n    <h3>$name</h3>\n    <slot />\n  </div>\n</define>",
        "Defines your own reusable custom HTML tag with isolated local scope.",
        "<define tag=\"vip-card\" name=\"\"><h3>$name</h3></define>",
    ),
    (
        "each",
        "<each item=\"member\" in=\"crew\">\n  <p>$member</p>\n</each>",
        "Repeats an HTML block for every item in an `<array>`.",
        "<each item=\"member\" in=\"crew\"><vip-card name=\"$member\" /></each>",
    ),
    (
        "link",
        "<link rel=\"include\" href=\"./header.htmp\" />",
        "Links external `.hny`/`.htmp` files (PHP require/include style) or `.css` stylesheets.",
        "<link rel=\"include\" href=\"./functions.htmp\" />",
    ),
    (
        "import",
        "<import from=\"./auth.hny\" as=\"auth\" />",
        "v2.4 Namespaced Module Import (Python/C# style) — call imported functions as `auth.verify($tok)` with optional SHA-256 `integrity`.",
        "<import from=\"./math.hny\" as=\"math\" integrity=\"sha256-...\" />",
    ),
    (
        "type",
        "<type name=\"User\" id=\"int\" email=\"string\" role=\"string\" active=\"bool\" />",
        "v2.4 C#-style Typed Record Schema — strictly validates `<object type=\"User\" ... />` and `validate-type(\"User\", $obj)`.",
        "<type name=\"Order\" id=\"int\" total=\"float\" paid=\"bool\" />",
    ),
    (
        "fetch",
        "<fetch id=\"feed\" url=\"https://api.example.com/data\" into=\"live\" />",
        "Loads live JSON from an API URL with `:loading` and `:error` CSS states.",
        "<fetch id=\"scores\" url=\"https://api.jetston.city/scores\" into=\"scores\" />",
    ),
    (
        "route",
        "<route path=\"/vip\" href=\"./vip.hny\" />",
        "Maps a URL route to a `.hny` page or JSON endpoint for `honey serve`.",
        "<route path=\"/\" href=\"./home.hny\" />",
    ),
    (
        "style",
        "<style>\n  body { background: #070908; color: #f3f6f4; }\n</style>",
        "Standard CSS3 visual styling — keeps look & layout completely clean.",
        "<style>\n  .card { padding: 24px; border-radius: 16px; }\n</style>",
    ),
    (
        "rules",
        "<rules>\n  #btn-save:click {\n    $count: calc($count + 1);\n  }\n</rules>",
        "Interactive app logic! Reacts to button clicks, form submits, and page loads without writing JavaScript.",
        "<rules>\n  #intake:submit {\n    @if (valid-form(\"#intake\")) { $msg: \"Saved!\"; }\n  }\n</rules>",
    ),
    (
        "db",
        "<db id=\"store\" src=\"./app.hdb\" />",
        "Built-in local database! Saves real tables and vector search data directly on disk — zero SQL server setup needed.",
        "<db id=\"customers\" src=\"./customers.hdb\" />",
    ),
    (
        "test",
        "<test name=\"verifies button click\">\n  trigger: #btn-save:click;\n  assert: $count == 1;\n</test>",
        "Automated check that simulates a user clicking or submitting and verifies your app behaves right.",
        "<test name=\"saves record\">\n  set: $name = \"Ada\";\n  trigger: #intake:submit;\n  assert: $count == 1;\n</test>",
    ),
    (
        "eval",
        "<eval name=\"checks model accuracy\">\n  trigger: #run-rag:click;\n  assert-close: $loss 0.0 0.01;\n</eval>",
        "HoneyScript AI & GPU benchmark check — verifies tensors, Vector RAG answers, shaders, and physics math.",
        "<eval name=\"verifies WGSL shader\">\n  assert: $shader-ok == true;\n</eval>",
    ),
    (
        "tensor",
        "<tensor id=\"w\" shape=\"2,2\" values=\"0.5, -0.5, 1.0, 0.25\" />",
        "HoneyScript AI grid of numbers (like a mini spreadsheet for neural networks). Multiply with matmul($x, $w).",
        "<tensor id=\"x\" shape=\"1,2\" values=\"1.0, 2.0\" />",
    ),
    (
        "model",
        "<model id=\"llm\" provider=\"local\" name=\"honey-nano-v1\" max-tokens=\"1024\" />",
        "Connects an AI language model (local or API) that your app can ask questions with ask($llm, $prompt).",
        "<model id=\"llm\" provider=\"local\" name=\"honey-nano-v1\" />",
    ),
    (
        "tool",
        "<tool name=\"rag-lookup\" fn=\"search-kb\" desc=\"Searches local knowledge base\" />",
        "Gives an AI <agent> a safe skill it can call automatically to look up facts or run logic.",
        "<tool name=\"rag-lookup\" fn=\"search-kb\" desc=\"Cosine RAG search\" />",
    ),
    (
        "agent",
        "<agent id=\"analyst\" model=\"$llm\" tools=\"rag-lookup\" max-turns=\"4\" />",
        "Autonomous AI helper that combines a <model> with your <tool> skills to solve multi-step tasks.",
        "<agent id=\"analyst\" model=\"$llm\" tools=\"rag-lookup\" max-turns=\"4\" />",
    ),
    (
        "shader",
        "<shader id=\"fx\" stage=\"fragment\" target=\"wgsl\">\n  @fragment\n  fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {\n    return vec4<f32>(0.20, 0.91, 0.62, 1.0);\n  }\n</shader>",
        "GPU graphics program (WGSL or GLSL) that paints pixels at 60+ FPS. Validated automatically with shader-valid().",
        "<shader id=\"emerald-pbr\" stage=\"fragment\" target=\"wgsl\">...</shader>",
    ),
    (
        "form",
        "<form id=\"signup\">\n  <input name=\"email\" type=\"email\" bind=\"$email\" required=\"true\" placeholder=\"you@domain.com\" />\n  <button type=\"submit\">Submit</button>\n</form>",
        "Groups inputs together and automatically checks required fields & emails when the user clicks Submit.",
        "<form id=\"intake\">...</form>",
    ),
    (
        "input",
        "<input id=\"txt-name\" name=\"name\" type=\"text\" bind=\"$name\" placeholder=\"Type here...\" />",
        "Text box where users type. Adding bind=\"$name\" keeps your $name variable automatically synced as they type!",
        "<input id=\"txt-email\" type=\"email\" bind=\"$email\" required=\"true\" />",
    ),
    (
        "button",
        "<button id=\"btn-go\">Click Me</button>",
        "Clickable button on screen. Give it an id=\"...\" so <rules> can listen to #btn-go:click.",
        "<button id=\"boost-btn\" class=\"primary\">Nitro Boost (+30)</button>",
    ),
    (
        "div",
        "<div class=\"card\">\n  \n</div>",
        "Invisible layout box used to group elements neatly and style them together with CSS.",
        "<div class=\"win-form\">...</div>",
    ),
    (
        "p",
        "<p id=\"status\">$msg</p>",
        "Paragraph of text. Put any $variable inside and it updates automatically whenever that variable changes!",
        "<p id=\"lbl-status\">$msg ($count saved)</p>",
    ),
    (
        "h1",
        "<h1>App Title</h1>",
        "Main large heading for your screen or page.",
        "<h1>Customer Intake</h1>",
    ),
    (
        "h2",
        "<h2>Section Heading</h2>",
        "Second-level section heading.",
        "<h2>Recent Orders</h2>",
    ),
    (
        "h3",
        "<h3>Card Title</h3>",
        "Third-level heading — ideal for cards and sub-sections.",
        "<h3>Starter Plan</h3>",
    ),
    (
        "h4",
        "<h4>Subheading</h4>",
        "Fourth-level compact heading.",
        "<h4>Details</h4>",
    ),
    (
        "span",
        "<span class=\"badge\">$status</span>",
        "Inline text wrapper for styling badges, highlights, or $variables inside a sentence.",
        "<span class=\"pill\">Live</span>",
    ),
    (
        "a",
        "<a href=\"https://underlisted-x.com/honeyscript/\">Learn More</a>",
        "Clickable hyperlink that opens another page or website.",
        "<a id=\"cta\" href=\"https://underlisted-x.com/\">View Order</a>",
    ),
    (
        "img",
        "<img src=\"./photo.png\" alt=\"Description\" width=\"320\" />",
        "Displays an image on the page. Always add alt=\"...\" for accessibility.",
        "<img src=\"./logo.png\" alt=\"Brand Logo\" loading=\"lazy\" />",
    ),
    (
        "header",
        "<header class=\"topbar\">\n  <h1>App Name</h1>\n</header>",
        "Semantic top header bar for navigation, branding, or titles.",
        "<header><nav><a href=\"/\">Home</a></nav></header>",
    ),
    (
        "nav",
        "<nav class=\"nav\">\n  <a href=\"/\">Home</a>\n  <a href=\"/about\">About</a>\n</nav>",
        "Semantic navigation bar holding page links.",
        "<nav aria-label=\"Main\"><a href=\"/\">Home</a></nav>",
    ),
    (
        "main",
        "<main class=\"container\">\n  \n</main>",
        "Semantic primary content area of the page.",
        "<main class=\"card\"><h1>Dashboard</h1></main>",
    ),
    (
        "section",
        "<section class=\"panel\">\n  <h2>Section</h2>\n</section>",
        "Groups related content into a named thematic section.",
        "<section id=\"pricing\">...</section>",
    ),
    (
        "article",
        "<article class=\"post\">\n  <h2>Title</h2>\n  <p>Content...</p>\n</article>",
        "Self-contained content block like a blog post, card, or feed item.",
        "<article class=\"card\"><h3>Release Notes</h3></article>",
    ),
    (
        "aside",
        "<aside class=\"sidebar\">\n  \n</aside>",
        "Secondary sidebar or callout panel beside main content.",
        "<aside class=\"panel\">Quick Links</aside>",
    ),
    (
        "footer",
        "<footer class=\"footer\">\n  <p>Built with HTML+</p>\n</footer>",
        "Semantic bottom footer for copyright, links, or status info.",
        "<footer><small>© 2026 Underlisted X</small></footer>",
    ),
    (
        "ul",
        "<ul>\n  <li>First item</li>\n  <li>Second item</li>\n</ul>",
        "Bulleted (unordered) list container.",
        "<ul><each item=\"x\" in=\"$items\"><li>$x</li></each></ul>",
    ),
    (
        "ol",
        "<ol>\n  <li>Step one</li>\n  <li>Step two</li>\n</ol>",
        "Numbered (ordered) list container.",
        "<ol><li>Install</li><li>Run</li></ol>",
    ),
    (
        "li",
        "<li>List item</li>",
        "Single item inside a <ul> or <ol> list.",
        "<li>$member</li>",
    ),
    (
        "label",
        "<label for=\"txt-name\">Full Name</label>",
        "Accessible text label linked to a form <input> by its id.",
        "<label for=\"email\">Email Address</label>",
    ),
    (
        "textarea",
        "<textarea id=\"notes\" rows=\"4\" bind=\"$notes\" placeholder=\"Write notes...\"></textarea>",
        "Multi-line text input box with optional HTML+ bind=\"$var\".",
        "<textarea bind=\"$bio\" rows=\"3\"></textarea>",
    ),
    (
        "select",
        "<select id=\"plan\" bind=\"$plan\">\n  <option value=\"free\">Free</option>\n  <option value=\"pro\">Pro</option>\n</select>",
        "Dropdown menu for picking from predefined <option> choices.",
        "<select bind=\"$role\"><option value=\"vip\">VIP</option></select>",
    ),
    (
        "option",
        "<option value=\"pro\">Pro</option>",
        "Single selectable choice inside a <select> dropdown.",
        "<option value=\"dark\">Dark Mode</option>",
    ),
    (
        "table",
        "<table>\n  <thead><tr><th>Name</th><th>Status</th></tr></thead>\n  <tbody><tr><td>Ada</td><td>Active</td></tr></tbody>\n</table>",
        "Structured data table with rows and columns.",
        "<table><tr><th>Item</th><th>Price</th></tr></table>",
    ),
    (
        "thead",
        "<thead>\n  <tr><th>Column</th></tr>\n</thead>",
        "Header row group inside a <table>.",
        "<thead><tr><th>User</th><th>Role</th></tr></thead>",
    ),
    (
        "tbody",
        "<tbody>\n  <tr><td>Value</td></tr>\n</tbody>",
        "Main data rows container inside a <table>.",
        "<tbody><tr><td>$name</td><td>$tier</td></tr></tbody>",
    ),
    (
        "tr",
        "<tr><td>Cell</td></tr>",
        "Single horizontal row inside a <table>.",
        "<tr><td>$item</td><td>$price</td></tr>",
    ),
    (
        "th",
        "<th>Heading</th>",
        "Bold header cell inside a table row.",
        "<th>Email</th>",
    ),
    (
        "td",
        "<td>Data</td>",
        "Standard data cell inside a table row.",
        "<td>$customer</td>",
    ),
    (
        "strong",
        "<strong>Important</strong>",
        "Bold text with strong semantic emphasis.",
        "<strong>Total: $total</strong>",
    ),
    (
        "em",
        "<em>Emphasized</em>",
        "Italicized text with stress emphasis.",
        "<em>Zero JavaScript required</em>",
    ),
    (
        "small",
        "<small>Helper caption</small>",
        "Smaller fine-print or secondary caption text.",
        "<small>Updated just now</small>",
    ),
    (
        "code",
        "<code>honey serve app.htmp</code>",
        "Inline monospace code snippet.",
        "<code>$count</code>",
    ),
    (
        "pre",
        "<pre><code>Line 1\nLine 2</code></pre>",
        "Preformatted text block that preserves spaces and line breaks.",
        "<pre>$log</pre>",
    ),
    (
        "blockquote",
        "<blockquote>Don't break the internet or workflows. Extend it.</blockquote>",
        "Indented quote callout block.",
        "<blockquote>Built in one file.</blockquote>",
    ),
    (
        "hr",
        "<hr />",
        "Clean horizontal divider line between sections.",
        "<hr />",
    ),
    (
        "br",
        "<br />",
        "Single line break inside text.",
        "Line one<br />Line two",
    ),
    (
        "video",
        "<video src=\"./demo.mp4\" controls width=\"640\"></video>",
        "Embeds a native HTML5 video player.",
        "<video src=\"./clip.mp4\" controls muted></video>",
    ),
    (
        "audio",
        "<audio src=\"./track.mp3\" controls></audio>",
        "Embeds a native HTML5 audio player.",
        "<audio src=\"./theme.mp3\" controls></audio>",
    ),
    (
        "canvas",
        "<canvas id=\"stage\" width=\"640\" height=\"360\"></canvas>",
        "2D/WebGL drawing surface for charts, games, and GPU shaders.",
        "<canvas id=\"gl\" width=\"800\" height=\"450\"></canvas>",
    ),
    (
        "svg",
        "<svg width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"></svg>",
        "Crisp scalable vector graphic icon or illustration.",
        "<svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\">...</svg>",
    ),
    (
        "dialog",
        "<dialog id=\"modal\" open>\n  <h3>Notice</h3>\n  <p>$msg</p>\n</dialog>",
        "Native HTML5 modal or popup dialog box.",
        "<dialog id=\"confirm\">Are you sure?</dialog>",
    ),
    (
        "details",
        "<details>\n  <summary>More Info</summary>\n  <p>Hidden details revealed on click.</p>\n</details>",
        "Native zero-JS expandable accordion widget.",
        "<details><summary>FAQ</summary><p>Answer here.</p></details>",
    ),
    (
        "summary",
        "<summary>Click to expand</summary>",
        "Visible clickable heading inside a <details> accordion.",
        "<summary>Show Advanced Options</summary>",
    ),
    (
        "progress",
        "<progress value=\"70\" max=\"100\"></progress>",
        "Native progress bar indicator.",
        "<progress value=\"$pct\" max=\"100\"></progress>",
    ),
    (
        "html",
        "<html lang=\"en\">\n<head>\n  <title>My App</title>\n</head>\n<body>\n  \n</body>\n</html>",
        "Root HTML document element.",
        "<html lang=\"en\">...</html>",
    ),
    (
        "head",
        "<head>\n  <meta charset=\"utf-8\" />\n  <title>My App</title>\n</head>",
        "Document metadata section (title, meta tags, linked stylesheets).",
        "<head><title>Dashboard</title></head>",
    ),
    (
        "meta",
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />",
        "Metadata tag for character set, mobile viewport, or SEO description.",
        "<meta charset=\"utf-8\" />",
    ),
    (
        "title",
        "<title>My HTML+ App</title>",
        "Sets the browser tab and desktop window title.",
        "<title>Invoice Studio</title>",
    ),
    (
        "body",
        "<body>\n  \n</body>",
        "Main visible body of your HTML / HTML+ document.",
        "<body><h1>Hello World</h1></body>",
    ),
    // Studio / 3D Scene Tags (backward compatible)
    (
        "world",
        "<world id=\"MyWorld\" style=\"lighting: underlisted-noir;\">\n  \n</world>",
        "Root container for a 3D world or city.",
        "<world id=\"Jetston\" style=\"lighting: underlisted-noir;\">...</world>",
    ),
    (
        "scene",
        "<scene id=\"Main_Scene\" style=\"lighting: warm-neon;\">\n  \n</scene>",
        "A walkable room, interior, or cinematic scene.",
        "<scene id=\"Motel_104\" style=\"lighting: warm-neon;\">...</scene>",
    ),
    (
        "actor",
        "<actor id=\"Actor_1\" class=\"npc\" style=\"pos: 0m 0m 0m; color: #ff2e88; anim: idle;\" />",
        "A living character or NPC with morphs, outfit, and animations.",
        "<actor id=\"Veronica\" style=\"pos: 2m 0m -3m; outfit: club-dress;\" />",
    ),
    (
        "group",
        "<group id=\"Street_Block\" style=\"pos: 0m 0m 0m;\">\n  \n</group>",
        "3D transform group container for props, actors, and lights.",
        "<group id=\"Downtown_Block\">...</group>",
    ),
    (
        "zone",
        "<zone id=\"Vip_Zone\" style=\"pos: 0m 0m 0m; scale: 4m 3m 4m;\" />",
        "Interactive 3D trigger volume or venue zone inside a scene.",
        "<zone id=\"Talk_Npc\" style=\"pos: 12m 0m -8m;\" />",
    ),
    (
        "prop",
        "<prop id=\"Neon_Sign\" src=\"./runtime/props/neon_sign.glb\" style=\"pos: 0m 2m 0m;\" />",
        "Places a 3D static prop or custom GLB model in the scene.",
        "<prop id=\"Bench_1\" style=\"pos: 2m 0m -4m;\" />",
    ),
    (
        "room",
        "<room id=\"Suite_104\" style=\"lighting: warm-neon;\">\n  \n</room>",
        "Walkable interior room definition inside a Studio world.",
        "<room id=\"Suite_104\">...</room>",
    ),
    (
        "ui",
        "<ui id=\"HUD_Status\">$msg</ui>",
        "Studio live HUD overlay element bound to HoneyScript `$variables`.",
        "<ui id=\"HUD_Objective\">Objective: Reach the Downtown Plaza</ui>",
    ),
    (
        "vehicle",
        "<vehicle id=\"Whip_1\" model=\"coupe\" style=\"pos: 0m 0m 0m;\" />",
        "Drivable 3D street vehicle spawned inside a Honey Studio world.",
        "<vehicle id=\"Street_Coupe\" model=\"coupe\" style=\"pos: 16m 0m 24m;\" />",
    ),
    (
        "slot",
        "<slot />",
        "Placeholder inside a `<define>` custom HTML+ component where child content renders.",
        "<define tag=\"vip-card\"><div><slot /></div></define>",
    ),
    // v2.5.0 Concurrency, Realtime WS/SSE, Supervision, WASM Imports & GPU Compute Tags
    (
        "channel",
        "<channel id=\"jobs\" capacity=\"64\" />",
        "Go-style multi-core MPMC channel shared safely across @spawn OS threads.",
        "<channel id=\"jobs\" capacity=\"64\" />",
    ),
    (
        "supervisor",
        "<supervisor id=\"worker-sup\" fn=\"job-worker\" restarts=\"3\" />",
        "Elixir-style fault-tolerant supervisor that automatically restarts failing workers.",
        "<supervisor id=\"sup\" fn=\"worker\" restarts=\"3\" />",
    ),
    (
        "socket",
        "<socket path=\"/ws\" id=\"chat\" />",
        "Native RFC 6455 WebSocket endpoint handled by #chat:connect, #chat:message, and ws-send().",
        "<socket path=\"/ws\" id=\"chat\" />",
    ),
    (
        "stream",
        "<stream path=\"/events\" id=\"feed\" />",
        "Native Server-Sent Events (text/event-stream) push endpoint using sse-send().",
        "<stream path=\"/events\" id=\"feed\" />",
    ),
    (
        "compute",
        "<compute id=\"scale-kernel\" workgroup=\"64\" op=\"scale\">\n@compute @workgroup_size(64)\nfn main() {}\n</compute>",
        "Parallel GPU compute shader kernel dispatched over dense tensors via gpu-dispatch().",
        "<compute id=\"relu-k\" workgroup=\"64\" op=\"relu\">@compute @workgroup_size(64) fn main() {}</compute>",
    ),
    (
        "import-wasm",
        "<import-wasm from=\"./fast.wasm\" as=\"fast\" integrity=\"sha256-...\" />",
        "Imports a compiled WebAssembly (.wasm) module from Rust, C, C++, Go, or HoneyScript.",
        "<import-wasm from=\"./math.wasm\" as=\"fast\" />",
    ),
];

const CORE_AT_RULES: &[(&str, &str, &str, &str)] = &[
    (
        "@spawn",
        "@spawn {\n  chan-send($jobs, \"done\");\n}",
        "Spawns a true multi-core OS background worker thread sharing <channel> handles (Go goroutine style).",
        "@spawn { chan-send($jobs, calc(21 * 2)); }",
    ),
    (
        "@if",
        "@if ($cash >= 25) {\n  $cash: calc($cash - 25);\n} @else {\n  #status { color: red; display: \"Not enough cash.\"; }\n}",
        "Checks a condition before running a CSS logic block.",
        "@if ($vip-open == true) { #banner { display: \"VIP Open\"; } }",
    ),
    (
        "@switch",
        "@switch ($rank) {\n  @case \"VIP\" { #badge { color: gold; } }\n  @default { #badge { color: gray; } }\n}",
        "Matches a variable against multiple cases cleanly.",
        "@switch ($code) { @case 1 { display: \"OK\"; } @default { display: \"ERR\"; } }",
    ),
    (
        "@for",
        "@for ($member in $crew) {\n  #log { display: \"$member\"; }\n}",
        "Loops over every item in an array or a number range (`1..5`).",
        "@for ($i in 1..=5) { $total: calc($total + $i); }",
    ),
    (
        "@while",
        "@while ($count > 0) {\n  $count: calc($count - 1);\n}",
        "Repeats a CSS block while the condition stays true.",
        "@while ($tries < 3) { $tries: calc($tries + 1); }",
    ),
    (
        "@try",
        "@try {\n  load: \"velvet-door\";\n} @catch ($err) {\n  #banner { color: red; display: \"Failed: $err\"; }\n}",
        "Catches runtime errors (missing save, divide-by-zero, const violation) safely.",
        "@try { load: \"slot1\"; } @catch ($err) { #msg { display: \"$err\"; } }",
    ),
    (
        "@after",
        "@after(3s) {\n  #banner { color: white; display: \"Door ready.\"; }\n}",
        "Waits a set duration (`3s` or `500ms`) and then runs the block.",
        "@after(2s) { #toast { display: \"\"; } }",
    ),
    (
        "@every",
        "@every(10s) {\n  $ticks: calc($ticks + 1);\n}",
        "Runs repeatedly on a timer interval.",
        "@every(1s) { $timer: calc($timer + 1); }",
    ),
    (
        "@media",
        "@media (max-width: 768px) {\n  .grid { grid-template-columns: 1fr; }\n}",
        "Standard CSS3 responsive query — adapts layout for mobile, tablet, or desktop screens.",
        "@media (max-width: 640px) { body { padding: 16px; } }",
    ),
    (
        "@keyframes",
        "@keyframes fadeIn {\n  from { opacity: 0; transform: translateY(6px); }\n  to { opacity: 1; transform: translateY(0); }\n}",
        "Standard CSS3 animation timeline used with the animation: property.",
        "@keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.5; } }",
    ),
    (
        "@supports",
        "@supports (display: grid) {\n  .grid { display: grid; }\n}",
        "Standard CSS3 feature query that applies styles only when the browser supports a property.",
        "@supports (backdrop-filter: blur(8px)) { .glass { backdrop-filter: blur(8px); } }",
    ),
    (
        "@import",
        "@import url(\"./theme.css\");",
        "Standard CSS3 rule to import an external stylesheet.",
        "@import url(\"./tokens.css\");",
    ),
    (
        "@on",
        "@on(interact) {\n  notify: 'Triggered!';\n}",
        "Legacy Studio event block (`interact`, `enter`, `signal`).",
        "@on(interact) { notify: 'Triggered!'; }",
    ),
];

const CORE_PROPERTIES: &[(&str, &str, &str, &str)] = &[
    ("content", "content: \"Ready!\";", "Native CSS3 property: updates an element's text content.", "#banner { content: \"Guest admitted!\"; }"),
    ("display", "display: flex;", "CSS layout mode (`flex`, `grid`, `none`) or quoted text shorthand.", "#lounge { display: none; }"),
    ("call", "call: my-action();", "Calls a `<function>` or `<fn>` by name.", "#btn:click { call: admit-guest(); }"),
    ("return", "return: calc($price * $tax);", "Returns a value from a `<function>` or `<fn>`.", "return: round(calc($amount * 1.08));"),
    ("save", "save: \"slot1\";", "Saves current reactive `$var` state to a named slot.", "save: \"velvet-door\";"),
    ("load", "load: \"slot1\";", "Loads saved `$var` state from a named slot (catchable with `@try`).", "load: \"velvet-door\";"),
    ("throw", "throw: \"Invalid input\";", "Throws a custom error caught by `@try / @catch ($err)`.", "throw: \"Out of stock\";"),
    ("color", "color: #f4f7f5;", "Sets text color (hex, rgb, hsl, or CSS color name).", "color: #34e89e;"),
    ("background", "background: #090b0a;", "Sets background color, gradient, or image.", "background: linear-gradient(135deg, #090b0a, #101815);"),
    ("background-color", "background-color: #090b0a;", "Sets solid background fill color.", "background-color: #ffffff;"),
    ("background-image", "background-image: linear-gradient(135deg, #090b0a, #121c18);", "Sets a CSS gradient or background image URL.", "background-image: url('./hero.jpg');"),
    ("background-size", "background-size: cover;", "Controls how a background image scales (cover, contain).", "background-size: cover;"),
    ("background-position", "background-position: center;", "Positions a background image inside its box.", "background-position: center top;"),
    ("padding", "padding: 16px;", "Inner spacing between an element's border and its content.", "padding: 12px 24px;"),
    ("padding-top", "padding-top: 12px;", "Inner top spacing.", "padding-top: 16px;"),
    ("padding-right", "padding-right: 12px;", "Inner right spacing.", "padding-right: 16px;"),
    ("padding-bottom", "padding-bottom: 12px;", "Inner bottom spacing.", "padding-bottom: 16px;"),
    ("padding-left", "padding-left: 12px;", "Inner left spacing.", "padding-left: 16px;"),
    ("margin", "margin: 0 auto;", "Outer spacing around an element (use 0 auto to center a block).", "margin: 16px 0;"),
    ("margin-top", "margin-top: 12px;", "Outer top spacing.", "margin-top: 24px;"),
    ("margin-right", "margin-right: 12px;", "Outer right spacing.", "margin-right: 8px;"),
    ("margin-bottom", "margin-bottom: 12px;", "Outer bottom spacing.", "margin-bottom: 16px;"),
    ("margin-left", "margin-left: 12px;", "Outer left spacing.", "margin-left: auto;"),
    ("width", "width: 100%;", "Sets the width of an element.", "width: 320px;"),
    ("height", "height: 100%;", "Sets the height of an element.", "height: 48px;"),
    ("min-width", "min-width: 0;", "Sets the minimum allowed width (0 prevents flex/grid overflow).", "min-width: 240px;"),
    ("max-width", "max-width: 680px;", "Caps the maximum width — great for readable cards and containers.", "max-width: 1120px;"),
    ("min-height", "min-height: 100vh;", "Sets minimum height (100vh fills the full screen height).", "min-height: 100vh;"),
    ("max-height", "max-height: 80vh;", "Caps maximum height before scrolling.", "max-height: 400px;"),
    ("box-sizing", "box-sizing: border-box;", "Includes padding & border inside width/height calculations.", "box-sizing: border-box;"),
    ("position", "position: relative;", "Controls layout positioning (static, relative, absolute, fixed, sticky).", "position: sticky; top: 0;"),
    ("top", "top: 0;", "Vertical offset from the top edge for positioned elements.", "top: 16px;"),
    ("right", "right: 0;", "Horizontal offset from the right edge.", "right: 16px;"),
    ("bottom", "bottom: 0;", "Vertical offset from the bottom edge.", "bottom: 16px;"),
    ("left", "left: 0;", "Horizontal offset from the left edge.", "left: 16px;"),
    ("inset", "inset: 0;", "Shorthand for top, right, bottom, and left all at once.", "inset: 0;"),
    ("z-index", "z-index: 10;", "Controls front-to-back stacking order of positioned elements.", "z-index: 100;"),
    ("flex", "flex: 1;", "Flexbox shorthand for grow, shrink, and basis (flex: 1 fills remaining space).", "flex: 1;"),
    ("flex-direction", "flex-direction: column;", "Direction of flex items (row or column).", "flex-direction: column;"),
    ("flex-wrap", "flex-wrap: wrap;", "Allows flex items to wrap onto new lines on smaller screens.", "flex-wrap: wrap;"),
    ("justify-content", "justify-content: space-between;", "Aligns flex/grid items along the main axis (center, space-between, flex-end).", "justify-content: center;"),
    ("align-items", "align-items: center;", "Aligns flex/grid items along the cross axis (center, stretch, flex-start).", "align-items: center;"),
    ("gap", "gap: 12px;", "Clean spacing between Flexbox or Grid children.", "gap: 16px;"),
    ("grid-template-columns", "grid-template-columns: repeat(3, minmax(0, 1fr));", "Defines CSS Grid column tracks.", "grid-template-columns: 1fr 1fr;"),
    ("grid-template-rows", "grid-template-rows: auto 1fr;", "Defines CSS Grid row tracks.", "grid-template-rows: 56px 1fr;"),
    ("place-items", "place-items: center;", "Centers Grid items both horizontally and vertically in 1 line.", "place-items: center;"),
    ("font-family", "font-family: system-ui, -apple-system, sans-serif;", "Sets the typeface for text.", "font-family: 'Inter', sans-serif;"),
    ("font-size", "font-size: 15px;", "Sets text size (px, rem, em).", "font-size: 1.25rem;"),
    ("font-weight", "font-weight: 600;", "Sets text thickness (400 normal, 600 semibold, 700 bold).", "font-weight: 700;"),
    ("font-style", "font-style: italic;", "Sets normal or italic text style.", "font-style: italic;"),
    ("line-height", "line-height: 1.6;", "Sets vertical spacing between lines of text.", "line-height: 1.5;"),
    ("letter-spacing", "letter-spacing: -0.01em;", "Adjusts horizontal spacing between characters.", "letter-spacing: 0.06em;"),
    ("text-align", "text-align: center;", "Aligns text horizontally (left, center, right).", "text-align: center;"),
    ("text-decoration", "text-decoration: none;", "Controls underlines or strikethroughs (none removes link underlines).", "text-decoration: none;"),
    ("text-transform", "text-transform: uppercase;", "Changes letter casing (uppercase, lowercase, capitalize).", "text-transform: uppercase;"),
    ("white-space", "white-space: nowrap;", "Controls line wrapping (nowrap, pre, pre-wrap).", "white-space: nowrap;"),
    ("border", "border: 1px solid rgba(255, 255, 255, 0.12);", "Sets border width, style, and color.", "border: 1px solid #34e89e;"),
    ("border-top", "border-top: 1px solid rgba(255, 255, 255, 0.1);", "Sets only the top border.", "border-top: 1px solid #222;"),
    ("border-bottom", "border-bottom: 1px solid rgba(255, 255, 255, 0.1);", "Sets only the bottom border.", "border-bottom: 1px solid #222;"),
    ("border-left", "border-left: 3px solid #34e89e;", "Sets only the left border.", "border-left: 3px solid #34e89e;"),
    ("border-right", "border-right: 1px solid rgba(255, 255, 255, 0.1);", "Sets only the right border.", "border-right: 1px solid #222;"),
    ("border-color", "border-color: #34e89e;", "Changes the color of an existing border.", "border-color: #34e89e;"),
    ("border-radius", "border-radius: 12px;", "Rounds the corners of an element (use 999px for pill buttons).", "border-radius: 999px;"),
    ("outline", "outline: none;", "Controls focus outline around inputs and buttons.", "outline: 2px solid #34e89e;"),
    ("box-shadow", "box-shadow: 0 12px 32px rgba(0, 0, 0, 0.35);", "Adds depth with a soft drop shadow.", "box-shadow: 0 8px 24px rgba(0, 0, 0, 0.25);"),
    ("opacity", "opacity: 0.85;", "Sets transparency from 0 (invisible) to 1 (solid).", "opacity: 0.5;"),
    ("visibility", "visibility: hidden;", "Hides or shows an element while preserving its layout space.", "visibility: visible;"),
    ("overflow", "overflow: hidden;", "Controls content that exceeds box bounds (hidden, auto, scroll).", "overflow: auto;"),
    ("overflow-x", "overflow-x: auto;", "Controls horizontal scrolling or clipping.", "overflow-x: hidden;"),
    ("overflow-y", "overflow-y: auto;", "Controls vertical scrolling or clipping.", "overflow-y: auto;"),
    ("cursor", "cursor: pointer;", "Changes the mouse pointer style (pointer, default, text, grab).", "cursor: pointer;"),
    ("pointer-events", "pointer-events: none;", "Controls whether an element receives mouse/touch clicks.", "pointer-events: none;"),
    ("user-select", "user-select: none;", "Prevents or allows text selection.", "user-select: none;"),
    ("transition", "transition: all 0.18s ease;", "Smoothly animates CSS property changes on hover or state updates.", "transition: transform 0.15s ease, opacity 0.15s ease;"),
    ("transform", "transform: translateY(-2px);", "Moves, scales, or rotates an element visually with GPU acceleration.", "transform: scale(1.02);"),
    ("animation", "animation: fadeIn 0.3s ease forwards;", "Plays a @keyframes animation.", "animation: pulse 2s infinite;"),
    ("filter", "filter: brightness(1.08);", "Applies visual filters like blur(), brightness(), or drop-shadow().", "filter: blur(4px);"),
    ("backdrop-filter", "backdrop-filter: blur(12px);", "Applies frosted-glass blur behind translucent surfaces.", "backdrop-filter: blur(12px);"),
    ("object-fit", "object-fit: cover;", "Controls how an <img> or <video> fills its box without stretching.", "object-fit: cover;"),
    ("aspect-ratio", "aspect-ratio: 16 / 9;", "Locks an element's width-to-height ratio.", "aspect-ratio: 1 / 1;"),
    ("pos", "pos: 0m 0m 0m;", "Sets 3D X/Y/Z position in meters.", "pos: 3m 0m -5m;"),
    ("scale", "scale: 1m 1m 1m;", "Sets 3D width/height/depth scale.", "scale: 2m 4m 2m;"),
    ("rot", "rot: 0deg 90deg 0deg;", "Sets 3D rotation angles.", "rot: 0deg 180deg 0deg;"),
    ("lighting", "lighting: underlisted-noir;", "Sets world or room lighting mood preset.", "lighting: smoky-neon-purple;"),
    ("outfit", "outfit: club-dress;", "Swaps modular clothing layer on an actor.", "outfit: club-lingerie;"),
    ("anim", "anim: idle;", "Plays a skeletal animation clip on an actor.", "anim: stage_dance;"),
    ("music", "music: club_bass_mix.mp3;", "Plays background music for a room or world.", "music: slow_jam.mp3;"),
    ("play-audio", "play-audio: sfx.wav;", "Triggers a 1-shot sound effect or voice clip.", "play-audio: bar_pour.wav;"),
    ("notify", "notify: 'Hello!';", "Shows an on-screen toast or console message.", "notify: 'Room #104 unlocked!';"),
    ("say", "say: 'Dialogue line';", "Outputs character dialogue or script speech.", "say: 'Meet me upstairs.';"),
    ("text", "text: 'Updated text';", "Live-updates the text inside the element.", "#HUD_Cash { text: 'Cash: $500'; }"),
    ("add-class", "add-class: active;", "Adds a CSS class to the node.", "#Alert { add-class: flashing; }"),
    ("remove-class", "remove-class: hidden;", "Removes a CSS class from the node.", "#Menu { remove-class: hidden; }"),
    ("emit-signal", "emit-signal: 'police-raid';", "Broadcasts a custom signal to all listeners.", "emit-signal: 'police-raid';"),
    ("spawn-fx", "spawn-fx: flying-bills;", "Spawns a particle burst (bills, sparks, explosion).", "spawn-fx: flying-bills;"),
    ("action", "action: flee-block;", "Sets an NPC/gang AI behavior directive.", "action: flee-block;"),
    ("reply-json", "reply-json: { ok: true };", "Sends a JSON response in a web route.", "reply-json: { visits: $visits };"),
];

const CORE_EVENTS: &[(&str, &str, &str, &str)] = &[
    (":click", ":click {\n  $count: calc($count + 1);\n}", "Runs whenever the user clicks or taps this button/element.", "#btn-save:click { $count: calc($count + 1); }"),
    (":submit", ":submit {\n  @if (valid-form(\"#intake\")) {\n    $msg: \"Submitted!\";\n  }\n}", "Runs when the user submits a <form> (pressing Enter or clicking its submit button).", "#intake:submit { @if (valid-form(\"#intake\")) { $msg: \"Saved!\"; } }"),
    (":load", ":load {\n  $ok: db-create($customers, \"records\", \"name, email\");\n}", "Runs automatically one time as soon as the app starts up — great for initializing a <db> or shader check.", "body:load { $shader-ok: shader-valid(\"emerald-pbr\"); }"),
    (":enter", ":enter {\n  $msg: \"Submitted with Enter!\";\n}", "Runs when the user presses the Enter key inside an input field.", "#search-in:enter { $query: trim($input); }"),
    (":loading", ":loading {\n  opacity: 0.6;\n}", "Applies automatically while a <fetch> API call is still loading.", "#feed:loading { content: \"Loading live data...\"; }"),
    (":hover", ":hover {\n  opacity: 0.9;\n}", "Standard CSS3 pseudo-class — applies styles while the user hovers over an element.", "button:hover { filter: brightness(1.08); }"),
    (":focus", ":focus {\n  border-color: #34e89e;\n}", "Standard CSS3 pseudo-class — applies styles when an input or button has keyboard focus.", "input:focus { outline: 2px solid #34e89e; }"),
    (":active", ":active {\n  transform: scale(0.98);\n}", "Standard CSS3 pseudo-class — applies styles while a button is being pressed.", "button:active { transform: scale(0.98); }"),
    (":disabled", ":disabled {\n  opacity: 0.5;\n  cursor: not-allowed;\n}", "Standard CSS3 pseudo-class — styles disabled form controls.", "button:disabled { opacity: 0.45; }"),
    (":first-child", ":first-child {\n  margin-top: 0;\n}", "Standard CSS3 pseudo-class — targets the first child inside a parent.", "li:first-child { font-weight: 700; }"),
    (":last-child", ":last-child {\n  border-bottom: none;\n}", "Standard CSS3 pseudo-class — targets the last child inside a parent.", "li:last-child { margin-bottom: 0; }"),
    (":nth-child", ":nth-child(even) {\n  background: rgba(255,255,255,0.03);\n}", "Standard CSS3 pseudo-class — targets elements by index or pattern (odd, even, 2n).", "tr:nth-child(even) { background: #101412; }"),
    ("::before", "::before {\n  content: \"\";\n}", "Standard CSS3 pseudo-element — inserts decorative content before an element.", ".badge::before { content: \"• \"; }"),
    ("::after", "::after {\n  content: \"\";\n}", "Standard CSS3 pseudo-element — inserts decorative content after an element.", "a::after { content: \" ↗\"; }"),
    (":root", ":root {\n  --accent: #34e89e;\n}", "Standard CSS3 root selector — ideal for declaring global --css-variables.", ":root { --bg: #040605; --accent: #34e89e; }"),
    (":error", ":error {\n  color: #f87171;\n}", "Applies automatically if a <fetch> API call fails.", "#feed:error { content: \"Could not reach server.\"; }"),
];

const HTML_ATTRS: &[(&str, &str, &str, &str)] = &[
    ("id", "id=\"my-id\"", "Unique HTML identifier so CSS and <rules> can target this element with #my-id.", "<button id=\"btn-save\">Save</button>"),
    ("class", "class=\"card\"", "One or more CSS class names for styling with .card.", "<div class=\"card active\">...</div>"),
    ("bind", "bind=\"$value\"", "HTML+ two-way binding! Automatically syncs this input's text with your $value variable.", "<input type=\"text\" bind=\"$name\" />"),
    ("if", "if=\"$logged-in == true\"", "HTML+ conditional rendering — only shows this element when the condition is true.", "<p if=\"$count > 0\">Saved $count</p>"),
    ("type", "type=\"text\"", "HTML5 input or button type (text, email, password, number, submit, button).", "<input type=\"email\" bind=\"$email\" />"),
    ("name", "name=\"email\"", "HTML5 field name for forms and <function>/<tool> declarations.", "<input name=\"email\" type=\"email\" />"),
    ("placeholder", "placeholder=\"Enter value...\"", "Hint text shown inside an empty <input> or <textarea>.", "<input placeholder=\"you@company.com\" />"),
    ("required", "required=\"true\"", "Marks a form input as required so valid-form() enforces it automatically.", "<input type=\"email\" required=\"true\" />"),
    ("href", "href=\"https://underlisted-x.com/\"", "Destination URL for <a> links or <link> includes.", "<a href=\"/docs\">Read Docs</a>"),
    ("src", "src=\"./image.png\"", "File path or URL for <img>, <video>, <audio>, or <db>.", "<db id=\"store\" src=\"./app.hdb\" />"),
    ("alt", "alt=\"Description\"", "Accessible text description for an <img>.", "<img src=\"./logo.png\" alt=\"Logo\" />"),
    ("value", "value=\"\"", "Initial value for an <input> or <option>.", "<option value=\"pro\">Pro</option>"),
    ("style", "style=\"color: #34e89e;\"", "Inline CSS styles applied directly to this element.", "<div style=\"display: flex; gap: 12px;\">"),
    ("target", "target=\"_blank\"", "Where to open a link (_blank opens a new tab) or <shader> target (wgsl/glsl).", "<a href=\"https://...\" target=\"_blank\">Open</a>"),
    ("rel", "rel=\"noopener noreferrer\"", "Relationship for <a> or <link rel=\"include\">.", "<link rel=\"include\" href=\"./nav.htmp\" />"),
    ("integrity", "integrity=\"sha256-...\"", "HTML+ SHA-256 Subresource Integrity hash verifying a <link rel=\"include\">.", "<link rel=\"include\" href=\"./card.htmp\" integrity=\"sha256-...\" />"),
    ("disabled", "disabled=\"true\"", "Disables a button or input so it cannot be clicked.", "<button disabled=\"true\">Locked</button>"),
    ("readonly", "readonly=\"true\"", "Makes an input read-only (can select/copy, cannot edit).", "<input readonly=\"true\" value=\"$id\" />"),
    ("minlength", "minlength=\"6\"", "Minimum character length enforced by valid-form().", "<input type=\"password\" minlength=\"6\" />"),
    ("maxlength", "maxlength=\"120\"", "Maximum character length allowed in an input.", "<input maxlength=\"80\" />"),
    ("aria-label", "aria-label=\"Close\"", "Accessible screen-reader label for icon buttons and landmarks.", "<button aria-label=\"Close\">✕</button>"),
    ("role", "role=\"dialog\"", "ARIA semantic role for assistive technologies.", "<div role=\"status\">$msg</div>"),
    ("title", "title=\"Tooltip text\"", "Hover tooltip text shown by the browser.", "<button title=\"Save (Ctrl+S)\">Save</button>"),
    ("loading", "loading=\"lazy\"", "Defers offscreen <img> loading until scrolled near.", "<img src=\"./shot.png\" loading=\"lazy\" />"),
    ("for", "for=\"input-id\"", "Links a <label> to the matching <input id=\"input-id\">.", "<label for=\"txt-email\">Email</label>"),
];

const CORE_BUILTINS: &[(&str, &str, &str, &str)] = &[
    ("calc", "calc($count + 1)", "Does math (+, -, *, /) with your $variables cleanly.", "$total: calc($price * 1.08);"),
    ("concat", "concat(\"Saved #\", $count, \"!\")", "Joins pieces of text and $variables together into one sentence.", "$msg: concat(\"Hello, \", $name, \"!\");"),
    ("trim", "trim($name)", "Removes accidental extra spaces at the start or end of user input.", "$clean: trim($name);"),
    ("lower", "lower($email)", "Converts text to all lowercase — great for normalizing emails.", "$email: lower(trim($email));"),
    ("upper", "upper($code)", "Converts text to ALL UPPERCASE.", "$tag: upper($tier);"),
    ("len", "len($records)", "Counts how many items are in a list or characters in text.", "$n: len($records);"),
    ("round", "round($score)", "Rounds a decimal number to the nearest whole number.", "$pct: round(calc($hits * 100));"),
    ("add", "add(trim($name))", "Appends a new item onto the end of an <array> list so <each> displays it instantly.", "$records: add(trim($name));"),
    ("valid-form", "valid-form(\"#intake\")", "Returns true if every required field and email inside the <form> is valid.", "@if (valid-form(\"#intake\")) { ... }"),
    ("form-error", "form-error(\"#intake\")", "Returns a friendly message telling the user which form field needs fixing.", "$msg: form-error(\"#intake\");"),
    ("db-create", "db-create($customers, \"records\", \"name, email\")", "Creates a table inside your local <db> file if it doesn't exist yet.", "body:load { $ok: db-create($customers, \"records\", \"name, email\"); }"),
    ("db-insert", "db-insert($customers, \"records\", $name, $email)", "Safely inserts a new row into your <db> and returns the new total row count.", "$count: db-insert($customers, \"records\", trim($name), lower($email));"),
    ("db-query", "db-query($customers, \"SELECT * FROM records\")", "Reads saved rows back out of your local <db> safely.", "$rows: db-query($customers, \"SELECT name FROM records\");"),
    ("db-vec-insert", "db-vec-insert($kb, \"doc1\", $text, embed($text))", "Stores a document + AI embedding vector in your local <db> for offline Vector RAG.", "$n: db-vec-insert($kb, \"guide\", $doc, embed($doc));"),
    ("db-vec-search", "db-vec-search($kb, embed($query), 3)", "Finds the closest matching knowledge docs by cosine similarity — zero cloud vector DB needed.", "$hits: db-vec-search($kb, embed($query), 3);"),
    ("embed", "embed($query)", "Turns any English sentence into a pure-Rust AI vector for local semantic search.", "$vec: embed(\"WGSL fragment shader\");"),
    ("matmul", "matmul($x, $w)", "Multiplies two dense <tensor> matrices together (core building block of AI neural networks).", "$pred: matmul($x, $w);"),
    ("softmax", "softmax($logits)", "Turns raw AI scores into clean probabilities that add up to 1.0.", "$probs: softmax($pred);"),
    ("relu", "relu($x)", "Neural network activation: replaces negative numbers with 0 while keeping positive numbers.", "$h: relu(matmul($x, $w));"),
    ("mse-loss", "mse-loss($pred, $target)", "Measures how far an AI prediction is from the target answer (lower = smarter!).", "$loss: mse-loss($pred, $y);"),
    ("sgd-step", "sgd-step($w, $grad, 0.05)", "Updates neural network weights by one learning step so the model improves.", "$w: sgd-step($w, $grad, 0.05);"),
    ("ask", "ask($llm, $prompt)", "Sends a prompt to your <model> and returns the AI response.", "$reply: ask($llm, $query);"),
    ("agent-run", "agent-run($analyst, $query)", "Runs your <agent> loop with its <tool> abilities to answer a complex question.", "$reply: agent-run($analyst, $query);"),
    ("shader-valid", "shader-valid(\"emerald-pbr\")", "Checks that your WGSL/GLSL <shader> has valid syntax and entry point before rendering.", "$shader-ok: shader-valid(\"emerald-pbr\");"),
    ("vec3-add", "vec3-add($pos, $vel)", "Adds two 3D vectors (X, Y, Z) — used for movement and physics.", "$pos: vec3-add($pos, $vel);"),
    ("lerp", "lerp($a, $b, 0.5)", "Smoothly blends between two numbers (great for animations and camera smoothing).", "$cam: lerp($cam, $target, 0.1);"),
    ("aabb-hit", "aabb-hit($boxA, $boxB)", "Checks whether two 3D game hitboxes are colliding right now.", "$hit: aabb-hit($player, $wall);"),
    // v2.4 Python / C# / C++ General-Purpose Stdlib
    ("json-parse", "json-parse($raw)", "Parses a JSON string into a live HoneyScript Map or List.", "$data: json-parse($res.body);"),
    ("json-stringify", "json-stringify($obj)", "Serializes any variable, list, or object into a compact JSON string.", "$body: json-stringify($payload);"),
    ("json-pretty", "json-pretty($obj)", "Formats any object or list into indented pretty JSON.", "$txt: json-pretty($user);"),
    ("json-get", "json-get($obj, \"user.orders.0.total\")", "Reads a deeply nested field or array index from a JSON object cleanly.", "$amt: json-get($data, \"items.0.price\");"),
    ("csv-parse", "csv-parse($raw)", "Parses an RFC 4180 CSV table into a list of objects using the header row.", "$rows: csv-parse(read($csv-file));"),
    ("csv-stringify", "csv-stringify($rows)", "Exports a list of objects back to an RFC 4180 CSV string.", "$out: csv-stringify($rows);"),
    ("regex-match", "regex-match($text, \"^[A-Z]{2}-[0-9]{4}$\")", "Returns true if text matches a regular expression (ReDoS-safe pure Rust).", "$ok: regex-match($sku, \"^HX-[0-9]+$\");"),
    ("regex-find", "regex-find($text, \"[0-9]+\")", "Returns the first substring matching the regex pattern.", "$id: regex-find($msg, \"#[0-9]+\");"),
    ("regex-find-all", "regex-find-all($text, \"\\w+@\\w+\\.\\w+\")", "Extracts all matches of a regex pattern as an array.", "$emails: regex-find-all($doc, \"[a-z0-9._%+-]+@[a-z0-9.-]+\");"),
    ("regex-replace", "regex-replace($text, \"\\s+\", \" \")", "Replaces every regex match with a replacement string.", "$clean: regex-replace($input, \"[^a-zA-Z0-9 ]\", \"\");"),
    ("now", "now()", "Returns the current UTC timestamp in ISO-8601 format.", "$stamp: now();"),
    ("unix-sec", "unix-sec()", "Returns current Unix epoch seconds.", "$ts: unix-sec();"),
    ("unix-ms", "unix-ms()", "Returns current Unix epoch milliseconds (great for profiling).", "$t0: unix-ms();"),
    ("date-format", "date-format(now(), \"YYYY-MM-DD HH:mm\")", "Formats a Unix timestamp or ISO date string using YYYY/MM/DD/HH/mm/ss.", "$day: date-format(now(), \"YYYY-MM-DD\");"),
    ("date-add", "date-add(now(), 3600)", "Adds seconds to a date/timestamp and returns the new ISO-8601 UTC date.", "$due: date-add(now(), 86400);"),
    ("date-diff", "date-diff($end, $start)", "Returns the difference in seconds between two dates/timestamps.", "$secs: date-diff($b, $a);"),
    ("uuid", "uuid()", "Generates a random RFC 4122 v4 UUID string.", "$order-id: uuid();"),
    ("base64-encode", "base64-encode($text)", "Encodes text into standard Base64.", "$b64: base64-encode($raw);"),
    ("base64-decode", "base64-decode($b64)", "Decodes Base64 or Base64URL back into text.", "$raw: base64-decode($b64);"),
    ("url-encode", "url-encode($query)", "Percent-encodes text safely for URL query parameters.", "$q: url-encode($search);"),
    ("url-decode", "url-decode($encoded)", "Decodes a percent-encoded URL parameter.", "$plain: url-decode($param);"),
    ("hex-encode", "hex-encode($text)", "Encodes bytes/text to lowercase hexadecimal.", "$h: hex-encode(\"Hi\");"),
    ("hex-decode", "hex-decode($hex)", "Decodes hexadecimal back into text.", "$s: hex-decode(\"4869\");"),
    ("crc32", "crc32($data)", "Computes IEEE 802.3 CRC-32 checksum (C++ / networking / binary integrity).", "$sum: crc32($packet);"),
    ("hmac-sha256", "hmac-sha256($msg, $secret)", "Computes RFC 2104 HMAC-SHA256 hex signature (webhooks & APIs).", "$sig: hmac-sha256($body, $webhook-secret);"),
    ("jwt-sign", "jwt-sign($claims, $secret, 3600)", "Signs a real HS256 JWT auth token with expiration in seconds.", "$token: jwt-sign($user, $secret, 3600);"),
    ("jwt-verify", "jwt-verify($token, $secret)", "Verifies an HS256 JWT signature and expiration, returning its payload object.", "$claims: jwt-verify($token, $secret);"),
    ("password-hash", "password-hash($password)", "Hashes a password with a random 16-byte salt using PBKDF2-HMAC-SHA256.", "$hash: password-hash($pw);"),
    ("password-verify", "password-verify($password, $hash)", "Verifies a password against a PBKDF2 hash in constant time.", "$ok: password-verify($pw, $stored-hash);"),
    ("validate-type", "validate-type(\"User\", $obj)", "Checks whether an object matches a C#-style `<type name=\"User\" ... />` schema.", "$valid: validate-type(\"User\", $ada);"),
    ("map", "map($nums, \"double\")", "Python/LINQ map — applies a `<fn>` to every item in a list and returns a new list.", "$doubled: map($nums, \"double\");"),
    ("filter", "filter($rows, \"role\", \"admin\")", "Python/LINQ filter — filters a list by a `<fn>` predicate or by field equality.", "$admins: filter($users, \"role\", \"admin\");"),
    ("reduce", "reduce($nums, \"add\", 0)", "Python/LINQ reduce/aggregate — folds a list into a single value using a `<fn>`.", "$sum: reduce($nums, \"add\", 0);"),
    ("sort", "sort($items)", "Sorts numbers or strings ascending (pass \"desc\" for descending).", "$sorted: sort($scores, \"desc\");"),
    ("sort-by", "sort-by($rows, \"price\", \"desc\")", "C# LINQ OrderBy — sorts a list of objects by a named field.", "$top: sort-by($orders, \"total\", \"desc\");"),
    ("group-by", "group-by($rows, \"role\")", "C# LINQ GroupBy — groups a list of objects into a map keyed by field value.", "$by-tier: group-by($users, \"tier\");"),
    ("pluck", "pluck($rows, \"email\")", "Extracts a single field from every object in a list.", "$emails: pluck($users, \"email\");"),
    ("unique", "unique($items)", "Removes duplicate entries from a list while preserving order.", "$tags: unique($all-tags);"),
    ("slice", "slice($items, 0, 5)", "Returns a sub-slice of a list or string (supports negative indices like Python).", "$top3: slice($sorted, 0, 3);"),
    ("range", "range(0, 10)", "Generates a list of integers from start up to end (Python range).", "$nums: range(1, 6);"),
    ("keys", "keys($obj)", "Returns all keys of an object/map as a list.", "$ks: keys($profile);"),
    ("values", "values($obj)", "Returns all values of an object/map as a list.", "$vs: values($profile);"),
    ("merge", "merge($defaults, $overrides)", "Merges two or more objects/maps into one.", "$cfg: merge($base, $env-cfg);"),
    ("get", "get($obj, $key, \"\")", "Dynamically reads a map key or list index (supports negative list indices).", "$val: get($users, 0);"),
    ("set", "set($obj, $key, $val)", "Returns a copy of a map/list with the key or index updated.", "$cfg: set($cfg, \"theme\", \"dark\");"),
    ("avg", "avg($nums)", "Computes the arithmetic mean of a list of numbers or an object field.", "$mean: avg($orders, \"total\");"),
    ("http-get", "http-get(\"http://127.0.0.1:8080/api/health\")", "Performs an HTTP GET request returning `{ status, ok, body, headers }`.", "$res: http-get($url);"),
    ("http-post", "http-post($url, $payload, $headers)", "Performs an HTTP POST request with JSON body & custom headers.", "$res: http-post($api, $data);"),
    ("http-request", "http-request(\"PUT\", $url, $headers, $body)", "Full HTTP client supporting GET, POST, PUT, PATCH, DELETE, headers & body.", "$res: http-request(\"PATCH\", $url, $hdrs, $body);"),
    ("exec", "exec(\"git\", \"status\", \"--short\")", "Runs an OS command (opt-in `--allow-proc`) returning `{ status, ok, stdout, stderr }`.", "$git: exec(\"git\", \"rev-parse\", \"--short\", \"HEAD\");"),
    // v2.5.0 Go Concurrency, Realtime WS/SSE, GPU Compute, WASM, Migrations, Redis/Postgres & Studio Signals
    ("chan-send", "chan-send($jobs, \"task\")", "v2.5 Sends a message into a multi-core `<channel>` across `@spawn` worker threads.", "chan-send($jobs, $payload);"),
    ("chan-recv", "chan-recv($jobs)", "v2.5 Blocks until the next message arrives from a `<channel>`.", "$msg: chan-recv($jobs);"),
    ("chan-try-recv", "chan-try-recv($jobs)", "v2.5 Non-blocking receive from a `<channel>` (returns empty if none queued).", "$msg: chan-try-recv($jobs);"),
    ("chan-len", "chan-len($jobs)", "v2.5 Returns the number of queued messages waiting in a `<channel>`.", "$pending: chan-len($jobs);"),
    ("chan-close", "chan-close($jobs)", "v2.5 Cleanly closes a `<channel>` so worker loops finish gracefully.", "chan-close($jobs);"),
    ("ws-send", "ws-send($client, $payload)", "v2.5 Sends a native RFC 6455 WebSocket frame to a connected client.", "ws-send($client, json-stringify($ev));"),
    ("ws-broadcast", "ws-broadcast(\"chat\", $payload)", "v2.5 Broadcasts a WebSocket message to every client connected to `<socket id=\"chat\">`.", "ws-broadcast(\"chat\", $msg);"),
    ("sse-send", "sse-send(\"feed\", \"update\", $payload)", "v2.5 Pushes a live Server-Sent Event over `<stream id=\"feed\">`.", "sse-send(\"feed\", \"tick\", $data);"),
    ("gpu-dispatch", "gpu-dispatch(\"scale-kernel\", $tensor, 2.0)", "v2.5 Runs a parallel `<compute>` GPU kernel over a dense `<tensor>`.", "$out: gpu-dispatch(\"relu-k\", $x);"),
    ("wasm-call", "wasm-call(\"fast\", \"add\", 20, 22)", "v2.5 Calls an exported function inside an `<import-wasm>` WebAssembly module.", "$sum: wasm-call(\"fast\", \"add\", $a, $b);"),
    ("db-migrate", "db-migrate($store, \"001_init\", \"CREATE TABLE users (id, email)\")", "v2.5 Applies an idempotent versioned schema migration tracked in `_honey_migrations`.", "$applied: db-migrate($store, \"001\", $sql);"),
    ("redis-connect", "redis-connect(\"127.0.0.1:6379\")", "v2.5 Opens a native zero-dep RESP2 Redis connection.", "$rds: redis-connect(\"127.0.0.1:6379\");"),
    ("redis-get", "redis-get($rds, \"session:1\")", "v2.5 Fetches a key from Redis over native RESP2.", "$val: redis-get($rds, $key);"),
    ("redis-set", "redis-set($rds, \"session:1\", $val)", "v2.5 Stores a key/value pair in Redis over native RESP2.", "$ok: redis-set($rds, $key, $val);"),
    ("pg-connect", "pg-connect(\"postgres://user:pass@127.0.0.1:5432/app\")", "v2.5 Connects to PostgreSQL v3.0 with SCRAM-SHA-256 auth.", "$pg: pg-connect($pg-url);"),
    ("pg-query", "pg-query($pg, \"SELECT id, name FROM users LIMIT 10\")", "v2.5 Runs a PostgreSQL query and returns rows as HoneyScript objects.", "$rows: pg-query($pg, $sql);"),
    ("device-info", "device-info()", "v2.5 Returns cross-platform OS, architecture, and CPU core details.", "$sys: device-info();"),
    ("signal", "signal(\"mission_start\")", "Matches or fires a live Honey Studio gameplay signal inside `@on(signal(...))`.", "@on(signal(\"mission_start\")) { $score: calc($score + 10); }"),
];

const STUDIO_SIGNALS: &[(&str, &str, &str)] = &[
    ("HNY:TOAST|Message here", "Shows an immediate golden HUD toast inside live Honey Studio PlayTest.", "notify: \"HNY:TOAST|Checkpoint reached!\";"),
    ("HNY:ACT|ACT 1 — CUSTOM|Mission Title|Objective text", "Updates the active Act & Mission Objective HUD card live.", "notify: \"HNY:ACT|ACT 1|Neon Run|Reach the Downtown Plaza\";"),
    ("HNY:WARP|downtown", "Warps the player immediately to a target Studio zone (`downtown`, `plaza`, `garage`, `suite_104`).", "notify: \"HNY:WARP|downtown\";"),
    ("HNY:ENDING|ENDING TITLE|Epilogue subtitle", "Triggers a playable scene Ending banner inside PlayTest.", "notify: \"HNY:ENDING|CHAPTER COMPLETE|All objectives cleared.\";"),
    ("mission_start", "Gameplay signal emitted when a Studio mission starts.", "@on(signal(\"mission_start\")) { ... }"),
    ("checkpoint_reached", "Gameplay signal emitted when the player enters a checkpoint `<zone>`.", "@on(signal(\"checkpoint_reached\")) { ... }"),
    ("dialog_complete", "Gameplay signal emitted when an NPC conversation finishes.", "@on(signal(\"dialog_complete\")) { ... }"),
];

const LIGHTING_PRESETS: &[(&str, &str)] = &[
    ("underlisted-noir", "Moody neon night with warm streetlamps & rich contrast."),
    ("smoky-neon-purple", "Hazy purple/magenta club lighting with deep rim glow."),
    ("warm-neon", "Intimate warm amber/crimson motel room mood."),
    ("tropical-golden", "Bright golden-hour daylight with vivid sky & water."),
    ("gritty-film", "Desaturated cinema contrast for rain-slicked streets."),
    ("cyberpunk-neon", "High-bloom cyan & magenta futuristic night look."),
    ("red-blue-strobe", "Emergency police crime-scene strobe lights."),
];

/// Provides context-aware, plain-English Guided Intellisense at `cursor_byte` (supports `#id`, `.class`, `$var`, `<tag>`, `@rule`).
pub fn get_completions(src: &str, cursor_byte: usize) -> Vec<CompletionItem> {
    let clamped = cursor_byte.min(src.len());
    let mut c = clamped;
    while c > 0 && !src.is_char_boundary(c) {
        c -= 1;
    }
    let before = &src[..c];
    let token_start = before
        .rfind(|ch: char| {
            ch.is_whitespace() || matches!(ch, '"' | '\'' | '{' | '}' | ';' | '(' | ')' | ',' | '>')
        })
        .map(|i| i + 1)
        .unwrap_or(0);
    let prefix = &before[token_start..];
    let prefix_lower = prefix.to_ascii_lowercase();

    // Pure static AST symbol scan — ZERO runtime execution or file I/O while typing!
    let mut static_ids: Vec<(String, String)> = Vec::new();
    let mut static_classes: Vec<String> = Vec::new();
    let mut static_vars: BTreeMap<String, (String, String, bool)> = BTreeMap::new(); // key -> (type, val, is_const)
    if let Ok(doc) = parse_honey_document(src) {
        scan_ast_symbols(&doc.roots, &mut static_ids, &mut static_classes, &mut static_vars);
    }
    let scanned_ids = if !static_ids.is_empty() {
        static_ids
    } else {
        scan_ids_fallback(src)
    };
    let scanned_classes = if !static_classes.is_empty() {
        static_classes
    } else {
        scan_classes_fallback(src)
    };

    let mut items = Vec::new();

    // 1. Tag completion (`<...` or `<!...`)
    if prefix_lower.starts_with("<!") {
        items.push(CompletionItem {
            label: "<!DOCTYPE html+>".to_string(),
            insert_text: "<!DOCTYPE html+>".to_string(),
            kind: CompletionKind::Tag,
            plain_english: "Canonical HTML+ v2.5 document header (enables zero-JS reactive tags, <rules>, and <test>).".to_string(),
            example: "<!DOCTYPE html+>\n<html>...</html>".to_string(),
        });
        items.push(CompletionItem {
            label: "<!-- comment -->".to_string(),
            insert_text: "<!--  -->".to_string(),
            kind: CompletionKind::Snippet,
            plain_english: "HTML+ / HoneyScript comment ignored by the compiler.".to_string(),
            example: "<!-- HTML+ v2.5 Interactive Component -->".to_string(),
        });
        return items;
    }
    if let Some(tag_pref) = prefix_lower.strip_prefix('<') {
        for (name, ins, desc, ex) in CORE_TAGS {
            if name.starts_with(tag_pref) {
                items.push(CompletionItem {
                    label: format!("<{}>", name),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::Tag,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
        return items;
    }

    // 1.25 Studio Game Bridge / Signal completions inside `notify: "..."` or `signal("...")`
    let tail_trim = before[..token_start].trim_end();
    if tail_trim.ends_with("notify:") || tail_trim.ends_with("notify: \"") || tail_trim.ends_with("signal(\"") || tail_trim.ends_with("emit-signal:") {
        for (sig, desc, ex) in STUDIO_SIGNALS {
            if prefix_lower.is_empty() || sig.to_ascii_lowercase().contains(&prefix_lower) {
                let ins = if tail_trim.ends_with('"') {
                    format!("{}\"", sig)
                } else {
                    format!("\"{}\";", sig)
                };
                items.push(CompletionItem {
                    label: (*sig).to_string(),
                    insert_text: ins,
                    kind: CompletionKind::Snippet,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
        if !items.is_empty() {
            return items;
        }
    }

    // 1.5 Context-aware HTML5 + HTML+ Attribute completion inside an open tag (`<input bi...`, `<div cl...`)
    if !prefix.starts_with('<') && !prefix.starts_with('$') && !prefix.starts_with('@') && !prefix.starts_with('#') && !prefix.starts_with('.') {
        let last_lt = before.rfind('<');
        let last_gt = before.rfind('>');
        let in_open_tag = match (last_lt, last_gt) {
            (Some(lt), Some(gt)) => lt > gt,
            (Some(_), None) => true,
            _ => false,
        };
        if in_open_tag {
            let tag_head = &before[last_lt.unwrap()..];
            if tag_head.contains(char::is_whitespace) && !tag_head.starts_with("</") {
                for (attr, ins, desc, ex) in HTML_ATTRS {
                    if prefix_lower.is_empty() || attr.starts_with(&prefix_lower) || attr.contains(&prefix_lower) {
                        items.push(CompletionItem {
                            label: (*attr).to_string(),
                            insert_text: (*ins).to_string(),
                            kind: CompletionKind::Property,
                            plain_english: (*desc).to_string(),
                            example: (*ex).to_string(),
                        });
                    }
                }
                if !items.is_empty() {
                    return items;
                }
            }
        }
    }

    // 2. At-rule completion (`@...`)
    if prefix_lower.starts_with('@') {
        for (name, ins, desc, ex) in CORE_AT_RULES {
            if name.starts_with(&prefix_lower) {
                items.push(CompletionItem {
                    label: (*name).to_string(),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::AtRule,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
        return items;
    }

    // 3. Live `$variable` completion (`$...`)!
    if let Some(var_pref) = prefix.strip_prefix('$') {
        let vp_lower = var_pref.to_ascii_lowercase();
        for (k, (ty_str, val_str, is_const)) in &static_vars {
            if vp_lower.is_empty() || k.to_ascii_lowercase().starts_with(&vp_lower) {
                let kind_label = if *is_const { "constant" } else { "variable" };
                items.push(CompletionItem {
                    label: format!("${}", k),
                    insert_text: format!("${}", k),
                    kind: CompletionKind::StateVar,
                    plain_english: format!(
                        "Declared {} ({}) — initial value `{}`.",
                        kind_label, ty_str, val_str
                    ),
                    example: format!("${}: calc(${} + 1);", k, k),
                });
            }
        }
        return items;
    }

    // 4. Live DOM `#id` selector completion (`#...`)
    if let Some(id_pref) = prefix.strip_prefix('#') {
        let id_pref_l = id_pref.to_ascii_lowercase();
        for (id, tag) in &scanned_ids {
            if id.to_ascii_lowercase().starts_with(&id_pref_l) {
                items.push(CompletionItem {
                    label: format!("#{}", id),
                    insert_text: format!("#{}", id),
                    kind: CompletionKind::NodeId,
                    plain_english: format!("Targets live <{}> node '{}'.", tag, id),
                    example: format!("#{} {{ color: gold; }}", id),
                });
            }
        }
        return items;
    }

    // 5. Live DOM `.class` selector completion (`....`)
    if let Some(cls_pref) = prefix.strip_prefix('.') {
        let cls_pref_l = cls_pref.to_ascii_lowercase();
        for cls in &scanned_classes {
            if cls.to_ascii_lowercase().starts_with(&cls_pref_l) {
                items.push(CompletionItem {
                    label: format!(".{}", cls),
                    insert_text: format!(".{}", cls),
                    kind: CompletionKind::Class,
                    plain_english: format!("Targets every element with class '{}'.", cls),
                    example: format!(".{} {{ color: cyan; }}", cls),
                });
            }
        }
        return items;
    }

    // 5.5 Event pseudo-class completion (`#btn:cl...` or `body:lo...`)
    if let Some(colon_pos) = prefix.rfind(':') {
        let ev_part = &prefix_lower[colon_pos..];
        if prefix.starts_with('#') || prefix.starts_with('.') || prefix.starts_with(':') || before[..token_start].ends_with('\n') || token_start == 0 || prefix[..colon_pos].chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
            for (ev_name, ins, desc, ex) in CORE_EVENTS {
                if ev_name.starts_with(ev_part) {
                    let stem = &prefix[..colon_pos];
                    items.push(CompletionItem {
                        label: format!("{}{}", stem, ev_name),
                        insert_text: format!("{}{}", stem, ins),
                        kind: CompletionKind::Event,
                        plain_english: (*desc).to_string(),
                        example: (*ex).to_string(),
                    });
                }
            }
            if !items.is_empty() {
                return items;
            }
        }
    }

    // 6. After `lighting:` suggest presets
    if before.trim_end().ends_with("lighting:")
        || before[..token_start].trim_end().ends_with("lighting:")
    {
        for (preset, desc) in LIGHTING_PRESETS {
            if preset.starts_with(&prefix_lower) {
                items.push(CompletionItem {
                    label: (*preset).to_string(),
                    insert_text: format!("{};", preset),
                    kind: CompletionKind::Preset,
                    plain_english: (*desc).to_string(),
                    example: format!("lighting: {};", preset),
                });
            }
        }
        return items;
    }

    // 6.5 Context-aware CSS3 Property Value IntelliSense (`display: fl|`, `justify-content: sp|`, `position: |`, ...)
    let before_tok = before[..token_start].trim_end();
    if let Some(colon_i) = before_tok.rfind(':') {
        let after_colon = &before_tok[colon_i + 1..];
        if after_colon.trim().is_empty() {
            let prop_tail = before_tok[..colon_i].trim_end();
            let prop_start = prop_tail
                .rfind(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
                .map(|i| i + 1)
                .unwrap_or(0);
            let css_prop = prop_tail[prop_start..].to_ascii_lowercase();
            let css_vals: &[(&str, &str)] = match css_prop.as_str() {
                "display" => &[
                    ("flex", "Flexbox 1D row/column layout."),
                    ("grid", "CSS Grid 2D rows & columns layout."),
                    ("block", "Full-width block element."),
                    ("inline-flex", "Inline Flexbox container."),
                    ("inline-block", "Inline box with width/height support."),
                    ("inline", "Flows inline with text."),
                    ("none", "Hides the element completely."),
                ],
                "position" => &[
                    ("relative", "Positioned relative to its normal flow."),
                    ("absolute", "Positioned relative to nearest positioned ancestor."),
                    ("fixed", "Pinned to the viewport even when scrolling."),
                    ("sticky", "Sticks to the top/edge while scrolling."),
                    ("static", "Default normal document flow."),
                ],
                "flex-direction" => &[
                    ("row", "Places flex children side-by-side horizontally."),
                    ("column", "Stacks flex children vertically."),
                    ("row-reverse", "Horizontal row in reverse order."),
                    ("column-reverse", "Vertical stack in reverse order."),
                ],
                "flex-wrap" => &[
                    ("wrap", "Wraps items onto multiple lines when needed."),
                    ("nowrap", "Keeps all items on a single line."),
                ],
                "justify-content" => &[
                    ("center", "Centers items along the main axis."),
                    ("space-between", "Pushes first/last items to edges with equal gaps."),
                    ("space-around", "Equal space around every item."),
                    ("space-evenly", "Uniform spacing between all items and edges."),
                    ("flex-start", "Packs items to the start."),
                    ("flex-end", "Packs items to the end."),
                ],
                "align-items" => &[
                    ("center", "Centers items vertically/cross-axis."),
                    ("stretch", "Stretches items to fill container height."),
                    ("flex-start", "Aligns items to the top/start."),
                    ("flex-end", "Aligns items to the bottom/end."),
                    ("baseline", "Aligns items along their text baseline."),
                ],
                "text-align" => &[
                    ("left", "Aligns text to the left."),
                    ("center", "Centers text horizontally."),
                    ("right", "Aligns text to the right."),
                    ("justify", "Stretches lines to equal width."),
                ],
                "overflow" | "overflow-x" | "overflow-y" => &[
                    ("hidden", "Clips overflowing content."),
                    ("auto", "Adds scrollbars only when needed."),
                    ("scroll", "Always shows scrollbars."),
                    ("visible", "Allows content to overflow outside the box."),
                ],
                "cursor" => &[
                    ("pointer", "Hand pointer for clickable buttons & links."),
                    ("default", "Standard arrow cursor."),
                    ("text", "I-beam text selection cursor."),
                    ("not-allowed", "Disabled / blocked action cursor."),
                    ("grab", "Draggable handle cursor."),
                ],
                "font-weight" => &[
                    ("400", "Regular body weight."),
                    ("500", "Medium weight."),
                    ("600", "Semibold — great for buttons & labels."),
                    ("700", "Bold headings & emphasis."),
                ],
                "box-sizing" => &[
                    ("border-box", "Includes padding & border inside width/height."),
                    ("content-box", "Default CSS box sizing."),
                ],
                "object-fit" => &[
                    ("cover", "Fills box while preserving aspect ratio (crops edges)."),
                    ("contain", "Fits entire image inside box without cropping."),
                    ("fill", "Stretches image to fill box."),
                ],
                "text-decoration" => &[
                    ("none", "Removes underlines from links."),
                    ("underline", "Underlines text."),
                    ("line-through", "Strikethrough text."),
                ],
                "text-transform" => &[
                    ("uppercase", "ALL CAPS text."),
                    ("lowercase", "all lowercase text."),
                    ("capitalize", "Capitalizes Each Word."),
                    ("none", "Normal casing."),
                ],
                "white-space" => &[
                    ("nowrap", "Prevents line wrapping."),
                    ("pre", "Preserves spaces and line breaks."),
                    ("pre-wrap", "Preserves whitespace and wraps long lines."),
                    ("normal", "Default wrapping."),
                ],
                "visibility" => &[
                    ("visible", "Shows the element."),
                    ("hidden", "Hides element while keeping its layout space."),
                ],
                "pointer-events" => &[
                    ("none", "Clicks pass straight through this element."),
                    ("auto", "Normal pointer interaction."),
                ],
                "user-select" => &[
                    ("none", "Prevents accidental text highlighting."),
                    ("text", "Allows normal text selection."),
                    ("all", "Selects entire block on click."),
                ],
                _ => &[],
            };
            if !css_vals.is_empty() {
                for (val, desc) in css_vals {
                    if prefix_lower.is_empty() || val.starts_with(&prefix_lower) || val.contains(&prefix_lower) {
                        items.push(CompletionItem {
                            label: (*val).to_string(),
                            insert_text: format!("{};", val),
                            kind: CompletionKind::Preset,
                            plain_english: format!("CSS `{}: {}` — {}", css_prop, val, desc),
                            example: format!("{}: {};", css_prop, val),
                        });
                    }
                }
                if !items.is_empty() {
                    return items;
                }
            }
        }
    }

    // 6.8 Detect if cursor is inside a `<style>...</style>` block so CSS3 properties rank FIRST!
    let lower_before = before.to_ascii_lowercase();
    let in_style_block = match (lower_before.rfind("<style"), lower_before.rfind("</style")) {
        (Some(o), Some(c)) => o > c,
        (Some(_), None) => true,
        _ => false,
    };
    if in_style_block {
        let mut exact = Vec::new();
        let mut partial = Vec::new();
        for (name, ins, desc, ex) in CORE_PROPERTIES {
            if prefix_lower.is_empty() || name.starts_with(&prefix_lower) {
                exact.push(CompletionItem {
                    label: (*name).to_string(),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::Property,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            } else if name.contains(&prefix_lower) {
                partial.push(CompletionItem {
                    label: (*name).to_string(),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::Property,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
        exact.extend(partial);
        if !exact.is_empty() {
            return exact;
        }
    }

    // 7. General context: live `$vars` + core properties + `@-rules` + core tags
    for (k, (_ty, val_str, _is_const)) in &static_vars {
        if prefix_lower.is_empty() || k.to_ascii_lowercase().contains(&prefix_lower) {
            items.push(CompletionItem {
                label: format!("${}", k),
                insert_text: format!("${}", k),
                kind: CompletionKind::StateVar,
                plain_english: format!(
                    "Declared variable (initial `{}`). Update with `${}: calc(${} + 1);`.",
                    val_str, k, k
                ),
                example: format!("${}: calc(${} + 50);", k, k),
            });
        }
    }

    for (name, ins, desc, ex) in CORE_BUILTINS {
        if prefix_lower.is_empty() || name.starts_with(&prefix_lower) || name.contains(&prefix_lower) {
            items.push(CompletionItem {
                label: format!("{}()", name),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::Snippet,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    for (name, ins, desc, ex) in CORE_PROPERTIES {
        if prefix_lower.is_empty() || name.starts_with(&prefix_lower) {
            items.push(CompletionItem {
                label: (*name).to_string(),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::Property,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    for (name, ins, desc, ex) in CORE_AT_RULES {
        if prefix_lower.is_empty() || name.trim_start_matches('@').starts_with(&prefix_lower) {
            items.push(CompletionItem {
                label: (*name).to_string(),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::AtRule,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    if prefix_lower.is_empty() {
        for (name, ins, desc, ex) in CORE_TAGS.iter().take(8) {
            items.push(CompletionItem {
                label: format!("<{}>", name),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::Tag,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    items
}

/// Checks an HTML+ (`.htmp`) or HoneyScript (`.hny` / `.honey`) file for syntax errors,
/// `<const>` mutation violations, unbalanced braces/parens, unclosed strings, missing semicolons,
/// misspelled tags, undefined `$var` typos, and property typos — all with exact spans & 1-tap Auto-Fix!
pub fn diagnose(src: &str) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(src.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line_col_to_byte = |line_1: usize, col_1: usize| -> usize {
        let li = line_1.saturating_sub(1);
        let base = line_starts.get(li).copied().unwrap_or(src.len());
        let line_slice = &src[base..];
        let line_len = line_slice.find('\n').unwrap_or(line_slice.len());
        let mut off = 0usize;
        for (ci, (bi, _)) in line_slice[..line_len].char_indices().enumerate() {
            if ci + 1 >= col_1 {
                off = bi;
                break;
            }
            off = bi + 1;
        }
        (base + off).min(src.len())
    };

    // 1. Parse + static `<const>` immutability check + declared symbol table
    let mut declared_vars: BTreeSet<String> = BTreeSet::new();
    let mut declared_consts: BTreeSet<String> = BTreeSet::new();
    let mut defined_custom_tags: BTreeSet<String> = BTreeSet::new();
    let has_external_includes = src.contains("<link") || src.contains("<import");

    // Pre-scan `<const ...>` names so const-mutation red error markers ALWAYS fire even mid-syntax-error!
    for line in src.lines() {
        let t = line.trim();
        let tl = t.to_ascii_lowercase();
        if tl.starts_with("<const ") || (tl.starts_with("<var ") && tl.contains("readonly")) {
            for tok in t.split_whitespace().skip(1) {
                if let Some(eq) = tok.find('=') {
                    let k = tok[..eq].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
                    if !k.is_empty() && !matches!(k, "type" | "scope" | "readonly" | "id" | "class") {
                        declared_consts.insert(k.to_string());
                    }
                }
            }
        }
    }

    match parse_honey_document(src) {
        Err(err) => {
            let mut fix_label = None;
            let mut fix_start = None;
            let mut fix_end = None;
            let mut fix_replacement = None;

            if let Some(after) = err.message.strip_prefix("Tag <") {
                if let Some(tag_end) = after.find('>') {
                    let tag = &after[..tag_end];
                    fix_label = Some(format!("Add closing </{}>", tag));
                    fix_start = Some(src.len());
                    fix_end = Some(src.len());
                    fix_replacement = Some(format!("\n</{}>", tag));
                }
            }
            if fix_start.is_none() {
                let s = line_col_to_byte(err.line, err.col);
                let mut e = s;
                for (bi, ch) in src[s..].char_indices() {
                    if bi > 0 && (ch.is_whitespace() || ch == '\n' || ch == '\r') {
                        break;
                    }
                    e = s + bi + ch.len_utf8();
                }
                if e == s && s < src.len() {
                    e = (s + 1).min(src.len());
                    while e < src.len() && !src.is_char_boundary(e) {
                        e += 1;
                    }
                }
                fix_start = Some(s);
                fix_end = Some(e);
            }
            diags.push(Diagnostic {
                line: err.line,
                col: err.col,
                severity: DiagSeverity::Error,
                message: err.message,
                fix_label,
                fix_start,
                fix_end,
                fix_replacement,
            });
        }
        Ok(doc) => {
            let mut consts = BTreeSet::new();
            collect_consts_from_nodes(&doc.roots, &mut consts);
            if !consts.is_empty() {
                check_const_mutations(&doc.style_blocks, &consts, &mut diags);
                check_const_mutations_in_nodes(&doc.roots, &consts, &mut diags);
            }
            let mut ids = Vec::new();
            let mut classes = Vec::new();
            let mut vars = BTreeMap::new();
            scan_ast_symbols(&doc.roots, &mut ids, &mut classes, &mut vars);
            for k in vars.keys() {
                declared_vars.insert(k.clone());
            }
            collect_extra_scopes(&doc.roots, &mut declared_vars, &mut defined_custom_tags);
        }
    }

    // Fallback scan for <define tag="..."> & <var ...> even if parse failed mid-edit
    scan_defines_and_vars_fallback(src, &mut declared_vars, &mut defined_custom_tags);

    // 2. Line-by-line structural & semantic checks (exact line/col + byte spans for Red Error Markers!)
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut byte_offset = 0usize;
    let mut in_html_comment = false;
    let mut active_block: Option<&'static str> = None; // "rules" | "style" | "fn" | "test" | "eval" | "shader" | "compute" | "pre"
    let mut brace_stack: Vec<(usize, usize, usize)> = Vec::new(); // (line, col, byte_pos)
    let mut paren_stack: Vec<(usize, usize, usize)> = Vec::new();

    for (idx, raw_segment) in lines.iter().enumerate() {
        let line_str = raw_segment.trim_end_matches(&['\r', '\n'][..]);
        let line_no = idx + 1;
        let trimmed = line_str.trim();
        let lower_t = trimmed.to_ascii_lowercase();

        // Track multi-line HTML comments `<!-- ... -->`
        if in_html_comment {
            if trimmed.contains("-->") {
                in_html_comment = false;
            }
            byte_offset += raw_segment.len();
            continue;
        }
        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                in_html_comment = true;
            }
            byte_offset += raw_segment.len();
            continue;
        }

        // Detect block enter/exit tags
        let was_block = active_block;
        let opens_block = if lower_t.starts_with("<rules") && !lower_t.contains("</rules>") {
            Some("rules")
        } else if lower_t.starts_with("<style") && !lower_t.contains("</style>") {
            Some("style")
        } else if (lower_t.starts_with("<function") || lower_t.starts_with("<fn ") || lower_t == "<fn>")
            && !lower_t.contains("</function>")
            && !lower_t.contains("</fn>")
        {
            Some("fn")
        } else if lower_t.starts_with("<test") && !lower_t.contains("</test>") {
            Some("test")
        } else if lower_t.starts_with("<eval") && !lower_t.contains("</eval>") {
            Some("eval")
        } else if lower_t.starts_with("<shader") && !lower_t.contains("</shader>") {
            Some("shader")
        } else if lower_t.starts_with("<compute") && !lower_t.contains("</compute>") {
            Some("compute")
        } else if lower_t.starts_with("<pre") && !lower_t.contains("</pre>") {
            Some("pre")
        } else {
            None
        };

        let closes_block = lower_t.contains("</rules>")
            || lower_t.contains("</style>")
            || lower_t.contains("</function>")
            || lower_t.contains("</fn>")
            || lower_t.contains("</test>")
            || lower_t.contains("</eval>")
            || lower_t.contains("</shader>")
            || lower_t.contains("</compute>")
            || lower_t.contains("</pre>");

        if let Some(b) = opens_block {
            active_block = Some(b);
            // Also capture <fn args="$a, $b"> local parameter names!
            if b == "fn" {
                collect_fn_args_from_line(line_str, &mut declared_vars);
            }
            byte_offset += raw_segment.len();
            continue;
        }
        if closes_block {
            active_block = None;
            byte_offset += raw_segment.len();
            continue;
        }

        let in_raw_block = matches!(was_block, Some("shader" | "compute" | "pre"));
        let in_code_block = matches!(was_block, Some("rules" | "style" | "fn" | "test" | "eval"));
        let in_logic_block = matches!(was_block, Some("rules" | "fn"));
        let is_comment_line = trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*');

        if !in_raw_block && !is_comment_line {
            // 2a. Quote-aware `{` `}` and `(` `)` and unclosed `"` check!
            let mut in_dq = false;
            let mut in_sq = false;
            let mut dq_start_col = 1usize;
            let mut escaped = false;
            let mut prev_ch = '\0';
            let chars_vec: Vec<(usize, char)> = line_str.char_indices().collect();
            for (ci, &(bi, ch)) in chars_vec.iter().enumerate() {
                if !in_dq && !in_sq && ch == '/' && prev_ch == '/' {
                    break; // rest of line is `//` comment
                }
                if escaped {
                    escaped = false;
                    prev_ch = ch;
                    continue;
                }
                if ch == '\\' && (in_dq || in_sq) {
                    escaped = true;
                    prev_ch = ch;
                    continue;
                }
                if ch == '"' && !in_sq {
                    if !in_dq {
                        in_dq = true;
                        dq_start_col = ci + 1;
                    } else {
                        in_dq = false;
                    }
                } else if ch == '\'' && !in_dq && in_code_block {
                    in_sq = !in_sq;
                } else if !in_dq && !in_sq {
                    if in_code_block {
                        match ch {
                            '{' => brace_stack.push((line_no, ci + 1, byte_offset + bi)),
                            '}' => {
                                if brace_stack.pop().is_none() {
                                    diags.push(Diagnostic {
                                        line: line_no,
                                        col: ci + 1,
                                        severity: DiagSeverity::Error,
                                        message: "Unexpected extra '}' brace with no matching '{'.".into(),
                                        fix_label: Some("Remove stray '}'".into()),
                                        fix_start: Some(byte_offset + bi),
                                        fix_end: Some(byte_offset + bi + 1),
                                        fix_replacement: Some(String::new()),
                                    });
                                }
                            }
                            '(' => paren_stack.push((line_no, ci + 1, byte_offset + bi)),
                            ')' => {
                                if paren_stack.pop().is_none() {
                                    diags.push(Diagnostic {
                                        line: line_no,
                                        col: ci + 1,
                                        severity: DiagSeverity::Error,
                                        message: "Unexpected extra ')' parenthesis with no matching '('.".into(),
                                        fix_label: Some("Remove stray ')'".into()),
                                        fix_start: Some(byte_offset + bi),
                                        fix_end: Some(byte_offset + bi + 1),
                                        fix_replacement: Some(String::new()),
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
                prev_ch = ch;
            }

            // Unclosed double quote on this line (in logic/style blocks, or a closed `<tag ...>` missing its closing quote — allows valid multi-line `style="\n...\n"`)
            if in_dq && (in_code_block || (trimmed.starts_with('<') && trimmed.ends_with('>'))) {
                let line_end_byte = byte_offset + line_str.len();
                diags.push(Diagnostic {
                    line: line_no,
                    col: dq_start_col,
                    severity: DiagSeverity::Error,
                    message: "Unclosed string literal — missing closing '\"' quote.".into(),
                    fix_label: Some("Close quote '\"'".into()),
                    fix_start: Some(line_end_byte),
                    fix_end: Some(line_end_byte),
                    fix_replacement: Some("\"".into()),
                });
            }

            // 2b. Missing semicolon `;` check inside `<rules>`, `<style>`, `<fn>`, `<test>`, `<eval>`
            if in_code_block && !trimmed.is_empty() && !trimmed.starts_with('<') && !trimmed.starts_with('@') {
                // Strip trailing `// ...` or `/* ... */` inline comment before inspecting ending
                let code_part = strip_inline_comment(line_str).trim_end();
                let code_trim = code_part.trim();
                let next_nonempty = lines[idx + 1..]
                    .iter()
                    .map(|l| l.trim())
                    .find(|l| !l.is_empty() && !l.starts_with("//"));
                let next_is_open_brace = next_nonempty.map(|n| n.starts_with('{')).unwrap_or(false);
                let ends_cleanly = code_trim.ends_with(';')
                    || code_trim.ends_with('{')
                    || code_trim.ends_with('}')
                    || code_trim.ends_with(',')
                    || code_trim.ends_with('(')
                    || code_trim.ends_with("*/")
                    || code_trim.is_empty();
                if !ends_cleanly && !next_is_open_brace && !in_dq {
                    if let Some(colon) = code_trim.find(':') {
                        let lhs = code_trim[..colon].trim();
                        let rhs = code_trim[colon + 1..].trim();
                        // True declaration: `$var: expr` or `prop-name: val` (NOT a selector like `#btn:click` or `.a:hover` with empty rhs)
                        let is_var_assign = lhs.starts_with('$') && !rhs.is_empty();
                        let is_prop_decl = !lhs.is_empty()
                            && !lhs.starts_with('#')
                            && !lhs.starts_with('.')
                            && !lhs.starts_with(':')
                            && !lhs.contains(' ')
                            && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                            && !rhs.is_empty()
                            && !rhs.starts_with("hover")
                            && !rhs.starts_with("focus")
                            && !rhs.starts_with("active")
                            && !rhs.starts_with("click")
                            && !rhs.starts_with("submit")
                            && !rhs.starts_with("load");
                        if is_var_assign || is_prop_decl {
                            let insert_at = byte_offset + code_part.len();
                            diags.push(Diagnostic {
                                line: line_no,
                                col: code_part.chars().count() + 1,
                                severity: DiagSeverity::Error,
                                message: format!("Missing semicolon ';' at end of `{}` statement.", lhs),
                                fix_label: Some("Add ';'".into()),
                                fix_start: Some(insert_at),
                                fix_end: Some(insert_at),
                                fix_replacement: Some(";".into()),
                            });
                        }
                    }
                }
            }

            // 2c. Capture loop/catch/local assigned vars on this line before checking undefined `$vars` & `<const>` mutations
            if in_logic_block {
                collect_local_vars_from_logic_line(trimmed, &mut declared_vars);
                if !declared_consts.is_empty() {
                    let code_clean = strip_inline_comment(line_str).trim();
                    if let Some(colon) = code_clean.find(':') {
                        let lhs = code_clean[..colon].trim();
                        if let Some(cname) = lhs.strip_prefix('$') {
                            let root = cname.split('.').next().unwrap_or(cname);
                            if declared_consts.contains(root) {
                                let start_in_line = line_str.find(lhs).unwrap_or(0);
                                diags.push(Diagnostic {
                                    line: line_no,
                                    col: start_in_line + 1,
                                    severity: DiagSeverity::Error,
                                    message: format!(
                                        "Cannot reassign constant '${}' — declared with <const>.",
                                        root
                                    ),
                                    fix_label: None,
                                    fix_start: Some(byte_offset + start_in_line),
                                    fix_end: Some(byte_offset + start_in_line + lhs.len()),
                                    fix_replacement: None,
                                });
                            }
                        }
                    }
                }
                check_undefined_vars_in_line(
                    line_str,
                    line_no,
                    byte_offset,
                    &declared_vars,
                    has_external_includes,
                    &mut diags,
                );
            }

            // 2d. Unknown / misspelled HTML+ & HoneyScript `<tag>` check (markup outside code/raw blocks)
            if !in_code_block && !in_raw_block {
                check_unknown_tags_in_line(
                    line_str,
                    line_no,
                    byte_offset,
                    &defined_custom_tags,
                    &mut diags,
                );
            }

            // 2e. Common beginner CSS/HoneyScript property typo check (e.g. `lightng:`, `colr:`)
            if !matches!(was_block, Some("test" | "eval" | "shader" | "compute" | "pre"))
                && !trimmed.starts_with('<')
                && !trimmed.starts_with('@')
            {
                if let Some(colon) = line_str.find(':') {
                    let lhs = line_str[..colon].trim();
                    if !lhs.is_empty()
                        && !lhs.starts_with("--")
                        && !lhs.starts_with('$')
                        && !lhs.starts_with('#')
                        && !lhs.starts_with('.')
                        && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    {
                        let is_known = CORE_PROPERTIES
                            .iter()
                            .any(|(p, _, _, _)| p.eq_ignore_ascii_case(lhs))
                            || matches!(
                                lhs.to_ascii_lowercase().as_str(),
                                "src" | "volume" | "loop" | "mode" | "intensity" | "type" | "speed"
                                    | "radius" | "margin" | "border" | "border-radius" | "width"
                                    | "height" | "font-family" | "font-size" | "font-weight"
                                    | "text-align" | "cash" | "heat" | "count" | "mood" | "spawn"
                                    | "title" | "bind" | "animation" | "gap" | "cursor"
                                    | "background-color" | "max-width" | "set" | "trigger" | "assert"
                                    | "assert-valid" | "assert-invalid" | "assert-close"
                                    | "assert-gt" | "assert-lt" | "assert-text" | "return"
                                    | "grid-column" | "grid-row" | "align-self" | "justify-self"
                                    | "flex-grow" | "flex-shrink" | "flex-basis" | "order"
                                    | "stroke" | "fill" | "stroke-width" | "accent-color"
                                    | "scroll-behavior" | "text-overflow" | "word-break"
                                    | "resize" | "list-style" | "border-collapse"
                            );
                        if !is_known {
                            if let Some(best) = closest_property(lhs) {
                                let start_in_line = line_str.find(lhs).unwrap_or(0);
                                let abs_start = byte_offset + start_in_line;
                                let abs_end = abs_start + lhs.len();
                                diags.push(Diagnostic {
                                    line: line_no,
                                    col: start_in_line + 1,
                                    severity: DiagSeverity::Hint,
                                    message: format!("Did you mean `{}` instead of `{}`?", best, lhs),
                                    fix_label: Some(format!("{} -> {}", lhs, best)),
                                    fix_start: Some(abs_start),
                                    fix_end: Some(abs_end),
                                    fix_replacement: Some(best.to_string()),
                                });
                            }
                        }
                    }
                }
            }
        }

        byte_offset += raw_segment.len();
    }

    // Report any remaining unclosed `{` or `(` right on the exact line that opened them!
    for &(lno, col, bpos) in &brace_stack {
        diags.push(Diagnostic {
            line: lno,
            col,
            severity: DiagSeverity::Error,
            message: format!("Unclosed '{{' brace opened on line {} — add '}}' to close the block.", lno),
            fix_label: Some("Add closing '}'".into()),
            fix_start: Some(src.len()),
            fix_end: Some(src.len()),
            fix_replacement: Some("\n}".into()),
        });
        let _ = bpos;
    }
    for &(lno, col, bpos) in &paren_stack {
        let end_of_line = src[bpos..]
            .find('\n')
            .map(|o| bpos + o)
            .unwrap_or(src.len());
        let trim_end = src[bpos..end_of_line].trim_end().len() + bpos;
        diags.push(Diagnostic {
            line: lno,
            col,
            severity: DiagSeverity::Error,
            message: format!("Unclosed '(' parenthesis on line {} — missing matching ')'.", lno),
            fix_label: Some("Add closing ')'".into()),
            fix_start: Some(trim_end),
            fix_end: Some(trim_end),
            fix_replacement: Some(")".into()),
        });
    }

    diags.sort_by_key(|d| (d.line, d.col, matches!(d.severity, DiagSeverity::Hint)));
    diags.dedup_by(|a, b| a.line == b.line && a.message == b.message);
    diags
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_dq = false;
    let mut in_sq = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' && !in_sq && (i == 0 || bytes[i - 1] != b'\\') {
            in_dq = !in_dq;
        } else if b == b'\'' && !in_dq && (i == 0 || bytes[i - 1] != b'\\') {
            in_sq = !in_sq;
        } else if !in_dq && !in_sq && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn collect_extra_scopes(
    nodes: &[HtmlNode],
    vars: &mut BTreeSet<String>,
    custom_tags: &mut BTreeSet<String>,
) {
    for n in nodes {
        let tl = n.tag.to_ascii_lowercase();
        if tl == "define" {
            if let Some(t) = n.attrs.get("tag") {
                custom_tags.insert(t.to_ascii_lowercase());
            }
            for k in &n.attr_order {
                if !matches!(k.as_str(), "tag" | "id" | "class") {
                    vars.insert(k.trim_start_matches('$').to_string());
                }
            }
        } else if tl == "each" {
            if let Some(item) = n.attrs.get("item") {
                vars.insert(item.trim_start_matches('$').to_string());
            }
        } else if tl == "function" || tl == "fn" {
            if let Some(args) = n.attrs.get("args") {
                for a in args.split(&[',', ' '][..]) {
                    let clean = a.trim().trim_start_matches('$');
                    if !clean.is_empty() {
                        vars.insert(clean.to_string());
                    }
                }
            }
        } else if matches!(tl.as_str(), "channel" | "socket" | "stream" | "compute" | "fetch" | "supervisor") {
            if let Some(id) = n.attrs.get("id").or_else(|| n.attrs.get("into")) {
                vars.insert(id.trim_start_matches('$').to_string());
            }
        }
        collect_extra_scopes(&n.children, vars, custom_tags);
    }
}

fn scan_defines_and_vars_fallback(
    src: &str,
    vars: &mut BTreeSet<String>,
    custom_tags: &mut BTreeSet<String>,
) {
    for line in src.lines() {
        let t = line.trim();
        let tl = t.to_ascii_lowercase();
        if tl.starts_with("<define") {
            if let Some(pos) = tl.find("tag=") {
                let tail = &t[pos + 4..];
                if let Some(q @ ('"' | '\'')) = tail.chars().next() {
                    if let Some(end) = tail[1..].find(q) {
                        custom_tags.insert(tail[1..1 + end].to_ascii_lowercase());
                    }
                }
            }
        }
        if tl.starts_with("<var ") || tl.starts_with("<const ") || tl.starts_with("<array ") {
            for tok in t.split_whitespace().skip(1) {
                if let Some(eq) = tok.find('=') {
                    let k = tok[..eq].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
                    if !k.is_empty() && !matches!(k, "type" | "scope" | "readonly" | "id" | "class") {
                        vars.insert(k.to_string());
                    }
                }
            }
        }
        if tl.starts_with("<fn ") || tl.starts_with("<function ") {
            collect_fn_args_from_line(t, vars);
        }
    }
}

fn collect_fn_args_from_line(line: &str, vars: &mut BTreeSet<String>) {
    let tl = line.to_ascii_lowercase();
    if let Some(pos) = tl.find("args=") {
        let tail = &line[pos + 5..];
        if let Some(q @ ('"' | '\'')) = tail.chars().next() {
            if let Some(end) = tail[1..].find(q) {
                for a in tail[1..1 + end].split(&[',', ' '][..]) {
                    let clean = a.trim().trim_start_matches('$');
                    if !clean.is_empty() {
                        vars.insert(clean.to_string());
                    }
                }
            }
        }
    }
}

fn collect_local_vars_from_logic_line(trimmed: &str, vars: &mut BTreeSet<String>) {
    // Capture `@for ($x in ...)` or `@catch ($err)` or `$target: ...` LHS
    if let Some(idx) = trimmed.find('@') {
        let tail = &trimmed[idx..];
        if tail.starts_with("@for") || tail.starts_with("@catch") {
            if let Some(d) = tail.find('$') {
                let name: String = tail[d + 1..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if !name.is_empty() {
                    vars.insert(name);
                }
            }
        }
    }
}

fn is_known_builtin_var(name: &str) -> bool {
    matches!(
        name,
        "cash" | "clout" | "confidence" | "submission" | "jealousy" | "energy" | "day" | "zone"
            | "wanted" | "heat" | "hp" | "health" | "stamina" | "score" | "level" | "time" | "dt"
            | "event" | "value" | "item" | "error" | "err" | "this" | "args" | "result" | "req"
            | "res" | "body" | "params" | "query" | "headers" | "client" | "msg" | "status" | "ok"
            | "count" | "index" | "i" | "j" | "k" | "x" | "y" | "z" | "true" | "false"
    )
}

fn check_undefined_vars_in_line(
    line_str: &str,
    line_no: usize,
    byte_offset: usize,
    declared: &BTreeSet<String>,
    has_includes: bool,
    diags: &mut Vec<Diagnostic>,
) {
    let code = strip_inline_comment(line_str);
    let bytes = code.as_bytes();
    let mut in_dq = false;
    let mut in_sq = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' && !in_sq && (i == 0 || bytes[i - 1] != b'\\') {
            in_dq = !in_dq;
            i += 1;
            continue;
        }
        if b == b'\'' && !in_dq && (i == 0 || bytes[i - 1] != b'\\') {
            in_sq = !in_sq;
            i += 1;
            continue;
        }
        if !in_dq && !in_sq && b == b'$' {
            let start = i;
            let mut end = i + 1;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-' || bytes[end] == b'_')
            {
                end += 1;
            }
            if end > start + 1 {
                let var_name = &code[start + 1..end];
                if !declared.contains(var_name) && !is_known_builtin_var(var_name) {
                    // Check if it's a close typo of an existing declared `$var`
                    let mut best: Option<(&str, usize)> = None;
                    for d in declared {
                        let dist = levenshtein(&var_name.to_ascii_lowercase(), &d.to_ascii_lowercase());
                        if dist > 0 && dist <= 2 {
                            if best.map(|(_, bd)| dist < bd).unwrap_or(true) {
                                best = Some((d.as_str(), dist));
                            }
                        }
                    }
                    let col = code[..start].chars().count() + 1;
                    if let Some((closest, _)) = best {
                        diags.push(Diagnostic {
                            line: line_no,
                            col,
                            severity: DiagSeverity::Error,
                            message: format!(
                                "Unknown variable `${}` — did you mean `${}`?",
                                var_name, closest
                            ),
                            fix_label: Some(format!("${} -> ${}", var_name, closest)),
                            fix_start: Some(byte_offset + start),
                            fix_end: Some(byte_offset + end),
                            fix_replacement: Some(format!("${}", closest)),
                        });
                    } else if !has_includes && !code[end..].trim_start().starts_with(':') {
                        diags.push(Diagnostic {
                            line: line_no,
                            col,
                            severity: DiagSeverity::Hint,
                            message: format!(
                                "Variable `${}` isn't declared in this file — add `<var {}=\"0\" />`.",
                                var_name, var_name
                            ),
                            fix_label: None,
                            fix_start: Some(byte_offset + start),
                            fix_end: Some(byte_offset + end),
                            fix_replacement: None,
                        });
                    }
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
}

fn is_known_tag_name(tag_lower: &str, custom_tags: &BTreeSet<String>) -> bool {
    if tag_lower.contains('-') || custom_tags.contains(tag_lower) {
        return true;
    }
    if CORE_TAGS.iter().any(|(name, _, _, _)| *name == tag_lower) {
        return true;
    }
    matches!(
        tag_lower,
        "h5" | "h6" | "b" | "i" | "u" | "s" | "mark" | "sup" | "sub" | "cite" | "q" | "abbr"
            | "time" | "wbr" | "dl" | "dt" | "dd" | "tfoot" | "caption" | "colgroup" | "col"
            | "optgroup" | "fieldset" | "legend" | "datalist" | "output" | "meter" | "figure"
            | "figcaption" | "picture" | "source" | "track" | "iframe" | "embed" | "param"
            | "template" | "script" | "noscript" | "base" | "path" | "circle" | "rect" | "line"
            | "polyline" | "polygon" | "g" | "defs" | "lineargradient" | "radialgradient"
            | "stop" | "text" | "tspan" | "use" | "light" | "camera" | "sky" | "struct"
            | "arena" | "buffer" | "extern" | "asm" | "file" | "thread" | "unsafe" | "portal"
            | "mission" | "npc" | "prop" | "room" | "group" | "zone" | "slot" | "ui" | "vehicle"
            | "hud" | "panel" | "building" | "road" | "trigger" | "choice" | "ending" | "dialogue"
    )
}

fn closest_tag(input: &str) -> Option<&'static str> {
    let lower = input.to_ascii_lowercase();
    let mut best: Option<(&'static str, usize)> = None;
    for (tag, _, _, _) in CORE_TAGS {
        let d = levenshtein(&lower, tag);
        if d > 0 && d <= 2 {
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((tag, d));
            }
        }
    }
    best.map(|(t, _)| t)
}

fn check_unknown_tags_in_line(
    line_str: &str,
    line_no: usize,
    byte_offset: usize,
    custom_tags: &BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let bytes = line_str.as_bytes();
    let mut in_dq = false;
    let mut in_sq = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' && !in_sq && (i == 0 || bytes[i - 1] != b'\\') {
            in_dq = !in_dq;
            i += 1;
            continue;
        }
        if b == b'\'' && !in_dq && (i == 0 || bytes[i - 1] != b'\\') {
            in_sq = !in_sq;
            i += 1;
            continue;
        }
        if !in_dq && !in_sq && b == b'<' {
            let mut name_start = i + 1;
            if name_start < bytes.len() && bytes[name_start] == b'/' {
                name_start += 1;
            }
            if name_start < bytes.len() && bytes[name_start].is_ascii_alphabetic() {
                let mut name_end = name_start;
                while name_end < bytes.len()
                    && (bytes[name_end].is_ascii_alphanumeric() || bytes[name_end] == b'-')
                {
                    name_end += 1;
                }
                let tag_raw = &line_str[name_start..name_end];
                let tag_lower = tag_raw.to_ascii_lowercase();
                if !is_known_tag_name(&tag_lower, custom_tags) {
                    let col = line_str[..name_start].chars().count() + 1;
                    let closest = closest_tag(&tag_lower);
                    let (msg, flbl, frep) = if let Some(best) = closest {
                        (
                            format!("Unknown HTML+/HoneyScript tag `<{}>` — did you mean `<{}>`?", tag_raw, best),
                            Some(format!("<{}> -> <{}>", tag_raw, best)),
                            Some(best.to_string()),
                        )
                    } else {
                        (
                            format!("Unknown tag `<{}>` — declare custom components with `<define tag=\"{}\">` or use a hyphenated name.", tag_raw, tag_lower),
                            None,
                            None,
                        )
                    };
                    diags.push(Diagnostic {
                        line: line_no,
                        col,
                        severity: DiagSeverity::Error,
                        message: msg,
                        fix_label: flbl,
                        fix_start: Some(byte_offset + name_start),
                        fix_end: Some(byte_offset + name_end),
                        fix_replacement: frep,
                    });
                }
                i = name_end;
                continue;
            }
        }
        i += 1;
    }
}

fn collect_consts_from_nodes(nodes: &[HtmlNode], consts: &mut BTreeSet<String>) {
    for n in nodes {
        if n.tag.eq_ignore_ascii_case("const")
            || (n.tag.eq_ignore_ascii_case("var") && n.attrs.contains_key("readonly"))
        {
            for k in &n.attr_order {
                if !matches!(k.as_str(), "type" | "scope" | "id" | "class" | "readonly") {
                    consts.insert(k.trim_start_matches('$').to_string());
                }
            }
        }
        collect_consts_from_nodes(&n.children, consts);
    }
}

fn check_const_mutations_in_nodes(
    nodes: &[HtmlNode],
    consts: &BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for n in nodes {
        if !n.inline_stmts.is_empty() {
            check_const_mutations(&n.inline_stmts, consts, diags);
        }
        check_const_mutations_in_nodes(&n.children, consts, diags);
    }
}

fn check_const_mutations(
    stmts: &[Stmt],
    consts: &BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for s in stmts {
        match s {
            Stmt::VarAssign { target, line, .. } => {
                let root = target.split('.').next().unwrap_or(target).trim_start_matches('$');
                if consts.contains(root) {
                    diags.push(Diagnostic {
                        line: *line,
                        col: 1,
                        severity: DiagSeverity::Error,
                        message: format!(
                            "Cannot reassign constant '${}' — declared with <const>.",
                            root
                        ),
                        fix_label: None,
                        fix_start: None,
                        fix_end: None,
                        fix_replacement: None,
                    });
                }
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                for (_, b) in branches {
                    check_const_mutations(b, consts, diags);
                }
                check_const_mutations(else_body, consts, diags);
            }
            Stmt::Switch {
                cases,
                default_body,
                ..
            } => {
                for (_, b) in cases {
                    check_const_mutations(b, consts, diags);
                }
                check_const_mutations(default_body, consts, diags);
            }
            Stmt::ForRange { body, .. }
            | Stmt::Each { body, .. }
            | Stmt::While { body, .. }
            | Stmt::OnEvent { body, .. }
            | Stmt::After { body, .. }
            | Stmt::Every { body, .. }
            | Stmt::SelectorBlock { body, .. }
            | Stmt::FnDef { body, .. } => {
                check_const_mutations(body, consts, diags);
            }
            Stmt::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                check_const_mutations(try_body, consts, diags);
                check_const_mutations(catch_body, consts, diags);
            }
            _ => {}
        }
    }
}

/// Applies a Diagnostic's 1-tap Auto-Fix to `src`, returning the fixed code (UTF-8 boundary safe!).
pub fn apply_autofix(src: &str, diag: &Diagnostic) -> Option<String> {
    let start = diag.fix_start?;
    let end = diag.fix_end?;
    let rep = diag.fix_replacement.as_ref()?;
    if start > src.len()
        || end > src.len()
        || start > end
        || !src.is_char_boundary(start)
        || !src.is_char_boundary(end)
    {
        return None;
    }
    let mut out = String::with_capacity(src.len() + rep.len());
    out.push_str(&src[..start]);
    out.push_str(rep);
    out.push_str(&src[end..]);
    Some(out)
}

fn scan_ast_symbols(
    nodes: &[HtmlNode],
    ids: &mut Vec<(String, String)>,
    classes: &mut Vec<String>,
    vars: &mut BTreeMap<String, (String, String, bool)>,
) {
    for n in nodes {
        let tl = n.tag.to_ascii_lowercase();
        if let Some(id) = n.attrs.get("id") {
            if !id.is_empty() && !ids.iter().any(|(x, _)| x == id) {
                ids.push((id.clone(), n.tag.clone()));
            }
        }
        if let Some(cls_attr) = n.attrs.get("class") {
            for c in cls_attr.split_whitespace() {
                let cs = c.trim_start_matches('.').to_string();
                if !cs.is_empty() && !classes.contains(&cs) {
                    classes.push(cs);
                }
            }
        }
        match tl.as_str() {
            "var" | "const" => {
                let is_const = tl == "const" || n.attrs.contains_key("readonly");
                let explicit = n.attrs.get("type").map(|s| s.as_str());
                for k in &n.attr_order {
                    if matches!(
                        k.as_str(),
                        "type" | "scope" | "atomic" | "simd" | "id" | "class" | "readonly"
                    ) {
                        continue;
                    }
                    if let Some(raw) = n.attrs.get(k) {
                        let (v, ty) = HoneyValue::parse_typed_attr(raw, explicit);
                        vars.insert(
                            k.trim_start_matches('$').to_string(),
                            (ty.display_name(), v.to_display_string(), is_const),
                        );
                    }
                }
            }
            "array" => {
                for k in &n.attr_order {
                    if matches!(k.as_str(), "scope" | "type" | "id" | "class") {
                        continue;
                    }
                    if let Some(raw) = n.attrs.get(k) {
                        let v = HoneyValue::parse_array_attr(raw);
                        vars.insert(
                            k.trim_start_matches('$').to_string(),
                            (HoneyType::Array.display_name(), v.to_display_string(), false),
                        );
                    }
                }
            }
            "object" => {
                let name = n.attrs.get("id").cloned().or_else(|| {
                    n.attr_order
                        .iter()
                        .find(|k| {
                            *k != "scope"
                                && n.attrs.get(*k).map(|v| v == "true").unwrap_or(false)
                        })
                        .cloned()
                });
                if let Some(nm) = name {
                    vars.insert(
                        nm.trim_start_matches('$').to_string(),
                        ("object".into(), "{...}".into(), false),
                    );
                }
            }
            "db" => {
                if let Some(id) = n.attrs.get("id") {
                    let src = n.attrs.get("src").cloned().unwrap_or_else(|| ":memory:".into());
                    vars.insert(
                        id.trim_start_matches('$').to_string(),
                        ("ACID <db>".into(), src, false),
                    );
                }
            }
            "tensor" => {
                if let Some(id) = n.attrs.get("id") {
                    let shape = n.attrs.get("shape").cloned().unwrap_or_else(|| "1,1".into());
                    vars.insert(
                        id.trim_start_matches('$').to_string(),
                        (format!("tensor [{}]", shape), "dense f64".into(), false),
                    );
                }
            }
            "model" => {
                if let Some(id) = n.attrs.get("id") {
                    let model_name = n.attrs.get("name").cloned().unwrap_or_else(|| "local".into());
                    vars.insert(
                        id.trim_start_matches('$').to_string(),
                        ("AI <model>".into(), model_name, false),
                    );
                }
            }
            "agent" => {
                if let Some(id) = n.attrs.get("id") {
                    vars.insert(
                        id.trim_start_matches('$').to_string(),
                        ("AI <agent>".into(), "autonomous".into(), false),
                    );
                }
            }
            _ => {}
        }
        scan_ast_symbols(&n.children, ids, classes, vars);
    }
}

/// Returns the byte offset of the start of the token being typed at `cursor_byte`.
pub fn completion_token_start(src: &str, cursor_byte: usize) -> usize {
    let mut c = cursor_byte.min(src.len());
    while c > 0 && !src.is_char_boundary(c) {
        c -= 1;
    }
    src[..c]
        .rfind(|ch: char| {
            ch.is_whitespace() || matches!(ch, '"' | '\'' | '{' | '}' | ';' | '(' | ')' | ',' | '>')
        })
        .map(|i| i + 1)
        .unwrap_or(0)
}

/// Plain-English "Live Code Coach" explanation for whatever token the user's cursor is resting on!
pub fn explain_at_cursor(src: &str, cursor_byte: usize) -> Option<CompletionItem> {
    if src.is_empty() {
        return None;
    }
    let mut c = cursor_byte.min(src.len());
    while c > 0 && !src.is_char_boundary(c) {
        c -= 1;
    }
    let is_delim = |ch: char| {
        ch.is_whitespace() || matches!(ch, '"' | '\'' | '{' | '}' | ';' | '(' | ')' | ',' | '>' | '=' | '/')
    };
    let start = src[..c].rfind(is_delim).map(|i| i + 1).unwrap_or(0);
    let end = src[c..].find(is_delim).map(|i| c + i).unwrap_or(src.len());
    let tok = src[start..end].trim();
    if tok.is_empty() {
        return None;
    }
    let lower = tok.to_ascii_lowercase();

    // 1. Tag `<var`, `<db`, `<tensor`, etc.
    if let Some(tag) = lower.strip_prefix('<') {
        for (name, ins, desc, ex) in CORE_TAGS {
            if *name == tag {
                return Some(CompletionItem {
                    label: format!("<{}>", name),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::Tag,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
    }

    // 2. At-rule `@if`, `@else`, etc.
    if lower.starts_with('@') {
        for (name, ins, desc, ex) in CORE_AT_RULES {
            if *name == lower {
                return Some(CompletionItem {
                    label: (*name).to_string(),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::AtRule,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
    }

    // 3. Event pseudo-class `#intake:submit`, `body:load`, `#btn:click`
    if let Some(colon) = lower.rfind(':') {
        let ev = &lower[colon..];
        for (ev_name, ins, desc, ex) in CORE_EVENTS {
            if *ev_name == ev {
                return Some(CompletionItem {
                    label: tok.to_string(),
                    insert_text: (*ins).to_string(),
                    kind: CompletionKind::Event,
                    plain_english: (*desc).to_string(),
                    example: (*ex).to_string(),
                });
            }
        }
    }

    // 4. Built-in function (`db-insert`, `valid-form`, `matmul`, `calc`, ...)
    let clean_fn = lower.trim_end_matches(':');
    for (name, ins, desc, ex) in CORE_BUILTINS {
        if *name == clean_fn {
            return Some(CompletionItem {
                label: format!("{}()", name),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::Snippet,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    // 5. Declared `$var` / `<db>` / `<tensor>` / `<model>` / `<agent>`
    if let Some(var_name) = tok.strip_prefix('$') {
        let vn = var_name.trim_end_matches(':');
        let mut ids = Vec::new();
        let mut classes = Vec::new();
        let mut vars = BTreeMap::new();
        if let Ok(doc) = parse_honey_document(src) {
            scan_ast_symbols(&doc.roots, &mut ids, &mut classes, &mut vars);
        }
        if let Some((ty, val, is_const)) = vars.get(vn) {
            let role = if *is_const { "immutable constant" } else { "reactive variable" };
            return Some(CompletionItem {
                label: format!("${}", vn),
                insert_text: format!("${}", vn),
                kind: CompletionKind::StateVar,
                plain_english: format!(
                    "Your {} (${} · {}, starts as `{}`). Put ${} anywhere in HTML to display it live, or update it inside <rules>!",
                    role, vn, ty, val, vn
                ),
                example: format!("${}: calc(${} + 1);", vn, vn),
            });
        }
    }

    // 6. Test/eval keywords
    match clean_fn {
        "set" => return Some(CompletionItem { label: "set:".into(), insert_text: "set: $name = \"Ada\";".into(), kind: CompletionKind::Snippet, plain_english: "Sets a variable's value before simulating a user click inside a <test> or <eval>.".into(), example: "set: $email = \"ada@underlisted-x.com\";".into() }),
        "trigger" => return Some(CompletionItem { label: "trigger:".into(), insert_text: "trigger: #btn:click;".into(), kind: CompletionKind::Snippet, plain_english: "Simulates a real user clicking a button or submitting a form during a <test> or <eval>.".into(), example: "trigger: #intake:submit;".into() }),
        "assert" => return Some(CompletionItem { label: "assert:".into(), insert_text: "assert: $count == 1;".into(), kind: CompletionKind::Snippet, plain_english: "Verifies that a condition is true — fails the test immediately if something broke!".into(), example: "assert: $speed == 150;".into() }),
        "assert-valid" => return Some(CompletionItem { label: "assert-valid:".into(), insert_text: "assert-valid: \"#intake\";".into(), kind: CompletionKind::Snippet, plain_english: "Checks that a <form> passes all required/email validation rules right now.".into(), example: "assert-valid: \"#intake\";".into() }),
        "assert-close" => return Some(CompletionItem { label: "assert-close:".into(), insert_text: "assert-close: $loss 0.0 0.01;".into(), kind: CompletionKind::Snippet, plain_english: "Checks that an AI/physics floating-point number is within tolerance of the expected value.".into(), example: "assert-close: $loss 0.0 0.001;".into() }),
        _ => {}
    }

    // 7. CSS / HTML+ property
    for (name, ins, desc, ex) in CORE_PROPERTIES {
        if *name == clean_fn {
            return Some(CompletionItem {
                label: (*name).to_string(),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::Property,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    // 8. HTML5 / HTML+ attribute
    for (attr, ins, desc, ex) in HTML_ATTRS {
        if *attr == clean_fn {
            return Some(CompletionItem {
                label: (*attr).to_string(),
                insert_text: (*ins).to_string(),
                kind: CompletionKind::Property,
                plain_english: (*desc).to_string(),
                example: (*ex).to_string(),
            });
        }
    }

    None
}

fn scan_ids_fallback(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find("id=") {
        let boundary_ok = pos == 0
            || rest.as_bytes()[pos - 1].is_ascii_whitespace()
            || rest.as_bytes()[pos - 1] == b'<';
        let after = &rest[pos + 3..];
        if !boundary_ok {
            rest = after;
            continue;
        }
        let before = &rest[..pos];
        let tag = before
            .rfind('<')
            .and_then(|lt| before[lt + 1..].split_whitespace().next())
            .unwrap_or("node")
            .to_string();
        let mut chars = after.chars();
        if let Some(q @ ('"' | '\'')) = chars.next() {
            let tail = chars.as_str();
            if let Some(end) = tail.find(q) {
                let id = tail[..end].trim().to_string();
                if !id.is_empty() && !out.iter().any(|(x, _)| x == &id) {
                    out.push((id, tag));
                }
                rest = &tail[end + 1..];
                continue;
            }
        }
        rest = after;
    }
    out
}

fn scan_classes_fallback(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find("class=") {
        let boundary_ok = pos == 0 || rest.as_bytes()[pos - 1].is_ascii_whitespace();
        let after = &rest[pos + 6..];
        if !boundary_ok {
            rest = after;
            continue;
        }
        let mut chars = after.chars();
        if let Some(q @ ('"' | '\'')) = chars.next() {
            let tail = chars.as_str();
            if let Some(end) = tail.find(q) {
                for cls in tail[..end].split_whitespace() {
                    let c = cls.trim().to_string();
                    if !c.is_empty() && !out.contains(&c) {
                        out.push(c);
                    }
                }
                rest = &tail[end + 1..];
                continue;
            }
        }
        rest = after;
    }
    out
}

fn closest_property(input: &str) -> Option<&'static str> {
    let lower = input.to_ascii_lowercase();
    let mut best: Option<(&'static str, usize)> = None;
    for (prop, _, _, _) in CORE_PROPERTIES {
        let d = levenshtein(&lower, prop);
        if d <= 2 && d > 0 {
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((prop, d));
            }
        }
    }
    best.map(|(p, _)| p)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let mut dp = vec![vec![0usize; bc.len() + 1]; ac.len() + 1];
    for i in 0..=ac.len() {
        dp[i][0] = i;
    }
    for j in 0..=bc.len() {
        dp[0][j] = j;
    }
    for i in 1..=ac.len() {
        for j in 1..=bc.len() {
            let cost = if ac[i - 1] == bc[j - 1] { 0 } else { 1 };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[ac.len()][bc.len()]
}
