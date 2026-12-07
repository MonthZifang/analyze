//! Static GitHub Pages site generator.
//!
//! The page is a single self-contained HTML file. All analysis happens in the
//! visitor's browser via the public GitHub REST API, so no server is needed.
//! Rust owns the page source and writes `site/index.html`; CI deploys it.

/// The full single-page app (HTML + CSS + vanilla JS, no dependencies).
pub const INDEX_HTML: &str = r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Git 仓库分析 · GitHub Pages</title>
<style>
  :root { --bg:#0d1117; --card:#161b22; --border:#30363d; --fg:#e6edf3; --muted:#8b949e; --accent:#58a6ff; --green:#3fb950; --red:#f85149; }
  * { box-sizing:border-box; }
  body { margin:0; background:var(--bg); color:var(--fg); font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,"Noto Sans SC",sans-serif; line-height:1.6; }
  header { border-bottom:1px solid var(--border); padding:20px 24px; background:var(--card); }
  header h1 { margin:0; font-size:20px; }
  header p { margin:4px 0 0; color:var(--muted); font-size:13px; }
  main { max-width:960px; margin:0 auto; padding:24px; }
  .box { background:var(--card); border:1px solid var(--border); border-radius:8px; padding:16px; margin-bottom:20px; }
  label { display:block; font-size:13px; color:var(--muted); margin-bottom:6px; }
  input[type=text] { width:100%; padding:10px 12px; border:1px solid var(--border); border-radius:6px; background:var(--bg); color:var(--fg); font-size:14px; }
  .row { display:flex; gap:12px; align-items:end; flex-wrap:wrap; }
  .row > div { flex:1; min-width:180px; }
  button { padding:10px 18px; border:0; border-radius:6px; background:var(--accent); color:#fff; font-size:14px; cursor:pointer; }
  button:disabled { opacity:.5; cursor:not-allowed; }
  .hint { color:var(--muted); font-size:12px; margin-top:8px; }
  .meta { font-size:14px; }
  .meta b { color:var(--accent); }
  table { width:100%; border-collapse:collapse; margin:10px 0 4px; font-size:13px; }
  th,td { border:1px solid var(--border); padding:6px 10px; text-align:left; vertical-align:top; }
  th { background:var(--bg); }
  td.num,th.num { text-align:right; }
  .commit { border-top:1px solid var(--border); padding-top:12px; margin-top:18px; }
  .commit h3 { margin:0 0 6px; font-size:15px; }
  .commit .sub { color:var(--muted); font-size:12px; margin-bottom:8px; }
  code { background:var(--bg); padding:1px 5px; border-radius:4px; font-size:12px; }
  .add { color:var(--green); } .del { color:var(--red); }
  .err { color:var(--red); }
  a { color:var(--accent); }
  .tabs { display:flex; gap:6px; flex-wrap:wrap; margin:6px 0 2px; }
  .tab { padding:6px 12px; border:1px solid var(--border); border-radius:16px; background:var(--bg); color:var(--muted); font-size:12px; cursor:pointer; }
  .tab.active { background:var(--accent); color:#fff; border-color:var(--accent); }
  .svgbox { background:#fff; border-radius:8px; padding:10px; overflow:auto; margin-top:12px; }
  .svgbox img { max-width:100%; display:block; }
</style>
</head>
<body>
<header>
  <h1>Git 仓库分析</h1>
  <p>提交数 · 提交榜 · 每次提交改了什么 —— 由 Rust 项目生成，浏览器直接调用 GitHub API</p>
</header>
<main>
  <div class="box">
    <div class="row">
      <div>
        <label for="repo">GitHub 仓库</label>
        <input id="repo" type="text" placeholder="https://github.com/MonthZifang/Quelmara 或 owner/repo">
      </div>
      <div style="flex:0 0 120px">
        <label for="recent">最近提交数</label>
        <input id="recent" type="text" value="5">
      </div>
      <div><button id="go">分析</button></div>
    </div>
    <div class="hint">
      免登录限 60 次/小时（每次分析约 3+N 次请求），触发限流时可在下方填入
      <a href="#" id="tokenToggle">Personal Access Token</a>（提高到 5000 次/小时，只存在本浏览器会话），
      或在链接后面加 <code>&amp;token=ghp_...</code> 自动带入。
    </div>
    <div id="tokenRow" style="display:none;margin-top:10px">
      <input id="token" type="text" placeholder="ghp_... （仅存在本浏览器 sessionStorage）">
    </div>
    <div class="tabs" id="tabs"></div>
    <div class="hint">切换样式可生成不同风格的报告图片（SVG），可在 GitHub Markdown 里用 <code>![](图片地址)</code> 内联显示。</div>
  </div>
  <div id="out"></div>
  <div class="box" id="svgPanel" style="display:none">
    <h2 style="margin-top:0;font-size:15px">报告图片（SVG）</h2>
    <div class="svgbox" id="svgPreview"></div>
    <div class="hint">
      <a href="#" id="svgDownload">下载 SVG</a> ·
      <a href="#" id="svgCopy">复制 Markdown 图片链接</a>
    </div>
  </div>
</main>
<script>
const $ = (id) => document.getElementById(id);
const out = $('out');
const VIEWS = [
  ['overview','总览'], ['dashboard','数据看板'], ['users','提交用户'],
  ['leaderboard','提交榜'], ['contributors','贡献者'], ['commits','提交列表'],
  ['daily','每日统计'], ['trend','更新趋势'], ['heatmap','热力图'],
  ['weekday','星期分布'], ['hourly','时段分布'], ['cumulative','累计增长'],
  ['summary','仓库摘要'], ['files','文件统计'], ['activity','活跃度']
];
let currentView = 'overview';
const BASE = location.origin + location.pathname.replace(/index\.html?$/, '');

function renderTabs() {
  $('tabs').innerHTML = VIEWS.map(([v, label]) =>
    '<button class="tab' + (v === currentView ? ' active' : '') + '" data-view="' + v + '">' + label + '</button>'
  ).join('');
  $('tabs').querySelectorAll('.tab').forEach(b => {
    b.addEventListener('click', () => { currentView = b.dataset.view; renderTabs(); showSvg(); });
  });
}
function svgUrl() { return BASE + 'assets/' + currentView + '.svg'; }
function showSvg() {
  $('svgPanel').style.display = 'block';
  $('svgPreview').innerHTML = '<img src="' + svgUrl() + '" alt="' + currentView + '">';
}
$('svgDownload').addEventListener('click', (e) => { e.preventDefault(); window.open(svgUrl(), '_blank'); });
$('svgCopy').addEventListener('click', async (e) => {
  e.preventDefault();
  const md = '![' + currentView + '](' + svgUrl() + ')';
  try { await navigator.clipboard.writeText(md); alert('已复制 Markdown 图片链接'); }
  catch (err) { prompt('复制：', md); }
});
renderTabs();

let sessionToken = sessionStorage.getItem('gha_token') || '';
if (sessionToken) $('token').value = sessionToken;

$('tokenToggle').addEventListener('click', (e) => {
  e.preventDefault();
  const r = $('tokenRow');
  r.style.display = r.style.display === 'none' ? 'block' : 'none';
});
$('token').addEventListener('change', () => {
  sessionToken = $('token').value.trim();
  if (sessionToken) sessionStorage.setItem('gha_token', sessionToken);
  else sessionStorage.removeItem('gha_token');
});

function parseRepo(input) {
  let s = (input || '').trim().replace(/\.git\/?$/, '').replace(/\/$/, '');
  let m = s.match(/github\.com[/:]([^/]+)\/([^/]+)/i);
  if (m) return [m[1], m[2]];
  m = s.match(/^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/);
  if (m) return [m[1], m[2]];
  return null;
}

async function api(path) {
  const headers = { 'Accept': 'application/vnd.github+json' };
  if (sessionToken) headers['Authorization'] = 'token ' + sessionToken;
  const res = await fetch('https://api.github.com' + path, { headers });
  if (!res.ok) {
    let msg = 'HTTP ' + res.status;
    try { const d = await res.json(); if (d.message) msg += ': ' + d.message; } catch (e) {}
    if (res.status === 403 || res.status === 429) msg += '（可能触发限流，稍后再试或填入 token）';
    throw new Error(msg);
  }
  return res.json();
}

function esc(s) {
  return String(s == null ? '' : s).replace(/[&<>"']/g, (c) =>
    ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
}

async function run() {
  const pair = parseRepo($('repo').value);
  if (!pair) { out.innerHTML = '<div class="box err">仓库格式不对，请用 https://github.com/owner/repo 或 owner/repo</div>'; return; }
  const [owner, repo] = pair;
  let recent = parseInt($('recent').value, 10);
  if (!isFinite(recent) || recent < 1) recent = 5;
  recent = Math.min(recent, 20); // avoid burning the anonymous rate limit
  $('go').disabled = true;
  out.innerHTML = '<div class="box">正在分析 ' + esc(owner + '/' + repo) + ' …</div>';
  try {
    const base = '/repos/' + encodeURIComponent(owner) + '/' + encodeURIComponent(repo);
    const meta = await api(base);
    const contributors = await api(base + '/contributors?per_page=100&an=true');
    const commits = await api(base + '/commits?per_page=' + recent);
    let total = 0;
    const authors = [];
    for (const c of (Array.isArray(contributors) ? contributors : [])) {
      const n = c.contributions || 0;
      total += n;
      authors.push([c.login || 'unknown', n]);
    }
    authors.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));

    let h = '<div class="box meta">';
    h += '<h2>' + esc(meta.full_name || (owner + '/' + repo)) + '</h2>';
    h += '<div>分支：<b>' + esc(meta.default_branch || 'HEAD') + '</b> ｜ 提交总数：<b>' + total + '</b> ｜ 最近更新：' + esc(meta.pushed_at || '-') + '</div>';
    h += '<div class="hint">来源：<a href="' + esc(meta.html_url || '#') + '" target="_blank" rel="noopener">GitHub</a> · 本页由浏览器直接调用 GitHub API</div>';
    h += '</div>';

    h += '<div class="box"><h2>提交榜</h2>';
    h += '<table><thead><tr><th class="num">排名</th><th>作者</th><th class="num">提交数</th></tr></thead><tbody>';
    authors.slice(0, 10).forEach((a, i) => {
      h += '<tr><td class="num">' + (i + 1) + '</td><td>' + esc(a[0]) + '</td><td class="num">' + a[1] + '</td></tr>';
    });
    h += '</tbody></table></div>';

    h += '<div class="box"><h2>每次提交更新了什么</h2>';
    const list = Array.isArray(commits) ? commits.slice(0, recent) : [];
    for (const c of list) {
      const sha = c.sha || '';
      let detail = null;
      try { detail = await api(base + '/commits/' + encodeURIComponent(sha)); } catch (e) { /* keep going */ }
      const cm = (detail && detail.commit) || c.commit || {};
      const au = cm.author || {};
      const msg = cm.message || '';
      const subject = msg.split('\n')[0];
      const files = (detail && detail.files) || [];
      let add = 0, del = 0;
      files.forEach(f => { add += f.additions || 0; del += f.deletions || 0; });
      h += '<div class="commit">';
      h += '<h3><a href="' + esc(c.html_url || '#') + '" target="_blank" rel="noopener">' + esc(sha.slice(0, 10)) + '</a> — ' + esc(subject) + '</h3>';
      h += '<div class="sub">' + esc(au.name || '') + ' &lt;' + esc(au.email || '') + '&gt; ｜ ' + esc(au.date || '') +
           ' ｜ ' + files.length + ' 个文件，<span class="add">+' + add + '</span> / <span class="del">-' + del + '</span> 行</div>';
      if (files.length) {
        h += '<table><thead><tr><th>状态</th><th>文件</th><th class="num">增</th><th class="num">删</th></tr></thead><tbody>';
        files.forEach(f => {
          const map = {added:'A', removed:'D', renamed:'R', copied:'C', modified:'M', changed:'T'};
          h += '<tr><td>' + (map[f.status] || 'M') + '</td><td><code>' + esc(f.filename) + '</code></td><td class="num">' + (f.additions||0) + '</td><td class="num">' + (f.deletions||0) + '</td></tr>';
        });
        h += '</tbody></table>';
      }
      h += '</div>';
    }
    h += '</div>';
    out.innerHTML = h;
  } catch (e) {
    out.innerHTML = '<div class="box err">分析失败：' + esc(e.message) + '</div>';
  } finally {
    $('go').disabled = false;
  }
}

$('go').addEventListener('click', run);
$('repo').addEventListener('keydown', (e) => { if (e.key === 'Enter') run(); });

const qs = new URLSearchParams(location.search);
if (qs.has('repo')) $('repo').value = qs.get('repo');
if (qs.has('recent')) $('recent').value = qs.get('recent');
// A token can be supplied via ?token=... (saved to this browser session).
if (qs.has('token')) {
  const t = qs.get('token').trim();
  if (t) {
    sessionToken = t;
    sessionStorage.setItem('gha_token', t);
    $('token').value = t;
    $('tokenRow').style.display = 'block';
    // Remove the token from the address bar so it isn't leaked in history.
    try { history.replaceState(null, '', location.pathname + '?' + new URLSearchParams({repo: $('repo').value, recent: $('recent').value}).toString()); } catch (e) {}
  }
}
if (qs.has('repo')) run();
</script>
</body>
</html>
"##;

/// Files that make up the static site, as (relative path, content).
pub fn files() -> Vec<(&'static str, String)> {
    vec![
        ("site/index.html", INDEX_HTML.to_string()),
        ("site/.nojekyll", String::new()),
    ]
}
