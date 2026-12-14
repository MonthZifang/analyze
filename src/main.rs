//! git-analyze-mcp — Git repository analyser exposed as MCP tools.
//!
//! Default mode is MCP over stdio (spawn from any MCP host):
//!     git-analyze-mcp
//!
//! HTTP mode exposes the same JSON-RPC tools over a link:
//!     git-analyze-mcp --http --port 8765 --host 0.0.0.0
//!     # GET  http://host:8765/mcp  -> SSE endpoint
//!     # POST http://host:8765/mcp  -> JSON-RPC messages
//!
//! One-shot CLI analysis without any MCP host:
//!     git-analyze-mcp --analyze --repo /path/to/repo

use git_analyze_mcp::{analyzer, json, mcp};
use git_analyze_mcp::json::Json;
use std::env;

fn print_help() {
    println!("git-analyze-mcp — analyse a git repo through MCP tools");
    println!();
    println!("Usage:");
    println!("  git-analyze-mcp                          MCP over stdio (default)");
    println!("  git-analyze-mcp --http [--host H] [--port P]");
    println!("                                           MCP over HTTP (GET /mcp SSE, POST /mcp)");
    println!("  git-analyze-mcp --analyze [--repo DIR]   Print a full repo analysis as JSON");
    println!("  git-analyze-mcp --leaderboard [--repo DIR] [--limit N]");
    println!("  git-analyze-mcp --commits [--repo DIR] [--limit N]");
    println!("  git-analyze-mcp --site                          Generate static GitHub Pages site");
    println!("  git-analyze-mcp --svg --repo URL [--recent N] [--view V]");
    println!("  git-analyze-mcp --svg --all-views DIR [--repo URL]");
    println!("                                           Render every view into DIR (one API analysis)");
    println!("  git-analyze-mcp --svg --from-json FILE --view V");
    println!("                                           Render a view from a saved analysis JSON");
    println!("  git-analyze-mcp --from-json FILE --badges DIR");
    println!("                                           Write shields-style README badges into DIR");
    println!("  git-analyze-mcp --badge METRIC [--repo URL]");
    println!("                                           Print one badge SVG (e.g. stars, commits)");
    println!("  git-analyze-mcp --deps-json FILE [--from-json ANALYSIS]");
    println!("                                           Write only the dependency graph JSON");
    println!("  git-analyze-mcp --profile OWNER [--out DIR] [--inject README.md]");
    println!("                                           Generate a GitHub profile index for OWNER");
    println!("                                           (profile.md + profile.svg, or inject a section)");
    println!();
    println!("  Views: {}", git_analyze_mcp::svg::VIEWS.join("|"));
    println!("  git-analyze-mcp --help");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut http = false;
    let mut host = "127.0.0.1".to_string();
    let mut port: u16 = 8765;
    let mut repo: Option<String> = None;
    let mut one_shot: Option<&str> = None;
    let mut limit: usize = 20;
    let mut gen_site = false;
    let mut gen_svg = false;
    let mut view = "overview".to_string();
    let mut from_json: Option<String> = None;
    let mut all_views: Option<String> = None;
    let mut deps_json: Option<String> = None;
    let mut badges_dir: Option<String> = None;
    let mut badge: Option<String> = None;
    let mut profile_owner: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut inject_readme: Option<String> = None;
    let mut svg_url: Option<String> = None;
    let mut include_self = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--http" => { http = true; i += 1; }
            "--host" if i + 1 < args.len() => { host = args[i + 1].clone(); i += 2; }
            "--port" if i + 1 < args.len() => {
                port = args[i + 1].parse().unwrap_or(8765);
                i += 2;
            }
            "--repo" if i + 1 < args.len() => { repo = Some(args[i + 1].clone()); i += 2; }
            "--limit" if i + 1 < args.len() => {
                limit = args[i + 1].parse().unwrap_or(20);
                i += 2;
            }
            "--analyze" => { one_shot = Some("analyze"); i += 1; }
            "--leaderboard" => { one_shot = Some("leaderboard"); i += 1; }
            "--commits" => { one_shot = Some("commits"); i += 1; }
            "--site" => { gen_site = true; i += 1; }
            "--svg" => { gen_svg = true; i += 1; }
            "--view" if i + 1 < args.len() => { view = args[i + 1].clone(); i += 2; }
            "--from-json" if i + 1 < args.len() => { from_json = Some(args[i + 1].clone()); i += 2; }
            "--all-views" if i + 1 < args.len() => { all_views = Some(args[i + 1].clone()); i += 2; }
            "--deps-json" if i + 1 < args.len() => { deps_json = Some(args[i + 1].clone()); i += 2; }
            "--badges" if i + 1 < args.len() => { badges_dir = Some(args[i + 1].clone()); i += 2; }
            "--badge" if i + 1 < args.len() => { badge = Some(args[i + 1].clone()); i += 2; }
            "--profile" if i + 1 < args.len() => { profile_owner = Some(args[i + 1].clone()); i += 2; }
            "--out" if i + 1 < args.len() => { out_dir = Some(args[i + 1].clone()); i += 2; }
            "--inject" if i + 1 < args.len() => { inject_readme = Some(args[i + 1].clone()); i += 2; }
            "--svg-url" if i + 1 < args.len() => { svg_url = Some(args[i + 1].clone()); i += 2; }
            "--include-profile-repo" => { include_self = true; i += 1; }
            "--help" | "-h" => { print_help(); return; }
            other => {
                eprintln!("unknown argument: {}", other);
                print_help();
                std::process::exit(1);
            }
        }
    }

    if http {
        mcp::run_http(&host, port);
        return;
    }

    if gen_site {
        for (path, content) in git_analyze_mcp::site::files() {
            if let Err(e) = std::fs::write(path, content) {
                eprintln!("failed to write {}: {}", path, e);
                std::process::exit(1);
            }
            println!("wrote {}", path);
        }
        return;
    }

    if let Some(owner) = profile_owner.as_deref() {
        let out = out_dir.clone().unwrap_or_else(|| ".".to_string());
        if let Err(e) = std::fs::create_dir_all(&out) {
            eprintln!("error: cannot create {}: {}", out, e);
            std::process::exit(1);
        }
        let prof = match git_analyze_mcp::profile::collect_with(owner, include_self) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        };
        let svg_path = std::path::Path::new(&out).join("profile.svg");
        if let Err(e) = std::fs::write(&svg_path, prof.svg()) {
            eprintln!("error: cannot write {}: {}", svg_path.display(), e);
            std::process::exit(1);
        }
        println!("wrote {}", svg_path.display());

        let mut charts: Vec<(String, String)> = vec![
            ("activity.svg".to_string(), prof.activity_svg()),
            ("contribution.svg".to_string(), prof.contribution_svg()),
        ];
        for spokes in 5..=8 {
            charts.push((
                format!("activity-{}.svg", spokes),
                prof.activity_axes_svg(spokes),
            ));
        }
        for (name, content) in charts {
            let path = std::path::Path::new(&out).join(&name);
            if let Err(e) = std::fs::write(&path, content) {
                eprintln!("error: cannot write {}: {}", path.display(), e);
                std::process::exit(1);
            }
            println!("wrote {}", path.display());
        }

        let json_path = std::path::Path::new(&out).join("profile.json");
        if let Err(e) = std::fs::write(&json_path, json::to_string(&prof.to_json())) {
            eprintln!("error: cannot write {}: {}", json_path.display(), e);
            std::process::exit(1);
        }
        println!("wrote {}", json_path.display());

        // The image is served from the owner's profile repository (owner/owner).
        // Only a repository-relative --out can be turned into a raw URL; for
        // absolute paths fall back to the conventional `assets/` directory.
        let rel = out.trim_start_matches("./").trim_end_matches('/');
        let rel_ok = !rel.is_empty()
            && !rel.starts_with('/')
            && !rel.starts_with("..")
            && !rel.contains("://");
        let image_url = svg_url.clone().unwrap_or_else(|| {
            format!(
                "https://raw.githubusercontent.com/{o}/{o}/main/{p}/profile.svg",
                o = owner,
                p = if rel_ok { rel } else { "assets" }
            )
        });
        let section = prof.markdown(&image_url);

        if let Some(readme) = inject_readme.as_deref() {
            let existing = match std::fs::read_to_string(readme) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("error: cannot read {}: {}", readme, e);
                    std::process::exit(1);
                }
            };
            let merged = git_analyze_mcp::profile::inject_section(&existing, &section);
            if merged == existing {
                println!("{} is already up to date", readme);
            } else if let Err(e) = std::fs::write(readme, merged) {
                eprintln!("error: cannot write {}: {}", readme, e);
                std::process::exit(1);
            } else {
                println!("updated {}", readme);
            }
        } else {
            let md_path = std::path::Path::new(&out).join("profile.md");
            if let Err(e) = std::fs::write(&md_path, &section) {
                eprintln!("error: cannot write {}: {}", md_path.display(), e);
                std::process::exit(1);
            }
            println!("wrote {}", md_path.display());
        }
        return;
    }

    if gen_svg || from_json.is_some() || all_views.is_some() || deps_json.is_some()
        || badges_dir.is_some() || badge.is_some() {
        // Obtain the analysis once: from a saved JSON file, or by analysing now.
        let value = if let Some(path) = from_json.as_deref() {
            match std::fs::read_to_string(path) {
                Ok(text) => match json::parse(&text) {
                    Ok(v) => v,
                    Err(e) => { eprintln!("error: invalid JSON in {}: {}", path, e); std::process::exit(1); }
                },
                Err(e) => { eprintln!("error: cannot read {}: {}", path, e); std::process::exit(1); }
            }
        } else {
            match git_analyze_mcp::analyze_any(repo.as_deref(), 10, limit.min(20), None, None, None) {
                Ok(v) => v,
                Err(e) => { eprintln!("error: {}", e); std::process::exit(1); }
            }
        };

        if let Some(metric) = badge.as_deref() {
            match git_analyze_mcp::badges::one(&value, metric) {
                Some(svg) => { print!("{}", svg); return; }
                None => { eprintln!("error: no data for badge metric '{}'", metric); std::process::exit(1); }
            }
        }

        if let Some(dir) = badges_dir.as_deref() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("error: cannot create {}: {}", dir, e);
                std::process::exit(1);
            }
            for (name, svg) in git_analyze_mcp::badges::all(&value) {
                let path = std::path::Path::new(dir).join(name);
                if let Err(e) = std::fs::write(&path, svg) {
                    eprintln!("error: cannot write {}: {}", path.display(), e);
                    std::process::exit(1);
                }
                println!("wrote {}", path.display());
            }
            return;
        }

        if let Some(path) = deps_json.as_deref() {
            let deps = value.get("dependencies").cloned().unwrap_or(Json::Null);
            if let Err(e) = std::fs::write(path, json::to_string(&deps)) {
                eprintln!("error: cannot write {}: {}", path, e);
                std::process::exit(1);
            }
            println!("wrote {}", path);
            return;
        }

        if let Some(dir) = all_views.as_deref() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("error: cannot create {}: {}", dir, e);
                std::process::exit(1);
            }
            for name in git_analyze_mcp::svg::VIEWS {
                let svg = git_analyze_mcp::svg::render_view(&value, name);
                let path = std::path::Path::new(dir).join(format!("{}.svg", name));
                if let Err(e) = std::fs::write(&path, svg) {
                    eprintln!("error: cannot write {}: {}", path.display(), e);
                    std::process::exit(1);
                }
                println!("wrote {}", path.display());
            }
            return;
        }

        println!("{}", git_analyze_mcp::svg::render_view(&value, &view));
        return;
    }

    if let Some(mode) = one_shot {
        let repo_ref = repo.as_deref();
        let result = match mode {
            "analyze" => git_analyze_mcp::analyze_any(repo_ref, 10, limit, None, None, None),
            "leaderboard" => analyzer::leaderboard(repo_ref, limit, false, None, None, None),
            "commits" => analyzer::recent_commits(
                repo_ref, limit, 0, None, None, None, None, None, false,
            ),
            _ => unreachable!(),
        };
        match result {
            Ok(value) => println!("{}", json::to_string(&value)),
            Err(e) => {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    mcp::run_stdio();
}
