//! Integration tests for git-analyze-mcp.
//!
//! Run: cargo test

use git_analyze_mcp::{analyzer, json, mcp};

const REPO: &str = "/root/test/monthzifang";

fn has_repo() -> bool {
    std::path::Path::new(REPO).join(".git").exists()
}

#[test]
fn json_roundtrip() {
    let v = json::parse(r#"{"a":1,"b":[true,false,null,"x"],"c":{"d":2.5}}"#).unwrap();
    let s = json::to_string(&v);
    let v2 = json::parse(&s).unwrap();
    assert_eq!(v, v2);
}

#[test]
fn mcp_initialize_and_tools() {
    let init = json::parse(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#).unwrap();
    let resp = mcp::handle(&init).unwrap();
    assert_eq!(resp.get("result").unwrap().get("protocolVersion").unwrap().as_str(), Some("2025-06-18"));

    let list = json::parse(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
    let resp = mcp::handle(&list).unwrap();
    let tools = resp.get("result").unwrap().get("tools").unwrap().as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t.get("name").unwrap().as_str().unwrap()).collect();
    assert!(names.contains(&"analyze"));
    assert!(names.contains(&"leaderboard"));
    assert!(names.contains(&"commit_detail"));
    for t in tools {
        assert_eq!(t.get("inputSchema").unwrap().get("type").unwrap().as_str(), Some("object"));
    }
}

#[test]
fn mcp_unsupported_version() {
    let msg = json::parse(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1999-01-01"}}}"#).unwrap();
    let resp = mcp::handle(&msg).unwrap();
    assert_eq!(resp.get("error").unwrap().get("code").unwrap().as_f64(), Some(-32022.0));
}

#[test]
fn mcp_notification_no_response() {
    let msg = json::parse(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap();
    assert!(mcp::handle(&msg).is_none());
}

#[test]
fn mcp_tool_validation() {
    let msg = json::parse(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"commit_detail","arguments":{}}}"#).unwrap();
    let resp = mcp::handle(&msg).unwrap();
    let result = resp.get("result").unwrap();
    assert_eq!(result.get("isError").unwrap().as_bool(), Some(true));
}

#[test]
fn analyze_sample_repo() {
    if !has_repo() { return; }
    let result = analyzer::analyze(Some(REPO), 10, 5, None, None, None).unwrap();
    assert_eq!(result.get("total_commits").unwrap().as_f64(), Some(23.0));
    let leaders = result.get("leaderboard").unwrap().as_array().unwrap();
    assert!(!leaders.is_empty());
    let commits = result.get("recent_commits").unwrap().as_array().unwrap();
    assert_eq!(commits.len(), 5);
    let first = &commits[0];
    assert!(first.get("files").unwrap().as_array().unwrap().len() > 0);
    assert_eq!(first.get("short_hash").unwrap().as_str().unwrap().len(), 10);
}

#[test]
fn leaderboard_counts_match_repo() {
    if !has_repo() { return; }
    let lb = analyzer::leaderboard(Some(REPO), 20, false, None, None, None).unwrap();
    let total: i64 = lb.get("leaders").unwrap().as_array().unwrap()
        .iter().map(|e| e.get("commits").unwrap().as_f64().unwrap() as i64).sum();
    assert_eq!(total, 23);
}

#[test]
fn commit_detail_has_files() {
    if !has_repo() { return; }
    let commits = analyzer::recent_commits(Some(REPO), 1, 0, None, None, None, None, None, false).unwrap();
    let hash = commits.get("commits").unwrap().as_array().unwrap()[0]
        .get("hash").unwrap().as_str().unwrap().to_string();
    let detail = analyzer::commit_detail(&hash, Some(REPO)).unwrap();
    assert_eq!(detail.get("hash").unwrap().as_str(), Some(hash.as_str()));
    assert!(detail.get("files").unwrap().as_array().unwrap().len() > 0);
    assert_eq!(detail.get("is_merge").unwrap().as_bool(), Some(false));
}

#[test]
fn invalid_repo_errors() {
    assert!(analyzer::repo_info(Some("/definitely/not/a/repo")).is_err());
}

#[test]
fn markdown_report_contains_sections() {
    if !has_repo() { return; }
    let result = analyzer::analyze(Some(REPO), 10, 2, None, None, None).unwrap();
    let md = git_analyze_mcp::report::markdown(&result);
    assert!(md.contains("Git 仓库分析报告"));
    assert!(md.contains("## 提交榜"));
    assert!(md.contains("## 每次提交更新了什么"));
    assert!(md.contains("MonthZifang"));
    assert!(md.contains("README.md"));
}

#[test]
fn github_url_parser() {
    use git_analyze_mcp::remote::parse_github_url;
    assert_eq!(parse_github_url("https://github.com/MonthZifang/Quelmara"),
        Some(("MonthZifang".into(), "Quelmara".into())));
    assert_eq!(parse_github_url("https://github.com/MonthZifang/Quelmara.git/"),
        Some(("MonthZifang".into(), "Quelmara".into())));
    assert_eq!(parse_github_url("git@github.com:MonthZifang/Quelmara.git"),
        Some(("MonthZifang".into(), "Quelmara".into())));
    assert!(parse_github_url("/root/test/monthzifang").is_none());
}

#[test]
fn remote_github_analyze() {
    let result = match git_analyze_mcp::remote::analyze(
        "https://github.com/MonthZifang/Quelmara", 5, 2, None,
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("skipping remote test (network/API unavailable): {}", e);
            return;
        }
    };
    assert_eq!(result.get("source").unwrap().as_str(), Some("github-api"));
    // Commit counts grow over time; only assert a sane positive value.
    assert!(result.get("total_commits").unwrap().as_f64().unwrap() > 0.0);
    let leaders = result.get("leaderboard").unwrap().as_array().unwrap();
    assert_eq!(leaders[0].get("name").unwrap().as_str(), Some("MonthZifang"));
    let commits = result.get("recent_commits").unwrap().as_array().unwrap();
    assert_eq!(commits.len(), 2);
    assert!(commits[0].get("files").unwrap().as_array().unwrap().len() > 0);
}

#[test]
fn url_decode_and_query() {
    assert_eq!(git_analyze_mcp::report::url_decode("a+b%20c"), "a b c");
    let pairs = git_analyze_mcp::report::query_pairs("repo=/tmp/a%20b&recent=5");
    assert_eq!(pairs[0], ("repo".into(), "/tmp/a b".into()));
    assert_eq!(pairs[1], ("recent".into(), "5".into()));
}

#[test]
fn base64_roundtrip_known_vectors() {
    use git_analyze_mcp::b64;
    assert_eq!(b64::encode(b""), "");
    assert_eq!(b64::encode(b"f"), "Zg==");
    assert_eq!(b64::encode(b"fo"), "Zm8=");
    assert_eq!(b64::encode(b"foo"), "Zm9v");
    assert_eq!(b64::encode(b"foob"), "Zm9vYg==");
    assert_eq!(b64::encode(b"fooba"), "Zm9vYmE=");
    assert_eq!(b64::encode(b"foobar"), "Zm9vYmFy");
}

#[test]
fn every_view_renders_valid_svg() {
    // Build a small synthetic analysis so this test needs no network.
    let analysis = git_analyze_mcp::json::parse(r#"{
      "repo":"demo","name":"demo","branch":"main","total_commits":42,
      "leaderboard":[{"rank":1,"name":"alice","commits":42}],
      "recent_commits":[{"hash":"abc","short_hash":"abcdef1234","author":"alice",
        "date":"2026-01-02T03:04:05Z","subject":"feat: demo","insertions":10,"deletions":2,
        "files_changed":1,"files":[{"path":"a.rs","status":"M","status_label":"modified",
        "additions":10,"deletions":2}]}],
      "contributors":[{"login":"alice","contributions":42,"percent":100.0}],
      "daily_activity":[{"date":"2026-01-01","commits":5,"top_author":"alice","authors":1},
                        {"date":"2026-01-02","commits":7,"top_author":"alice","authors":1}],
      "weekday_activity":[{"day":"Mon","commits":12}],
      "hourly_activity":[{"hour":3,"commits":12}],
      "monthly_activity":[{"month":"2026-01","commits":12}],
      "commit_types":[{"type":"feat","count":1}],
      "top_files":[{"path":"a.rs","changes":1,"additions":10,"deletions":2}]
    }"#).unwrap();
    let mut count = 0;
    for view in git_analyze_mcp::svg::VIEWS {
        let svg = git_analyze_mcp::svg::render_view(&analysis, view);
        assert!(svg.starts_with("<svg"), "{} must start with <svg", view);
        assert!(svg.trim_end().ends_with("</svg>"), "{} must close", view);
        assert!(svg.contains("demo"), "{} must include repo name", view);
        assert!(!svg.contains("NaN"), "{} must not contain NaN", view);
        count += 1;
    }
    assert!(count >= 15, "expected at least 15 views, got {}", count);
}

#[test]
fn unknown_view_falls_back_to_overview() {
    let analysis = git_analyze_mcp::json::parse(r#"{"name":"x","total_commits":1}"#).unwrap();
    let a = git_analyze_mcp::svg::render_view(&analysis, "does-not-exist");
    let b = git_analyze_mcp::svg::render_view(&analysis, "overview");
    assert_eq!(a, b);
}

#[test]
fn dependency_import_parsing() {
    use git_analyze_mcp::deps;
    let q = deps::parse_imports("std/httpc.qma", "// c\nimport std.str\nimport std.url\nfn x() {}\n");
    assert_eq!(q, vec!["std.str".to_string(), "std.url".to_string()]);

    let py = deps::parse_imports("pkg/a.py", "import os, sys\nfrom pkg.b import thing\n");
    assert!(py.contains(&"os".to_string()));
    assert!(py.contains(&"sys".to_string()));
    assert!(py.contains(&"pkg.b".to_string()));

    let c = deps::parse_imports("src/a.c", "#include \"b.h\"\n#include <stdio.h>\n");
    assert_eq!(c, vec!["b.h".to_string()]);

    let js = deps::parse_imports("web/a.js", "import x from './b.js';\n");
    assert_eq!(js, vec!["./b.js".to_string()]);
}

#[test]
fn dependency_graph_edges() {
    use git_analyze_mcp::deps;
    let files = vec![
        ("std/core.qma".to_string(), "// core\n".to_string()),
        ("std/mem.qma".to_string(), "import std.core\n".to_string()),
        ("std/str.qma".to_string(), "import std.core\nimport std.mem\n".to_string()),
        ("std/unused.qma".to_string(), "".to_string()),
    ];
    let g = deps::build(&files);
    assert_eq!(g.nodes.len(), 4);
    assert_eq!(g.edges.len(), 3, "mem->core, str->core, str->mem");
    let json = deps::json_string_for_test(&g);
    assert!(json.contains("\"nodes\""));
    assert!(json.contains("\"edges\""));
}
