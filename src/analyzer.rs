//! Git history analysis using only the `git` CLI (zero Rust dependencies).
//!
//! A single `git log --raw -z --numstat` pass yields, for every commit:
//!   * hash, author name / e-mail, date, subject and body
//!   * per-file status (A/M/D/R/C/T/U/X) plus added/deleted line counts
//!
//! Robustness notes:
//!   * `-z` NUL-separates raw fields, so odd paths survive intact.
//!   * A private record separator (0x1e) and field separator (0x1f) delimit
//!     commit headers. They are effectively impossible in real commit text.
//!   * File status and numstat entries are paired by path (not by position),
//!     so merge commits and binary files cannot confuse the parser.

use crate::json::{self, Json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

const RS: char = '\u{1e}'; // record start
const FS: char = '\u{1f}'; // field separator
const RE: char = '\u{1d}'; // record end
const NUL: char = '\u{0}';

const PRETTY: &str = "\u{1e}%H\u{1f}%an\u{1f}%ae\u{1f}%aI\u{1f}%s\u{1f}%b\u{1f}END\u{1d}";

#[derive(Debug, Clone)]
pub struct GitError(pub String);

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for GitError {}

type Result<T> = std::result::Result<T, GitError>;

/// Run a git command in `repo` and return decoded stdout.
pub fn run_git(repo: &Path, args: &[&str], timeout_secs: u64) -> Result<String> {
    // Build owned strings so `--pretty` with separators can be passed safely.
    let mut cmd = Command::new("git");
    cmd.arg("-c")
        .arg("core.quotePath=false")
        .arg("--no-pager")
        .arg("-C")
        .arg(repo)
        .args(args);
    let output = cmd
        .output()
        .map_err(|e| GitError(format!("failed to run git: {}", e)))?;
    // Note: std::process::Command::output has no per-call timeout; git log on a
    // local repo is fast, and callers cap result counts.
    let _ = timeout_secs;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let msg = detail
            .lines()
            .last()
            .filter(|s| !s.is_empty())
            .unwrap_or("git command failed");
        return Err(GitError(msg.to_string()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Resolve `path` to a git working tree and return its absolute path.
pub fn resolve_repo(path: Option<&str>) -> Result<PathBuf> {
    let candidate = match path {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p.trim()),
        _ => std::env::current_dir().map_err(|e| GitError(e.to_string()))?,
    };
    let candidate = if candidate.is_file() {
        candidate
            .parent()
            .unwrap_or(&candidate)
            .to_path_buf()
    } else {
        candidate
    };
    let canonical = candidate
        .canonicalize()
        .map_err(|e| GitError(format!("path does not exist: {} ({})", candidate.display(), e)))?;
    let root = run_git(&canonical, &["rev-parse", "--show-toplevel"], 10)?;
    let root = root.trim();
    if root.is_empty() {
        return Err(GitError(format!("not a git repository: {}", canonical.display())));
    }
    Ok(PathBuf::from(root))
}

/// Validate a revision/ref string by asking git to resolve it.
fn validate_ref(repo: &Path, rev: &str) -> Result<String> {
    let rev = rev.trim();
    if rev.is_empty() {
        return Err(GitError("revision must be a non-empty string".into()));
    }
    if rev.starts_with('-') {
        return Err(GitError(format!("invalid revision: {}", rev)));
    }
    // "--verify --quiet" fails silently for unknown refs.
    run_git(repo, &["rev-parse", "--verify", "--quiet", rev], 10)?;
    Ok(rev.to_string())
}

fn default_branch(repo: &Path) -> String {
    match run_git(repo, &["symbolic-ref", "--quiet", "--short", "HEAD"], 10) {
        Ok(s) => {
            let s = s.trim();
            if s.is_empty() { "HEAD".into() } else { s.to_string() }
        }
        Err(_) => "HEAD".into(),
    }
}

#[derive(Debug, Clone)]
pub struct FileChange {
    pub path: String,
    pub status: char,
    pub status_label: String,
    pub additions: i64,
    pub deletions: i64,
}

#[derive(Debug, Clone)]
pub struct Commit {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub email: String,
    pub date: String,
    pub subject: String,
    pub message: String,
    pub files: Vec<FileChange>,
    pub insertions: i64,
    pub deletions: i64,
}

impl Commit {
    fn to_json(&self) -> Json {
        let files: Vec<Json> = self.files.iter().map(|f| {
            json::object(vec![
                ("path", Json::str(&f.path)),
                ("status", Json::str(f.status.to_string())),
                ("status_label", Json::str(&f.status_label)),
                ("additions", Json::num(f.additions)),
                ("deletions", Json::num(f.deletions)),
            ])
        }).collect();
        json::object(vec![
            ("hash", Json::str(&self.hash)),
            ("short_hash", Json::str(&self.short_hash)),
            ("author", Json::str(&self.author)),
            ("email", Json::str(&self.email)),
            ("date", Json::str(&self.date)),
            ("subject", Json::str(&self.subject)),
            ("message", Json::str(&self.message)),
            ("files_changed", Json::num(self.files.len() as i64)),
            ("insertions", Json::num(self.insertions)),
            ("deletions", Json::num(self.deletions)),
            ("files", Json::Arr(files)),
        ])
    }
}

/// Parse combined `git log --raw -z --numstat` output.
///
/// With `-z --raw`, each commit is laid out as:
///   `\x1e <header fields> \x1d \n <NUL-separated raw/numstat tokens>`
/// so the file tokens follow the header inside the same `\x1e` record.
fn parse_log(raw: &str, include_files: bool) -> Vec<Commit> {
    let mut commits = Vec::new();
    for block in raw.split(RS) {
        if block.trim().is_empty() {
            continue;
        }
        let (header, body) = match block.split_once(RE) {
            Some(pair) => pair,
            None => continue,
        };
        let fields: Vec<&str> = header.split(FS).collect();
        if fields.len() < 6 {
            continue;
        }
        let (hash, author, email, date, subject, message) =
            (fields[0], fields[1], fields[2], fields[3], fields[4], fields[5]);

        let mut commit = Commit {
            hash: hash.to_string(),
            short_hash: hash.chars().take(10).collect(),
            author: author.to_string(),
            email: email.to_string(),
            date: date.to_string(),
            subject: subject.to_string(),
            message: message.trim().to_string(),
            files: Vec::new(),
            insertions: 0,
            deletions: 0,
        };

        if include_files {
            // Tokens are NUL-separated: raw header (":... STATUS"), path, then
            // numstat ("add\tdel\tpath"). Pair status and stats BY PATH.
            let tokens: Vec<&str> = body
                .split(NUL)
                .filter(|t| !t.trim().is_empty())
                .collect();
            let mut statuses: HashMap<String, (char, String)> = HashMap::new();
            let mut stats: HashMap<String, (i64, i64)> = HashMap::new();
            let mut pending: Option<(char, String)> = None;
            let mut i = 0;
            while i < tokens.len() {
                // git inserts a newline after --pretty=format: before --raw
                // output; strip leading CR/LF without touching path spaces.
                let token = tokens[i].trim_start_matches(|c| c == '\n' || c == '\r');
                if token.starts_with(':') {
                    // raw: :oldmode newmode oldsha newsha STATUS [score]
                    let parts: Vec<&str> = token.split_whitespace().collect();
                    let status_label = parts.get(4).copied().unwrap_or("M").to_string();
                    let status = status_label.chars().next().unwrap_or('M');
                    pending = Some((status, status_label));
                    i += 1;
                    continue;
                }
                if let Some((status, label)) = pending.take() {
                    statuses.insert(token.to_string(), (status, label));
                    i += 1;
                    continue;
                }
                // numstat line: "add\tdel\tpath"
                let parts: Vec<&str> = token.splitn(3, '\t').collect();
                if parts.len() == 3 {
                    let add = parts[0].parse::<i64>().unwrap_or(0);
                    let del = parts[1].parse::<i64>().unwrap_or(0);
                    stats.insert(parts[2].to_string(), (add, del));
                }
                i += 1;
            }
            for (path, (status, label)) in statuses {
                let (add, del) = stats.get(&path).copied().unwrap_or((0, 0));
                commit.insertions += add;
                commit.deletions += del;
                commit.files.push(FileChange {
                    path,
                    status,
                    status_label: label,
                    additions: add,
                    deletions: del,
                });
            }
            // Deterministic file order.
            commit.files.sort_by(|a, b| a.path.cmp(&b.path));
        }
        commits.push(commit);
    }
    commits
}

#[derive(Debug, Clone, Default)]
pub struct LogFilter<'a> {
    pub rev: Option<&'a str>,
    pub path: Option<&'a str>,
    pub author: Option<&'a str>,
    pub since: Option<&'a str>,
    pub until: Option<&'a str>,
    pub max_count: Option<usize>,
    pub skip: usize,
    pub first_parent: bool,
}

pub fn fetch_commits(repo: &Path, filter: &LogFilter<'_>, include_files: bool) -> Result<Vec<Commit>> {
    let mut args: Vec<String> = vec![
        "log".into(),
        "--no-renames".into(),
        "--raw".into(),
        "-z".into(),
        "--numstat".into(),
        format!("--pretty=format:{}", PRETTY),
    ];
    if filter.first_parent {
        args.push("--first-parent".into());
    }
    if let Some(s) = filter.since {
        args.push("--since".into());
        args.push(s.to_string());
    }
    if let Some(s) = filter.until {
        args.push("--until".into());
        args.push(s.to_string());
    }
    if let Some(a) = filter.author {
        args.push("--author".into());
        args.push(a.to_string());
    }
    if let Some(n) = filter.max_count {
        args.push(format!("--max-count={}", n));
    }
    if filter.skip > 0 {
        args.push(format!("--skip={}", filter.skip));
    }
    if let Some(r) = filter.rev {
        args.push(r.to_string());
    }
    if let Some(p) = filter.path {
        args.push("--".into());
        args.push(p.to_string());
    }
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let raw = run_git(repo, &refs, 120)?;
    Ok(parse_log(&raw, include_files))
}

fn count_refs(repo: &Path, rev: Option<&str>) -> (i64, i64) {
    let target = rev.unwrap_or("HEAD");
    let total = run_git(repo, &["rev-list", "--count", target], 30)
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let merges = run_git(repo, &["rev-list", "--merges", "--count", target], 30)
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    (total, merges)
}

fn date_range(repo: &Path, rev: Option<&str>) -> (Option<String>, Option<String>) {
    let mut args: Vec<&str> = vec!["log", "--format=%aI"];
    if let Some(r) = rev {
        args.push(r);
    }
    let dates: Vec<String> = match run_git(repo, &args, 30) {
        Ok(s) => s.lines().filter(|l| !l.trim().is_empty()).map(|s| s.to_string()).collect(),
        Err(_) => Vec::new(),
    };
    if dates.is_empty() {
        (None, None)
    } else {
        (Some(dates[dates.len() - 1].clone()), Some(dates[0].clone()))
    }
}

fn base_result(repo: &Path, rev: Option<&str>) -> Json {
    let (total, merges) = count_refs(repo, rev);
    let (first, last) = date_range(repo, rev);
    let mut obj = json::object(vec![
        ("repo", Json::str(repo.display().to_string())),
        ("name", Json::str(
            repo.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
        )),
        ("branch", Json::str(default_branch(repo))),
        ("total_commits", Json::num(total)),
        ("merges", Json::num(merges)),
        ("first", first.map(Json::str).unwrap_or(Json::Null)),
        ("last", last.map(Json::str).unwrap_or(Json::Null)),
    ]);
    if let Some(r) = rev {
        obj = json::insert(obj, "revision", Json::str(r));
    }
    obj
}

// ---------------------------------------------------------------------------
// Public tool implementations (all return Json)
// ---------------------------------------------------------------------------

pub fn repo_info(path: Option<&str>) -> Result<Json> {
    let repo = resolve_repo(path)?;
    let mut obj = base_result(&repo, None);
    let head = run_git(&repo, &["rev-parse", "--short", "HEAD"], 10)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    obj = json::insert(obj, "head", Json::str(head));
    Ok(obj)
}

pub fn count_commits(
    path: Option<&str>,
    since: Option<&str>,
    until: Option<&str>,
    author: Option<&str>,
    file_path: Option<&str>,
) -> Result<Json> {
    let repo = resolve_repo(path)?;
    let mut args: Vec<&str> = vec!["rev-list", "--count", "HEAD"];
    if let Some(s) = since {
        args.push("--since");
        args.push(s);
    }
    if let Some(s) = until {
        args.push("--until");
        args.push(s);
    }
    if let Some(a) = author {
        args.push("--author");
        args.push(a);
    }
    if let Some(p) = file_path {
        args.push("--");
        args.push(p);
    }
    let count = run_git(&repo, &args, 30)?
        .trim()
        .parse::<i64>()
        .unwrap_or(0);
    let mut obj = json::object(vec![
        ("repo", Json::str(repo.display().to_string())),
        ("commits", Json::num(count)),
    ]);
    if let Some(s) = since { obj = json::insert(obj, "since", Json::str(s)); }
    if let Some(s) = until { obj = json::insert(obj, "until", Json::str(s)); }
    if let Some(a) = author { obj = json::insert(obj, "author", Json::str(a)); }
    if let Some(p) = file_path { obj = json::insert(obj, "path", Json::str(p)); }
    Ok(obj)
}

pub fn leaderboard(
    path: Option<&str>,
    limit: usize,
    group_by_email: bool,
    since: Option<&str>,
    until: Option<&str>,
    rev: Option<&str>,
) -> Result<Json> {
    let repo = resolve_repo(path)?;
    let revision = rev.map(|r| validate_ref(&repo, r)).transpose()?;
    let mut args: Vec<&str> = vec!["log", "--format=%an%x1f%ae%x1f%aI"];
    if let Some(s) = since { args.push("--since"); args.push(s); }
    if let Some(s) = until { args.push("--until"); args.push(s); }
    if let Some(r) = revision.as_deref() { args.push(r); }
    let raw = run_git(&repo, &args, 60)?;

    #[derive(Default)]
    struct Author {
        name: String,
        emails: BTreeMap<String, ()>,
        commits: i64,
        first: String,
        last: String,
    }
    let mut authors: BTreeMap<String, Author> = BTreeMap::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split(FS).collect();
        if parts.len() < 3 { continue; }
        let (name, email, date) = (parts[0], parts[1], parts[2]);
        let key = if group_by_email {
            format!("{}|{}", name.to_lowercase(), email.to_lowercase())
        } else {
            name.to_lowercase()
        };
        let entry = authors.entry(key).or_insert_with(|| Author {
            name: name.to_string(),
            first: date.to_string(),
            last: date.to_string(),
            ..Default::default()
        });
        entry.commits += 1;
        entry.emails.insert(email.to_string(), ());
        if date < entry.first.as_str() { entry.first = date.to_string(); }
        if date > entry.last.as_str() { entry.last = date.to_string(); }
    }
    let mut ranked: Vec<(&String, &Author)> = authors.iter().collect();
    ranked.sort_by(|a, b| {
        b.1.commits.cmp(&a.1.commits)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
    });
    let total_authors = ranked.len();
    let rows: Vec<Json> = ranked.into_iter().take(limit).enumerate().map(|(i, (_, e))| {
        let emails: Vec<String> = e.emails.keys().cloned().collect();
        json::object(vec![
            ("rank", Json::num(i as i64 + 1)),
            ("name", Json::str(&e.name)),
            ("commits", Json::num(e.commits)),
            ("emails", json::string_array(&emails)),
            ("first_commit", Json::str(&e.first)),
            ("last_commit", Json::str(&e.last)),
        ])
    }).collect();
    let mut obj = json::object(vec![
        ("repo", Json::str(repo.display().to_string())),
        ("total_authors", Json::num(total_authors as i64)),
        ("grouped_by", Json::str(if group_by_email { "name+email" } else { "name" })),
        ("leaders", Json::Arr(rows)),
    ]);
    if let Some(r) = revision { obj = json::insert(obj, "revision", Json::str(r)); }
    Ok(obj)
}

pub fn recent_commits(
    path: Option<&str>,
    limit: usize,
    skip: usize,
    rev: Option<&str>,
    since: Option<&str>,
    until: Option<&str>,
    author: Option<&str>,
    file_path: Option<&str>,
    first_parent: bool,
) -> Result<Json> {
    let repo = resolve_repo(path)?;
    let revision = rev.map(|r| validate_ref(&repo, r)).transpose()?;
    let commits = fetch_commits(&repo, &LogFilter {
        rev: revision.as_deref(),
        path: file_path,
        author,
        since,
        until,
        max_count: Some(limit),
        skip,
        first_parent,
    }, true)?;
    let items: Vec<Json> = commits.iter().map(|c| c.to_json()).collect();
    Ok(json::object(vec![
        ("repo", Json::str(repo.display().to_string())),
        ("count", Json::num(items.len() as i64)),
        ("offset", Json::num(skip as i64)),
        ("commits", Json::Arr(items)),
    ]))
}

pub fn commit_detail(hash_or_ref: &str, path: Option<&str>) -> Result<Json> {
    if hash_or_ref.trim().is_empty() {
        return Err(GitError("hash_or_ref must be a non-empty string".into()));
    }
    let repo = resolve_repo(path)?;
    let ref_name = validate_ref(&repo, hash_or_ref)?;
    let commits = fetch_commits(&repo, &LogFilter {
        rev: Some(&ref_name),
        max_count: Some(1),
        ..Default::default()
    }, true)?;
    let commit = commits.into_iter().next()
        .ok_or_else(|| GitError(format!("no commit found for: {}", hash_or_ref)))?;
    let parents: Vec<String> = run_git(&repo, &["rev-list", "--parents", "-n", "1", &ref_name], 10)
        .map(|s| s.split_whitespace().skip(1).map(|x| x.to_string()).collect())
        .unwrap_or_default();
    let is_merge = parents.len() > 1;
    let mut obj = commit.to_json();
    obj = json::insert(obj, "parents", json::string_array(&parents));
    obj = json::insert(obj, "is_merge", Json::Bool(is_merge));
    Ok(obj)
}

pub fn file_changes(
    path: Option<&str>,
    file_path: Option<&str>,
    limit: usize,
    since: Option<&str>,
    until: Option<&str>,
    rev: Option<&str>,
) -> Result<Json> {
    let repo = resolve_repo(path)?;
    let revision = rev.map(|r| validate_ref(&repo, r)).transpose()?;
    let commits = fetch_commits(&repo, &LogFilter {
        rev: revision.as_deref(),
        path: file_path,
        since,
        until,
        max_count: Some(limit),
        ..Default::default()
    }, true)?;

    #[derive(Default)]
    struct FileAgg {
        changes: i64,
        additions: i64,
        deletions: i64,
        authors: BTreeMap<String, ()>,
        statuses: BTreeMap<String, ()>,
    }
    let mut files: BTreeMap<String, FileAgg> = BTreeMap::new();
    for commit in &commits {
        for f in &commit.files {
            let entry = files.entry(f.path.clone()).or_default();
            entry.changes += 1;
            entry.additions += f.additions;
            entry.deletions += f.deletions;
            entry.authors.insert(commit.author.clone(), ());
            entry.statuses.insert(f.status.to_string(), ());
        }
    }
    let mut ranked: Vec<(&String, &FileAgg)> = files.iter().collect();
    ranked.sort_by(|a, b| b.1.changes.cmp(&a.1.changes).then_with(|| a.0.cmp(b.0)));
    let rows: Vec<Json> = ranked.into_iter().take(limit).map(|(path, e)| {
        json::object(vec![
            ("path", Json::str(path)),
            ("changes", Json::num(e.changes)),
            ("additions", Json::num(e.additions)),
            ("deletions", Json::num(e.deletions)),
            ("authors", json::string_array(&e.authors.keys().cloned().collect::<Vec<_>>())),
            ("statuses", json::string_array(&e.statuses.keys().cloned().collect::<Vec<_>>())),
        ])
    }).collect();
    Ok(json::object(vec![
        ("repo", Json::str(repo.display().to_string())),
        ("commits_analyzed", Json::num(commits.len() as i64)),
        ("files", Json::Arr(rows)),
    ]))
}

pub fn analyze(
    path: Option<&str>,
    top_authors: usize,
    recent: usize,
    since: Option<&str>,
    until: Option<&str>,
    rev: Option<&str>,
) -> Result<Json> {
    let repo = resolve_repo(path)?;
    let revision = rev.map(|r| validate_ref(&repo, r)).transpose()?;
    let mut obj = base_result(&repo, revision.as_deref());
    let head = run_git(&repo, &["rev-parse", "--short", "HEAD"], 10)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    obj = json::insert(obj, "head", Json::str(head));
    if let Some(s) = since { obj = json::insert(obj, "since", Json::str(s)); }
    if let Some(s) = until { obj = json::insert(obj, "until", Json::str(s)); }

    let leaders = leaderboard(Some(repo.to_str().unwrap_or("")), top_authors, false, since, until, revision.as_deref())?
        .get("leaders").cloned().unwrap_or(Json::Arr(vec![]));
    let commits = recent_commits(Some(repo.to_str().unwrap_or("")), recent, 0, revision.as_deref(), since, until, None, None, false)?
        .get("commits").cloned().unwrap_or(Json::Arr(vec![]));
    obj = json::insert(obj, "leaderboard", leaders);
    obj = json::insert(obj, "recent_commits", commits);
    Ok(obj)
}
