//! Render analysis results as self-contained SVG images in multiple styles.
//!
//! GitHub renders SVG in Markdown image embeds (like shields.io badges).
//! Views: overview, leaderboard, contributors, commits, files, activity.
//! Select via `?view=` (HTTP) or `--view` (CLI).

use crate::json::Json;

const W: i32 = 960;

fn s(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn n(v: Option<&Json>) -> i64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0) as i64
}

fn f(v: Option<&Json>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0)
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

fn arr<'a>(a: &'a Json, key: &str) -> Vec<&'a Json> {
    a.get(key).and_then(|v| v.as_array()).map(|v| v.iter().collect()).unwrap_or_default()
}

const STYLE: &str = r#"
  .bg { fill: #0d1117; }
  .panel { fill: #161b22; stroke: #30363d; stroke-width: 1; }
  .panel2 { fill: #1c2128; }
  .bar { fill: #161b22; }
  .h1 { fill: #e6edf3; font: bold 22px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }
  .h2 { fill: #58a6ff; font: bold 15px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }
  .body { fill: #e6edf3; font: 13px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }
  .meta { fill: #8b949e; font: 11px -apple-system, "Segoe UI", "Noto Sans SC", sans-serif; }
  .rank { fill: #3fb950; font: bold 13px -apple-system, sans-serif; }
  .num { fill: #e6edf3; font: 12px -apple-system, sans-serif; }
  .hash { fill: #58a6ff; font: bold 12px monospace; }
  .subject { fill: #e6edf3; font: bold 13px -apple-system, "Noto Sans SC", sans-serif; }
  .file { fill: #c9d1d9; font: 12px monospace; }
  .status { fill: #8b949e; font: 11px -apple-system, sans-serif; }
  .add { fill: #3fb950; } .del { fill: #f85149; }
  .blue { fill: #58a6ff; } .purple { fill: #bc8cff; } .yellow { fill: #e3b341; }
  .big { fill: #e6edf3; font: bold 30px -apple-system, "Segoe UI", sans-serif; }
  .biglabel { fill: #8b949e; font: 11px -apple-system, "Noto Sans SC", sans-serif; }
  .rank1 { fill: #e3b341; } .rank2 { fill: #c9d1d9; } .rank3 { fill: #d29922; }
"#;

fn name_of(a: &Json) -> String {
    let n = s(a.get("github"));
    let n = if n.is_empty() { s(a.get("name")) } else { n };
    if n.is_empty() { "repository".to_string() } else { n }
}

fn header(a: &Json, view: &str) -> String {
    let total = n(a.get("total_commits"));
    let branch = s(a.get("branch"));
    let head = s(a.get("head"));
    let updated = if head.len() >= 10 { &head[..10] } else { &head };
    format!(
        r#"<rect width="{w}" height="96" class="bar"/>
<text x="40" y="40" class="h1">{name} <tspan class="meta" font-size="12">/ {view}</tspan></text>
<text x="40" y="68" class="meta">提交总数 {total} · 分支 {branch} · 更新 {updated} · git-analyze-mcp</text>"#,
        w = W, name = esc(&name_of(a)), view = view, total = total,
        branch = esc(&branch), updated = esc(updated))
}

fn wrap(body: &str, height: i32, a: &Json, view: &str) -> String {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">
<defs><style>{style}</style></defs>
<rect width="{w}" height="{h}" class="bg"/>
{header}
{body}
</svg>
"##, w = W, h = height, style = STYLE, header = header(a, view), body = body)
}

// ---------------------------------------------------------------------------
// 1. Overview (default) — the original combined report
// ---------------------------------------------------------------------------
fn overview(a: &Json) -> String {
    let leaders = arr(a, "leaderboard");
    let commits = { let mut v = arr(a, "recent_commits"); v.truncate(5); v };
    let mut body = String::new();
    let mut y = 118i32;

    body.push_str(&format!(r#"<text x="40" y="{}" class="h2">提交榜 (Leaderboard)</text>"#, y));
    y += 26;
    body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="{}" rx="8" class="panel"/>"#,
        y - 16, 30 + (leaders.len() as i32) * 26));
    for (i, l) in leaders.iter().enumerate() {
        let ly = y + 12 + (i as i32) * 26;
        body.push_str(&format!(r#"<text x="56" y="{}" class="rank">#{}</text>"#, ly, n(l.get("rank"))));
        body.push_str(&format!(r#"<text x="110" y="{}" class="body">{}</text>"#, ly, esc(&cut(&s(l.get("name")), 28))));
        body.push_str(&format!(r#"<text x="904" y="{}" class="num" text-anchor="end">{} commits</text>"#, ly, n(l.get("commits"))));
    }
    y += 30 + (leaders.len() as i32) * 26 + 16;

    body.push_str(&format!(r#"<text x="40" y="{}" class="h2">每次提交更新了什么 (Recent changes)</text>"#, y));
    y += 20;
    for c in &commits {
        let short = cut(&s(c.get("short_hash")), 10);
        let subject = cut(&s(c.get("subject")), 60);
        let author = cut(&s(c.get("author")), 22);
        let ins = n(c.get("insertions"));
        let del = n(c.get("deletions"));
        let files = arr(c, "files");
        let card_h = 34 + 22 + (files.len().min(6) as i32) * 20 + 14;
        body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="{}" rx="8" class="panel"/>"#, y, card_h));
        body.push_str(&format!(r#"<text x="56" y="{}" class="hash">{}</text>"#, y + 22, esc(&short)));
        body.push_str(&format!(r#"<text x="150" y="{}" class="subject">{}</text>"#, y + 22, esc(&subject)));
        body.push_str(&format!(r#"<text x="904" y="{}" class="meta" text-anchor="end">{} · <tspan class="add">+{}</tspan> / <tspan class="del">-{}</tspan></text>"#,
            y + 22, esc(&author), ins, del));
        let mut fy = y + 46;
        for f in files.iter().take(6) {
            body.push_str(&format!(r#"<text x="60" y="{}" class="file">{}</text>"#, fy, esc(&cut(&s(f.get("path")), 58))));
            body.push_str(&format!(r#"<text x="600" y="{}" class="status">{}</text>"#, fy, esc(&cut(&s(f.get("status_label")), 10))));
            body.push_str(&format!(r#"<text x="760" y="{}" class="num" text-anchor="end">+{}</text>"#, fy, n(f.get("additions"))));
            body.push_str(&format!(r#"<text x="840" y="{}" class="num" text-anchor="end">-{}</text>"#, fy, n(f.get("deletions"))));
            fy += 20;
        }
        y += card_h + 12;
    }
    wrap(&body, y + 36, a, "总览 Overview")
}

// ---------------------------------------------------------------------------
// 2. Dashboard — big number cards + mini bars + type breakdown
// ---------------------------------------------------------------------------
fn dashboard(a: &Json) -> String {
    let total = n(a.get("total_commits"));
    let adds = n(a.get("total_insertions"));
    let dels = n(a.get("total_deletions"));
    let authors = arr(a, "contributors").len();
    let files = n(a.get("size_kb"));
    let types = arr(a, "commit_types");
    let mut body = String::new();

    // KPI cards
    let cards = vec![
        ("总提交", total.to_string(), "blue"),
        ("贡献者", authors.to_string(), "purple"),
        ("新增行", format!("+{}", adds), "add"),
        ("删除行", format!("-{}", dels), "del"),
        ("仓库大小", format!("{} MB", files / 1024), "yellow"),
    ];
    let cw = 168;
    for (i, (label, value, cls)) in cards.iter().enumerate() {
        let x = 40 + (i as i32) * (cw + 10);
        body.push_str(&format!(r#"<rect x="{}" y="118" width="{}" height="90" rx="10" class="panel"/>"#, x, cw));
        body.push_str(&format!(r#"<text x="{}" y="160" class="big {}" text-anchor="middle">{}</text>"#, x + cw/2, cls, value));
        body.push_str(&format!(r#"<text x="{}" y="186" class="biglabel" text-anchor="middle">{}</text>"#, x + cw/2, label));
    }

    // Commit type breakdown bars
    let by = 232i32;
    body.push_str(&format!(r#"<text x="40" y="{}" class="h2">提交类型分布 (Commit types · 最近提交)</text>"#, by));
    let max = types.iter().map(|t| n(t.get("count"))).max().unwrap_or(1).max(1);
    for (i, t) in types.iter().enumerate() {
        let y = by + 26 + (i as i32) * 30;
        let cnt = n(t.get("count"));
        let bw = (cnt as f64 / max as f64 * 560.0) as i32;
        let colors = ["blue", "purple", "add", "yellow", "del", "blue", "purple"];
        let color = colors[i % colors.len()];
        body.push_str(&format!(r#"<text x="40" y="{}" class="body">{}</text>"#, y + 10, esc(&cut(&s(t.get("type")), 12))));
        body.push_str(&format!(r#"<rect x="150" y="{}" width="{}" height="16" rx="4" class="{}" opacity="0.85"/>"#, y, bw.max(2), color));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="num">{}</text>"#, 150 + bw.max(2) + 8, y + 12, cnt));
    }

    // Footer stats line
    let fy = by + 26 + (types.len() as i32) * 30 + 24;
    body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="46" rx="8" class="panel2"/>"#, fy));
    body.push_str(&format!(r#"<text x="60" y="{}" class="meta">数据来自 GitHub REST API · 每次分析约需 3+N 次请求 · 由 git-analyze-mcp 自动生成</text>"#, fy + 28));
    wrap(&body, fy + 70, a, "数据看板 Dashboard")
}

// ---------------------------------------------------------------------------
// 3. Leaderboard — ranked podium with bars
// ---------------------------------------------------------------------------
fn leaderboard(a: &Json) -> String {
    let leaders = arr(a, "leaderboard");
    let max = leaders.iter().map(|l| n(l.get("commits"))).max().unwrap_or(1).max(1);
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">提交排行榜 (Leaderboard) — 按提交数排序</text>"#));
    for (i, l) in leaders.iter().enumerate() {
        let y = 152 + (i as i32) * 40;
        let cnt = n(l.get("commits"));
        let bw = (cnt as f64 / max as f64 * 560.0) as i32;
        let rank = n(l.get("rank"));
        let rcls = if rank == 1 { "rank1" } else if rank == 2 { "rank2" } else if rank == 3 { "rank3" } else { "rank" };
        let medal = if rank == 1 { "🥇" } else if rank == 2 { "🥈" } else if rank == 3 { "🥉" } else { "" };
        body.push_str(&format!(r#"<text x="48" y="{}" class="{}">#{} {}</text>"#, y + 14, rcls, rank, medal));
        body.push_str(&format!(r#"<text x="120" y="{}" class="body">{}</text>"#, y + 14, esc(&cut(&s(l.get("name")), 22))));
        body.push_str(&format!(r#"<rect x="300" y="{}" width="{}" height="20" rx="4" class="{}" opacity="0.8"/>"#, y, bw.max(3), if rank == 1 { "yellow" } else { "blue" }));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="num">{}</text>"#, 300 + bw.max(3) + 8, y + 14, cnt));
    }
    wrap(&body, 190 + (leaders.len() as i32) * 40, a, "提交榜 Leaderboard")
}

// ---------------------------------------------------------------------------
// 4. Contributors — user list with avatars (GitHub avatar URLs)
// ---------------------------------------------------------------------------
fn contributors(a: &Json) -> String {
    let users = arr(a, "contributors");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">贡献者列表 (Contributors) · Top {}</text>"#, users.len()));
    let cols = 2;
    let cw = 430;
    for (i, u) in users.iter().enumerate() {
        let col = (i % cols) as i32;
        let row = (i / cols) as i32;
        let x = 40 + col * (cw + 10);
        let y = 138 + row * 62;
        body.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="54" rx="8" class="panel"/>"#, x, y, cw));
        // Colored circle with initial; avatar URLs are stripped by GitHub's
        // SVG sanitizer in Markdown, so a local glyph is more reliable.
        let login = s(u.get("login"));
        let initial = login.chars().next().unwrap_or('?').to_uppercase().to_string();
        body.push_str(&format!(r#"<circle cx="{}" cy="{}" r="19" class="panel2"/>"#, x + 29, y + 27));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="h2" text-anchor="middle">{}</text>"#, x + 29, y + 34, esc(&initial)));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="body">{}</text>"#, x + 60, y + 22, esc(&cut(&s(u.get("login")), 24))));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="meta">{} commits · {}%</text>"#,
            x + 60, y + 40, n(u.get("contributions")), f64::round(f(u.get("percent")) * 10.0) / 10.0));
    }
    let rows = (users.len() + cols - 1) / cols;
    wrap(&body, 160 + (rows as i32) * 62 + 10, a, "贡献者 Contributors")
}

// ---------------------------------------------------------------------------
// 5. Commits — compact commit list with file info
// ---------------------------------------------------------------------------
fn commits(a: &Json) -> String {
    let list = { let mut v = arr(a, "recent_commits"); v.truncate(10); v };
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">提交记录 (Commits) · 最近 {} 条</text>"#, list.len()));
    for (i, c) in list.iter().enumerate() {
        let y = 140 + (i as i32) * 44;
        let ins = n(c.get("insertions"));
        let del = n(c.get("deletions"));
        let author = cut(&s(c.get("author")), 18);
        let subj = cut(&s(c.get("subject")), 52);
        body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="38" rx="6" class="{}"/>"#, y, if i % 2 == 0 { "panel" } else { "panel2" }));
        body.push_str(&format!(r#"<text x="52" y="{}" class="hash">{}</text>"#, y + 24, esc(&cut(&s(c.get("short_hash")), 9))));
        body.push_str(&format!(r#"<text x="140" y="{}" class="body">{}</text>"#, y + 24, esc(&subj)));
        body.push_str(&format!(r#"<text x="700" y="{}" class="meta">{}</text>"#, y + 24, esc(&author)));
        body.push_str(&format!(r#"<text x="800" y="{}" class="add" text-anchor="end">+{}</text>"#, y + 24, ins));
        body.push_str(&format!(r#"<text x="858" y="{}" class="del" text-anchor="end">-{}</text>"#, y + 24, del));
        body.push_str(&format!(r#"<text x="906" y="{}" class="meta" text-anchor="end">{}f</text>"#, y + 24, n(c.get("files_changed"))));
    }
    wrap(&body, 160 + (list.len() as i32) * 44, a, "提交列表 Commits")
}

// ---------------------------------------------------------------------------
// 6. Files — most-changed files with line bars
// ---------------------------------------------------------------------------
fn files_view(a: &Json) -> String {
    let files = arr(a, "top_files");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">热门修改文件 (Top Files) · 按变更次数</text>"#));
    for (i, f) in files.iter().enumerate() {
        let y = 150 + (i as i32) * 38;
        let add = n(f.get("additions"));
        let del = n(f.get("deletions"));
        let changes = n(f.get("changes"));
        body.push_str(&format!(r#"<text x="48" y="{}" class="file">{}</text>"#, y + 12, esc(&cut(&s(f.get("path")), 48))));
        body.push_str(&format!(r#"<rect x="420" y="{}" width="{}" height="14" rx="3" class="add" opacity="0.85"/>"#, y, (add.max(1) as f64 / 20.0).min(360.0) as i32));
        body.push_str(&format!(r#"<text x="790" y="{}" class="meta" text-anchor="end">{} 次改动</text>"#, y + 12, changes));
        body.push_str(&format!(r#"<text x="850" y="{}" class="add" text-anchor="end">+{}</text>"#, y + 12, add));
        body.push_str(&format!(r#"<text x="910" y="{}" class="del" text-anchor="end">-{}</text>"#, y + 12, del));
    }
    wrap(&body, 170 + (files.len() as i32) * 38, a, "文件统计 Files")
}

// ---------------------------------------------------------------------------
// 7. Activity — monthly commits bar chart
// ---------------------------------------------------------------------------
fn activity(a: &Json) -> String {
    let months = arr(a, "monthly_activity");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">提交活跃度 (Activity) · 按月统计（最近提交样本）</text>"#));
    let max = months.iter().map(|m| n(m.get("commits"))).max().unwrap_or(1).max(1) as f64;
    let base_y = 400i32;
    let bar_w = if months.len() > 0 { (780 / months.len()) as i32 } else { 40 };
    body.push_str(&format!(r#"<line x1="40" y1="{}" x2="900" y2="{}" class="panel"/>"#, base_y, base_y));
    for (i, m) in months.iter().enumerate() {
        let cnt = n(m.get("commits"));
        let h = (cnt as f64 / max * 220.0) as i32;
        let x = 50 + (i as i32) * bar_w;
        body.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" class="blue" opacity="0.85"/>"#,
            x, base_y - h, bar_w - 10, h.max(2)));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="num" text-anchor="middle">{}</text>"#, x + (bar_w-10)/2, base_y - h - 6, cnt));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="meta" text-anchor="middle">{}</text>"#, x + (bar_w-10)/2, base_y + 18, esc(&cut(&s(m.get("month")), 7))));
    }
    wrap(&body, base_y + 60, a, "活跃度 Activity")
}

/// Available view names.
pub const VIEWS: &[&str] = &["overview", "dashboard", "leaderboard", "contributors", "commits", "files", "activity"];

/// Dispatch to a named view; unknown names fall back to overview.
pub fn render_view(a: &Json, view: &str) -> String {
    match view {
        "dashboard" => dashboard(a),
        "leaderboard" => leaderboard(a),
        "contributors" => contributors(a),
        "commits" => commits(a),
        "files" => files_view(a),
        "activity" => activity(a),
        _ => overview(a),
    }
}

/// Default renderer (overview).
pub fn render(a: &Json) -> String {
    render_view(a, "overview")
}
