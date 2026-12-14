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
    /// Commits authored in this repository (sum of contributor counts; 0 when
    /// commit counting is skipped or the repository is a fork).
    pub commits: i64,
}

/// Repository index for one user, plus the aggregates the page needs.
pub struct Profile {
    pub owner: String,
    pub fetched_at: String,
    pub repos: Vec<Repo>,
    /// Opened pull requests (GitHub search `author:owner type:pr`).
    pub pull_requests: i64,
    /// Opened issues (`author:owner type:issue`).
    pub issues: i64,
    /// Pull requests reviewed (`reviewed-by:owner type:pr`).
    pub reviews: i64,
    /// Account followers (`/users/owner`).
    pub followers: i64,
}

impl Profile {
    /// Build a profile from already-fetched repositories (used by tests too).
    pub fn from_repos(owner: &str, fetched_at: &str, repos: Vec<Repo>) -> Self {
        Profile {
            owner: owner.to_string(),
            fetched_at: fetched_at.to_string(),
            repos,
            pull_requests: 0,
            issues: 0,
            reviews: 0,
            followers: 0,
        }
    }

    /// Attach the activity counters fetched from GitHub search / profile.
    pub fn with_activity(
        mut self,
        pull_requests: i64,
        issues: i64,
        reviews: i64,
        followers: i64,
    ) -> Self {
        self.pull_requests = pull_requests;
        self.issues = issues;
        self.reviews = reviews;
        self.followers = followers;
        self
    }

    /// Activity mix as (label, count, percent), ordered like GitHub's card:
    /// commits, code review, issues, pull requests.
    fn activity_mix(&self) -> Vec<(&'static str, i64, f64)> {
        self.activity_metrics(4)
    }

    /// The first `spokes` activity metrics, each as a share of their sum.
    ///
    /// Four spokes reproduce GitHub's card; extra spokes add profile stats so
    /// the same chart can be drawn with 5–8 corners.
    fn activity_metrics(&self, spokes: usize) -> Vec<(&'static str, i64, f64)> {
        let catalog: [(&'static str, i64); 8] = [
            ("Commits", self.total_commits()),
            ("Code review", self.reviews),
            ("Issues", self.issues),
            ("Pull requests", self.pull_requests),
            ("Stars", self.total_stars()),
            ("Repositories", self.repos.len() as i64),
            ("Followers", self.followers),
            ("Forks", self.total_forks()),
        ];
        let count = spokes.clamp(4, catalog.len());
        let rows = &catalog[..count];
        let total = rows.iter().map(|(_, v)| *v).sum::<i64>().max(1) as f64;
        rows.iter()
            .map(|(label, value)| {
                (*label, *value, ((*value as f64) / total * 1000.0).round() / 10.0)
            })
            .collect()
    }

    fn total_forks(&self) -> i64 {
        self.repos.iter().map(|r| r.forks).sum()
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

    /// Total commits across counted repositories.
    fn total_commits(&self) -> i64 {
        self.repos.iter().map(|r| r.commits).sum()
    }

    /// Repositories ranked by commit count (forks excluded).
    fn commit_leaderboard(&self, limit: usize) -> Vec<&Repo> {
        let mut rows: Vec<&Repo> =
            self.repos.iter().filter(|r| !r.is_fork && r.commits > 0).collect();
        rows.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.name.cmp(&b.name)));
        rows.truncate(limit);
        rows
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
                    ("commits", Json::num(r.commits)),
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
            ("activity", json::object(vec![
                ("commits", Json::num(self.total_commits())),
                ("reviews", Json::num(self.reviews)),
                ("issues", Json::num(self.issues)),
                ("pull_requests", Json::num(self.pull_requests)),
            ])),
            ("totals", json::object(vec![
                ("repos", Json::num(self.repos.len() as i64)),
                ("originals", Json::num(self.originals().len() as i64)),
                ("forks", Json::num(self.forks().len() as i64)),
                ("stars", Json::num(self.total_stars())),
                ("commits", Json::num(self.total_commits())),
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
        // Minimal by design: the card carries the numbers, one line summarises,
        // and the full index stays available behind a collapsed <details>.
        out.push_str(&format!(
            "> **{}** 个仓库（原创 {} · 派生 {}）· **{}** 次提交 · **{}** stars · {} · 近 30 天活跃 **{}**\n\n",
            self.repos.len(),
            originals.len(),
            forks.len(),
            self.total_commits(),
            stars,
            if top_langs.is_empty() { "—".to_string() } else { top_langs.join(" / ") },
            active30
        ));
        // Companion charts share the card's directory and naming scheme.
        let sibling = |name: &str| -> String {
            match svg_url.rsplit_once('/') {
                Some((dir, _)) if !dir.is_empty() => format!("{}/{}", dir, name),
                _ if svg_url.is_empty() => String::new(),
                _ => name.to_string(),
            }
        };
        let activity_url = sibling("activity.svg");
        let contribution_url = sibling("contribution.svg");
        if !activity_url.is_empty() {
            out.push_str(&format!(
                "<div align=\"center\">\n\n![活动构成]({})\n\n</div>\n\n",
                activity_url
            ));
        }
        // Extra chart styles live in their own collapsed block so the project
        // list below keeps its own (also collapsed) section.
        let mut variants = String::new();
        if !contribution_url.is_empty() {
            variants.push_str(&format!(
                "<div align=\"center\">\n\n![活动构成柱状]({})\n\n</div>\n\n",
                contribution_url
            ));
        }
        let mut wrote_header = false;
        for spokes in 5..=8 {
            let url = sibling(&format!("activity-{}.svg", spokes));
            if url.is_empty() {
                continue;
            }
            if !wrote_header {
                variants.push_str("#### 多轴活动图（5–8 轴）\n\n<div align=\"center\">\n\n");
                wrote_header = true;
            }
            variants.push_str(&format!("![活动构成 {} 轴]({})\n\n", spokes, url));
        }
        if wrote_header {
            variants.push_str("</div>\n\n");
        }
        if !variants.is_empty() {
            out.push_str("<details>\n<summary>📊 更多图表样式（柱状图 · 5–8 轴）</summary>\n\n");
            out.push_str(&variants);
            out.push_str("</details>\n\n");
        }

        out.push_str(&format!(
            "<details>\n<summary>📦 展开全部 {} 个项目</summary>\n\n",
            self.repos.len()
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
            out.push_str("| 项目 | 简介 | 语言 | 提交 | Stars | 大小 | 最近更新 |\n");
            out.push_str("| --- | --- | --- | ---: | ---: | ---: | --- |\n");
            let mut rows = originals;
            rows.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at).then_with(|| a.name.cmp(&b.name)));
            for r in rows {
                out.push_str(&format!(
                    "| **[{}]({})** | {} | {} | {} | {} | {} | {} |\n",
                    escape_md(&r.name),
                    r.url,
                    desc_or_dash(&r.description, 44),
                    lang_or_dash(&r.language),
                    r.commits,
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

        // Commit leaderboard
        let board = self.commit_leaderboard(10);
        if !board.is_empty() {
            out.push_str("### 🏆 提交次数排行榜\n\n");
            out.push_str("| 排名 | 项目 | 提交次数 | 语言 |\n");
            out.push_str("| ---: | --- | ---: | --- |\n");
            for (i, r) in board.iter().enumerate() {
                out.push_str(&format!(
                    "| {} | **[{}]({})** | {} | {} |\n",
                    i + 1,
                    escape_md(&r.name),
                    r.url,
                    r.commits,
                    lang_or_dash(&r.language)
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
        out.push_str("</details>\n");
        out.push_str("<!-- profile:auto-end -->\n");
        out
    }

    /// Cross-axis "activity mix" chart, mirroring GitHub's profile activity
    /// card: commits left, code review up, issues right, pull requests down.
    pub fn activity_svg(&self) -> String {
        self.activity_axes_svg(4)
    }

    /// Same chart drawn with `spokes` axes (4–8), evenly spaced clockwise from
    /// the commits axis. Extra spokes add stars / repos / followers / forks.
    pub fn activity_axes_svg(&self, spokes: usize) -> String {
        const W: i32 = 760;
        const H: i32 = 560;
        const CX: f64 = W as f64 / 2.0;
        const CY: f64 = H as f64 / 2.0;
        const AXIS: f64 = 168.0;
        const LABEL_R: f64 = 208.0;
        const GREEN: &str = "#3fb950";
        const FG: &str = "#c9d1d9";
        const MUTED: &str = "#8b949e";

        let mix = self.activity_metrics(spokes);
        let n = mix.len();
        let max = mix.iter().map(|(_, c, _)| *c).max().unwrap_or(1).max(1) as f64;

        // Unit vector for axis `i`: starts at 180° (left) and advances clockwise
        // on screen, so 4 spokes land on left / top / right / bottom.
        let unit = |i: usize| -> (f64, f64) {
            let theta = (180.0 - i as f64 * 360.0 / n as f64).to_radians();
            (theta.cos(), -theta.sin())
        };

        let mut body = String::new();
        // Full axes first.
        for i in 0..n {
            let (ux, uy) = unit(i);
            body.push_str(&format!(
                r##"<line x1="{cx:.1}" y1="{cy:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{GREEN}" stroke-width="2" opacity="0.55"/>"##,
                cx = CX,
                cy = CY,
                x2 = CX + ux * AXIS,
                y2 = CY + uy * AXIS,
                GREEN = GREEN
            ));
        }
        // Bright proportional segment + end dot + value / label.
        for (i, (label, count, pct)) in mix.iter().enumerate() {
            let (ux, uy) = unit(i);
            let len = (AXIS * (*count as f64 / max)).max(0.0);
            if len > 2.0 {
                body.push_str(&format!(
                    r##"<line x1="{cx:.1}" y1="{cy:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{GREEN}" stroke-width="5" stroke-linecap="round"/>"##,
                    cx = CX,
                    cy = CY,
                    x2 = CX + ux * len,
                    y2 = CY + uy * len,
                    GREEN = GREEN
                ));
            }
            body.push_str(&format!(
                r##"<circle cx="{x:.1}" cy="{y:.1}" r="5.5" fill="{GREEN}"/>"##,
                x = CX + ux * len,
                y = CY + uy * len,
                GREEN = GREEN
            ));

            let lx = CX + ux * LABEL_R;
            let ly = CY + uy * LABEL_R;
            let anchor = if ux > 0.35 {
                "start"
            } else if ux < -0.35 {
                "end"
            } else {
                "middle"
            };
            let (pct_y, name_y) = if uy < -0.3 {
                (ly, ly + 18.0) // top: percentage above, name below
            } else if uy > 0.3 {
                (ly - 2.0, ly + 16.0) // bottom
            } else {
                (ly - 8.0, ly + 10.0) // left / right
            };
            let pct_txt = if *pct >= 10.0 {
                format!("{:.0}%", pct)
            } else if *pct >= 0.05 {
                format!("{:.1}%", pct)
            } else {
                "0%".to_string()
            };
            body.push_str(&format!(
                r##"<text x="{x:.0}" y="{y:.0}" fill="{MUTED}" font-size="13" text-anchor="{anchor}" font-family="-apple-system,Noto Sans SC,sans-serif">{pct}</text>"##,
                x = lx, y = pct_y, anchor = anchor, MUTED = MUTED, pct = pct_txt
            ));
            body.push_str(&format!(
                r##"<text x="{x:.0}" y="{y:.0}" fill="{FG}" font-size="14" text-anchor="{anchor}" font-family="-apple-system,Noto Sans SC,sans-serif">{label}</text>"##,
                x = lx, y = name_y, anchor = anchor, FG = FG, label = xml_escape(label)
            ));
        }
        // Centre dot, drawn last so it stays on top.
        body.push_str(&format!(
            r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="5" fill="{GREEN}"/>"##,
            cx = CX, cy = CY, GREEN = GREEN
        ));

        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="活动构成">
{body}
</svg>
"##,
            W = W,
            H = H,
            body = body
        )
    }

    /// Horizontal contribution composition: one stacked bar plus a legend with
    /// absolute counts, as a companion to [`Profile::activity_svg`].
    pub fn contribution_svg(&self) -> String {
        const W: i32 = 760;
        const BAR_X: f64 = 40.0;
        const BAR_W: f64 = 680.0;
        let mix = self.activity_mix();
        let colors = ["#3fb950", "#bc8cff", "#f0883e", "#58a6ff"];

        let mut body = String::new();
        let total: i64 = mix.iter().map(|(_, c, _)| *c).sum::<i64>().max(1);
        let mut cursor = BAR_X;
        for (i, (label, count, _)) in mix.iter().enumerate() {
            let w = BAR_W * (*count as f64) / (total as f64);
            if w < 1.0 {
                continue;
            }
            body.push_str(&format!(
                r##"<rect x="{x:.1}" y="20" width="{w:.1}" height="30" fill="{color}"><title>{label} · {count}</title></rect>"##,
                x = cursor,
                w = w,
                color = colors[i % colors.len()],
                label = xml_escape(label),
                count = count
            ));
            if w > 70.0 {
                body.push_str(&format!(
                    r##"<text x="{x:.1}" y="40" fill="#0d1117" font-size="12" font-weight="bold" text-anchor="middle" font-family="-apple-system,sans-serif">{pct:.0}%</text>"##,
                    x = cursor + w / 2.0,
                    pct = count_f64(*count, total)
                ));
            }
            cursor += w;
        }
        // Legend rows: two columns.
        let y = 82i32;
        for (i, (label, count, pct)) in mix.iter().enumerate() {
            let col = (i % 2) as i32;
            let row = (i / 2) as i32;
            let x = 40 + col * 350;
            let ly = y + row * 30;
            body.push_str(&format!(
                r##"<circle cx="{cx}" cy="{cy}" r="5" fill="{color}"/>"##,
                cx = x + 5, cy = ly + 4, color = colors[i % colors.len()]
            ));
            body.push_str(&format!(
                r##"<text x="{x}" y="{ty}" fill="#c9d1d9" font-size="13" font-family="-apple-system,Noto Sans SC,sans-serif">{label}</text>"##,
                x = x + 18, ty = ly + 9, label = xml_escape(label)
            ));
            body.push_str(&format!(
                r##"<text x="{x}" y="{ty}" fill="#8b949e" font-size="12" font-family="-apple-system,sans-serif">{count} · {pct:.1}%</text>"##,
                x = x + 150, ty = ly + 9, count = count, pct = pct
            ));
        }
        let height = 82 + ((mix.len() as i32 + 1) / 2) * 30 + 6;

        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="活动构成柱状">
{body}
</svg>
"##,
            W = W,
            H = height,
            body = body
        )
    }

    /// Self-contained SVG summary card.
    ///
    /// Deliberately transparent and header-less: it sits directly on the
    /// profile page background and shows only the numbers, the language
    /// composition and a commit-count leaderboard.
    pub fn svg(&self) -> String {
        const W: i32 = 960;
        let originals = self.originals();
        let langs = self.languages();
        let commits = self.total_commits();
        let board = self.commit_leaderboard(5);
        const PANEL: &str = "rgba(22,27,34,0.55)";
        const BORDER: &str = "#30363d";
        const FG: &str = "#e6edf3";
        const MUTED: &str = "#8b949e";
        const ACCENT: &str = "#58a6ff";

        let mut body = String::new();
        let mut y = 20i32;

        // KPI row
        let cards = [
            ("仓库总数", self.repos.len().to_string(), "#58a6ff"),
            ("原创项目", originals.len().to_string(), "#3fb950"),
            ("提交次数", commits.to_string(), "#e3b341"),
            ("Stars", self.total_stars().to_string(), "#f0883e"),
            ("语言", langs.len().to_string(), "#bc8cff"),
        ];
        let cw = 168i32;
        for (i, (label, value, color)) in cards.iter().enumerate() {
            let x = 40 + i as i32 * (cw + 10);
            body.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="{cw}" height="88" rx="10" fill="{PANEL}" stroke="{BORDER}"/>"##,
                x = x, y = y, cw = cw, PANEL = PANEL, BORDER = BORDER
            ));
            body.push_str(&format!(
                r##"<text x="{cx}" y="{ty}" fill="{color}" font-size="30" font-weight="bold" text-anchor="middle" font-family="-apple-system,Segoe UI,sans-serif">{value}</text>"##,
                cx = x + cw / 2, ty = y + 46, color = color, value = value
            ));
            body.push_str(&format!(
                r##"<text x="{cx}" y="{ty}" fill="{MUTED}" font-size="12" text-anchor="middle" font-family="-apple-system,Noto Sans SC,sans-serif">{label}</text>"##,
                cx = x + cw / 2, ty = y + 70, MUTED = MUTED, label = label
            ));
        }
        y += 118;

        // Language composition
        body.push_str(&format!(
            r##"<text x="40" y="{y}" fill="{ACCENT}" font-size="15" font-weight="bold" font-family="-apple-system,Noto Sans SC,sans-serif">语言构成</text>"##,
            y = y, ACCENT = ACCENT
        ));
        y += 22;
        let total_size: i64 = langs.iter().map(|(_, _, s)| *s).sum::<i64>().max(1);
        let mut cursor = 40.0f64;
        const BAR_W: f64 = 880.0;
        for (name, _, size) in langs.iter().take(8) {
            let w = BAR_W * (*size as f64) / (total_size as f64);
            if w < 1.0 {
                continue;
            }
            body.push_str(&format!(
                r##"<rect x="{x:.1}" y="{y}" width="{w:.1}" height="26" fill="{color}"/>"##,
                x = cursor, y = y, w = w, color = lang_color(name)
            ));
            if w > 70.0 {
                body.push_str(&format!(
                    r##"<text x="{x:.1}" y="{ty}" fill="#0d1117" font-size="11" font-weight="bold" text-anchor="middle" font-family="-apple-system,Noto Sans SC,sans-serif">{pct:.0}%</text>"##,
                    x = cursor + w / 2.0,
                    ty = y + 18,
                    pct = *size as f64 / total_size as f64 * 100.0
                ));
            }
            cursor += w;
        }
        y += 34;
        // Legend
        let mut lx = 40.0f64;
        for (name, count, _) in langs.iter().take(6) {
            if lx > 720.0 {
                break;
            }
            body.push_str(&format!(
                r##"<circle cx="{cx:.0}" cy="{cy}" r="5" fill="{color}"/>"##,
                cx = lx + 5.0, cy = y + 8, color = lang_color(name)
            ));
            body.push_str(&format!(
                r##"<text x="{x:.0}" y="{ty}" fill="#c9d1d9" font-size="12" font-family="-apple-system,Noto Sans SC,sans-serif">{name} · {count}</text>"##,
                x = lx + 16.0, ty = y + 12, name = xml_escape(name), count = count
            ));
            lx += 18.0 + measure(name, 12) + 34.0 + (if *count > 0 { 20.0 } else { 0.0 });
        }
        y += 34;

        // Commit leaderboard
        body.push_str(&format!(
            r##"<text x="40" y="{y}" fill="{ACCENT}" font-size="15" font-weight="bold" font-family="-apple-system,Noto Sans SC,sans-serif">提交次数排行榜</text>"##,
            y = y, ACCENT = ACCENT
        ));
        y += 20;
        let max_commits = board.iter().map(|r| r.commits).max().unwrap_or(1).max(1) as f64;
        for r in &board {
            if r.commits <= 0 {
                continue;
            }
            let bar_w = (((r.commits as f64) / max_commits) * 540.0).max(3.0);
            body.push_str(&format!(
                r##"<text x="40" y="{ty}" fill="{FG}" font-size="13" font-family="-apple-system,Noto Sans SC,sans-serif">{name}</text>"##,
                ty = y + 12, FG = FG, name = xml_escape(&shorten(&r.name, 24))
            ));
            body.push_str(&format!(
                r##"<rect x="280" y="{y}" width="{w:.0}" height="16" rx="4" fill="{color}" fill-opacity="0.85"/>"##,
                y = y, w = bar_w, color = lang_color(&r.language)
            ));
            body.push_str(&format!(
                r##"<text x="{x:.0}" y="{ty}" fill="{MUTED}" font-size="12" font-family="-apple-system,sans-serif">{n}</text>"##,
                x = 280.0 + bar_w + 10.0, ty = y + 12, MUTED = MUTED, n = r.commits
            ));
            y += 28;
        }

        let height = y + 18;
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{h}" viewBox="0 0 {W} {h}" role="img" aria-label="仓库统计">
{body}
</svg>
"##,
            W = W,
            h = height,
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
    // Commit counts per original repository (one contributors call each). Set
    // GIT_ANALYZE_PROFILE_COMMITS=0 to skip, e.g. on a tight API budget.
    let count_commits = std::env::var("GIT_ANALYZE_PROFILE_COMMITS")
        .map(|v| v != "0")
        .unwrap_or(true);
    if count_commits {
        for r in repos.iter_mut().filter(|r| !r.is_fork) {
            r.commits = commit_count(owner, &r.name, token.as_deref());
        }
    }

    // Activity counters from GitHub search (3 requests). Failures degrade to 0
    // rather than breaking the page; skip with GIT_ANALYZE_PROFILE_ACTIVITY=0.
    let want_activity = std::env::var("GIT_ANALYZE_PROFILE_ACTIVITY")
        .map(|v| v != "0")
        .unwrap_or(true);
    let (prs, issues, reviews) = if want_activity {
        (
            search_count(&format!("author:{} type:pr", owner), token.as_deref()),
            search_count(&format!("author:{} type:issue", owner), token.as_deref()),
            search_count(&format!("reviewed-by:{} type:pr", owner), token.as_deref()),
        )
    } else {
        (0, 0, 0)
    };

    let followers = user_followers(owner, token.as_deref());

    // Stable order: most recently pushed first.
    repos.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at).then_with(|| a.name.cmp(&b.name)));
    Ok(Profile::from_repos(owner, &now_utc(), repos)
        .with_activity(prs, issues, reviews, followers))
}

/// Follower count from the user profile endpoint (0 on failure).
fn user_followers(owner: &str, token: Option<&str>) -> i64 {
    let url = format!("https://api.github.com/users/{}", owner);
    let Ok(text) = curl_get(&url, token) else { return 0 };
    let Ok(value) = json::parse(text.trim()) else { return 0 };
    value
        .get("followers")
        .and_then(|v| v.as_f64())
        .map(|v| v as i64)
        .unwrap_or(0)
}

/// `total_count` of a GitHub search query, 0 when the call fails.
fn search_count(query: &str, token: Option<&str>) -> i64 {
    let mut url = String::from("https://api.github.com/search/issues?per_page=1&q=");
    // Percent-encode the spaces and colons the qualifiers rely on.
    for b in query.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                url.push(b as char)
            }
            _ => url.push_str(&format!("%{:02X}", b)),
        }
    }
    let Ok(text) = curl_get(&url, token) else { return 0 };
    let Ok(value) = json::parse(text.trim()) else { return 0 };
    value
        .get("total_count")
        .and_then(|v| v.as_f64())
        .map(|v| v as i64)
        .unwrap_or(0)
}

/// Total commits of one repository, summed over its contributors.
///
/// Uses the contributors endpoint (one request); empty repositories and API
/// hiccups yield 0 rather than failing the whole page.
fn commit_count(owner: &str, repo: &str, token: Option<&str>) -> i64 {
    let url = format!(
        "https://api.github.com/repos/{}/{}/contributors?per_page=100&an=true",
        owner, repo
    );
    let Ok(text) = curl_get(&url, token) else { return 0 };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let Ok(value) = json::parse(trimmed) else { return 0 };
    match value.as_array() {
        Some(arr) => arr
            .iter()
            .map(|c| {
                c.get("contributions")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as i64
            })
            .sum(),
        None => 0,
    }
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
        commits: 0,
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

/// Percentage of `part` in `total`, rounded to one decimal.
fn count_f64(part: i64, total: i64) -> f64 {
    if total <= 0 { 0.0 } else { part as f64 / total as f64 * 100.0 }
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
            commits: 0,
        }
    }

    fn sample() -> Profile {
        let mut alpha = repo("alpha", "Rust", 10, 2000, "2026-12-10T00:00:00Z", false);
        alpha.commits = 120;
        let mut beta = repo("beta", "Python", 3, 500, "2026-12-01T00:00:00Z", false);
        beta.commits = 30;
        Profile::from_repos(
            "me",
            "2026-12-12",
            vec![
                alpha,
                beta,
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
    fn activity_mix_percentages() {
        let p = sample().with_activity(2, 1, 3, 7);
        let mix = p.activity_mix();
        assert_eq!(mix[0], ("Commits", 150, mix[0].2));
        assert_eq!(mix[1].1, 3); // code review
        assert_eq!(mix[2].1, 1); // issues
        assert_eq!(mix[3].1, 2); // pull requests
        let sum: f64 = mix.iter().map(|(_, _, p)| *p).sum();
        assert!((sum - 100.0).abs() < 0.6, "percentages should add up, got {}", sum);
        assert!(mix[0].2 > 90.0);
    }

    #[test]
    fn n_spoke_variants_use_expected_metrics() {
        let p = sample().with_activity(2, 1, 3, 7);
        assert_eq!(p.activity_metrics(4).len(), 4);
        assert_eq!(p.activity_metrics(5)[4].0, "Stars");
        assert_eq!(p.activity_metrics(6)[5].0, "Repositories");
        assert_eq!(p.activity_metrics(7)[6].0, "Followers");
        assert_eq!(p.activity_metrics(8)[7].0, "Forks");
        // Out-of-range requests are clamped to the available catalog.
        assert_eq!(p.activity_metrics(3).len(), 4);
        assert_eq!(p.activity_metrics(20).len(), 8);
        // Percentages always sum to ~100.
        for n in 4..=8 {
            let sum: f64 = p.activity_metrics(n).iter().map(|(_, _, pct)| *pct).sum();
            assert!((sum - 100.0).abs() < 0.6, "{} spokes sum {}", n, sum);
        }
    }

    #[test]
    fn n_spoke_svgs_render_with_their_labels() {
        let p = sample().with_activity(2, 1, 3, 7);
        for (spokes, extra) in [
            (4usize, "Pull requests"),
            (5, "Stars"),
            (6, "Repositories"),
            (7, "Followers"),
            (8, "Forks"),
        ] {
            let svg = p.activity_axes_svg(spokes);
            assert!(svg.starts_with("<svg"), "{} spokes", spokes);
            assert!(svg.trim_end().ends_with("</svg>"), "{} spokes", spokes);
            assert!(svg.contains("Commits"), "{} spokes", spokes);
            assert!(svg.contains(extra), "{} spokes missing {}", spokes, extra);
            assert!(!svg.contains("NaN"), "{} spokes", spokes);
        }
    }

    #[test]
    fn activity_and_contribution_cards_render() {
        let p = sample().with_activity(2, 1, 3, 7);
        let a = p.activity_svg();
        assert!(a.starts_with("<svg"));
        assert!(a.trim_end().ends_with("</svg>"));
        for label in ["Commits", "Code review", "Issues", "Pull requests"] {
            assert!(a.contains(label), "missing {}", label);
        }
        assert!(!a.contains("NaN"));

        let c = p.contribution_svg();
        assert!(c.starts_with("<svg"));
        assert!(c.contains("150"));
        assert!(!c.contains("NaN"));
        // Contribution sums to the same total as the cross chart.
        assert!(c.contains("150 · 96.2%"));
    }

    #[test]
    fn commit_totals_and_leaderboard() {
        let p = sample();
        assert_eq!(p.total_commits(), 150);
        let board = p.commit_leaderboard(3);
        assert_eq!(board[0].name, "alpha");
        assert_eq!(board[0].commits, 120);
        assert_eq!(board[1].name, "beta");
        // Forks and zero-commit repositories are excluded from the ranking.
        assert!(board.iter().all(|r| !r.is_fork && r.commits > 0));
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
        assert!(md.contains("**4** 个仓库"));
        assert!(md.contains("原创 3"));
        assert!(md.contains("派生 1"));
        assert!(md.contains("https://example.com/profile.svg"));
        assert!(md.contains("### 🗂️ 语言分布"));
        assert!(md.contains("<details>"));
        assert!(md.contains("展开全部 4 个项目"));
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
        // No solid page background: the card blends into the profile theme.
        assert!(!svg.contains(r#"<rect width="960""#));
        // The old title/subtitle block is gone; numbers and sections remain.
        assert!(!svg.contains("项目总览"));
        assert!(svg.contains("仓库总数"));
        assert!(svg.contains("提交次数"));
        assert!(svg.contains("提交次数排行榜"));
        assert!(!svg.contains("精选项目"));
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
