//! MCP server exposing git analysis tools over JSON-RPC 2.0.
//!
//! Two transports:
//!   * stdio — spawn via any MCP host (Claude Desktop, Cline, DSH, ...)
//!   * HTTP — `GET /mcp` (SSE stream) and `POST /mcp` (JSON-RPC messages),
//!     so a link such as http://host:port/mcp can be called directly.
//!
//! Supports both the legacy initialize/tools handshake and the modern
//! stateless 2026-07-28 `_meta` protocol, matching the sibling rust-mcp crate.

use crate::analyzer;
use crate::json::{self, Json};
use crate::report;
use std::io::{self, BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SERVER_INFO: &str = r#"{"name":"git-analyze-mcp","version":"1.0.0"}"#;
const SUPPORTED: [&str; 5] = [
    "2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05",
];
const PROTOCOL_VERSION: &str = "2026-07-28";

fn capabilities() -> Json {
    json::object(vec![
        ("tools", json::object(vec![("listChanged", Json::Bool(false))])),
        ("logging", Json::obj()),
    ])
}

fn server_info() -> Json {
    json::parse(SERVER_INFO).unwrap_or(Json::obj())
}

/// Definition of one MCP tool.
struct Tool {
    name: &'static str,
    description: &'static str,
    schema: &'static str, // JSON object literal
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "repo_info",
        description: "Get git repository metadata: path, branch, HEAD, total commit count, merge count, first/last commit dates.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string","description":"Repository path (default current working directory)"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "count_commits",
        description: "Count commits, optionally filtered by since/until date, author, or file path.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"since":{"type":"string"},"until":{"type":"string"},"author":{"type":"string"},"path":{"type":"string"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "leaderboard",
        description: "Show the commit leaderboard: contributors ranked by number of commits, with their email aliases and date range.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":200},"group_by_email":{"type":"boolean"},"since":{"type":"string"},"until":{"type":"string"},"rev":{"type":"string"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "recent_commits",
        description: "List recent commits (newest first) with per-commit file changes: added/deleted lines and modified paths.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":200},"skip":{"type":"integer","minimum":0},"rev":{"type":"string"},"since":{"type":"string"},"until":{"type":"string"},"author":{"type":"string"},"path":{"type":"string"},"first_parent":{"type":"boolean"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "commit_detail",
        description: "Get full details of one commit: message, author, date, parents, and every changed file with line counts.",
        schema: r#"{"type":"object","properties":{"hash":{"type":"string","description":"Commit hash, branch, tag, or ref"},"repo":{"type":"string"}},"required":["hash"],"additionalProperties":false}"#,
    },
    Tool {
        name: "file_changes",
        description: "Aggregate file-level changes across commits: most-modified files, total insertions/deletions, and authors.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"path":{"type":"string","description":"Only include commits touching this path"},"limit":{"type":"integer","minimum":1,"maximum":200},"since":{"type":"string"},"until":{"type":"string"},"rev":{"type":"string"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "render_svg",
        description: "Render one SVG visualization for a repository analysis. Views: overview, dashboard, leaderboard, contributors, commits, files, activity, users, daily, trend, heatmap, weekday, hourly, cumulative, summary, deps, languages, punchcard, pulse.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"view":{"type":"string","description":"View name (default overview)"},"top_authors":{"type":"integer","minimum":1,"maximum":200},"recent":{"type":"integer","minimum":1,"maximum":200},"since":{"type":"string"},"until":{"type":"string"},"rev":{"type":"string"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "repo_badges",
        description: "Generate shields-style README badges (SVG) for a repository: commits, contributors, stars, forks, issues, size, languages, license, updated.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"metrics":{"type":"array","items":{"type":"string"},"description":"Metric ids to render; omit for all available"},"top_authors":{"type":"integer","minimum":1,"maximum":200},"since":{"type":"string"},"until":{"type":"string"},"rev":{"type":"string"}},"additionalProperties":false}"#,
    },
    Tool {
        name: "analyze",
        description: "One-shot full analysis: repo metadata, commit counts, author leaderboard and recent commits with changes. This is the main tool to call when asked to analyse a repository.",
        schema: r#"{"type":"object","properties":{"repo":{"type":"string"},"top_authors":{"type":"integer","minimum":1,"maximum":200},"recent":{"type":"integer","minimum":1,"maximum":200},"since":{"type":"string"},"until":{"type":"string"},"rev":{"type":"string"}},"additionalProperties":false}"#,
    },
];

fn tools_list() -> Json {
    let tools: Vec<Json> = TOOLS.iter().map(|t| {
        json::object(vec![
            ("name", Json::str(t.name)),
            ("description", Json::str(t.description)),
            ("inputSchema", json::parse(t.schema).unwrap_or(Json::obj())),
        ])
    }).collect();
    json::object(vec![("tools", Json::Arr(tools))])
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

fn arg_str<'a>(args: &'a Json, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

fn arg_i64(args: &Json, key: &str, default: i64) -> i64 {
    args.get(key).and_then(|v| v.as_f64()).map(|n| n as i64).unwrap_or(default)
}

fn arg_bool(args: &Json, key: &str, default: bool) -> bool {
    args.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

/// Reject unexpected argument names, mirroring `additionalProperties: false`.
fn validate_args(name: &str, args: &Json) -> std::result::Result<(), String> {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or("unknown tool")?;
    let schema = json::parse(tool.schema).unwrap_or(Json::obj());
    let props = schema.get("properties").and_then(|v| v.as_object());
    if let Some(props) = props {
        if let Some(obj) = args.as_object() {
            for key in obj.keys() {
                if !props.contains_key(key) {
                    return Err(format!("unexpected argument: {}", key));
                }
            }
        }
    }
    if let Some(required) = schema.get("required").and_then(|v| v.as_array()) {
        for r in required {
            if let Some(key) = r.as_str() {
                if args.get(key).is_none() {
                    return Err(format!("missing required argument: {}", key));
                }
            }
        }
    }
    Ok(())
}

fn bounded(args: &Json, key: &str, default: i64, min: i64, max: i64) -> i64 {
    arg_i64(args, key, default).clamp(min, max)
}

// ---------------------------------------------------------------------------
// Tool dispatch
// ---------------------------------------------------------------------------

fn call_tool(name: &str, args: &Json) -> std::result::Result<Json, String> {
    validate_args(name, args)?;
    let repo = arg_str(args, "repo");
    let result = match name {
        "repo_info" => analyzer::repo_info(repo),
        "count_commits" => analyzer::count_commits(
            repo,
            arg_str(args, "since"),
            arg_str(args, "until"),
            arg_str(args, "author"),
            arg_str(args, "path"),
        ),
        "leaderboard" => analyzer::leaderboard(
            repo,
            bounded(args, "limit", 20, 1, 200) as usize,
            arg_bool(args, "group_by_email", false),
            arg_str(args, "since"),
            arg_str(args, "until"),
            arg_str(args, "rev"),
        ),
        "recent_commits" => analyzer::recent_commits(
            repo,
            bounded(args, "limit", 20, 1, 200) as usize,
            bounded(args, "skip", 0, 0, 1_000_000) as usize,
            arg_str(args, "rev"),
            arg_str(args, "since"),
            arg_str(args, "until"),
            arg_str(args, "author"),
            arg_str(args, "path"),
            arg_bool(args, "first_parent", false),
        ),
        "commit_detail" => {
            let hash = arg_str(args, "hash").ok_or("missing required argument: hash")?;
            analyzer::commit_detail(hash, repo)
        }
        "file_changes" => analyzer::file_changes(
            repo,
            arg_str(args, "path"),
            bounded(args, "limit", 20, 1, 200) as usize,
            arg_str(args, "since"),
            arg_str(args, "until"),
            arg_str(args, "rev"),
        ),
        "analyze" => crate::analyze_any(
            repo,
            bounded(args, "top_authors", 10, 1, 200) as usize,
            bounded(args, "recent", 10, 1, 200) as usize,
            arg_str(args, "since"),
            arg_str(args, "until"),
            arg_str(args, "rev"),
        ),
        "render_svg" => {
            let view = arg_str(args, "view");
            crate::analyze_any(
                repo,
                bounded(args, "top_authors", 10, 1, 200) as usize,
                bounded(args, "recent", 10, 1, 200) as usize,
                arg_str(args, "since"),
                arg_str(args, "until"),
                arg_str(args, "rev"),
            )
            .map(|value| {
                let view = view.unwrap_or("").trim();
                let view = if view.is_empty() { "overview" } else { view };
                let svg = crate::svg::render_view(&value, view);
                json::object(vec![
                    ("view", Json::str(view)),
                    ("svg", Json::str(&svg)),
                    ("bytes", Json::num(svg.len() as i64)),
                ])
            })
        }
        "repo_badges" => {
            crate::analyze_any(
                repo,
                bounded(args, "top_authors", 10, 1, 200) as usize,
                bounded(args, "recent", 10, 1, 200) as usize,
                arg_str(args, "since"),
                arg_str(args, "until"),
                arg_str(args, "rev"),
            )
            .map(|value| {
                let wanted: Vec<String> = args
                    .get("metrics")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                let pairs: Vec<(String, String)> = if wanted.is_empty() {
                    crate::badges::all(&value)
                } else {
                    wanted.iter().filter_map(|m| {
                        crate::badges::one(&value, m).map(|svg| (format!("{}.svg", m), svg))
                    }).collect()
                };
                let items: Vec<Json> = pairs.into_iter().map(|(name, svg)| {
                    json::object(vec![
                        ("metric", Json::str(name.trim_end_matches(".svg"))),
                        ("file", Json::str(&name)),
                        ("svg", Json::str(&svg)),
                    ])
                }).collect();
                json::object(vec![("badges", Json::Arr(items))])
            })
        }
        _ => return Err(format!("unknown tool: {}", name)),
    };
    result.map_err(|e| e.0)
}

// ---------------------------------------------------------------------------
// JSON-RPC dispatch
// ---------------------------------------------------------------------------

fn ok(id: &Json, result: Json, modern: bool) -> Json {
    let result = if modern {
        json::insert(result, "resultType", Json::str("complete"))
    } else {
        result
    };
    json::object(vec![
        ("jsonrpc", Json::str("2.0")),
        ("id", id.clone()),
        ("result", result),
    ])
}

fn err(id: &Json, code: i64, message: &str, data: Option<Json>) -> Json {
    let mut error = json::object(vec![
        ("code", Json::num(code)),
        ("message", Json::str(message)),
    ]);
    if let Some(d) = data {
        error = json::insert(error, "data", d);
    }
    json::object(vec![
        ("jsonrpc", Json::str("2.0")),
        ("id", id.clone()),
        ("error", error),
    ])
}

/// Handle one parsed request; `None` means no response (notification).
pub fn handle(msg: &Json) -> Option<Json> {
    if msg.as_object().is_none() || msg.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        return Some(err(&Json::Null, -32600, "Invalid Request", None));
    }
    if msg.get("result").is_some() || msg.get("error").is_some() {
        return None; // a response to a server request
    }
    let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id = msg.get("id").cloned().unwrap_or(Json::Null);
    let has_id = msg.get("id").is_some();
    let params = msg.get("params").cloned().unwrap_or_else(Json::obj);
    if params.as_object().is_none() {
        return Some(err(&id, -32602, "Invalid params", None));
    }
    let meta = params.get("_meta").cloned().unwrap_or_else(Json::obj);
    let requested_version = meta
        .get("io.modelcontextprotocol/protocolVersion")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let modern = requested_version.is_some();
    if let Some(ref v) = requested_version {
        if method != "initialize" && !SUPPORTED.contains(&v.as_str()) {
            let supported: Vec<String> = SUPPORTED.iter().map(|s| s.to_string()).collect();
            let data = json::object(vec![
                ("supported", json::string_array(&supported)),
                ("requested", Json::str(v)),
            ]);
            return Some(err(&id, -32022, "Unsupported protocol version", Some(data)));
        }
    }

    let result = match method.as_str() {
        "initialize" => {
            let requested = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("");
            let version = if SUPPORTED.contains(&requested) && requested != PROTOCOL_VERSION {
                requested
            } else {
                PROTOCOL_VERSION
            };
            let mut r = json::object(vec![
                ("protocolVersion", Json::str(version)),
                ("capabilities", capabilities()),
                ("serverInfo", server_info()),
                ("instructions", Json::str(
                    "Git repository analysis: commit counts, author leaderboard, and per-commit changes. Call the 'analyze' tool for a full report."
                )),
            ]);
            if modern {
                r = json::insert(r, "resultType", Json::str("complete"));
            }
            ok(&id, r, false)
        }
        "server/discover" => {
            let supported: Vec<String> = SUPPORTED.iter().map(|s| s.to_string()).collect();
            let mut r = json::object(vec![
                ("supportedVersions", json::string_array(&supported)),
                ("capabilities", capabilities()),
                ("_meta", json::object(vec![
                    ("io.modelcontextprotocol/serverInfo", server_info()),
                ])),
                ("instructions", Json::str("Git repository analysis via MCP tools.")),
                ("ttlMs", Json::num(3_600_000)),
                ("cacheScope", Json::str("public")),
            ]);
            r = json::insert(r, "resultType", Json::str("complete"));
            ok(&id, r, false)
        }
        "notifications/initialized" => return None,
        "ping" => ok(&id, Json::obj(), modern),
        "tools/list" => ok(&id, tools_list(), modern),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or_else(Json::obj);
            if arguments.as_object().is_none() {
                return Some(err(&id, -32602, "Invalid params", None));
            }
            let (text, is_error) = match call_tool(name, &arguments) {
                Ok(value) => (json::to_string(&value), false),
                Err(message) => (json::to_string(&json::object(vec![
                    ("error", Json::str(&message)),
                ])), true),
            };
            let r = json::object(vec![
                ("content", Json::Arr(vec![json::object(vec![
                    ("type", Json::str("text")),
                    ("text", Json::str(&text)),
                ])])),
                ("isError", Json::Bool(is_error)),
            ]);
            ok(&id, r, modern)
        }
        "logging/setLevel" => ok(&id, Json::obj(), modern),
        "resources/list" => ok(&id, json::object(vec![("resources", Json::Arr(vec![]))]), modern),
        "prompts/list" => ok(&id, json::object(vec![("prompts", Json::Arr(vec![]))]), modern),
        m if m.starts_with("notifications/") => return None,
        _ => {
            if !has_id {
                return None;
            }
            err(&id, -32601, &format!("Method not found: {}", method), None)
        }
    };
    Some(result)
}

/// Handle a raw line of JSON-RPC; returns the response line if any.
pub fn handle_line(line: &str) -> Option<String> {
    let msg = match json::parse(line) {
        Ok(m) => m,
        Err(e) => return Some(json::to_string(&err(&Json::Null, -32700, &format!("Parse error: {}", e), None))),
    };
    if let Json::Arr(_) = msg {
        return Some(json::to_string(&err(&Json::Null, -32600,
            "Invalid Request: batching not supported", None)));
    }
    handle(&msg).map(|r| json::to_string(&r))
}

// ---------------------------------------------------------------------------
// stdio transport
// ---------------------------------------------------------------------------

pub fn run_stdio() {
    eprintln!("git-analyze-mcp stdio server started");
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("stdin error: {}", e);
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        if line.len() > (1 << 20) {
            eprintln!("oversized line dropped");
            continue;
        }
        if let Some(response) = handle_line(&line) {
            let _ = writeln!(out, "{}", response);
            let _ = out.flush();
        }
    }
}

// ---------------------------------------------------------------------------
// HTTP transport (GET /mcp SSE + POST /mcp JSON-RPC)
// ---------------------------------------------------------------------------

fn http_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n",
        status, content_type, body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn serve_client(mut stream: TcpStream) {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    let mut buf = Vec::new();
    let mut temp = [0u8; 8192];
    let (request_line, rest) = loop {
        match stream.read(&mut temp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&temp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..pos]).into_owned();
                    let line = head.lines().next().unwrap_or("").to_string();
                    let remaining = buf[pos + 4..].to_vec();
                    break (line, remaining);
                }
            }
            Err(_) => return,
        }
    };
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        http_response(&mut stream, "400 Bad Request", "text/plain", b"bad request");
        return;
    }
    let (method, path) = (parts[0], parts[1]);
    // Direct-link endpoints: call in a browser/Markdown link, no JSON-RPC needed.
    //   GET /analyze?repo=...&recent=...   -> JSON
    //   GET /report?repo=...&recent=...    -> Markdown
    if method == "GET" && (path.starts_with("/analyze") || path.starts_with("/report") || path.starts_with("/svg")) {
        let is_svg = path.starts_with("/svg");
        let is_report = path.starts_with("/report");
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let params = report::query_pairs(query);
        let get = |key: &str| params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let repo = get("repo").unwrap_or("");
        let recent = get("recent").and_then(|v| v.parse::<usize>().ok()).unwrap_or(10).clamp(1, 200);
        let top_authors = get("top_authors").and_then(|v| v.parse::<usize>().ok()).unwrap_or(10).clamp(1, 200);
        let since = get("since");
        let until = get("until");
        let rev = get("rev");
        let result = crate::analyze_any(
            if repo.is_empty() { None } else { Some(repo) },
            top_authors, recent, since, until, rev,
        );
        match result {
            Ok(value) => {
                let body = if is_svg {
                    let view = get("view").unwrap_or("overview");
                    crate::svg::render_view(&value, view).into_bytes()
                } else if is_report {
                    report::markdown(&value).into_bytes()
                } else {
                    json::to_string(&value).into_bytes()
                };
                let ctype = if is_svg {
                    "image/svg+xml; charset=utf-8"
                } else if is_report {
                    "text/markdown; charset=utf-8"
                } else {
                    "application/json; charset=utf-8"
                };
                http_response(&mut stream, "200 OK", ctype, &body);
            }
            Err(e) => {
                let body = format!("error: {}", e);
                http_response(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", body.as_bytes());
            }
        }
        return;
    }
    if method == "GET" && path.starts_with("/mcp") {
        serve_sse_stream(stream, rest);
        return;
    }
    if method == "POST" && path.starts_with("/mcp") {
        let mut body = rest;
        // Read any remaining bytes implied by Content-Length.
        let head_end = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4).unwrap_or(buf.len());
        let head = String::from_utf8_lossy(&buf[..head_end]).to_lowercase();
        let content_length = head.lines().find_map(|l| {
            l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())
        }).unwrap_or(0);
        while body.len() < content_length {
            match stream.read(&mut temp) {
                Ok(0) => break,
                Ok(n) => body.extend_from_slice(&temp[..n]),
                Err(_) => break,
            }
        }
        let text = String::from_utf8_lossy(&body);
        let response = handle_line(text.trim()).unwrap_or_else(|| String::from("{}"));
        http_response(&mut stream, "200 OK", "application/json", response.as_bytes());
        return;
    }
    if method == "GET" && (path == "/" || path == "/health") {
        let body = br#"{"status":"ok","server":"git-analyze-mcp","endpoints":["GET /analyze?repo=... (JSON)","GET /report?repo=... (Markdown)","GET /mcp (SSE)","POST /mcp (JSON-RPC)"]}"#;
        http_response(&mut stream, "200 OK", "application/json", body);
        return;
    }
    if method == "OPTIONS" {
        http_response(&mut stream, "204 No Content", "text/plain", b"");
        return;
    }
    http_response(&mut stream, "404 Not Found", "text/plain", b"not found");
}

fn serve_sse_stream(mut stream: TcpStream, _initial: Vec<u8>) {
    let header = concat!(
        "HTTP/1.1 200 OK\r\n",
        "Content-Type: text/event-stream\r\n",
        "Cache-Control: no-cache\r\n",
        "Access-Control-Allow-Origin: *\r\n",
        "Connection: close\r\n\r\n",
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    let _ = stream.flush();
    let endpoint = b"event: endpoint\ndata: /mcp\n\n";
    if stream.write_all(endpoint).is_err() {
        return;
    }
    let _ = stream.flush();
    stream.set_read_timeout(Some(Duration::from_millis(500))).ok();
    let mut buf = [0u8; 1];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(ref e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                if stream.write_all(b": ping\n\n").is_err() {
                    break;
                }
                let _ = stream.flush();
            }
            Err(_) => break,
        }
    }
}

pub fn run_http(host: &str, port: u16) {
    let addr = format!("{}:{}", host, port);
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("failed to bind {}: {}", addr, e);
            std::process::exit(1);
        }
    };
    eprintln!("git-analyze-mcp HTTP server on http://{}", addr);
    eprintln!("  JSON link:     http://{}/analyze?repo=/path/to/repo", addr);
    eprintln!("  Markdown link: http://{}/report?repo=/path/to/repo", addr);
    eprintln!("  MCP:           http://{}/mcp", addr);
    let _ = Arc::new(Mutex::new(())); // keep std sync in use for future state
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                std::thread::spawn(move || serve_client(s));
            }
            Err(e) => eprintln!("connection error: {}", e),
        }
    }
}
