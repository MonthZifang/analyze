//! Remote GitHub repository analysis via the public REST API.
//!
//! Used when `repo` is an `https://github.com/owner/repo` URL. `git clone`/
//! `ls-remote` may be blocked by the network, so we use `curl` (already
//! available) with the GitHub REST API, which returns the same data:
//! repo metadata, contributor leaderboard, per-commit file changes.
//!
//! Unauthenticated rate limit: 60 requests/hour. We use ~3 + N commits.

use crate::json::{self, Json};
use crate::analyzer::GitError;
use crate::b64;
use std::collections::BTreeMap;
use std::process::Command;

type Result<T> = std::result::Result<T, GitError>;

/// Recognise a GitHub repo URL and return (owner, repo).
pub fn parse_github_url(url: &str) -> Option<(String, String)> {
    let u = url.trim().trim_end_matches('/');
    let rest = if let Some(r) = u.strip_prefix("https://github.com/") {
        r
    } else if let Some(r) = u.strip_prefix("http://github.com/") {
        r
    } else if let Some(r) = u.strip_prefix("git@github.com:") {
        r
    } else {
        return None;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 2 || parts[0].is_empty() || parts[1].is_empty() {
        return None;
    }
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if repo.is_empty() {
        return None;
    }
    Some((parts[0].to_string(), repo.to_string()))
}

/// Resolve a GitHub token: explicit env var, else the `gh` CLI login.
/// The token is read into memory only and never printed.
pub fn resolve_token() -> Option<String> {
    if let Ok(t) = std::env::var("GITHUB_TOKEN") {
        if !t.trim().is_empty() {
            return Some(t.trim().to_string());
        }
    }
    if let Ok(t) = std::env::var("GH_TOKEN") {
        if !t.trim().is_empty() {
            return Some(t.trim().to_string());
        }
    }
    let out = Command::new("gh").arg("auth").arg("token").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let t = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if t.is_empty() { None } else { Some(t) }
}

fn api_get(path: &str, token: Option<&str>) -> Result<Json> {
    let url = format!("https://api.github.com{}", path);
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("-m")
        .arg("25")
        .arg("-H")
        .arg("Accept: application/vnd.github+json")
        .arg("-H")
        .arg("User-Agent: git-analyze-mcp");
    if let Some(t) = token {
        cmd.arg("-H").arg(format!("Authorization: token {}", t));
    }
    let output = cmd.arg(&url)
        .output()
        .map_err(|e| GitError(format!("failed to run curl: {}", e)))?;
    if !output.status.success() {
        return Err(GitError(format!(
            "curl failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value = json::parse(text.trim())
        .map_err(|e| GitError(format!("invalid GitHub API response: {}", e)))?;
    if let Some(msg) = value.get("message").and_then(|v| v.as_str()) {
        if value.get("documentation_url").is_some() {
            return Err(GitError(format!("GitHub API error: {}", msg)));
        }
    }
    Ok(value)
}

/// Download a small avatar PNG/JPEG as a base64 data URL for SVG embedding.
/// Failures are silent (the caller falls back to an initial glyph).
fn avatar_data_url(url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    // GitHub avatars accept a size param; 64px keeps the SVG small.
    let small = if url.contains('?') {
        format!("{}&s=64", url)
    } else {
        format!("{}?s=64", url)
    };
    let out = Command::new("curl")
        .arg("-sS").arg("-m").arg("20").arg("-L")
        .arg("--retry").arg("2").arg("--http1.1")
        .arg("-A").arg("Mozilla/5.0")
        .arg(&small)
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > 500_000 {
        return None;
    }
    let mime = if out.stdout.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if out.stdout.starts_with(b"<svg") || out.stdout.starts_with(b"<?xml") {
        return None; // SVG avatars cannot be nested safely
    } else {
        "image/png"
    };
    Some(format!("data:{};base64,{}", mime, b64::encode(&out.stdout)))
}

fn s(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn n(v: Option<&Json>) -> i64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0) as i64
}

/// Full analysis of a remote GitHub repository.
pub fn analyze(url: &str, top_authors: usize, recent: usize, rev: Option<&str>) -> Result<Json> {
    let (owner, repo) = parse_github_url(url)
        .ok_or_else(|| GitError(format!("not a GitHub repo URL: {}", url)))?;
    let base = format!("/repos/{}/{}", owner, repo);
    let token = resolve_token();
    let token_ref = token.as_deref();
    let meta = api_get(&base, token_ref)?;
    let full_name = s(meta.get("full_name"));
    let branch = s(meta.get("default_branch"));
    let head = s(meta.get("pushed_at"));
    let size_kb = n(meta.get("size"));

    // Total commit count: the contributors endpoint contributions sum equals
    // the repo commit total (with `an=true` including anonymous authors).
    let contributors = api_get(&format!("{}/contributors?per_page=100&an=true", base), token_ref)?;
    let mut total: i64 = 0;
    let mut authors: Vec<(String, i64)> = Vec::new();
    if let Some(arr) = contributors.as_array() {
        for c in arr {
            let count = n(c.get("contributions"));
            total += count;
            let name = s(c.get("login"));
            authors.push((if name.is_empty() { "unknown".into() } else { name }, count));
        }
    }
    authors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut obj = json::object(vec![
        ("repo", Json::str(url.trim())),
        ("github", Json::str(full_name.clone())),
        ("name", Json::str(repo.clone())),
        ("branch", Json::str(if branch.is_empty() { "HEAD".into() } else { branch.clone() })),
        ("head", Json::str(head)),
        ("total_commits", Json::num(total)),
        ("size_kb", Json::num(size_kb)),
        ("source", Json::str("github-api")),
    ]);
    if let Some(r) = rev {
        obj = json::insert(obj, "revision", Json::str(r));
    }

    let leaders: Vec<Json> = authors.into_iter().take(top_authors).enumerate().map(|(i, (name, commits))| {
        json::object(vec![
            ("rank", Json::num(i as i64 + 1)),
            ("name", Json::str(&name)),
            ("commits", Json::num(commits)),
        ])
    }).collect();
    obj = json::insert(obj, "leaderboard", Json::Arr(leaders));

    // Recent commits list (without file stats).
    let rev_param = rev.map(|r| format!("&sha={}", r)).unwrap_or_default();
    let commits_url = format!("{}/commits?per_page={}{}", base, recent.min(100), rev_param);
    let commits = api_get(&commits_url, token_ref)?;
    let mut recent_rows: Vec<Json> = Vec::new();
    if let Some(arr) = commits.as_array() {
        for c in arr.iter().take(recent) {
            let sha = s(c.get("sha"));
            let commit = c.get("commit").unwrap_or(&Json::Null);
            let author = commit.get("author").unwrap_or(&Json::Null);
            let message = s(commit.get("message"));
            let subject = message.lines().next().unwrap_or("").to_string();
            let body = message.lines().skip(1).collect::<Vec<_>>().join("\n").trim().to_string();
            // Fetch per-commit files for "what changed".
            let detail = api_get(&format!("{}/commits/{}", base, sha), token_ref);
            let mut files: Vec<Json> = Vec::new();
            let mut additions: i64 = 0;
            let mut deletions: i64 = 0;
            if let Ok(detail) = detail {
                if let Some(arr) = detail.get("files").and_then(|v| v.as_array()) {
                    for f in arr {
                        let a = n(f.get("additions"));
                        let d = n(f.get("deletions"));
                        additions += a;
                        deletions += d;
                        let status = s(f.get("status"));
                        let code = match status.as_str() {
                            "added" => "A", "removed" => "D", "renamed" => "R",
                            "copied" => "C", "modified" => "M", "changed" => "T",
                            _ => "M",
                        };
                        files.push(json::object(vec![
                            ("path", Json::str(&s(f.get("filename")))),
                            ("status", Json::str(code)),
                            ("status_label", Json::str(&status)),
                            ("additions", Json::num(a)),
                            ("deletions", Json::num(d)),
                        ]));
                    }
                }
            }
            recent_rows.push(json::object(vec![
                ("hash", Json::str(&sha)),
                ("short_hash", Json::str(sha.chars().take(10).collect::<String>())),
                ("author", Json::str(&s(author.get("name")))),
                ("email", Json::str(&s(author.get("email")))),
                ("date", Json::str(&s(author.get("date")))),
                ("subject", Json::str(&subject)),
                ("message", Json::str(&body)),
                ("files_changed", Json::num(files.len() as i64)),
                ("insertions", Json::num(additions)),
                ("deletions", Json::num(deletions)),
                ("files", Json::Arr(files)),
                ("url", Json::str(&s(c.get("html_url")))),
            ]));
        }
    }
    obj = json::insert(obj, "recent_commits", Json::Arr(recent_rows.clone()));

    // ---- Enriched data for the multi-view report ----
    // Contributors with avatars, profile URLs and percentages.
    let mut contrib_rows: Vec<Json> = if let Some(arr) = contributors.as_array() {
        arr.iter().take(20).map(|c| {
            let cnt = n(c.get("contributions"));
            let avatar_url = s(c.get("avatar_url"));
            let avatar = avatar_data_url(&avatar_url).unwrap_or_default();
            json::object(vec![
                ("login", Json::str(&s(c.get("login")))),
                ("avatar_url", Json::str(&avatar_url)),
                ("avatar_data", Json::str(&avatar)),
                ("profile", Json::str(&s(c.get("html_url")))),
                ("contributions", Json::num(cnt)),
                ("percent", Json::num(if total > 0 {
                    (cnt as f64 / total as f64 * 1000.0).round() / 10.0
                } else { 0.0 })),
            ])
        }).collect()
    } else { Vec::new() };
    // Sort by contribution count descending (stable, then by name).
    contrib_rows.sort_by(|a, b| {
        n(b.get("contributions")).cmp(&n(a.get("contributions")))
            .then_with(|| s(a.get("login")).cmp(&s(b.get("login"))))
    });
    obj = json::insert(obj, "contributors", Json::Arr(contrib_rows));

    // Aggregate file stats + commit types + monthly activity from the recent
    // commits we already fetched (one extra API call per commit is avoided).
    let mut file_agg: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new(); // path -> (changes, add, del)
    let mut type_agg: BTreeMap<String, i64> = BTreeMap::new();
    let mut month_agg: BTreeMap<String, i64> = BTreeMap::new();
    let mut total_add: i64 = 0;
    let mut total_del: i64 = 0;
    for c in &recent_rows {
        let subj = s(c.get("subject")).to_lowercase();
        let kind = if subj.starts_with("merge") { "merge" }
            else if subj.starts_with("feat") || subj.contains("feat:") { "feat" }
            else if subj.starts_with("fix") || subj.contains("fix:") { "fix" }
            else if subj.starts_with("docs") || subj.contains("docs:") { "docs" }
            else if subj.starts_with("perf") || subj.contains("perf:") { "perf" }
            else if subj.starts_with("refactor") { "refactor" }
            else if subj.starts_with("test") { "test" }
            else { "other" };
        *type_agg.entry(kind.to_string()).or_insert(0) += 1;

        let date = s(c.get("date"));
        if date.len() >= 7 {
            *month_agg.entry(date[..7].to_string()).or_insert(0) += 1;
        }
        total_add += n(c.get("insertions"));
        total_del += n(c.get("deletions"));
        if let Some(files) = c.get("files").and_then(|v| v.as_array()) {
            for f in files {
                let path = s(f.get("path"));
                let e = file_agg.entry(path).or_insert((0, 0, 0));
                e.0 += 1;
                e.1 += n(f.get("additions"));
                e.2 += n(f.get("deletions"));
            }
        }
    }
    let mut files_vec: Vec<(&String, &(i64, i64, i64))> = file_agg.iter().collect();
    files_vec.sort_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| a.0.cmp(b.0)));
    let file_rows: Vec<Json> = files_vec.into_iter().take(12).map(|(path, (changes, add, del))| {
        json::object(vec![
            ("path", Json::str(path)),
            ("changes", Json::num(*changes)),
            ("additions", Json::num(*add)),
            ("deletions", Json::num(*del)),
        ])
    }).collect();
    obj = json::insert(obj, "top_files", Json::Arr(file_rows));
    obj = json::insert(obj, "total_insertions", Json::num(total_add));
    obj = json::insert(obj, "total_deletions", Json::num(total_del));

    let type_rows: Vec<Json> = {
        let mut v: Vec<(&String, &i64)> = type_agg.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        v.into_iter().map(|(k, cnt)| json::object(vec![
            ("type", Json::str(k)),
            ("count", Json::num(*cnt)),
        ])).collect()
    };
    obj = json::insert(obj, "commit_types", Json::Arr(type_rows));

    let activity_rows: Vec<Json> = {
        let mut v: Vec<(&String, &i64)> = month_agg.iter().collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        v.into_iter().map(|(m, cnt)| json::object(vec![
            ("month", Json::str(m)),
            ("commits", Json::num(*cnt)),
        ])).collect()
    };
    obj = json::insert(obj, "monthly_activity", Json::Arr(activity_rows));

    // ---- Daily activity: fetch up to 300 commits via pagination ----
    let mut day_agg: BTreeMap<String, i64> = BTreeMap::new();
    let mut day_author: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    let mut weekday_agg: BTreeMap<i64, i64> = BTreeMap::new();  // 0=Sun..6=Sat
    let mut hour_agg: BTreeMap<i64, i64> = BTreeMap::new();
    for page in 1..=3 {
        let daily_url = format!("{}/commits?per_page=100&page={}{}", base, page, rev_param);
        let daily = match api_get(&daily_url, token_ref) {
            Ok(v) => v,
            Err(_) => break,
        };
        let empty: Vec<Json> = Vec::new();
        let arr = daily.as_array().unwrap_or(&empty);
        if arr.is_empty() { break; }
        {
            for c in arr {
                let cm = c.get("commit").unwrap_or(&Json::Null);
                let au = cm.get("author").unwrap_or(&Json::Null);
                let date = s(au.get("date"));
                if date.len() >= 10 {
                    let day = date[..10].to_string();
                    *day_agg.entry(day.clone()).or_insert(0) += 1;
                    let who = cut_str(&s(au.get("name")), 20);
                    *day_author.entry(day.clone()).or_default()
                        .entry(who).or_insert(0) += 1;
                    // weekday + hour from the same timestamp (UTC)
                    if date.len() >= 19 {
                        let y = date[0..4].parse::<i64>().unwrap_or(2026);
                        let m = date[5..7].parse::<i64>().unwrap_or(1);
                        let dd = date[8..10].parse::<i64>().unwrap_or(1);
                        let hh = date[11..13].parse::<i64>().unwrap_or(12);
                        let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
                        let yy = if m < 3 { y - 1 } else { y };
                        let wd = (yy + yy/4 - yy/100 + yy/400 + t[(m-1) as usize] + dd) % 7;
                        *weekday_agg.entry(wd).or_insert(0) += 1;
                        *hour_agg.entry(hh).or_insert(0) += 1;
                    }
                }
            }
        }
        let daily_rows: Vec<Json> = {
            let mut v: Vec<(&String, &i64)> = day_agg.iter().collect();
            v.sort_by(|a, b| a.0.cmp(b.0));
            v.into_iter().map(|(d, cnt)| {
                let authors: Vec<(String, i64)> = day_author.get(d)
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), *v)).collect())
                    .unwrap_or_default();
                let top = authors.iter().max_by_key(|(_, c)| *c)
                    .map(|(k, _)| k.clone()).unwrap_or_default();
                json::object(vec![
                    ("date", Json::str(d)),
                    ("commits", Json::num(*cnt)),
                    ("top_author", Json::str(&top)),
                    ("authors", Json::num(authors.len() as i64)),
                ])
            }).collect()
        };
        obj = json::insert(obj, "daily_activity", Json::Arr(daily_rows));
    }

    // ---- Weekday & hourly distribution (from the paginated 300 commits) ----
    let wd_names = ["Sun","Mon","Tue","Wed","Thu","Fri","Sat"];
    let weekday_rows: Vec<Json> = (0..7).map(|i| json::object(vec![
        ("day", Json::str(wd_names[i as usize])),
        ("commits", Json::num(*weekday_agg.get(&i).unwrap_or(&0))),
    ])).collect();
    obj = json::insert(obj, "weekday_activity", Json::Arr(weekday_rows));

    let hour_rows: Vec<Json> = (0..24).map(|h| json::object(vec![
        ("hour", Json::num(h)),
        ("commits", Json::num(*hour_agg.get(&h).unwrap_or(&0))),
    ])).collect();
    obj = json::insert(obj, "hourly_activity", Json::Arr(hour_rows));

    // ---- Dependency graph (opt-in via GIT_ANALYZE_DEPS=1 or scope var) ----
    let scope = std::env::var("GIT_ANALYZE_DEPS_SCOPE").unwrap_or_else(|_| "std,bootstrap".to_string());
    let want_deps = std::env::var("GIT_ANALYZE_DEPS").map(|v| v != "0").unwrap_or(true);
    if want_deps && !scope.is_empty() {
        if let Some(deps) = collect_dependencies(&owner, &repo, &branch, token_ref, &scope) {
            obj = json::insert(obj, "dependencies", deps);
        }
    }

    Ok(obj)
}

/// Fetch a file's raw text via raw.githubusercontent.com (no API quota).
fn raw_get(owner: &str, repo: &str, branch: &str, path: &str) -> Option<String> {
    let url = format!(
        "https://raw.githubusercontent.com/{}/{}/{}/{}",
        owner, repo, branch, path
    );
    let out = Command::new("curl")
        .arg("-sS").arg("-m").arg("20").arg("-L")
        .arg("--retry").arg("2").arg("--http1.1")
        .arg("-A").arg("git-analyze-mcp")
        .arg(&url)
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Build the dependency graph for a remote repository.
///
/// Scope is a comma-separated list of top-level directories (default
/// `std,bootstrap`). Contents come from raw.githubusercontent.com so this
/// costs one API call (the tree) regardless of how many files are parsed.
pub fn collect_dependencies(
    owner: &str,
    repo: &str,
    branch: &str,
    token: Option<&str>,
    scope: &str,
) -> Option<Json> {
    let tree = api_get(
        &format!("/repos/{}/{}/git/trees/{}?recursive=1", owner, repo, branch),
        token,
    ).ok()?;
    let entries = tree.get("tree")?.as_array()?;

    let dirs: Vec<&str> = scope.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let allowed_ext = ["qma", "py", "rs", "c", "h", "cpp", "hpp", "go", "js", "ts"];

    let mut paths: Vec<String> = Vec::new();
    for e in entries {
        if e.get("type").and_then(|v| v.as_str()) != Some("blob") {
            continue;
        }
        let path = match e.get("path").and_then(|v| v.as_str()) {
            Some(p) => p,
            None => continue,
        };
        if !dirs.iter().any(|d| path.starts_with(&format!("{}/", d))) {
            continue;
        }
        let ext = path.rsplit('.').next().unwrap_or("");
        if !allowed_ext.contains(&ext) {
            continue;
        }
        paths.push(path.to_string());
        if paths.len() >= 120 {
            break;
        }
    }
    if paths.is_empty() {
        return None;
    }

    let mut files: Vec<(String, String)> = Vec::new();
    for p in &paths {
        if let Some(text) = raw_get(owner, repo, branch, p) {
            if text.len() <= 300_000 {
                files.push((p.clone(), text));
            }
        }
    }
    if files.is_empty() {
        return None;
    }

    let graph = crate::deps::build(&files);
    let mut out = match graph.to_json() {
        Json::Obj(m) => m,
        _ => return None,
    };
    out.insert("scope".to_string(), Json::str(scope));
    out.insert("files_scanned".to_string(), Json::num(files.len() as i64));
    Some(Json::Obj(out))
}

fn cut_str(input: &str, max: usize) -> String {
    if input.chars().count() > max {
        input.chars().take(max).collect()
    } else {
        input.to_string()
    }
}
