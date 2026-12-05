use crate::value::HoneyValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Native HTML `<link rel="include|honey|stylesheet|native" href="..." integrity="sha256-..." />` reference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoneyLink {
    pub rel: String,
    pub href: String,
    pub integrity: Option<String>,
    pub line: usize,
}

/// HTML `<route path="/vip" href="./vip.hny" guard="require-auth" />` declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteDecl {
    pub path: String,
    pub href: Option<String>,
    pub id: Option<String>,
    pub guard: Option<String>,
    pub line: usize,
}

/// Opt-in Systems Engineering `<struct name="Packet" magic="u16" flags="u8" packed="true" generic="T" />`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<(String, String)>,
    pub packed: bool,
    pub generic: Option<String>,
    pub line: usize,
}

/// Opt-in Systems Engineering `<extern fn="getpid" args="..." returns="i32" />`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternDecl {
    pub fn_name: String,
    pub args: Vec<(String, String)>,
    pub returns: Option<String>,
    pub line: usize,
}

/// Parsed `.hny` / `.honey` document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoneyDocument {
    pub imports: Vec<String>,
    pub links: Vec<HoneyLink>,
    pub routes: Vec<RouteDecl>,
    pub structs: Vec<StructDecl>,
    pub externs: Vec<ExternDecl>,
    pub roots: Vec<HtmlNode>,
    pub style_blocks: Vec<Stmt>,
}

/// HTML element parsed from a `.hny` / `.honey` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HtmlNode {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    /// Preserves attribute order for `<object profile name="Leon" ... />` and `<struct ... />`.
    pub attr_order: Vec<String>,
    pub inline_stmts: Vec<Stmt>,
    pub text: String,
    pub children: Vec<HtmlNode>,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrayMutOp {
    Add,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelOpKind {
    Send,
    Write,
    Append,
}

/// Statements allowed inside `<style>`, `<function>`, `<fn>`, or inline `style="..."`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Stmt {
    /// Legacy v1 `@state { cash: 500; --heat: 0; }`
    StateBlock(Vec<(String, Expr)>),
    /// Pure CSS property or command: `color: gold;`, `display: "Clean run.";`, `--cash: 500;`
    Property {
        name: String,
        value: Expr,
        line: usize,
    },
    /// HTSL v2 CSS `$var` assignment: `$cash: calc($cash + 50);` or `$club.heat: calc($club.heat + 1);`
    VarAssign {
        target: String,
        value: Expr,
        line: usize,
    },
    /// HTSL v2 array mutation: `$crew: add $guest-name;` or `$crew: remove "Bryce";`
    ArrayMut {
        target: String,
        op: ArrayMutOp,
        value: Expr,
        line: usize,
    },
    /// Systems tier channel/socket send: `$jobs: send $pkt;`, `$srv: send "OK\n";`
    ChannelOp {
        target: String,
        op: ChannelOpKind,
        value: Expr,
        line: usize,
    },
    /// Legacy v1 shorthand assignment: `cash -= 25;`, `cash += 10;`, `cash = 100;`
    Assign {
        name: String,
        op: AssignOp,
        value: Expr,
        line: usize,
    },
    /// `@if ($cond) { ... } @else if (...) { ... } @else { ... }`
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
        line: usize,
    },
    /// `@switch ($rank) { @case "VIP" { ... } @default { ... } }`
    Switch {
        expr: Expr,
        cases: Vec<(Expr, Vec<Stmt>)>,
        default_body: Vec<Stmt>,
        line: usize,
    },
    /// `@for ($i in 1..5) { ... }`
    ForRange {
        var_name: String,
        start: Expr,
        end: Expr,
        inclusive: bool,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `@for ($member in $crew) { ... }` or `@each ($item in list) { ... }`
    Each {
        var_name: String,
        iterable: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `@while ($count > 0) { ... }`
    While {
        cond: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `@try { ... } @catch ($err) { ... }`
    TryCatch {
        try_body: Vec<Stmt>,
        err_var: String,
        catch_body: Vec<Stmt>,
        line: usize,
    },
    /// `throw: "Invalid input";`
    Throw {
        expr: Expr,
        line: usize,
    },
    /// `<function name="..." args="...">` / `<fn>` / `@fn`
    FnDef {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `return: expr;` or `return expr;`
    Return(Option<Expr>),
    /// `@on(interact) { ... }` or CSS pseudo-event `#admit-btn:click { ... }`
    OnEvent {
        target_selector: Option<String>,
        event: String,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `@after(3s) { ... }`
    After {
        delay: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `@every(10s) { ... }`
    Every {
        interval: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    /// Go-style multi-core background task: `@spawn { ... }`
    Spawn {
        body: Vec<Stmt>,
        line: usize,
    },
    /// `save: "slot1";`
    SaveState {
        slot: Expr,
        line: usize,
    },
    /// `load: "slot1";`
    LoadState {
        slot: Expr,
        line: usize,
    },
    /// DOM selector rule / mutation block: `#hud { color: gold; }`, `.status { display: "Inside VIP"; }`
    SelectorBlock {
        selector: String,
        body: Vec<Stmt>,
        line: usize,
    },
    /// DOM command `add: <actor id="Dancer_2" ... />;`
    DomAdd {
        html_fragment: String,
        line: usize,
    },
    /// DOM command `remove;`
    DomRemove { line: usize },
    /// Function call statement: `call: admit-guest();`
    Call {
        name: String,
        args: Vec<Expr>,
        line: usize,
    },
    /// Native CSS3 passthrough at-rule (`@keyframes`, `@media`, `@supports`, `@font-face`).
    RawCssRule(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Expr {
    Literal(HoneyValue),
    /// Variable lookup: `$cash`, `cash`, `--cash`, or `var(cash)`
    Var(String),
    /// Selector reference value like `#Main_Stage` or `.door`
    SelectorRef(String),
    /// List literal `[a, b, c]`
    List(Vec<Expr>),
    /// Map / object literal `{ key: value, ... }`
    Map(Vec<(String, Expr)>),
    /// Unary `-x`, `!x`, or bitwise `~x`
    Unary {
        op: UnaryOp,
        rhs: Box<Expr>,
    },
    /// Binary expression `a + b`, `$cash >= 25`, `($flags & 0x04) >> 2`
    Binary {
        lhs: Box<Expr>,
        op: BinOp,
        rhs: Box<Expr>,
    },
    /// Built-in or user function call: `len($crew)`, `round(calc(...))`, `call(with-tax, $cover)`
    Call {
        name: String,
        args: Vec<Expr>,
    },
    /// Member lookup: `$profile.name`, `$club.heat`, `$pkt.magic`
    Member {
        object: Box<Expr>,
        field: String,
    },
    /// Index lookup: `$crew[0]`
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    /// Multi-token raw CSS property value (e.g. `2m 0m -4m`, `1px solid #fff`, `0 4px 12px rgba(0,0,0,0.4)`)
    RawTokens(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnaryOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
}
