//! Dependency graph extraction from source imports.
//!
//! Supports the import syntaxes used across the repositories this tool
//! analyses:
//!   * `.qma`  — `import std.str`        → `std/str.qma`
//!   * `.py`   — `import a.b` / `from a.b import c` → `a/b.py`
//!   * `.c/.h/.cpp/.hpp` — `#include "x.h"`
//!   * `.go`   — `import "a/b"`
//!   * `.js/.ts` — `import x from './y'` / `require('./y')`
//!   * `.rs`   — `mod x;` / `use crate::x`
//!
//! Only edges whose target exists in the analysed file set are kept, so the
//! graph stays self-contained.

use crate::json::Json;
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Edge {
    pub from: usize,
    pub to: usize,
}

pub struct Graph {
    pub nodes: Vec<String>,
    pub edges: Vec<Edge>,
}

impl Graph {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Serialise as `{ "nodes": [...], "edges": [...] }` for the web UI.
    pub fn to_json(&self) -> Json {
        let mut indeg = vec![0i64; self.nodes.len()];
        let mut outdeg = vec![0i64; self.nodes.len()];
        for e in &self.edges {
            outdeg[e.from] += 1;
            indeg[e.to] += 1;
        }
        let nodes: Vec<Json> = self.nodes.iter().enumerate().map(|(i, p)| {
            let group = p.split('/').next().unwrap_or("").to_string();
            Json::Obj(BTreeMap::from([
                ("id".to_string(), Json::num(i as i64)),
                ("path".to_string(), Json::str(p)),
                ("name".to_string(), Json::str(
                    p.rsplit('/').next().unwrap_or(p).trim_end_matches(".qma")
                        .trim_end_matches(".py").trim_end_matches(".rs")
                        .trim_end_matches(".c").trim_end_matches(".go")
                        .to_string())),
                ("group".to_string(), Json::str(&group)),
                ("imports".to_string(), Json::num(outdeg[i])),
                ("imported_by".to_string(), Json::num(indeg[i])),
            ]))
        }).collect();
        let edges: Vec<Json> = self.edges.iter().map(|e| {
            Json::Obj(BTreeMap::from([
                ("source".to_string(), Json::num(e.from as i64)),
                ("target".to_string(), Json::num(e.to as i64)),
            ]))
        }).collect();
        Json::Obj(BTreeMap::from([
            ("nodes".to_string(), Json::Arr(nodes)),
            ("edges".to_string(), Json::Arr(edges)),
        ]))
    }
}

fn ext_of(path: &str) -> &str {
    path.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map(|(_, e)| e).unwrap_or("")
}

/// Extract raw import specifiers from a file's text.
pub fn parse_imports(path: &str, content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let ext = ext_of(path);
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') && !line.starts_with("#include") {
            if !line.starts_with("#include") { continue; }
        }
        match ext {
            "qma" => {
                if let Some(rest) = line.strip_prefix("import ") {
                    let spec = rest.trim().trim_end_matches(';').trim();
                    if !spec.is_empty() && !spec.contains(' ') {
                        out.push(spec.to_string());
                    }
                }
            }
            "py" => {
                if let Some(rest) = line.strip_prefix("import ") {
                    for part in rest.split(',') {
                        let spec = part.trim().split_whitespace().next().unwrap_or("").trim();
                        if !spec.is_empty() && !spec.starts_with('.') {
                            out.push(spec.to_string());
                        }
                    }
                } else if let Some(rest) = line.strip_prefix("from ") {
                    let spec = rest.split_whitespace().next().unwrap_or("").trim();
                    if !spec.is_empty() && !spec.starts_with('.') {
                        out.push(spec.to_string());
                    }
                }
            }
            "c" | "h" | "cpp" | "hpp" | "cc" => {
                if let Some(idx) = line.find("#include") {
                    let rest = line[idx + 8..].trim();
                    if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.split('"').next()) {
                        out.push(inner.to_string());
                    }
                }
            }
            "go" => {
                if let Some(idx) = line.find("import ") {
                    let rest = line[idx + 7..].trim().trim_start_matches('(').trim();
                    if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.split('"').next()) {
                        out.push(inner.to_string());
                    }
                }
            }
            "js" | "ts" | "jsx" | "tsx" => {
                for pat in ["from ", "require("] {
                    if let Some(idx) = line.find(pat) {
                        let rest = line[idx + pat.len()..].trim();
                        let rest = rest.trim_matches(|c| c == '"' || c == '\'' || c == '(' || c == ')' || c == ';');
                        if rest.starts_with('.') {
                            out.push(rest.to_string());
                        }
                    }
                }
            }
            "rs" => {
                if let Some(rest) = line.strip_prefix("mod ") {
                    let spec = rest.trim().trim_end_matches(';').trim();
                    if !spec.is_empty() && !spec.contains(' ') {
                        out.push(spec.to_string());
                    }
                } else if let Some(rest) = line.strip_prefix("use crate::") {
                    let spec = rest.trim().trim_end_matches(';').trim();
                    let first = spec.split("::").next().unwrap_or("");
                    if !first.is_empty() {
                        out.push(format!("crate::{}", first));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn trim_ext(p: &str) -> String {
    match p.rsplit_once('.') {
        Some((base, _)) if !base.contains('/') || true => base.to_string(),
        _ => p.to_string(),
    }
}

/// Build a graph from `(path, content)` pairs.
///
/// Edges are only kept when the resolved target is one of the input files.
pub fn build(files: &[(String, String)]) -> Graph {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<String> = Vec::new();
    for (path, _) in files {
        if !index.contains_key(path) {
            index.insert(path.clone(), nodes.len());
            nodes.push(path.clone());
        }
    }

    // Extra lookup keys: path without extension, and bare module name.
    let mut by_stem: HashMap<String, usize> = HashMap::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, p) in nodes.iter().enumerate() {
        by_stem.insert(trim_ext(p), i);
        let base = p.rsplit('/').next().unwrap_or(p);
        by_name.entry(trim_ext(base)).or_insert(i);
    }

    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut edges: Vec<Edge> = Vec::new();

    for (path, content) in files {
        let from = match index.get(path) {
            Some(i) => *i,
            None => continue,
        };
        for spec in parse_imports(path, content) {
            let mut candidates: Vec<String> = Vec::new();
            let ext = ext_of(path);
            let ext = if ext.is_empty() { "qma" } else { ext };
            // Dotted (qma/python) and slashed (c/go/js) forms.
            let dotted = spec.replace('.', "/");
            candidates.push(format!("{}.{}", dotted, ext));
            candidates.push(format!("{}.{}", dotted, "qma"));
            candidates.push(dotted.clone());
            candidates.push(format!("lib/{}.{}", dotted, ext));
            candidates.push(format!("src/{}.{}", dotted, ext));
            // Relative to the importing file's directory (js/c style).
            if let Some(dir) = path.rsplit_once('/').map(|(d, _)| d) {
                let rel = format!("{}/{}", dir, spec.trim_start_matches("./"));
                candidates.push(rel.clone());
                candidates.push(trim_ext(&rel));
            }
            candidates.push(format!("{}.{}", spec, ext));

            let mut found: Option<usize> = None;
            for c in candidates {
                if let Some(i) = index.get(&c) {
                    if *i != from { found = Some(*i); break; }
                    found = Some(*i);
                }
                if let Some(i) = by_stem.get(&c) {
                    if *i != from { found = Some(*i); break; }
                }
            }
            if found.is_none() {
                // Fall back to bare module name (e.g. `std/mem` for `import std.mem`).
                let key = spec.rsplit('.').next().unwrap_or("");
                if let Some(i) = by_name.get(key) {
                    if *i != from { found = Some(*i); }
                }
            }

            if let Some(to) = found {
                if seen.insert((from, to)) {
                    edges.push(Edge { from, to });
                }
            }
        }
    }

    Graph { nodes, edges }
}

/// Helper for tests: the graph as a JSON string.
pub fn json_string_for_test(g: &Graph) -> String {
    crate::json::to_string(&g.to_json())
}
