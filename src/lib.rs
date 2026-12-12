//! git-analyze-mcp library root.
//!
//! Analyse a git repository through MCP tools: commit counts, an author
//! leaderboard, and per-commit change details.

pub mod analyzer;
pub mod badges;
pub mod b64;
pub mod deps;
pub mod json;
pub mod mcp;
pub mod profile;
pub mod remote;
pub mod report;
pub mod site;
pub mod svg;

pub use analyzer::GitError;

/// Analyse a local path or a GitHub URL with the same tool interface.
pub fn analyze_any(
    repo: Option<&str>,
    top_authors: usize,
    recent: usize,
    since: Option<&str>,
    until: Option<&str>,
    rev: Option<&str>,
) -> std::result::Result<json::Json, GitError> {
    if let Some(url) = repo {
        if remote::parse_github_url(url).is_some() {
            return remote::analyze(url, top_authors, recent, rev);
        }
    }
    analyzer::analyze(repo, top_authors, recent, since, until, rev)
}
