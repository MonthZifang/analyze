//! Render an analysis result as a self-contained SVG image.
//!
//! GitHub renders SVG in Markdown image embeds (like shields.io badges), so
//! `![report](https://raw.githubusercontent.com/.../report.svg)` displays
//! inline instead of being a link.

use crate::json::Json;

fn s(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn n(v: Option<&Json>) -> i64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0) as i64
}

/// XML-escape text placed inside an SVG element.
fn esc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Truncate to at most `max` characters (by char, not byte).
fn cut(input: &str, max: usize) -> String {
    let mut s = input.replace('\n', " ").replace('\r', "");
    if s.chars().count() > max {
        s = s.chars().take(max.saturating_sub(1)).collect::<String>() + "…";
    }
    s
}

pub fn render(a: &Json) -> String {
    let name = {
        let n = s(a.get("github"));
        if n.is_empty() { s(a.get("name")) } else { n }
    };
    let name = if name.is_empty() { "repository".to_string() } else { name };
    let total = n(a.get("total_commits"));
    let branch = s(a.get("branch"));
    let head = s(a.get("head"));
    let updated = if head.len() >= 10 { &head[..10] } else { &head };

    let leaders: Vec<&Json> = a.get("leaderboard")
        .and_then(|v| v.as_array())
        .map(|v| v.iter().collect())
        .unwrap_or_default();
    let commits: Vec<&Json> = a.get("recent_commits")
        .and_then(|v| v.as_array())
        .map(|v| v.iter().take(5).collect())
        .unwrap_or_default();

    // Build body sections first so we can compute the total height.
    let mut body = String::new();
    let mut y = 118i32;

    // -- leaderboard section --
    body.push_str(&format!(
        r#"<text x="40" y="{}" class="h2">提交榜 (Leaderboard)</text>"#, y));
    y += 26;
    body.push_str(&format!(
        r#"<rect x="40" y="{}" width="820" height="{}" rx="8" class="panel"/>"#,
        y - 16, 30 + (leaders.len() as i32) * 26));
    for (i, l) in leaders.iter().enumerate() {
        let ly = y + 12 + (i as i32) * 26;
        let rank = n(l.get("rank"));
        let who = cut(&s(l.get("name")), 28);
        let cnt = n(l.get("commits"));
        body.push_str(&format!(
            r#"<text x="56" y="{}" class="rank">#{}</text>"#, ly, rank));
        body.push_str(&format!(
            r#"<text x="110" y="{}" class="body">{}</text>"#, ly, esc(&who)));
        body.push_str(&format!(
            r#"<text x="844" y="{}" class="num" text-anchor="end">{} commits</text>"#,
            ly, cnt));
    }
    y += 30 + (leaders.len() as i32) * 26 + 16;

    // -- recent commits section --
    body.push_str(&format!(
        r#"<text x="40" y="{}" class="h2">每次提交更新了什么 (Recent changes)</text>"#, y));
    y += 20;

    for c in &commits {
        let short = cut(&s(c.get("short_hash")), 10);
        let subject = cut(&s(c.get("subject")), 62);
        let author = cut(&s(c.get("author")), 24);
        let ins = n(c.get("insertions"));
        let del = n(c.get("deletions"));
        let files = c.get("files").and_then(|v| v.as_array()).cloned().unwrap_or_default();

        let card_h = 34 + 22 + (files.len().min(6) as i32) * 20 + 14;
        body.push_str(&format!(
            r#"<rect x="40" y="{}" width="820" height="{}" rx="8" class="panel"/>"#, y, card_h));
        body.push_str(&format!(
            r#"<text x="56" y="{}" class="hash">{}</text>"#, y + 22, esc(&short)));
        body.push_str(&format!(
            r#"<text x="150" y="{}" class="subject">{}</text>"#, y + 22, esc(&subject)));
        body.push_str(&format!(
            r#"<text x="844" y="{}" class="meta" text-anchor="end">{} · <tspan class="add">+{}</tspan> / <tspan class="del">-{}</tspan></text>"#,
            y + 22, esc(&author), ins, del));

        let mut fy = y + 46;
        for f in files.iter().take(6) {
            let status = cut(&s(f.get("status_label")), 10);
            let path = cut(&s(f.get("path")), 58);
            let a = n(f.get("additions"));
            let d = n(f.get("deletions"));
            body.push_str(&format!(
                r#"<text x="60" y="{}" class="file">{}</text>"#, fy, esc(&path)));
            body.push_str(&format!(
                r#"<text x="560" y="{}" class="status">{}</text>"#, fy, esc(&status)));
            body.push_str(&format!(
                r#"<text x="700" y="{}" class="num" text-anchor="end">+{}</text>"#, fy, a));
            body.push_str(&format!(
                r#"<text x="780" y="{}" class="num" text-anchor="end">-{}</text>"#, fy, d));
            fy += 20;
        }
        y += card_h + 12;
    }

    let height = y + 36;

    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="{}" viewBox="0 0 900 {}">
<defs>
  <style>
    .bg {{ fill: #0d1117; }}
    .panel {{ fill: #161b22; stroke: #30363d; stroke-width: 1; }}
    .bar {{ fill: #161b22; }}
    .h1 {{ fill: #e6edf3; font: bold 22px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }}
    .h2 {{ fill: #58a6ff; font: bold 15px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }}
    .body {{ fill: #e6edf3; font: 13px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }}
    .meta {{ fill: #8b949e; font: 11px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }}
    .rank {{ fill: #3fb950; font: bold 13px -apple-system, sans-serif; }}
    .num {{ fill: #e6edf3; font: 12px -apple-system, sans-serif; }}
    .hash {{ fill: #58a6ff; font: bold 12px monospace; }}
    .subject {{ fill: #e6edf3; font: bold 13px -apple-system, "Noto Sans SC", sans-serif; }}
    .file {{ fill: #c9d1d9; font: 12px monospace; }}
    .status {{ fill: #8b949e; font: 11px -apple-system, sans-serif; }}
    .add {{ fill: #3fb950; }} .del {{ fill: #f85149; }}
  </style>
</defs>
<rect width="900" height="{}" class="bg"/>
<rect width="900" height="96" class="bar"/>
<text x="40" y="42" class="h1">{}</text>
<text x="40" y="68" class="meta">提交总数 {} · 分支 {} · 更新 {} · git-analyze-mcp</text>
{}
</svg>
"##, height, height, height, esc(&name), total, esc(&branch), esc(updated), body)
}
