//! Render an `analyze` result as a Markdown report (for direct-link calls).

use crate::json::Json;

fn s(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn n(v: Option<&Json>) -> i64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0) as i64
}

pub fn markdown(a: &Json) -> String {
    let mut out = String::new();
    let name = s(a.get("name"));
    out.push_str(&format!("# Git 仓库分析报告 — {}\n\n", if name.is_empty() { s(a.get("repo")) } else { name }));
    out.push_str(&format!("- 仓库路径：`{}`\n", s(a.get("repo"))));
    out.push_str(&format!("- 当前分支：`{}`\n", s(a.get("branch"))));
    out.push_str(&format!("- HEAD：`{}`\n", s(a.get("head"))));
    out.push_str(&format!("- 提交总数：**{}**（合并提交 {}）\n", n(a.get("total_commits")), n(a.get("merges"))));
    let first = s(a.get("first"));
    let last = s(a.get("last"));
    if !first.is_empty() {
        out.push_str(&format!("- 时间范围：{} ～ {}\n", first, last));
    }
    if let Some(rev) = a.get("revision").and_then(|v| v.as_str()) {
        out.push_str(&format!("- 分析版本：`{}`\n", rev));
    }
    out.push('\n');

    out.push_str("## 提交榜\n\n");
    out.push_str("| 排名 | 作者 | 提交数 | 邮箱 | 首次提交 | 最近提交 |\n");
    out.push_str("| ---: | --- | ---: | --- | --- | --- |\n");
    match a.get("leaderboard").and_then(|v| v.as_array()) {
        Some(rows) if !rows.is_empty() => {
            for r in rows {
                let emails = r.get("emails").and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|e| e.as_str()).collect::<Vec<_>>().join("<br>"))
                    .unwrap_or_default();
                out.push_str(&format!("| {} | {} | {} | {} | {} | {} |\n",
                    n(r.get("rank")), s(r.get("name")), n(r.get("commits")),
                    emails, s(r.get("first_commit")), s(r.get("last_commit"))));
            }
        }
        _ => out.push_str("| - | （无提交） | 0 | - | - | - |\n"),
    }
    out.push('\n');

    out.push_str("## 每次提交更新了什么\n\n");
    match a.get("recent_commits").and_then(|v| v.as_array()) {
        Some(rows) if !rows.is_empty() => {
            for c in rows {
                let subject = s(c.get("subject"));
                out.push_str(&format!("### {} — {}\n\n", s(c.get("short_hash")), subject.replace('\n', " ")));
                out.push_str(&format!(
                    "- 作者：{} <{}>\n- 时间：{}\n- 变更：{} 个文件，+{} / -{} 行\n",
                    s(c.get("author")), s(c.get("email")), s(c.get("date")),
                    n(c.get("files_changed")), n(c.get("insertions")), n(c.get("deletions")),
                ));
                if let Some(files) = c.get("files").and_then(|v| v.as_array()) {
                    if !files.is_empty() {
                        out.push_str("\n| 状态 | 文件 | 增 | 删 |\n| --- | --- | ---: | ---: |\n");
                        for f in files {
                            out.push_str(&format!("| {} | `{}` | {} | {} |\n",
                                s(f.get("status")), s(f.get("path")),
                                n(f.get("additions")), n(f.get("deletions"))));
                        }
                    }
                }
                out.push('\n');
            }
        }
        _ => out.push_str("（无提交）\n\n"),
    }
    out
}

/// URL-decode a form query component ('+' -> space, %XX -> byte).
pub fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => { out.push(b' '); i += 1; }
            b'%' if i + 2 < bytes.len() => {
                let h = hex_val(bytes[i + 1]);
                let l = hex_val(bytes[i + 2]);
                if let (Some(h), Some(l)) = (h, l) {
                    out.push(h * 16 + l);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => { out.push(b); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse a query string into decoded (key, value) pairs.
pub fn query_pairs(query: &str) -> Vec<(String, String)> {
    query.split('&').filter(|p| !p.is_empty()).map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (url_decode(k), url_decode(v))
    }).collect()
}
