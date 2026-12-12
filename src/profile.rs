//! GitHub profile homepage generator.
//!
//! Indexes every repository of a user and renders:
//!   * a Markdown "projects index + summary" section that can be injected into
//!     an existing profile README between two marker comments, and
//!   * an SVG hero card summarising repositories, stars and languages.
//!
//! Everything runs through the public REST API with the same `gh`/env token
//! resolution as the repository analyser, so it needs no extra credentials.

use crate::analyzer::GitError;
use crate::json::{self, Json};
use std::process::Command;

type Result<T> = std::result::Result<T, GitError>;

/// One repository as needed by the profile page.
#[derive(Debug, Clone, Default)]
pub struct Repo {
    pub name: String,
    pub description: String,
    pub language: String,
    pub stars: i64,
    pub forks: i64,
    pub size_kb: i64,
    pub pushed_at: String,
    pub created_at: String,
    pub is_fork: bool,
    pub archived: bool,
    pub url: String,
    pub topics: Vec<String>,
    pub open_issues: i64,
}

/// Repository index for one user, plus the aggregates the page needs.
pub struct Profile {
    pub owner: String,
    pub fetched_at: String,
    pub repos: Vec<Repo>,
}

impl Profile {
    /// Build a profile from already-fetched repositories (used by tests too).
    pub fn from_repos(owner: &str, fetched_at: &str, repos: Vec<Repo>) -> Self {
        Profile { owner: owner.to_string(), fetched_at: fetched_at.to_string(), repos }
    }

    fn originals(&self) -> Vec<&Repo> {
        self.repos.iter().filter(|r| !r.is_fork).collect()
    }

    fn forks(&self) -> Vec<&Repo> {
        self.repos.iter().filter(|r| r.is_fork).collect()
    }

    fn total_stars(&self) -> i64 {
        self.repos.iter().map(|r| r.stars).sum()
    }

    fn total_size_kb(&self) -> i64 {
        self.repos.iter().map(|r| r.size_kb).sum()
    }

    /// Repositories pushed within `days` days of the newest push date.
    fn active_since(&self, days: i64, today: &str) -> i64 {
        let cutoff = shift_date(today, -days);
        self.repos.iter().filter(|r| r.pushed_at.as_str() >= cutoff.as_str()).count() as i64
    }

    /// Language → (repo count, size KB), ordered by size descending.
    fn languages(&self) -> Vec<(String, i64, i64)> {
        let mut map: std::collections::BTreeMap<String, (i64, i64)> =
            std::collections::BTreeMap::new();
        for r in &self.repos {
            if r.language.is_empty() {
                continue;
            }
            let e = map.entry(r.language.clone()).or_insert((0, 0));
            e.0 += 1;
            e.1 += r.size_kb;
        }
        let mut rows: Vec<(String, i64, i64)> =
            map.into_iter().map(|(k, (n, size))| (k, n, size)).collect();
        rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
        rows
    }

    /// Stand-out projects: originals first by stars, then by size.
    fn highlights(&self, limit: usize) -> Vec<&Repo> {
        let mut rows = self.originals();
        rows.sort_by(|a, b| {
            // Stars first, then projects that describe themselves, then size.
            b.stars
                .cmp(&a.stars)
                .then_with(|| a.description.is_empty().cmp(&b.description.is_empty()))
                .then_with(|| b.size_kb.cmp(&a.size_kb))
                .then_with(|| a.name.cmp(&b.name))
        });
        rows.truncate(limit);
        rows
    }

    /// All projects, most recently pushed first.
    fn by_recency(&self) -> Vec<&Repo> {
        let mut rows: Vec<&Repo> = self.repos.iter().collect();
        rows.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at).then_with(|| a.name.cmp(&b.name)));
        rows
    }

    /// The generated JSON document (stable field order, BTreeMap-backed).
    pub fn to_json(&self) -> Json {
        let repos: Vec<Json> = self
            .repos
            .iter()
            .map(|r| {
                json::object(vec![
                    ("name", Json::str(&r.name)),
                    ("description", Json::str(&r.description)),
                    ("language", Json::str(&r.language)),
                    ("stars", Json::num(r.stars)),
                    ("forks", Json::num(r.forks)),
                    ("size_kb", Json::num(r.size_kb)),
                    ("pushed_at", Json::str(&r.pushed_at)),
                    ("created_at", Json::str(&r.created_at)),
                    ("fork", Json::Bool(r.is_fork)),
                    ("archived", Json::Bool(r.archived)),
                    ("url", Json::str(&r.url)),
                    ("topics", json::string_array(&r.topics)),
                    ("open_issues", Json::num(r.open_issues)),
                ])
            })
            .collect();
        let langs: Vec<Json> = self
            .languages()
            .into_iter()
            .map(|(name, count, size)| {
                json::object(vec![
                    ("name", Json::str(&name)),
                    ("repos", Json::num(count)),
                    ("size_kb", Json::num(size)),
                ])
            })
            .collect();
        json::object(vec![
            ("owner", Json::str(&self.owner)),
            ("fetched_at", Json::str(&self.fetched_at)),
            ("repos", Json::Arr(repos)),
            ("languages", Json::Arr(langs)),
            ("totals", json::object(vec![
                ("repos", Json::num(self.repos.len() as i64)),
                ("originals", Json::num(self.originals().len() as i64)),
                ("forks", Json::num(self.forks().len() as i64)),
                ("stars", Json::num(self.total_stars())),
                ("size_kb", Json::num(self.total_size_kb())),
            ])),
        ])
    }

    /// Markdown section listing every project plus a short summary.
    ///
    /// `svg_url` is embedded as the hero image; pass an empty string to omit it.
    pub fn markdown(&self, svg_url: &str) -> String {
        let today = if self.fetched_at.len() >= 10 {
            self.fetched_at[..10].to_string()
        } else {
            String::new()
        };
        let originals = self.originals();
        let forks = self.forks();
        let langs = self.languages();
        let stars = self.total_stars();
        let active30 = if today.is_empty() { 0 } else { self.active_since(30, &today) };
        let mut top_langs: Vec<String> =
            langs.iter().take(3).map(|(n, _, _)| n.clone()).collect();
        if langs.len() > 3 {
            top_langs.push("…".to_string());
        }

        let mut out = String::new();
        out.push_str("<!-- profile:auto-start · generated by git-analyze-mcp, do not edit by hand -->\n");
        if !svg_url.is_empty() {
            out.push_str(&format!(
                "<div align=\"center\">\n\n![{} 项目总览]({})\n\n</div>\n\n",
                self.owner, svg_url
            ));
        }
        out.push_str("## 📦 项目索引 · Projects\n\n");
        out.push_str(&format!(
            "> 共 **{}** 个仓库（原创 {} · 派生 {}）· 累计 **{}** stars · 主力语言 {} · 近 30 天有更新 **{}** 个仓库\n\n",
            self.repos.len(),
            originals.len(),
            forks.len(),
            stars,
            if top_langs.is_empty() { "—".to_string() } else { top_langs.join(" / ") },
            active30
        ));

        // Highlights
        out.push_str("### ⭐ 精选项目\n\n");
        out.push_str("| 项目 | 简介 | 语言 | Stars | 最近更新 |\n");
        out.push_str("| --- | --- | --- | ---: | --- |\n");
        for r in self.highlights(6) {
            out.push_str(&format!(
                "| **[{}]({})** | {} | {} | {} | {} |\n",
                escape_md(&r.name),
                r.url,
                desc_or_dash(&r.description, 48),
                lang_or_dash(&r.language),
                r.stars,
                date_only(&r.pushed_at)
            ));
        }
        out.push('\n');

        // All originals
        out.push_str(&format!("### 🧩 原创项目（{}）\n\n", originals.len()));
        if originals.is_empty() {
            out.push_str("_暂无原创仓库。_\n\n");
        } else {
            out.push_str("| 项目 | 简介 | 语言 | Stars | 大小 | 最近更新 |\n");
            out.push_str("| --- | --- | --- | ---: | ---: | --- |\n");
            let mut rows = originals;
            rows.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at).then_with(|| a.name.cmp(&b.name)));
            for r in rows {
                out.push_str(&format!(
                    "| **[{}]({})** | {} | {} | {} | {} | {} |\n",
                    escape_md(&r.name),
                    r.url,
                    desc_or_dash(&r.description, 44),
                    lang_or_dash(&r.language),
                    r.stars,
                    human_size(r.size_kb),
                    date_only(&r.pushed_at)
                ));
            }
            out.push('\n');
        }

        // Forks
        if !forks.is_empty() {
            out.push_str(&format!("### 🍴 派生项目（{}）\n\n", forks.len()));
            out.push_str("| 项目 | 简介 | 语言 | 最近更新 |\n");
            out.push_str("| --- | --- | --- | --- |\n");
            let mut rows = forks;
            rows.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at).then_with(|| a.name.cmp(&b.name)));
            for r in rows {
                out.push_str(&format!(
                    "| [{}]({}) | {} | {} | {} |\n",
                    escape_md(&r.name),
                    r.url,
                    desc_or_dash(&r.description, 40),
                    lang_or_dash(&r.language),
                    date_only(&r.pushed_at)
                ));
            }
            out.push('\n');
        }

        // Languages
        if !langs.is_empty() {
            out.push_str("### 🗂️ 语言分布\n\n");
            out.push_str("| 语言 | 仓库数 | 代码体量 |\n");
            out.push_str("| --- | ---: | ---: |\n");
            let total: i64 = langs.iter().map(|(_, _, s)| *s).sum::<i64>().max(1);
            for (name, count, size) in langs.iter().take(10) {
                out.push_str(&format!(
                    "| {} | {} | {} ({:.0}%) |\n",
                    escape_md(name),
                    count,
                    human_size(*size),
                    *size as f64 / total as f64 * 100.0
                ));
            }
            out.push('\n');
        }

        // Recent activity
        out.push_str("### 🕒 最近更新\n\n");
        for r in self.by_recency().into_iter().take(6) {
            out.push_str(&format!(
                "- `{}` **[{}]({})** — {} {}\n",
                date_only(&r.pushed_at),
                escape_md(&r.name),
                r.url,
                desc_or_dash(&r.description, 60),
                if r.archived { "（已归档）" } else { "" }
            ));
        }
        out.push('\n');
        out.push_str("<!-- profile:auto-end -->\n");
        out
    }

    /// Self-contained SVG hero card: totals, language composition, top projects.
    pub fn svg(&self) -> String {
        const W: i32 = 960;
        let originals = self.originals();
        let forks = self.forks();
        let langs = self.languages();
        let today = if self.fetched_at.len() >= 10 {
            self.fetched_at[..10].to_string()
        } else {
            String::new()
        };
        let active30 = if today.is_empty() { 0 } else { self.active_since(30, &today) };
        let stars = self.total_stars();

        let mut body = String::new();
        let mut y = 132i32;

        // KPI row
        let cards = [
            ("仓库总数", self.repos.len().to_string(), "#58a6ff"),
            ("原创项目", originals.len().to_string(), "#3fb950"),
            ("Stars", stars.to_string(), "#e3b341"),
            ("语言", langs.len().to_string(), "#bc8cff"),
            ("近 30 天活跃", active30.to_string(), "#f0883e"),
        ];
        let cw = 168i32;
        for (i, (label, value, color)) in cards.iter().enumerate() {
            let x = 40 + i as i32 * (cw + 10);
            body.push_str(&format!(
                r##"<rect x="{}" y="{}" width="{}" height="88" rx="10" fill="#161b22" stroke="#30363d"/>"##,
                x, y, cw
            ));
            body.push_str(&format!(
                r##"<text x="{}" y="{}" fill="{}" font-size="30" font-weight="bold" text-anchor="middle" font-family="-apple-system,Segoe UI,sans-serif">{}</text>"##,
                x + cw / 2, y + 46, color, value
            ));
            body.push_str(&format!(
                r##"<text x="{}" y="{}" fill="#8b949e" font-size="12" text-anchor="middle" font-family="-apple-system,Noto Sans SC,sans-serif">{}</text>"##,
                x + cw / 2, y + 70, label
            ));
        }
        y += 118;

        // Language composition bar
        body.push_str(&format!(
            r##"<text x="40" y="{}" fill="#58a6ff" font-size="15" font-weight="bold" font-family="-apple-system,Noto Sans SC,sans-serif">语言构成</text>"##,
            y
        ));
        y += 22;
        let total_size: i64 = langs.iter().map(|(_, _, s)| *s).sum::<i64>().max(1);
        let mut cursor = 40.0f64;
        const BAR_W: f64 = 880.0;
        for (i, (name, _, size)) in langs.iter().take(8).enumerate() {
            let w = BAR_W * (*size as f64) / (total_size as f64);
            if w < 1.0 {
                continue;
            }
            body.push_str(&format!(
                r##"<rect x="{:.1}" y="{}" width="{:.1}" height="26" fill="{}"/>"##,
                cursor,
                y,
                w,
                lang_color(name)
            ));
            if w > 70.0 {
                body.push_str(&format!(
                    r##"<text x="{:.1}" y="{}" fill="#0d1117" font-size="11" font-weight="bold" text-anchor="middle" font-family="-apple-system,Noto Sans SC,sans-serif">{:.0}%</text>"##,
                    cursor + w / 2.0,
                    y + 18,
                    *size as f64 / total_size as f64 * 100.0
                ));
            }
            cursor += w;
            let _ = i;
        }
        y += 34;
        // Legend
        let mut lx = 40.0f64;
        for (name, count, size) in langs.iter().take(6) {
            if lx > 720.0 {
                break;
            }
            body.push_str(&format!(
                r##"<circle cx="{:.0}" cy="{}" r="5" fill="{}"/>"##,
                lx + 5.0,
                y + 8,
                lang_color(name)
            ));
            body.push_str(&format!(
                r##"<text x="{:.0}" y="{}" fill="#c9d1d9" font-size="12" font-family="-apple-system,Noto Sans SC,sans-serif">{} · {}</text>"##,
                lx + 16.0,
                y + 12,
                xml_escape(name),
                count
            ));
            lx += 18.0 + measure(name, 12) + 34.0 + (if *size > 0 { 22.0 } else { 0.0 });
        }
        y += 34;

        // Top projects
        body.push_str(&format!(
            r##"<text x="40" y="{}" fill="#58a6ff" font-size="15" font-weight="bold" font-family="-apple-system,Noto Sans SC,sans-serif">精选项目</text>"##,
            y
        ));
        y += 18;
        for r in self.highlights(5) {
            let row_h = 40;
            body.push_str(&format!(
                r##"<rect x="40" y="{}" width="880" height="{}" rx="8" fill="#161b22" stroke="#30363d"/>"##,
                y, row_h - 8
            ));
            body.push_str(&format!(
                r##"<text x="56" y="{}" fill="#e6edf3" font-size="13" font-weight="bold" font-family="-apple-system,Noto Sans SC,sans-serif">{}</text>"##,
                y + 22,
                xml_escape(&shorten(&r.name, 28))
            ));
            body.push_str(&format!(
                r##"<text x="300" y="{}" fill="#8b949e" font-size="12" font-family="-apple-system,Noto Sans SC,sans-serif">{}</text>"##,
                y + 22,
                xml_escape(&shorten(&r.description, 46))
            ));
            body.push_str(&format!(
                r##"<circle cx="742" cy="{}" r="5" fill="{}"/>"##,
                y + 18,
                lang_color(&r.language)
            ));
            body.push_str(&format!(
                r##"<text x="754" y="{}" fill="#c9d1d9" font-size="12" font-family="-apple-system,Noto Sans SC,sans-serif">{}</text>"##,
                y + 22,
                xml_escape(&lang_or_dash(&r.language))
            ));
            body.push_str(&format!(
                r##"<text x="902" y="{}" fill="#e3b341" font-size="12" text-anchor="end" font-family="-apple-system,sans-serif">★ {}</text>"##,
                y + 22,
                r.stars
            ));
            y += row_h;
        }

        let height = y + 46;
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{h}" viewBox="0 0 {W} {h}" role="img" aria-label="{owner} 项目总览">
<rect width="{W}" height="{h}" fill="#0d1117"/>
<rect width="{W}" height="96" fill="#161b22"/>
<text x="40" y="42" fill="#e6edf3" font-size="22" font-weight="bold" font-family="-apple-system,Segoe UI,Noto Sans SC,sans-serif">{owner} · 项目总览</text>
<text x="40" y="70" fill="#8b949e" font-size="12" font-family="-apple-system,Noto Sans SC,sans-serif">共 {n} 个仓库 · 原创 {orig} · 派生 {forks} · 累计 {stars} stars · 生成于 {at}</text>
{body}
</svg>
"##,
            W = W,
            h = height,
            owner = xml_escape(&self.owner),
            n = self.repos.len(),
            orig = originals.len(),
            forks = forks.len(),
            stars = stars,
            at = xml_escape(&date_only(&self.fetched_at)),
            body = body
        )
    }
}

/// Replace the block between the profile markers, or append it when absent.
///
/// Content outside the markers (the hand-written part of the profile) is kept
/// byte-for-byte, so repeated runs only refresh the generated section.
pub fn inject_section(readme: &str, section: &str) -> String {
    const START: &str = "<!-- profile:auto-start";
    const END: &str = "<!-- profile:auto-end -->";
    let Some(start) = readme.find(START) else {
        let mut out = readme.trim_end().to_string();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(section.trim_end());
        out.push('\n');
        return out;
    };
    let after_start = match readme[start..].find('\n') {
        Some(off) => start + off + 1,
        None => readme.len(),
    };
    let Some(end_rel) = readme[after_start..].find(END) else {
        return format!("{}\n{}", readme.trim_end(), section.trim_end());
    };
    let end = after_start + end_rel + END.len();
    format!("{}{}{}", &readme[..start], section.trim_end(), &readme[end..])
}

// ---------------------------------------------------------------------------
// Fetching
// ---------------------------------------------------------------------------

fn curl_get(url: &str, token: Option<&str>) -> Result<String> {
    let mut cmd = Command::new("curl");
    cmd.arg("-sS").arg("-m").arg("30").arg("-L");
    cmd.arg("-H").arg("Accept: application/vnd.github+json");
    cmd.arg("-H").arg("User-Agent: git-analyze-mcp");
    if let Some(t) = token {
        cmd.arg("-H").arg(format!("Authorization: token {}", t));
    }
    cmd.arg(url);
    let out = cmd.output().map_err(|e| GitError(format!("failed to run curl: {}", e)))?;
    if !out.status.success() {
        return Err(GitError(format!(
            "curl failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Fetch every repository of `owner`, excluding the profile repository itself
/// (`owner/owner`) so that refreshing the page cannot change its own input.
pub fn collect(owner: &str) -> Result<Profile> {
    collect_with(owner, false)
}

/// Fetch every repository of `owner` (paginated, capped at 300).
///
/// `include_self` keeps the profile repository (`owner/owner`) in the index;
/// it is skipped by default because every sync commit would otherwise change
/// its `pushed_at`, which reorders the page and makes refreshes non-idempotent.
pub fn collect_with(owner: &str, include_self: bool) -> Result<Profile> {
    if owner.trim().is_empty() {
        return Err(GitError("owner must not be empty".into()));
    }
    let owner = owner.trim();
    let token = crate::remote::resolve_token();
    let mut repos: Vec<Repo> = Vec::new();
    for page in 1..=3 {
        let url = format!(
            "https://api.github.com/users/{}/repos?per_page=100&page={}&sort=pushed&type=owner",
            owner, page
        );
        let text = curl_get(&url, token.as_deref())?;
        let value = json::parse(text.trim())
            .map_err(|e| GitError(format!("invalid GitHub API response: {}", e)))?;
        if let Some(msg) = value.get("message").and_then(|v| v.as_str()) {
            if value.get("documentation_url").is_some() {
                return Err(GitError(format!("GitHub API error: {}", msg)));
            }
        }
        let arr = match value.as_array() {
            Some(a) => a,
            None => break,
        };
        if arr.is_empty() {
            break;
        }
        for r in arr {
            repos.push(parse_repo(r));
        }
        if arr.len() < 100 {
            break;
        }
    }
    if !include_self {
        repos.retain(|r| !is_profile_repo(owner, &r.name));
    }
    if repos.is_empty() {
        return Err(GitError(format!("no repositories found for {}", owner)));
    }
    // Stable order: most recently pushed first.
    repos.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at).then_with(|| a.name.cmp(&b.name)));
    Ok(Profile::from_repos(owner, &now_utc(), repos))
}

/// True when `name` is the special GitHub profile repository (`owner/owner`).
pub fn is_profile_repo(owner: &str, name: &str) -> bool {
    !owner.is_empty() && name.eq_ignore_ascii_case(owner)
}

fn parse_repo(r: &Json) -> Repo {
    let topics = r
        .get("topics")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    Repo {
        name: str_of(r.get("name")),
        description: str_of(r.get("description")),
        language: str_of(r.get("language")),
        stars: int_of(r.get("stargazers_count")),
        forks: int_of(r.get("forks_count")),
        size_kb: int_of(r.get("size")),
        pushed_at: str_of(r.get("pushed_at")),
        created_at: str_of(r.get("created_at")),
        is_fork: r.get("fork").and_then(|v| v.as_bool()).unwrap_or(false),
        archived: r.get("archived").and_then(|v| v.as_bool()).unwrap_or(false),
        url: str_of(r.get("html_url")),
        topics,
        open_issues: int_of(r.get("open_issues_count")),
    }
}

fn str_of(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn int_of(v: Option<&Json>) -> i64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0) as i64
}

/// Current UTC date, `YYYY-MM-DD`. Falls back to the newest repo date offline.
fn now_utc() -> String {
    let out = Command::new("date").arg("-u").arg("+%Y-%m-%d").output();
    match out {
        Ok(o) if o.status.success() => {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.len() == 10 { s } else { String::new() }
        }
        _ => String::new(),
    }
}

/// Shift an ISO date (`YYYY-MM-DD`) by `days` (negative = earlier).
fn shift_date(date: &str, days: i64) -> String {
    if date.len() < 10 {
        return String::new();
    }
    let (y, m, d) = match (
        date[0..4].parse::<i64>(),
        date[5..7].parse::<i64>(),
        date[8..10].parse::<i64>(),
    ) {
        (Ok(y), Ok(m), Ok(d)) => (y, m, d),
        _ => return String::new(),
    };
    let days_since_epoch = civil_to_days(y, m, d) + days;
    let (ny, nm, nd) = days_to_civil(days_since_epoch);
    format!("{:04}-{:02}-{:02}", ny, nm, nd)
}

/// Days since 1970-01-01 for a Gregorian date (Howard Hinnant's algorithm).
fn civil_to_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Inverse of [`civil_to_days`].
fn days_to_civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

fn date_only(s: &str) -> String {
    if s.len() >= 10 { s[..10].to_string() } else { s.to_string() }
}

/// Table cell text, showing a dash when the repository has no description.
fn desc_or_dash(desc: &str, max: usize) -> String {
    if desc.trim().is_empty() {
        "—".to_string()
    } else {
        escape_md(&shorten(desc, max))
    }
}

fn lang_or_dash(lang: &str) -> String {
    if lang.is_empty() { "—".to_string() } else { lang.to_string() }
}

fn human_size(kb: i64) -> String {
    if kb >= 1_048_576 {
        format!("{:.1} GB", kb as f64 / 1_048_576.0)
    } else if kb >= 1024 {
        format!("{:.1} MB", kb as f64 / 1024.0)
    } else {
        format!("{} KB", kb.max(0))
    }
}

fn shorten(s: &str, max: usize) -> String {
    let flat = s.replace(['\n', '\r'], " ");
    let flat = flat.trim();
    if flat.chars().count() > max {
        let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut)
    } else {
        flat.to_string()
    }
}

/// Escape characters that would break a Markdown table cell.
fn escape_md(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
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

/// Rough text width for the SVG legend layout (ASCII ≈ 6.2px at 12px).
fn measure(s: &str, px: i32) -> f64 {
    s.chars()
        .map(|c| if (c as u32) > 0x2E80 { px as f64 } else { px as f64 * 0.52 })
        .sum()
}

/// GitHub-like language colour.
fn lang_color(lang: &str) -> &'static str {
    match lang {
        "Python" => "#3572A5",
        "Rust" => "#dea584",
        "TypeScript" => "#3178c6",
        "JavaScript" => "#f1e05a",
        "Java" => "#b07219",
        "Go" => "#00ADD8",
        "HTML" => "#e34c26",
        "CSS" => "#563d7c",
        "C" => "#555555",
        "C++" => "#f34b7d",
        "C#" => "#178600",
        "Shell" => "#89e051",
        "Makefile" => "#427819",
        "Dockerfile" => "#384d54",
        "Zig" => "#ec915c",
        "Kotlin" => "#A97BFF",
        "Swift" => "#F05138",
        "Lua" => "#000080",
        "Ruby" => "#701516",
        "Vue" => "#41b883",
        "Svelte" => "#ff3e00",
        "Dart" => "#00B4AB",
        "PHP" => "#4F5D95",
        "Fortran" => "#4d41b1",
        "Ada" => "#02f88c",
        "Nim" => "#ffc200",
        "Jupyter Notebook" => "#DA5B0B",
        _ => "#8b949e",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(
        name: &str,
        lang: &str,
        stars: i64,
        size: i64,
        pushed: &str,
        fork: bool,
    ) -> Repo {
        Repo {
            name: name.to_string(),
            description: format!("{} 的简介", name),
            language: lang.to_string(),
            stars,
            forks: 0,
            size_kb: size,
            pushed_at: pushed.to_string(),
            created_at: "2025-01-01T00:00:00Z".to_string(),
            is_fork: fork,
            archived: false,
            url: format!("https://github.com/me/{}", name),
            topics: vec![],
            open_issues: 0,
        }
    }

    fn sample() -> Profile {
        Profile::from_repos(
            "me",
            "2026-12-12",
            vec![
                repo("alpha", "Rust", 10, 2000, "2026-12-10T00:00:00Z", false),
                repo("beta", "Python", 3, 500, "2026-12-01T00:00:00Z", false),
                repo("gamma", "", 0, 100, "2026-06-01T00:00:00Z", false),
                repo("forked", "Go", 0, 100, "2026-12-11T00:00:00Z", true),
            ],
        )
    }

    #[test]
    fn profile_repo_is_recognised_case_insensitively() {
        assert!(is_profile_repo("MonthZifang", "monthzifang"));
        assert!(is_profile_repo("MonthZifang", "MonthZifang"));
        assert!(!is_profile_repo("MonthZifang", "analyze"));
        assert!(!is_profile_repo("", ""));
    }

    #[test]
    fn totals_split_originals_from_forks() {
        let p = sample();
        assert_eq!(p.repos.len(), 4);
        assert_eq!(p.originals().len(), 3);
        assert_eq!(p.forks().len(), 1);
        assert_eq!(p.total_stars(), 13);
        assert_eq!(p.total_size_kb(), 2700);
    }

    #[test]
    fn languages_sorted_by_size() {
        let langs = sample().languages();
        assert_eq!(langs[0].0, "Rust");
        assert_eq!(langs[0].1, 1);
        assert_eq!(langs[0].2, 2000);
        assert_eq!(langs[1].0, "Python");
        // Empty language entries are skipped.
        assert!(langs.iter().all(|(n, _, _)| !n.is_empty()));
    }

    #[test]
    fn active_window_uses_cutoff_date() {
        let p = sample();
        // alpha (12-10), beta (12-01) and forked (12-11) are all within 30 days.
        assert_eq!(p.active_since(30, "2026-12-12"), 3);
        // Only alpha and forked fall inside a 7-day window; gamma (06-01) never does.
        assert_eq!(p.active_since(7, "2026-12-12"), 2);
        assert_eq!(p.active_since(1, "2026-12-12"), 1);
    }

    #[test]
    fn highlights_prefer_stars_then_size() {
        let p = sample();
        let h = p.highlights(2);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].name, "alpha");
        assert_eq!(h[1].name, "beta");
    }

    #[test]
    fn markdown_lists_every_project() {
        let md = sample().markdown("https://example.com/profile.svg");
        assert!(md.starts_with("<!-- profile:auto-start"));
        assert!(md.trim_end().ends_with("<!-- profile:auto-end -->"));
        for name in ["alpha", "beta", "gamma", "forked"] {
            assert!(md.contains(name), "missing {}", name);
        }
        assert!(md.contains("共 **4** 个仓库"));
        assert!(md.contains("原创 3"));
        assert!(md.contains("派生 1"));
        assert!(md.contains("https://example.com/profile.svg"));
        assert!(md.contains("### 🗂️ 语言分布"));
    }

    #[test]
    fn markdown_escapes_table_breakers() {
        let mut p = sample();
        p.repos[0].description = "a|b\nc".to_string();
        let md = p.markdown("");
        // Table cells must escape the pipe; the highlight and the full table
        // both render the description, so the escaped form appears twice.
        assert!(md.contains("| a\\|b c |"));
        assert!(md.matches("a\\|b").count() >= 2);
        // No raw pipe survives anywhere: tables and the bullet list all use the
        // escaped form (highlights + originals table + recent updates).
        assert_eq!(md.matches("a|b").count(), 0);
        assert_eq!(md.matches("a\\|b").count(), 3);
    }

    #[test]
    fn svg_is_well_formed_and_has_kpis() {
        let svg = sample().svg();
        assert!(svg.starts_with("<svg"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("me · 项目总览"));
        assert!(svg.contains("仓库总数"));
        assert!(svg.contains("精选项目"));
        assert!(!svg.contains("NaN"));
        // Every tag opened is closed: crude but catches unescaped `&`.
        assert!(!svg.contains(" & "));
    }

    #[test]
    fn injection_replaces_only_marked_block() {
        let readme = "# Hi\n\nintro text\n\n<!-- profile:auto-start old -->\nOLD BODY\n<!-- profile:auto-end -->\n\nfooter text\n";
        let section = "<!-- profile:auto-start -->\nNEW BODY\n<!-- profile:auto-end -->\n";
        let out = inject_section(readme, section);
        assert!(out.starts_with("# Hi\n\nintro text"));
        assert!(out.contains("NEW BODY"));
        assert!(!out.contains("OLD BODY"));
        assert!(out.contains("footer text"));
        // Idempotent.
        assert_eq!(inject_section(&out, section), out);
    }

    #[test]
    fn injection_appends_when_markers_absent() {
        let out = inject_section("# Hi\n", "<!-- profile:auto-start -->\nX\n<!-- profile:auto-end -->\n");
        assert!(out.starts_with("# Hi"));
        assert!(out.trim_end().ends_with("<!-- profile:auto-end -->"));
    }

    #[test]
    fn date_shift_crosses_month_and_year() {
        assert_eq!(shift_date("2026-12-12", -30), "2026-11-12");
        assert_eq!(shift_date("2026-01-05", -10), "2025-12-26");
        assert_eq!(shift_date("2024-03-01", -1), "2024-02-29");
    }

    #[test]
    fn human_size_units() {
        assert_eq!(human_size(500), "500 KB");
        assert_eq!(human_size(2048), "2.0 MB");
        assert_eq!(human_size(2_097_152), "2.0 GB");
    }
}
