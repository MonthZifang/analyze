//! Shields-style badges rendered from an analysis result.
//!
//! Each badge is a small self-contained SVG with two rounded halves, matching
//! the flat look of shields.io so it can sit next to other README badges.
//! Badges are cheap to render locally and need no network round-trip.

use crate::json::Json;

fn s(v: Option<&Json>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn n(v: Option<&Json>) -> i64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0) as i64
}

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

/// Rough character width for the bundled font stack (11px bold).
fn text_width(text: &str) -> i32 {
    let mut w = 0;
    for c in text.chars() {
        let cp = c as u32;
        // CJK glyphs are full-width; everything else averages ~6.1px.
        w += if (0x2E80..=0x9FFF).contains(&cp) || (0xF900..=0xFAFF).contains(&cp) {
            11
        } else {
            7
        };
    }
    w
}

fn fmt_num(v: i64) -> String {
    if v >= 1_000_000 {
        format!("{:.1}M", v as f64 / 1_000_000.0)
    } else if v >= 10_000 {
        format!("{:.1}k", v as f64 / 1_000.0)
    } else if v >= 1_000 {
        format!("{:.1}k", v as f64 / 1_000.0)
    } else {
        v.to_string()
    }
}

/// Render one badge: left label, right message, message colour.
pub fn render(label: &str, message: &str, color: &str) -> String {
    let pad = 6;
    let lw = text_width(label) + pad * 2;
    let mw = text_width(message) + pad * 2;
    let w = lw + mw;
    let h = 20;
    let lw_f = lw as f64;
    let mw_f = mw as f64;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{label}: {message}">
<linearGradient id="g" x2="0" y2="100%">
  <stop offset="0" stop-color="#bbb" stop-opacity=".1"/>
  <stop offset="1" stop-opacity=".1"/>
</linearGradient>
<clipPath id="r"><rect width="{w}" height="{h}" rx="3" fill="#fff"/></clipPath>
<g clip-path="url(#r)">
  <rect width="{lw}" height="{h}" fill="#555"/>
  <rect x="{lw}" width="{mw}" height="{h}" fill="{color}"/>
  <rect width="{w}" height="{h}" fill="url(#g)"/>
</g>
<g fill="#fff" text-anchor="middle" font-family="Verdana,DejaVu Sans,sans-serif" font-size="11">
  <text x="{lx}" y="15" fill="#010101" fill-opacity=".3">{label}</text>
  <text x="{lx}" y="14">{label}</text>
  <text x="{mx}" y="15" fill="#010101" fill-opacity=".3">{message}</text>
  <text x="{mx}" y="14">{message}</text>
</g>
</svg>
"##,
        w = w,
        h = h,
        lw = lw,
        mw = mw,
        color = color,
        label = esc(label),
        message = esc(message),
        lx = lw_f / 2.0,
        mx = lw_f + mw_f / 2.0,
    )
}

/// Metric definitions: (metric id, label, message builder, colour).
pub const METRICS: &[(&str, &str, &str)] = &[
    ("commits", "commits", "#3b82f6"),
    ("contributors", "contributors", "#3b82f6"),
    ("stars", "stars", "#e3b341"),
    ("forks", "forks", "#58a6ff"),
    ("issues", "issues", "#f85149"),
    ("size", "size", "#3fb950"),
    ("languages", "top language", "#bc8cff"),
    ("license", "license", "#3fb950"),
    ("updated", "updated", "#3fb950"),
];

/// Badge message for a metric id, or None when the analysis lacks the data.
pub fn message_for(a: &Json, metric: &str) -> Option<String> {
    let language_top = || -> Option<String> {
        a.get("languages")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .map(|l| s(l.get("name")))
            .filter(|x| !x.is_empty())
    };
    let count = |key: &str| a.get(key).and_then(|v| v.as_f64()).map(|v| fmt_num(v as i64));
    match metric {
        "commits" => count("total_commits"),
        "contributors" => {
            let c = a.get("contributors").and_then(|v| v.as_array()).map(|v| v.len() as i64);
            c.map(fmt_num)
        }
        "stars" => count("stars"),
        "forks" => count("forks"),
        "issues" => count("open_issues"),
        "size" => {
            let kb = n(a.get("size_kb"));
            if kb <= 0 {
                None
            } else if kb >= 1024 {
                Some(format!("{:.1} MB", kb as f64 / 1024.0))
            } else {
                Some(format!("{} KB", kb))
            }
        }
        "languages" => language_top(),
        "license" => {
            let l = s(a.get("license"));
            if l.is_empty() || l == "NOASSERTION" { None } else { Some(l) }
        }
        "updated" => {
            let u = s(a.get("updated_at"));
            if u.len() >= 10 { Some(u[..10].to_string()) } else { None }
        }
        _ => None,
    }
}

/// Colour for a metric id.
pub fn color_for(metric: &str) -> &'static str {
    METRICS.iter()
        .find(|(id, _, _)| *id == metric)
        .map(|(_, _, c)| *c)
        .unwrap_or("#555")
}

/// Human label for a metric id.
pub fn label_for(metric: &str) -> String {
    METRICS.iter()
        .find(|(id, _, _)| *id == metric)
        .map(|(_, label, _)| label.to_string())
        .unwrap_or_else(|| metric.to_string())
}

/// Render a single named badge, or None if the metric has no data.
pub fn one(a: &Json, metric: &str) -> Option<String> {
    let msg = message_for(a, metric)?;
    Some(render(&label_for(metric), &msg, color_for(metric)))
}

/// Render every badge that the analysis supports, as (filename, svg) pairs.
pub fn all(a: &Json) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (metric, _, _) in METRICS {
        if let Some(svg) = one(a, metric) {
            out.push((format!("{}.svg", metric), svg));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{self, Json};

    fn sample() -> Json {
        json::object(vec![
            ("total_commits", Json::num(1234)),
            ("stars", Json::num(42)),
            ("forks", Json::num(7)),
            ("open_issues", Json::num(3)),
            ("size_kb", Json::num(2048)),
            ("license", Json::str("MIT")),
            ("updated_at", Json::str("2026-12-01T10:00:00Z")),
            ("languages", Json::Arr(vec![
                json::object(vec![("name", Json::str("Rust")), ("percent", Json::num(88.5))]),
            ])),
        ])
    }

    #[test]
    fn renders_a_single_badge_with_both_halves() {
        let svg = one(&sample(), "stars").unwrap();
        assert!(svg.starts_with("<svg xmlns"));
        assert!(svg.contains("stars"));
        assert!(svg.contains(">42<"));
        assert!(svg.contains("#e3b341"));
    }

    #[test]
    fn formats_large_numbers() {
        assert_eq!(fmt_num(999), "999");
        assert_eq!(fmt_num(1234), "1.2k");
        assert_eq!(fmt_num(2_500_000), "2.5M");
    }

    #[test]
    fn missing_metrics_are_skipped() {
        let a = json::object(vec![("total_commits", Json::num(1))]);
        let names: Vec<String> = all(&a).into_iter().map(|(f, _)| f).collect();
        assert_eq!(names, vec!["commits.svg".to_string()]);
        assert!(one(&a, "license").is_none());
    }

    #[test]
    fn escapes_message_text() {
        let svg = render("a&b", "<x>", "#555");
        assert!(svg.contains("a&amp;b"));
        assert!(svg.contains("&lt;x&gt;"));
    }
}