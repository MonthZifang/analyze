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
        // Real embedded avatar (base64 data URL); initial glyph only as fallback.
        let login = s(u.get("login"));
        let data = s(u.get("avatar_data"));
        if !data.is_empty() {
            body.push_str(&format!(r#"<image href="{}" x="{}" y="{}" width="38" height="38" rx="19"/>"#, data, x + 10, y + 8));
        } else {
            let initial = login.chars().next().unwrap_or('?').to_uppercase().to_string();
            body.push_str(&format!(r#"<circle cx="{}" cy="{}" r="19" class="panel2"/>"#, x + 29, y + 27));
            body.push_str(&format!(r#"<text x="{}" y="{}" class="h2" text-anchor="middle">{}</text>"#, x + 29, y + 34, esc(&initial)));
        }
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
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">提交活跃度 (Activity) · 按月统计</text>"#));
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

// ---------------------------------------------------------------------------
// 8. Users — contributor table WITH embedded avatars, sorted by commits
// ---------------------------------------------------------------------------
fn users(a: &Json) -> String {
    let users = arr(a, "contributors");
    let total = n(a.get("total_commits")).max(1);
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">提交用户表 (Submitters) · 按提交数量排序</text>"#));

    // Table header
    let ty = 138;
    body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="28" rx="4" class="panel2"/>"#, ty));
    body.push_str(&format!(r#"<text x="56" y="{}" class="meta">#</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="96" y="{}" class="meta">用户</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="520" y="{}" class="meta">提交数</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="680" y="{}" class="meta">占比</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="900" y="{}" class="meta" text-anchor="end">贡献条</text>"#, ty + 18));

    for (i, u) in users.iter().enumerate() {
        let y = ty + 32 + (i as i32) * 46;
        let cnt = n(u.get("contributions"));
        let pct = f(u.get("percent"));
        let login = cut(&s(u.get("login")), 28);
        body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="42" rx="6" class="{}"/>"#, y, if i % 2 == 0 { "panel" } else { "panel2" }));
        // rank
        let rcls = if i == 0 { "rank1" } else if i == 1 { "rank2" } else if i == 2 { "rank3" } else { "rank" };
        body.push_str(&format!(r#"<text x="56" y="{}" class="{}">{}</text>"#, y + 27, rcls, i + 1));
        // avatar (embedded data URL); fallback to initial circle
        let data = s(u.get("avatar_data"));
        if !data.is_empty() {
            body.push_str(&format!(r#"<image href="{}" x="90" y="{}" width="32" height="32" rx="16"/>"#, data, y + 5));
        } else {
            let initial = login.chars().next().unwrap_or('?').to_uppercase().to_string();
            body.push_str(&format!(r#"<circle cx="106" cy="{}" r="16" class="blue" opacity="0.4"/>"#, y + 21));
            body.push_str(&format!(r#"<text x="106" y="{}" class="h2" text-anchor="middle">{}</text>"#, y + 27, esc(&initial)));
        }
        body.push_str(&format!(r#"<text x="134" y="{}" class="body">{}</text>"#, y + 27, esc(&login)));
        body.push_str(&format!(r#"<text x="520" y="{}" class="num">{}</text>"#, y + 27, cnt));
        body.push_str(&format!(r#"<text x="680" y="{}" class="meta">{}%</text>"#, y + 27, pct));
        // contribution bar
        let bw = ((cnt as f64 / total as f64) * 220.0).max(2.0) as i32;
        body.push_str(&format!(r#"<rect x="720" y="{}" width="{}" height="14" rx="3" class="{}" opacity="0.85"/>"#, y + 14, bw, if i == 0 { "yellow" } else { "blue" }));
    }
    wrap(&body, ty + 40 + (users.len() as i32) * 46, a, "提交用户 Users")
}

// ---------------------------------------------------------------------------
// 9. Daily — per-day commit counts table
// ---------------------------------------------------------------------------
fn daily(a: &Json) -> String {
    let days: Vec<&Json> = {
        let mut v = arr(a, "daily_activity");
        v.reverse(); // newest first
        v.truncate(20);
        v
    };
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">每日提交统计 (Daily commits) · 最近 {} 天</text>"#, days.len()));
    let ty = 138;
    body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="28" rx="4" class="panel2"/>"#, ty));
    body.push_str(&format!(r#"<text x="56" y="{}" class="meta">日期</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="240" y="{}" class="meta">提交数</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="440" y="{}" class="meta">最活跃用户</text>"#, ty + 18));
    body.push_str(&format!(r#"<text x="760" y="{}" class="meta">贡献者数</text>"#, ty + 18));
    for (i, d) in days.iter().enumerate() {
        let y = ty + 32 + (i as i32) * 32;
        let cnt = n(d.get("commits"));
        body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="28" rx="5" class="{}"/>"#, y, if i % 2 == 0 { "panel" } else { "panel2" }));
        body.push_str(&format!(r#"<text x="56" y="{}" class="body">{}</text>"#, y + 19, esc(&cut(&s(d.get("date")), 10))));
        body.push_str(&format!(r#"<text x="240" y="{}" class="num">{}</text>"#, y + 19, cnt));
        // mini bar
        let bw = (cnt * 12).min(140).max(2);
        body.push_str(&format!(r#"<rect x="300" y="{}" width="{}" height="12" rx="3" class="blue" opacity="0.8"/>"#, y + 8, bw));
        body.push_str(&format!(r#"<text x="440" y="{}" class="meta">{}</text>"#, y + 19, esc(&cut(&s(d.get("top_author")), 26))));
        body.push_str(&format!(r#"<text x="760" y="{}" class="meta">{}</text>"#, y + 19, n(d.get("authors"))));
    }
    wrap(&body, ty + 40 + (days.len() as i32) * 32, a, "每日统计 Daily")
}

// ---------------------------------------------------------------------------
// 10. Trend — line/area chart of daily commits
// ---------------------------------------------------------------------------
fn trend(a: &Json) -> String {
    let days: Vec<&Json> = arr(a, "daily_activity");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">更新趋势 (Trend) · 每日提交折线图</text>"#));
    let base_y = 430i32;
    let left = 70i32;
    let right = 910i32;
    let max = days.iter().map(|d| n(d.get("commits"))).max().unwrap_or(1).max(1) as f64;
    // grid lines
    for g in 0..=4 {
        let gy = base_y - (g as i32) * 90;
        body.push_str(&format!(r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#30363d" stroke-width="1" opacity="0.5"/>"##, left, gy, right, gy));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="meta" text-anchor="end">{}</text>"#, left - 8, gy + 4, g * (max / 4.0) as i64));
    }
    if !days.is_empty() {
        let npts = days.len();
        let step = (right - left) / (npts.max(2) - 1) as i32;
        let mut pts: Vec<(i32, i32)> = Vec::new();
        for (i, d) in days.iter().enumerate() {
            let x = left + (i as i32) * step;
            let y = base_y - ((n(d.get("commits")) as f64 / max) * 360.0) as i32;
            pts.push((x, y));
        }
        // area polygon
        let poly = pts.iter().map(|(x, y)| format!("{},{}", x, y)).collect::<Vec<_>>().join(" ");
        body.push_str(&format!(r##"<polygon points="{} {} {}" class="blue" opacity="0.18"/>"##,
            poly, format!("{},{}", right, base_y), format!("{},{}", left, base_y)));
        // line + points
        let path = pts.iter().map(|(x, y)| format!("{},{}", x, y)).collect::<Vec<_>>().join(" ");
        body.push_str(&format!(r##"<polyline points="{}" fill="none" stroke="#58a6ff" stroke-width="2.5"/>"##, path));
        for (x, y) in &pts {
            body.push_str(&format!(r#"<circle cx="{}" cy="{}" r="3.5" class="blue"/>"#, x, y));
        }
        // x labels (sparse)
        let label_every = (npts / 6).max(1);
        for (i, d) in days.iter().enumerate() {
            if i % label_every == 0 || i == npts - 1 {
                let x = left + (i as i32) * step;
                body.push_str(&format!(r#"<text x="{}" y="{}" class="meta" text-anchor="middle">{}</text>"#, x, base_y + 20, esc(&cut(&s(d.get("date")), 10))));
            }
        }
    }
    // legend
    let total_days = days.len();
    let sum: i64 = days.iter().map(|d| n(d.get("commits"))).sum();
    let avg = if total_days > 0 { sum / total_days as i64 } else { 0 };
    body.push_str(&format!(r#"<text x="40" y="{}" class="meta">统计 {} 天 · 合计 {} 次提交 · 日均 {} 次</text>"#, base_y + 52, total_days, sum, avg));

    // Contributor avatar strip (top contributors who drove the trend).
    let mut extra_h = 0i32;
    let users: Vec<&Json> = arr(a, "contributors").into_iter().take(8).collect();
    if !users.is_empty() {
        let sy = base_y + 74;
        body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="80" rx="8" class="panel"/>"#, sy));
        body.push_str(&format!(r#"<text x="56" y="{}" class="meta">主要贡献者</text>"#, sy + 18));
        let start_x = 56;
        for (i, u) in users.iter().enumerate() {
            let ux = start_x + (i as i32) * 104;
            let data = s(u.get("avatar_data"));
            if !data.is_empty() {
                body.push_str(&format!(r#"<image href="{}" x="{}" y="{}" width="40" height="40" rx="20"/>"#, data, ux, sy + 26));
            } else {
                let initial = s(u.get("login")).chars().next().unwrap_or('?').to_uppercase().to_string();
                body.push_str(&format!(r#"<circle cx="{}" cy="{}" r="20" class="blue" opacity="0.4"/>"#, ux + 20, sy + 46));
                body.push_str(&format!(r#"<text x="{}" y="{}" class="h2" text-anchor="middle">{}</text>"#, ux + 20, sy + 52, esc(&initial)));
            }
            body.push_str(&format!(r#"<text x="{}" y="{}" class="meta" text-anchor="middle">{}</text>"#, ux + 20, sy + 76, esc(&cut(&s(u.get("login")), 12))));
        }
        extra_h = 100;
    }
    wrap(&body, base_y + 80 + extra_h, a, "更新趋势 Trend")
}

// ---------------------------------------------------------------------------
// 11. Heatmap — GitHub-style contribution heatmap from daily activity
// ---------------------------------------------------------------------------
fn heatmap(a: &Json) -> String {
    let days: Vec<&Json> = arr(a, "daily_activity");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">贡献热力图 (Contribution Heatmap) · 每日提交</text>"#));
    let cell = 22i32;
    let gap = 4i32;
    let cols = 26i32;
    let start_x = 50i32;
    let start_y = 150i32;
    // Draw last N days in a grid (Wikipedia-style, grouped by week).
    let recent: Vec<&Json> = days.iter().rev().take((cols * 7) as usize).cloned().collect();
    let max = recent.iter().map(|d| n(d.get("commits"))).max().unwrap_or(1).max(1);
    for (i, d) in recent.iter().enumerate() {
        let col = (i / 7) as i32;
        let row = (i % 7) as i32;
        let x = start_x + col * (cell + gap);
        let y = start_y + row * (cell + gap);
        let cnt = n(d.get("commits"));
        let intensity = (cnt as f64 / max as f64).min(1.0);
        let fill = if cnt == 0 { "#161b22" }
            else if intensity < 0.25 { "#0e4429" }
            else if intensity < 0.5 { "#006d32" }
            else if intensity < 0.75 { "#26a641" }
            else { "#39d353" };
        body.push_str(&format!(r##"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{}" stroke="#30363d"/>"##, x, y, cell, cell, fill));
    }
    // Legend
    let ly = start_y + 7 * (cell + gap) + 20;
    body.push_str(&format!(r#"<text x="50" y="{}" class="meta">少</text>"#, ly + 12));
    for (i, fill) in ["#161b22","#0e4429","#006d32","#26a641","#39d353"].iter().enumerate() {
        body.push_str(&format!(r##"<rect x="{}" y="{}" width="16" height="16" rx="3" fill="{}"/>"##, 70 + (i as i32)*20, ly, fill));
    }
    body.push_str(&format!(r#"<text x="180" y="{}" class="meta">多</text>"#, ly + 12));
    body.push_str(&format!(r#"<text x="50" y="{}" class="meta">最近 {} 天 · 峰值 {} 次/天</text>"#, ly + 38, recent.len(), max));
    wrap(&body, ly + 60, a, "热力图 Heatmap")
}

// ---------------------------------------------------------------------------
// 12. Weekday — commits by day of week (bar chart)
// ---------------------------------------------------------------------------
fn weekday(a: &Json) -> String {
    let rows = arr(a, "weekday_activity");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">星期分布 (Weekday) · 哪天提交最多</text>"#));
    let max = rows.iter().map(|r| n(r.get("commits"))).max().unwrap_or(1).max(1);
    let base_y = 420i32;
    let bw = 80i32;
    for (i, r) in rows.iter().enumerate() {
        let x = 80 + (i as i32) * 120;
        let cnt = n(r.get("commits"));
        let h = ((cnt as f64 / max as f64) * 240.0) as i32;
        body.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="6" class="{}" opacity="0.85"/>"#,
            x, base_y - h, bw, h.max(3), if i == 0 || i == 6 { "purple" } else { "blue" }));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="num" text-anchor="middle">{}</text>"#, x + bw/2, base_y - h - 8, cnt));
        body.push_str(&format!(r#"<text x="{}" y="{}" class="body" text-anchor="middle">{}</text>"#, x + bw/2, base_y + 22, esc(&cut(&s(r.get("day")), 4))));
    }
    wrap(&body, base_y + 60, a, "星期分布 Weekday")
}

// ---------------------------------------------------------------------------
// 13. Hourly — commits by hour of day
// ---------------------------------------------------------------------------
fn hourly(a: &Json) -> String {
    let rows = arr(a, "hourly_activity");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">时段分布 (Hourly) · 一天中何时提交</text>"#));
    let max = rows.iter().map(|r| n(r.get("commits"))).max().unwrap_or(1).max(1);
    let base_y = 400i32;
    let bw = 32i32;
    for r in &rows {
        let h = n(r.get("hour"));
        let cnt = n(r.get("commits"));
        let x = 50 + (h as i32) * 37;
        let bh = ((cnt as f64 / max as f64) * 220.0) as i32;
        body.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3" class="blue" opacity="0.85"/>"#, x, base_y - bh, bw, bh.max(2)));
        if h % 3 == 0 {
            body.push_str(&format!(r#"<text x="{}" y="{}" class="meta" text-anchor="middle">{}</text>"#, x + bw/2, base_y + 18, h));
        }
    }
    body.push_str(&format!(r#"<text x="50" y="{}" class="meta">小时（UTC）</text>"#, base_y + 40));
    wrap(&body, base_y + 60, a, "时段分布 Hourly")
}

// ---------------------------------------------------------------------------
// 14. Cumulative — cumulative commit line (growth curve)
// ---------------------------------------------------------------------------
fn cumulative(a: &Json) -> String {
    let days: Vec<&Json> = arr(a, "daily_activity");
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">累计增长 (Cumulative) · 提交总量曲线</text>"#));
    let base_y = 430i32;
    let left = 70i32;
    let right = 910i32;
    if !days.is_empty() {
        let mut cum = 0i64;
        let mut pts: Vec<(i32,i32)> = Vec::new();
        let totals: Vec<i64> = days.iter().map(|d| { cum += n(d.get("commits")); cum }).collect();
        let max = *totals.last().unwrap_or(&1).max(&1) as f64;
        let step = (right - left) / (days.len().max(2) - 1) as i32;
        for (i, t) in totals.iter().enumerate() {
            let x = left + (i as i32) * step;
            let y = base_y - ((*t as f64 / max) * 340.0) as i32;
            pts.push((x, y));
        }
        let poly = pts.iter().map(|(x,y)| format!("{},{}",x,y)).collect::<Vec<_>>().join(" ");
        body.push_str(&format!(r##"<polygon points="{} {} {}" class="purple" opacity="0.18"/>"##,
            poly, format!("{},{}", right, base_y), format!("{},{}", left, base_y)));
        body.push_str(&format!(r##"<polyline points="{}" fill="none" stroke="#bc8cff" stroke-width="2.5"/>"##, poly));
        for (x,y) in &pts { body.push_str(&format!(r#"<circle cx="{}" cy="{}" r="3" class="purple"/>"#, x,y)); }
        // labels
        let label_every = (days.len() / 6).max(1);
        for (i,d) in days.iter().enumerate() {
            if i % label_every == 0 || i == days.len()-1 {
                let x = left + (i as i32)*step;
                body.push_str(&format!(r#"<text x="{}" y="{}" class="meta" text-anchor="middle">{}</text>"#, x, base_y+20, esc(&cut(&s(d.get("date")),10))));
            }
        }
        body.push_str(&format!(r#"<text x="40" y="{}" class="meta">最终累计 {} 次提交 · 增长曲线</text>"#, base_y+50, cum));
    }
    wrap(&body, base_y + 80, a, "累计增长 Cumulative")
}

// ---------------------------------------------------------------------------
// 15. Summary — compact digest card
// ---------------------------------------------------------------------------
fn summary(a: &Json) -> String {
    let total = n(a.get("total_commits"));
    let days: Vec<&Json> = arr(a, "daily_activity");
    let peak = days.iter().max_by_key(|d| n(d.get("commits")));
    let users = arr(a, "contributors");
    let top_user = users.first();
    let mut body = String::new();
    body.push_str(&format!(r#"<text x="40" y="118" class="h2">仓库摘要 (Summary)</text>"#));
    let cards = vec![
        ("提交总数", total.to_string(), "big"),
        ("贡献者", users.len().to_string(), "purple"),
        ("统计天数", days.len().to_string(), "blue"),
        ("单日峰值", peak.map(|d| n(d.get("commits")).to_string()).unwrap_or_default(), "yellow"),
    ];
    for (i,(label,value,cls)) in cards.iter().enumerate() {
        let x = 40 + (i as i32)*225;
        body.push_str(&format!(r#"<rect x="{}" y="140" width="210" height="96" rx="10" class="panel"/>"#,x));
        body.push_str(&format!(r#"<text x="{}" y="190" class="big {}" text-anchor="middle">{}</text>"#,x+105,cls,value));
        body.push_str(&format!(r#"<text x="{}" y="220" class="biglabel" text-anchor="middle">{}</text>"#,x+105,label));
    }
    let mut ly = 270i32;
    let lines = vec![
        format!("仓库：{}", name_of(a)),
        format!("默认分支：{}", s(a.get("branch"))),
        format!("最活跃贡献者：{}（{} 次提交）", top_user.map(|u| s(u.get("login"))).unwrap_or_default(), top_user.map(|u| n(u.get("contributions"))).unwrap_or(0)),
        format!("峰值日：{}（{} 次提交）", peak.map(|d| s(d.get("date"))).unwrap_or_default(), peak.map(|d| n(d.get("commits"))).unwrap_or(0)),
        format!("新增行：+{} · 删除行：-{}", n(a.get("total_insertions")), n(a.get("total_deletions"))),
    ];
    body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="{}" rx="8" class="panel"/>"#,ly, lines.len() as i32 * 30 + 20));
    for line in lines {
        ly += 28;
        body.push_str(&format!(r#"<text x="60" y="{}" class="body">{}</text>"#,ly, esc(&cut(&line, 70))));
    }
    wrap(&body, ly + 40, a, "仓库摘要 Summary")
}

// ---------------------------------------------------------------------------
// 16. Deps — module dependency graph (static; the web page is draggable)
// ---------------------------------------------------------------------------
fn deps(a: &Json) -> String {
    let dep = a.get("dependencies").cloned().unwrap_or(Json::Null);
    let nodes = dep.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let edges = dep.get("edges").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut body = String::new();
    body.push_str(&format!(
        r#"<text x="40" y="118" class="h2">模块依赖图 (Dependencies) · {} 个模块 / {} 条依赖</text>"#,
        nodes.len(), edges.len()));

    if nodes.is_empty() {
        body.push_str(r#"<text x="40" y="160" class="meta">无依赖数据（仓库未提供可解析的 import，或依赖扫描被关闭）</text>"#);
        return wrap(&body, 200, a, "依赖图 Deps");
    }

    // Circular layout grouped by top-level directory.
    let cx = 480.0f64;
    let cy = 150.0 + (nodes.len() as f64).sqrt() * 34.0;
    let radius = 90.0 + (nodes.len() as f64) * 5.2;
    let mut pos: Vec<(f64, f64)> = Vec::new();
    for (i, _) in nodes.iter().enumerate() {
        let ang = (i as f64) / (nodes.len() as f64) * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        pos.push((cx + radius * ang.cos(), cy + radius * ang.sin()));
    }

    // Edges first (under nodes), curved toward the centre for readability.
    let palette = ["#58a6ff", "#3fb950", "#bc8cff", "#e3b341", "#f0883e", "#f85149", "#39c5cf"];
    for e in &edges {
        let s = n(e.get("source")) as usize;
        let t = n(e.get("target")) as usize;
        if s >= pos.len() || t >= pos.len() { continue; }
        let (x1, y1) = pos[s];
        let (x2, y2) = pos[t];
        let mx = (x1 + x2) / 2.0;
        let my = (y1 + y2) / 2.0;
        // pull control point toward the centre
        let cxp = mx + (cx - mx) * 0.28;
        let cyp = my + (cy - my) * 0.28;
        body.push_str(&format!(
            r##"<path d="M{:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1}" fill="none" stroke="#58a6ff" stroke-width="0.9" opacity="0.35"/>"##,
            x1, y1, cxp, cyp, x2, y2));
    }

    // Nodes.
    for (i, nd) in nodes.iter().enumerate() {
        let (x, y) = pos[i];
        let path = s(nd.get("path"));
        let group = s(nd.get("group"));
        let indeg = n(nd.get("imported_by"));
        let outdeg = n(nd.get("imports"));
        let r = 6.0 + (indeg as f64).sqrt() * 2.4 + (outdeg as f64) * 0.5;
        let color = palette[group.len() % palette.len()];
        body.push_str(&format!(
            r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{}" opacity="0.9" stroke="#0d1117" stroke-width="1.5"><title>{}</title></circle>"##,
            x, y, r.min(22.0), color, esc(&path)));
        if indeg >= 3 || outdeg >= 3 || nodes.len() <= 24 {
            let label = path.rsplit('/').next().unwrap_or(&path);
            body.push_str(&format!(
                r#"<text x="{:.1}" y="{:.1}" class="meta" text-anchor="middle">{}</text>"#,
                x, y - r.min(22.0) - 5.0, esc(&cut(label, 18))));
        }
    }

    // Legend by group.
    let mut groups: Vec<String> = Vec::new();
    for nd in &nodes {
        let g = s(nd.get("group"));
        if !groups.contains(&g) { groups.push(g); }
    }
    let ly = cy + radius + 34.0;
    for (i, g) in groups.iter().take(7).enumerate() {
        let lx = 60.0 + (i as f64) * 120.0;
        body.push_str(&format!(
            r##"<circle cx="{:.0}" cy="{:.0}" r="5" fill="{}"/>"##,
            lx, ly, palette[g.len() % palette.len()]));
        body.push_str(&format!(
            r#"<text x="{:.0}" y="{:.0}" class="meta">{}</text>"#, lx + 10.0, ly + 4.0, esc(&cut(g, 12))));
    }
    body.push_str(&format!(
        r#"<text x="40" y="{:.0}" class="meta">节点大小 = 被依赖次数 · 圆环布局 · 在线交互版可拖拽每个节点</text>"#,
        ly + 26.0));

    wrap(&body, (ly + 50.0) as i32, a, "依赖图 Deps")
}

/// Available view names.
pub const VIEWS: &[&str] = &[
    "overview", "dashboard", "leaderboard", "contributors", "commits",
    "files", "activity", "users", "daily", "trend", "heatmap", "weekday",
    "hourly", "cumulative", "summary", "deps", "languages", "punchcard", "pulse",
];

// ---------------------------------------------------------------------------
// 17. Languages — byte share per language
// ---------------------------------------------------------------------------
fn languages(a: &Json) -> String {
    let rows = arr(a, "languages");
    let mut body = String::new();
    body.push_str(r#"<text x="40" y="118" class="h2">语言构成 (Languages)</text>"#);
    if rows.is_empty() {
        body.push_str(r#"<text x="40" y="160" class="meta">此仓库没有可用的语言数据。</text>"#);
        return wrap(&body, 220, a, "语言构成 Languages");
    }
    // 100% stacked bar
    const BAR_X: i32 = 40;
    const BAR_W: i32 = 880;
    const BAR_Y: i32 = 140;
    let mut cursor = BAR_X as f64;
    let palette = ["#58a6ff","#3fb950","#bc8cff","#e3b341","#f0883e",
                   "#f85149","#39c5cf","#a5d6ff","#d29922","#8b949e"];
    for (i, r) in rows.iter().enumerate() {
        let pct = f(r.get("percent"));
        let w = BAR_W as f64 * pct / 100.0;
        if w < 0.2 { continue; }
        body.push_str(&format!(
            r#"<rect x="{:.1}" y="{}" width="{:.1}" height="34" fill="{}"/>"#,
            cursor, BAR_Y, w, palette[i % palette.len()]));
        if w > 46.0 {
            body.push_str(&format!(
                r#"<text x="{:.1}" y="{}" class="subject" text-anchor="middle">{:.1}%</text>"#,
                cursor + w / 2.0, BAR_Y + 22, pct));
        }
        cursor += w;
    }
    body.push_str(&format!(
        r##"<rect x="{}" y="{}" width="{}" height="34" rx="4" fill="none" stroke="#30363d" stroke-width="1"/>"##,
        BAR_X, BAR_Y, BAR_W));

    // Legend grid
    let mut ly = BAR_Y + 70;
    for (i, r) in rows.iter().enumerate() {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let x = 46 + col * 440;
        let y = ly + row * 34;
        body.push_str(&format!(
            r#"<rect x="{}" y="{}" width="12" height="12" rx="3" fill="{}"/>"#,
            x, y, palette[i % palette.len()]));
        body.push_str(&format!(
            r#"<text x="{}" y="{}" class="body">{}</text>"#,
            x + 20, y + 11, esc(&s(r.get("name")))));
        body.push_str(&format!(
            r#"<text x="{}" y="{}" class="meta" text-anchor="end">{} · {:.1}%</text>"#,
            x + 420, y + 11, human_bytes(n(r.get("bytes"))), f(r.get("percent"))));
    }
    ly += ((rows.len() as i32 + 1) / 2) * 34;
    wrap(&body, ly + 40, a, "语言构成 Languages")
}

fn human_bytes(n: i64) -> String {
    if n >= 1_048_576 { format!("{:.1} MB", n as f64 / 1_048_576.0) }
    else if n >= 1024 { format!("{:.1} KB", n as f64 / 1024.0) }
    else { format!("{} B", n) }
}

// ---------------------------------------------------------------------------
// 18. Punchcard — 7 x 24 heat grid "when do we commit"
// ---------------------------------------------------------------------------
fn punchcard(a: &Json) -> String {
    let rows = arr(a, "punchcard");
    let mut body = String::new();
    body.push_str(r#"<text x="40" y="118" class="h2">提交打卡图 (Punchcard) · 星期 × 时段</text>"#);
    if rows.is_empty() {
        body.push_str(r#"<text x="40" y="160" class="meta">没有足够的提交时间数据。</text>"#);
        return wrap(&body, 220, a, "提交打卡图 Punchcard");
    }
    let mut max = 1i64;
    for r in &rows {
        for h in arr(r, "hours") {
            max = max.max(n(h.get("commits")));
        }
    }
    let left = 76i32;
    let top = 150i32;
    let cw = 34i32;
    let ch = 38i32;
    // hour header (every 3h)
    for h in (0..24).step_by(3) {
        body.push_str(&format!(
            r#"<text x="{}" y="{}" class="meta" text-anchor="middle">{}h</text>"#,
            left + h * cw + cw / 2, top - 10, h));
    }
    for (wi, r) in rows.iter().enumerate() {
        let y = top + wi as i32 * ch;
        body.push_str(&format!(
            r#"<text x="{}" y="{}" class="meta" text-anchor="end">{}</text>"#,
            left - 10, y + 24, esc(&s(r.get("day")))));
        for h in arr(r, "hours") {
            let hour = n(h.get("hour"));
            let cnt = n(h.get("commits"));
            let x = left + hour as i32 * cw;
            let alpha = if cnt == 0 { 0.06 } else { 0.15 + 0.85 * (cnt as f64 / max as f64) };
            let fill = if cnt == 0 { "#8b949e" } else { "#58a6ff" };
            body.push_str(&format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="{}" fill-opacity="{:.2}"><title>{} {}:00 · {} 次</title></rect>"#,
                x + 1, y, cw - 3, ch - 4, fill, alpha,
                esc(&s(r.get("day"))), hour, cnt));
            if cnt > 0 && cnt as f64 / max as f64 > 0.6 {
                body.push_str(&format!(
                    r#"<text x="{}" y="{}" class="num" text-anchor="middle" style="font-size:9px">{}</text>"#,
                    x + cw / 2, y + ch - 12, cnt));
            }
        }
    }
    let height = top + rows.len() as i32 * ch + 70;
    body.push_str(&format!(
        r#"<text x="40" y="{}" class="meta">颜色越亮 = 该时段提交越多；悬停可看具体次数。时间基于 UTC。</text>"#,
        height - 34));
    wrap(&body, height, a, "提交打卡图 Punchcard")
}

// ---------------------------------------------------------------------------
// 19. Pulse — repo health: stars/forks/issues + recency + weekly rhythm
// ---------------------------------------------------------------------------
fn pulse(a: &Json) -> String {
    let stars = n(a.get("stars"));
    let forks = n(a.get("forks"));
    let issues = n(a.get("open_issues"));
    let watchers = n(a.get("watchers"));
    let total = n(a.get("total_commits"));
    let weeks = arr(a, "weekly_activity");
    let mut body = String::new();
    body.push_str(r#"<text x="40" y="118" class="h2">仓库脉搏 (Pulse) · 社区指标与活跃节奏</text>"#);

    let cards = [
        ("Stars", stars.to_string(), "yellow"),
        ("Forks", forks.to_string(), "blue"),
        ("Watchers", watchers.to_string(), "purple"),
        ("Open issues", issues.to_string(), "del"),
        ("Commits", total.to_string(), "add"),
    ];
    let cw = 168i32;
    for (i, (label, value, cls)) in cards.iter().enumerate() {
        let x = 40 + i as i32 * (cw + 10);
        body.push_str(&format!(
            r#"<rect x="{}" y="140" width="{}" height="88" rx="10" class="panel"/>"#, x, cw));
        body.push_str(&format!(
            r#"<text x="{}" y="182" class="big {}" text-anchor="middle">{}</text>"#, x + cw / 2, cls, value));
        body.push_str(&format!(
            r#"<text x="{}" y="208" class="biglabel" text-anchor="middle">{}</text>"#, x + cw / 2, label));
    }

    // Weekly rhythm bars
    let mut y = 264i32;
    body.push_str(&format!(r#"<text x="40" y="{}" class="h2">每周提交节奏 (Weekly)</text>"#, y));
    y += 22;
    if weeks.is_empty() {
        body.push_str(&format!(r#"<text x="40" y="{}" class="meta">没有可用的周数据。</text>"#, y + 10));
        y += 30;
    } else {
        let shown = weeks.len().min(26);
        let slice = &weeks[weeks.len() - shown..];
        let max = slice.iter().map(|w| n(w.get("commits"))).max().unwrap_or(1).max(1);
        let left = 60i32;
        let right = 910i32;
        let base_y = y + 150;
        let step = ((right - left) / shown as i32).max(4);
        for (i, w) in slice.iter().enumerate() {
            let cnt = n(w.get("commits"));
            let x = left + i as i32 * step;
            let bh = ((cnt as f64 / max as f64) * 140.0) as i32;
            body.push_str(&format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="2" class="blue" opacity="0.85"><title>{} · {} 次</title></rect>"#,
                x, base_y - bh, (step - 3).max(2), bh.max(2), esc(&s(w.get("week"))), cnt));
        }
        body.push_str(&format!(
            r#"<text x="{}" y="{}" class="meta">最近 {} 周</text>"#, left, base_y + 20, shown));
        y = base_y + 50;
    }

    // Repo facts
    let desc = s(a.get("description"));
    let lines = vec![
        format!("描述：{}", if desc.is_empty() { "（无）".to_string() } else { cut(&desc, 78) }),
        format!("许可证：{} · 默认分支：{}", {
            let l = s(a.get("license")); if l.is_empty() { "未标注".into() } else { l }
        }, s(a.get("default_branch"))),
        format!("创建：{} · 最近推送：{}", {
            let c = s(a.get("created_at")); if c.len() >= 10 { c[..10].to_string() } else { c }
        }, {
            let u = s(a.get("updated_at")); if u.len() >= 10 { u[..10].to_string() } else { u }
        }),
        format!("标签：{}", {
            let t: Vec<String> = a.get("topics").and_then(|v| v.as_array())
                .map(|v| v.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if t.is_empty() { "（无）".to_string() } else { t.join(" · ") }
        }),
    ];
    body.push_str(&format!(r#"<rect x="40" y="{}" width="880" height="{}" rx="8" class="panel"/>"#,
        y, lines.len() as i32 * 28 + 20));
    for line in lines {
        y += 26;
        body.push_str(&format!(r#"<text x="58" y="{}" class="body">{}</text>"#, y, esc(&cut(&line, 86))));
    }
    wrap(&body, y + 40, a, "仓库脉搏 Pulse")
}

pub fn render_view(a: &Json, view: &str) -> String {
    match view {
        "dashboard" => dashboard(a),
        "leaderboard" => leaderboard(a),
        "contributors" => contributors(a),
        "commits" => commits(a),
        "files" => files_view(a),
        "activity" => activity(a),
        "users" => users(a),
        "daily" => daily(a),
        "trend" => trend(a),
        "heatmap" => heatmap(a),
        "weekday" => weekday(a),
        "hourly" => hourly(a),
        "cumulative" => cumulative(a),
        "summary" => summary(a),
        "deps" => deps(a),
        "languages" => languages(a),
        "punchcard" => punchcard(a),
        "pulse" => pulse(a),
        _ => overview(a),
    }
}

/// Default renderer (overview).
pub fn render(a: &Json) -> String {
    render_view(a, "overview")
}
