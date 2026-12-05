use crate::ast::HtmlNode;
use crate::value::HoneyValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type NodeId = usize;

/// A live node inside the Honey DOM Tree (Web App, HTML Email, Native UI, or 3D Inner World).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomNode {
    pub uid: NodeId,
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: BTreeMap<String, String>,
    pub raw_attrs: BTreeMap<String, String>,
    pub styles: BTreeMap<String, HoneyValue>,
    pub text: String,
    /// Preserves the original template text (`Cash: \$$cash`) so reactive updates never lose `$var` placeholders.
    pub raw_text: String,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub visible: bool,
    pub scope_id: Option<usize>,
    pub removed: bool,
}

impl DomNode {
    pub fn has_class(&self, cls: &str) -> bool {
        self.classes.iter().any(|c| c == cls)
    }

    pub fn add_class(&mut self, cls: &str) {
        let trimmed = cls.trim().trim_start_matches('.');
        if !trimmed.is_empty() && !self.has_class(trimmed) {
            self.classes.push(trimmed.to_string());
        }
    }

    pub fn remove_class(&mut self, cls: &str) {
        let trimmed = cls.trim().trim_start_matches('.');
        self.classes.retain(|c| c != trimmed);
    }

    pub fn parse_vec3_style(&self, key: &str, default: [f32; 3]) -> [f32; 3] {
        let Some(v) = self.styles.get(key) else {
            return default;
        };
        let raw = v.to_display_string();
        let nums: Vec<f32> = raw
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty())
            .filter_map(|t| {
                t.trim_end_matches("px")
                    .trim_end_matches("deg")
                    .trim_end_matches('m')
                    .trim_end_matches('%')
                    .parse::<f32>()
                    .ok()
            })
            .collect();
        match nums.len() {
            1 => [nums[0], nums[0], nums[0]],
            2 => [nums[0], default[1], nums[1]],
            n if n >= 3 => [nums[0], nums[1], nums[2]],
            _ => default,
        }
    }

    pub fn parse_hex_color(&self, key: &str, default: [f32; 3]) -> [f32; 3] {
        let Some(v) = self.styles.get(key) else {
            return default;
        };
        parse_color_str(&v.to_display_string()).unwrap_or(default)
    }
}

pub fn parse_color_str(raw: &str) -> Option<[f32; 3]> {
    let s = raw.trim().to_ascii_lowercase();
    match s.as_str() {
        "red" | "crimson" => return Some([0.92, 0.22, 0.28]),
        "pink" | "neon-pink" | "hotpink" => return Some([1.0, 0.18, 0.55]),
        "purple" | "neon-purple" | "violet" => return Some([0.66, 0.28, 0.96]),
        "cyan" | "neon-cyan" => return Some([0.12, 0.88, 0.96]),
        "blue" | "police-blue" => return Some([0.18, 0.45, 0.98]),
        "gold" | "amber" | "warm-neon" => return Some([1.0, 0.76, 0.22]),
        "green" | "emerald" | "lime" => return Some([0.18, 0.84, 0.46]),
        "orange" => return Some([0.98, 0.52, 0.14]),
        "white" => return Some([0.96, 0.96, 0.98]),
        "black" | "dark" => return Some([0.08, 0.09, 0.12]),
        "gray" | "grey" | "concrete" => return Some([0.52, 0.54, 0.58]),
        _ => {}
    }
    let hex = s.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
        Some([r, g, b])
    } else if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()? as f32 / 15.0;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()? as f32 / 15.0;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()? as f32 / 15.0;
        Some([r, g, b])
    } else {
        None
    }
}

/// Live Honey DOM tree supporting scoped custom tags, full CSS queries, creation, update, and removal.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct HoneyDom {
    pub nodes: Vec<DomNode>,
    pub roots: Vec<NodeId>,
    pub templates: BTreeMap<String, HtmlNode>,
}

impl HoneyDom {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_html_node(&mut self, html: &HtmlNode, parent: Option<NodeId>) -> NodeId {
        self.insert_html_node_scoped(html, parent, None)
    }

    pub fn insert_html_node_scoped(
        &mut self,
        html: &HtmlNode,
        parent: Option<NodeId>,
        scope_id: Option<usize>,
    ) -> NodeId {
        self.insert_html_node_scoped_inner(html, parent, scope_id, 0)
    }

    fn insert_html_node_scoped_inner(
        &mut self,
        html: &HtmlNode,
        parent: Option<NodeId>,
        scope_id: Option<usize>,
        depth: usize,
    ) -> NodeId {
        if depth > crate::security::MAX_MOUNT_DEPTH || self.nodes.len() >= crate::security::MAX_DOM_NODES {
            return usize::MAX;
        }
        if html.tag.eq_ignore_ascii_case("template") {
            if let Some(id) = html.attrs.get("id").or_else(|| html.attrs.get("name")) {
                self.templates.insert(id.clone(), html.clone());
            }
            return usize::MAX;
        }

        // Legacy `<use template="MyCard" id="..." />` expansion!
        if html.tag.eq_ignore_ascii_case("use") {
            if let Some(tpl_name) = html.attrs.get("template") {
                if let Some(tpl) = self.templates.get(tpl_name).cloned() {
                    let mut first_id = usize::MAX;
                    for child in &tpl.children {
                        let mut cloned = child.clone();
                        for (k, v) in &html.attrs {
                            if k != "template" {
                                cloned.attrs.insert(k.clone(), v.clone());
                            }
                        }
                        if !html.inline_stmts.is_empty() {
                            cloned.inline_stmts.extend(html.inline_stmts.clone());
                        }
                        let uid = self.insert_html_node_scoped_inner(&cloned, parent, scope_id, depth + 1);
                        if first_id == usize::MAX {
                            first_id = uid;
                        }
                    }
                    return first_id;
                }
            }
        }

        let uid = self.nodes.len();
        let id = html.attrs.get("id").cloned();
        let classes = html
            .attrs
            .get("class")
            .map(|c| {
                c.split_whitespace()
                    .map(|s| s.trim_start_matches('.').to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let node = DomNode {
            uid,
            tag: html.tag.clone(),
            id,
            classes,
            attrs: html.attrs.clone(),
            raw_attrs: html.attrs.clone(),
            styles: BTreeMap::new(),
            text: html.text.clone(),
            raw_text: html.text.clone(),
            parent,
            children: Vec::new(),
            visible: true,
            scope_id,
            removed: false,
        };
        self.nodes.push(node);

        if let Some(p) = parent {
            if let Some(pnode) = self.nodes.get_mut(p) {
                pnode.children.push(uid);
            }
        } else {
            self.roots.push(uid);
        }

        for ch in &html.children {
            let _ = self.insert_html_node_scoped_inner(ch, Some(uid), scope_id, depth + 1);
        }

        uid
    }

    pub fn get(&self, uid: NodeId) -> Option<&DomNode> {
        self.nodes.get(uid).filter(|n| !n.removed)
    }

    pub fn get_mut(&mut self, uid: NodeId) -> Option<&mut DomNode> {
        self.nodes.get_mut(uid).filter(|n| !n.removed)
    }

    pub fn remove_node(&mut self, uid: NodeId) {
        let children = match self.nodes.get_mut(uid) {
            Some(n) => {
                n.removed = true;
                n.children.clone()
            }
            None => return,
        };
        for c in children {
            self.remove_node(c);
        }
    }

    pub fn clear_children(&mut self, parent_uid: NodeId) {
        let children = match self.nodes.get_mut(parent_uid) {
            Some(n) => {
                let c = n.children.clone();
                n.children.clear();
                c
            }
            None => return,
        };
        for cid in children {
            self.remove_node(cid);
        }
    }

    pub fn is_descendant_or_self(&self, candidate: NodeId, ancestor: NodeId) -> bool {
        let mut cur = Some(candidate);
        let mut hops = 0usize;
        while let Some(id) = cur {
            if id == ancestor {
                return true;
            }
            cur = self.nodes.get(id).and_then(|n| n.parent);
            hops += 1;
            if hops > 1024 {
                break;
            }
        }
        false
    }

    /// Queries the live DOM globally using CSS selectors (`self`, `#id`, `.class`, `tag`, `#Parent .child`, `a, b`).
    pub fn query(&self, selector: &str, self_node: Option<NodeId>) -> Vec<NodeId> {
        self.query_scoped(selector, self_node, None)
    }

    /// Queries the live DOM, preferring descendants of `scope_root` when executing inside a local `<define>` instance.
    pub fn query_scoped(
        &self,
        selector: &str,
        self_node: Option<NodeId>,
        scope_root: Option<NodeId>,
    ) -> Vec<NodeId> {
        let mut results = Vec::new();
        for part in selector.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed == "self" {
                if let Some(sn) = self_node {
                    if self.get(sn).is_some() && !results.contains(&sn) {
                        results.push(sn);
                    }
                }
                continue;
            }
            let segments: Vec<&str> = trimmed.split_whitespace().collect();
            if segments.is_empty() {
                continue;
            }
            let mut current: Vec<NodeId> = self
                .nodes
                .iter()
                .filter(|n| {
                    !n.removed
                        && matches_simple(n, segments[0])
                        && scope_root
                            .map(|sr| self.is_descendant_or_self(n.uid, sr))
                            .unwrap_or(true)
                })
                .map(|n| n.uid)
                .collect();

            // Fallback: if a scoped query targets a global `#id`, allow reaching it when not inside the component
            if current.is_empty() && scope_root.is_some() && segments[0].starts_with('#') {
                current = self
                    .nodes
                    .iter()
                    .filter(|n| !n.removed && matches_simple(n, segments[0]))
                    .map(|n| n.uid)
                    .collect();
            }

            for seg in &segments[1..] {
                let mut next = Vec::new();
                for parent_id in &current {
                    self.collect_descendants_matching(*parent_id, seg, &mut next);
                }
                current = next;
            }

            for uid in current {
                if !results.contains(&uid) {
                    results.push(uid);
                }
            }
        }
        results
    }

    fn collect_descendants_matching(&self, root: NodeId, seg: &str, out: &mut Vec<NodeId>) {
        let Some(node) = self.get(root) else { return };
        for &cid in &node.children {
            if let Some(child) = self.get(cid) {
                if matches_simple(child, seg) && !out.contains(&cid) {
                    out.push(cid);
                }
                self.collect_descendants_matching(cid, seg, out);
            }
        }
    }

    /// Lists all active `#id`s in the DOM (used by Guided Intellisense!).
    pub fn all_ids(&self) -> Vec<(String, String)> {
        self.nodes
            .iter()
            .filter(|n| !n.removed)
            .filter_map(|n| n.id.as_ref().map(|id| (id.clone(), n.tag.clone())))
            .collect()
    }

    /// Lists all active `.class` names in the DOM (used by Guided Intellisense!).
    pub fn all_classes(&self) -> Vec<String> {
        let mut out = Vec::new();
        for n in &self.nodes {
            if n.removed {
                continue;
            }
            for c in &n.classes {
                if !out.contains(c) {
                    out.push(c.clone());
                }
            }
        }
        out
    }

    /// Pretty ASCII outline of the live DOM tree for CLI / Inspector.
    pub fn render_tree_text(&self) -> String {
        let mut out = String::new();
        for &r in &self.roots {
            self.fmt_node(r, 0, &mut out);
        }
        out
    }

    fn fmt_node(&self, uid: NodeId, depth: usize, out: &mut String) {
        let Some(n) = self.get(uid) else { return };
        if !n.visible {
            return;
        }
        let indent = "  ".repeat(depth);
        let id_str = n
            .id
            .as_ref()
            .map(|i| format!("#{}", i))
            .unwrap_or_default();
        let cls_str = if n.classes.is_empty() {
            String::new()
        } else {
            format!(".{}", n.classes.join("."))
        };
        let text_str = if n.text.trim().is_empty() {
            String::new()
        } else {
            format!(" \"{}\"", n.text.trim())
        };
        let style_preview = if n.styles.is_empty() {
            String::new()
        } else {
            let pairs: Vec<String> = n
                .styles
                .iter()
                .take(4)
                .map(|(k, v)| format!("{}: {}", k, v.to_display_string()))
                .collect();
            format!(" [{}]", pairs.join("; "))
        };
        out.push_str(&format!(
            "{}<{}{}{}>{}{}\n",
            indent, n.tag, id_str, cls_str, text_str, style_preview
        ));
        for &cid in &n.children {
            self.fmt_node(cid, depth + 1, out);
        }
    }
}

fn matches_simple(node: &DomNode, sel: &str) -> bool {
    let base = sel.split(':').next().unwrap_or(sel).trim();
    if base.is_empty() || base == "*" {
        return true;
    }
    if let Some(id) = base.strip_prefix('#') {
        return node.id.as_deref() == Some(id);
    }
    if let Some(cls) = base.strip_prefix('.') {
        return node.has_class(cls);
    }
    let mut tag_part = "";
    let mut id_part: Option<&str> = None;
    let mut cls_parts: Vec<&str> = Vec::new();
    let bytes = base.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let prefix = bytes[i] as char;
        if prefix == '#' || prefix == '.' {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && bytes[i] != b'#' && bytes[i] != b'.' {
            i += 1;
        }
        let seg = &base[name_start..i];
        if start == 0 && prefix != '#' && prefix != '.' {
            tag_part = seg;
        } else if prefix == '#' {
            id_part = Some(seg);
        } else if prefix == '.' {
            cls_parts.push(seg);
        }
    }
    if !tag_part.is_empty() && !node.tag.eq_ignore_ascii_case(tag_part) {
        return false;
    }
    if let Some(req_id) = id_part {
        if node.id.as_deref() != Some(req_id) {
            return false;
        }
    }
    for cls in cls_parts {
        if !node.has_class(cls) {
            return false;
        }
    }
    true
}
