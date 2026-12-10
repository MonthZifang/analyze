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
    <div style="margin-top:10px;display:flex;gap:8px;flex-wrap:wrap">
      <a href="./deps.html" style="display:inline-block;padding:8px 14px;border:1px solid var(--accent);border-radius:6px;color:var(--accent);text-decoration:none;font-size:13px">🧩 交互式依赖图（搜索 + 上下游高亮）</a>
      <a href="./assets/badges/stars.svg" style="display:inline-block;padding:8px 14px;border:1px solid var(--border);border-radius:6px;color:var(--fg);text-decoration:none;font-size:13px">🏷️ README 徽章</a>
    </div>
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
  ['summary','仓库摘要'], ['files','文件统计'], ['activity','活跃度'],
  ['languages','语言构成'], ['punchcard','打卡图'], ['pulse','仓库脉搏']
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
        ("site/deps.html", DEPS_HTML.to_string()),
        ("site/.nojekyll", String::new()),
    ]
}

/// Interactive dependency-graph page (drag nodes, pan, zoom).
pub const DEPS_HTML: &str = r####"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>依赖图 · 可拖拽</title>
<style>
  :root { --bg:#0d1117; --panel:#161b22; --border:#30363d; --fg:#e6edf3; --muted:#8b949e; --accent:#58a6ff; }
  * { box-sizing:border-box; }
  html,body { margin:0; height:100%; background:var(--bg); color:var(--fg);
    font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,"Noto Sans SC",sans-serif; overflow:hidden; }
  #bar { position:fixed; top:0; left:0; right:0; height:52px; display:flex; align-items:center; gap:10px;
    padding:0 16px; background:rgba(22,27,34,.95); border-bottom:1px solid var(--border); z-index:10; }
  #bar h1 { font-size:15px; margin:0; font-weight:600; }
  #bar .meta { color:var(--muted); font-size:12px; }
  #bar .spacer { flex:1; }
  button { background:var(--panel); color:var(--fg); border:1px solid var(--border); border-radius:6px;
    padding:6px 10px; font-size:12px; cursor:pointer; }
  button:hover { border-color:var(--accent); }
  button.on { background:var(--accent); border-color:var(--accent); color:#fff; }
  #bar input, #bar select { background:var(--panel); color:var(--fg); border:1px solid var(--border);
    border-radius:6px; padding:6px 9px; font-size:12px; font-family:inherit; outline:none; }
  #bar input { width:180px; }
  #bar input:focus, #bar select:focus { border-color:var(--accent); }
  canvas { display:block; width:100%; height:100%; cursor:grab; touch-action:none; }
  canvas.grabbing { cursor:grabbing; }
  #tip { position:fixed; pointer-events:none; background:#1c2128; border:1px solid var(--border);
    border-radius:6px; padding:6px 9px; font-size:12px; display:none; z-index:20; max-width:340px; }
  #legend { position:fixed; left:16px; bottom:16px; background:rgba(22,27,34,.9); border:1px solid var(--border);
    border-radius:8px; padding:10px 12px; font-size:12px; z-index:10; }
  #legend div { display:flex; align-items:center; gap:8px; margin:3px 0; }
  #legend i { width:10px; height:10px; border-radius:50%; display:inline-block; }
  #legend .hint { color:var(--muted); margin-top:8px; font-size:11px; }
  #empty { position:fixed; inset:52px 0 0 0; display:none; align-items:center; justify-content:center;
    color:var(--muted); font-size:14px; text-align:center; padding:24px; }
</style>
</head>
<body>
<div id="bar">
  <h1>依赖图</h1>
  <span class="meta" id="stats">加载中…</span>
  <input id="search" placeholder="搜索模块…" autocomplete="off">
  <select id="kind"><option value="">全部</option><option value="up">被依赖最多</option><option value="down">依赖最多</option></select>
  <span class="spacer"></span>
  <button id="btnLabels" class="on">标签</button>
  <button id="btnPause">暂停</button>
  <button id="btnReset">重置布局</button>
  <button id="btnZoomIn">＋</button>
  <button id="btnZoomOut">－</button>
  <a href="./index.html" style="color:var(--accent);font-size:12px;text-decoration:none">← 返回报告</a>
</div>
<canvas id="c"></canvas>
<div id="tip"></div>
<div id="legend"></div>
<div id="empty">此仓库没有可用的依赖数据。<br>（需要 <code>site/assets/deps.json</code>）</div>
<script>
const canvas = document.getElementById('c');
const ctx = canvas.getContext('2d');
const tip = document.getElementById('tip');
const PALETTE = ['#58a6ff','#3fb950','#bc8cff','#e3b341','#f0883e','#f85149','#39c5cf','#a5d6ff'];
let nodes = [], edges = [], w = 0, h = 0, dpr = 1;
let showLabels = true, paused = false;
let view = { x: 0, y: 0, k: 1 };
let hover = null, dragNode = null, panning = false, last = { x: 0, y: 0 };
let query = '', sortKind = '';
let selected = null;   // node whose upstream/downstream chain is highlighted
function matches(n) {
  if (!query) return true;
  const q = query.toLowerCase();
  return n.name.toLowerCase().includes(q) || n.path.toLowerCase().includes(q);
}
// Ancestors (dependencies) and descendants (dependents) of a node, BFS.
function chainOf(root, forward) {
  const seen = new Set([root]);
  let frontier = [root];
  while (frontier.length) {
    const next = [];
    for (const n of frontier) {
      for (const e of edges) {
        const from = nodes[e.source], to = nodes[e.target];
        if (forward && from === n && !seen.has(to)) { seen.add(to); next.push(to); }
        if (!forward && to === n && !seen.has(from)) { seen.add(from); next.push(from); }
      }
    }
    frontier = next;
  }
  seen.delete(root);
  return seen;
}

function resize() {
  dpr = window.devicePixelRatio || 1;
  w = canvas.clientWidth; h = canvas.clientHeight;
  canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}
window.addEventListener('resize', resize);

// Stable per-group color: groups sorted by name take distinct palette slots, so
// two groups never collide until there are more groups than palette entries.
const GROUP_COLOR = new Map();
function assignGroupColors() {
  GROUP_COLOR.clear();
  const groups = [...new Set(nodes.map(n => n.group || 'other'))].sort();
  groups.forEach((g, i) => GROUP_COLOR.set(g, PALETTE[i % PALETTE.length]));
}
function colorOf(g) {
  return GROUP_COLOR.get(g) || PALETTE[0];
}

function toWorld(sx, sy) { return { x: (sx - view.x) / view.k, y: (sy - view.y) / view.k }; }

function pick(sx, sy) {
  const p = toWorld(sx, sy);
  let best = null, bestD = 1e9;
  for (const n of nodes) {
    const d = Math.hypot(n.x - p.x, n.y - p.y);
    if (d < n.r + 4 && d < bestD) { best = n; bestD = d; }
  }
  return best;
}

function layout() {
  const n = nodes.length || 1;
  const R = Math.min(w, h) * 0.34;
  nodes.forEach((node, i) => {
    const a = i / n * Math.PI * 2;
    node.x = Math.cos(a) * R * (0.6 + Math.random() * 0.5);
    node.y = Math.sin(a) * R * (0.6 + Math.random() * 0.5);
    node.vx = 0; node.vy = 0;
  });
  view = { x: w / 2, y: h / 2 + 26, k: 1 };
}

function step() {
  if (paused) return;
  const k = 0.02;
  for (let i = 0; i < nodes.length; i++) {
    const a = nodes[i];
    for (let j = i + 1; j < nodes.length; j++) {
      const b = nodes[j];
      let dx = a.x - b.x, dy = a.y - b.y;
      let d2 = dx * dx + dy * dy;
      if (d2 < 1) { dx = Math.random() - .5; dy = Math.random() - .5; d2 = 1; }
      const d = Math.sqrt(d2);
      const f = Math.min(900 / d2, 4);
      const fx = dx / d * f, fy = dy / d * f;
      a.vx += fx; a.vy += fy; b.vx -= fx; b.vy -= fy;
    }
  }
  for (const e of edges) {
    const a = nodes[e.source], b = nodes[e.target];
    if (!a || !b) continue;
    const dx = b.x - a.x, dy = b.y - a.y;
    const d = Math.hypot(dx, dy) || 1;
    const target = 120;
    const f = (d - target) * 0.004;
    const fx = dx / d * f, fy = dy / d * f;
    a.vx += fx; a.vy += fy; b.vx -= fx; b.vy -= fy;
  }
  for (const n of nodes) {
    if (n === dragNode || n.pinned) { n.vx = n.vy = 0; continue; }
    n.vx -= n.x * k; n.vy -= n.y * k;      // gravity to centre
    n.vx *= 0.86; n.vy *= 0.86;            // damping
    n.x += n.vx; n.y += n.vy;
  }
}

let upChain = new Set(), downChain = new Set();
function recomputeChains() {
  if (!selected) { upChain = new Set(); downChain = new Set(); return; }
  upChain = chainOf(selected, true);
  downChain = chainOf(selected, false);
}
function draw() {
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  ctx.save();
  ctx.translate(view.x, view.y);
  ctx.scale(view.k, view.k);

  const focus = selected || hover;
  const near = new Set();
  if (focus) {
    near.add(focus);
    for (const e of edges) {
      if (nodes[e.source] === focus) near.add(nodes[e.target]);
      if (nodes[e.target] === focus) near.add(nodes[e.source]);
    }
  }
  const chainLit = (n) => selected && (n === selected || upChain.has(n) || downChain.has(n));

  ctx.lineWidth = 1 / view.k;
  for (const e of edges) {
    const a = nodes[e.source], b = nodes[e.target];
    if (!a || !b) continue;
    let stroke = 'rgba(88,166,255,.22)';
    if (selected) {
      const onUp = (a === selected && upChain.has(b)) || (b === selected && upChain.has(a)) ||
                   (upChain.has(a) && upChain.has(b));
      const onDown = (a === selected && downChain.has(b)) || (b === selected && downChain.has(a)) ||
                     (downChain.has(a) && downChain.has(b));
      if (onUp) stroke = 'rgba(63,185,80,.85)';        // dependencies: green
      else if (onDown) stroke = 'rgba(240,136,62,.85)'; // dependents: orange
      else if (a === selected || b === selected) stroke = 'rgba(88,166,255,.9)';
      else stroke = 'rgba(88,166,255,.10)';
    } else if (focus && (a === focus || b === focus)) {
      stroke = 'rgba(88,166,255,.9)';
    }
    ctx.strokeStyle = stroke;
    ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
  }

  for (const n of nodes) {
    const hit = matches(n);
    const related = focus ? near.has(n) : true;
    let dim = !hit || (focus && !related);
    if (selected) dim = !chainLit(n) && n !== selected;
    if (!query) {
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r, 0, Math.PI * 2);
      ctx.fillStyle = dim ? 'rgba(110,118,129,.35)' : colorOf(n.group);
      ctx.fill();
    } else if (hit) {
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r + 2 / view.k, 0, Math.PI * 2);
      ctx.fillStyle = colorOf(n.group);
      ctx.fill();
      ctx.strokeStyle = 'rgba(230,237,243,.85)'; ctx.lineWidth = 2 / view.k; ctx.stroke();
    } else {
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r * 0.9, 0, Math.PI * 2);
      ctx.fillStyle = 'rgba(110,118,129,.18)';
      ctx.fill();
    }
    if (n === focus) { ctx.strokeStyle = '#fff'; ctx.lineWidth = 2 / view.k; ctx.stroke(); }
    if (n === selected) { ctx.strokeStyle = '#e3b341'; ctx.lineWidth = 3 / view.k; ctx.stroke(); }
    if ((showLabels && hit && (view.k > 0.75 || n.imported_by >= 3 || (selected && chainLit(n)))) || (hit && query)) {
      ctx.fillStyle = dim ? 'rgba(139,148,158,.5)' : '#c9d1d9';
      ctx.font = (11 / view.k) + 'px -apple-system, "Noto Sans SC", sans-serif';
      ctx.textAlign = 'center';
      ctx.fillText(n.name, n.x, n.y - n.r - 5 / view.k);
    }
  }
  ctx.restore();
}

function loop() { step(); draw(); requestAnimationFrame(loop); }

// ---- pointer interaction -------------------------------------------------
function localPos(ev) {
  const r = canvas.getBoundingClientRect();
  return { x: ev.clientX - r.left, y: ev.clientY - r.top };
}
let downAt = null;
canvas.addEventListener('pointerdown', (ev) => {
  canvas.setPointerCapture(ev.pointerId);
  const p = localPos(ev);
  const n = pick(p.x, p.y);
  downAt = n ? { x: p.x, y: p.y, node: n } : null;
  if (n) { dragNode = n; canvas.classList.add('grabbing'); }
  else { panning = true; last = p; canvas.classList.add('grabbing'); }
});
canvas.addEventListener('pointermove', (ev) => {
  const p = localPos(ev);
  if (dragNode) {
    const wp = toWorld(p.x, p.y);
    dragNode.x = wp.x; dragNode.y = wp.y;
    dragNode.vx = dragNode.vy = 0;
    tip.style.display = 'none';
    return;
  }
  if (panning) {
    view.x += p.x - last.x; view.y += p.y - last.y;
    last = p;
    return;
  }
  hover = pick(p.x, p.y);
  canvas.style.cursor = hover ? 'pointer' : 'grab';
  if (hover) {
    tip.style.display = 'block';
    tip.style.left = (p.x + 14) + 'px';
    tip.style.top = (p.y + 14) + 'px';
    tip.innerHTML = '<b>' + hover.path + '</b><br><span style="color:#8b949e">被依赖 ' +
      hover.imported_by + ' 次 · 依赖 ' + hover.imports + ' 个' +
      (selected ? '<br><span style="color:#3fb950">上游 ' + upChain.size + ' 个</span> · <span style="color:#f0883e">下游 ' + downChain.size + ' 个</span>' : '') + '</span>';
  } else {
    tip.style.display = 'none';
  }
});
function endDrag() {
  dragNode = null; panning = false; canvas.classList.remove('grabbing');
}
function finishPointer(ev) {
  // A click (no meaningful drag) selects/deselects a node for chain focus.
  if (downAt && ev) {
    const p = localPos(ev);
    if (Math.hypot(p.x - downAt.x, p.y - downAt.y) < 4) {
      selected = (selected === downAt.node) ? null : downAt.node;
      recomputeChains();
    }
  }
  downAt = null;
  endDrag(ev);
}
canvas.addEventListener('pointerup', finishPointer);
canvas.addEventListener('pointercancel', finishPointer);
canvas.addEventListener('pointerleave', () => { tip.style.display = 'none'; });
canvas.addEventListener('wheel', (ev) => {
  ev.preventDefault();
  const p = localPos(ev);
  const before = toWorld(p.x, p.y);
  const factor = ev.deltaY < 0 ? 1.12 : 1 / 1.12;
  view.k = Math.min(4, Math.max(0.25, view.k * factor));
  const after = toWorld(p.x, p.y);
  view.x += (after.x - before.x) * view.k;
  view.y += (after.y - before.y) * view.k;
}, { passive: false });

// double click a node to pin/unpin (freeze its position)
canvas.addEventListener('dblclick', (ev) => {
  const p = localPos(ev);
  const n = pick(p.x, p.y);
  if (n) { n.pinned = !n.pinned; }
});

// ---- toolbar -------------------------------------------------------------
document.getElementById('btnLabels').addEventListener('click', (e) => {
  showLabels = !showLabels; e.target.classList.toggle('on', showLabels);
});
document.getElementById('btnPause').addEventListener('click', (e) => {
  paused = !paused; e.target.textContent = paused ? '继续' : '暂停';
  e.target.classList.toggle('on', paused);
});
document.getElementById('btnReset').addEventListener('click', () => { layout(); });
document.getElementById('btnZoomIn').addEventListener('click', () => { view.k = Math.min(4, view.k * 1.2); });
document.getElementById('btnZoomOut').addEventListener('click', () => { view.k = Math.max(0.25, view.k / 1.2); });

// ---- search / sort / chain focus ----------------------------------------
document.getElementById('search').addEventListener('input', (e) => {
  query = e.target.value.trim();
});
document.getElementById('kind').addEventListener('change', (e) => {
  sortKind = e.target.value;
  // Re-rank node radii so the chosen metric dominates the visual weight.
  const key = sortKind === 'up' ? 'imported_by' : (sortKind === 'down' ? 'imports' : 'imported_by');
  const max = Math.max(1, ...nodes.map(n => n[key] || 0));
  for (const n of nodes) n.r = 5 + Math.sqrt((n[key] || 0) / max) * 13;
});
window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { selected = null; recomputeChains(); }
  if (e.key === '/' && document.activeElement !== document.getElementById('search')) {
    e.preventDefault();
    document.getElementById('search').focus();
  }
});

// ---- load ---------------------------------------------------------------
function renderLegend() {
  const all = [...new Set(nodes.map(n => n.group || 'other'))].sort();
  const groups = all.slice(0, 12);
  const el = document.getElementById('legend');
  el.innerHTML = groups.map(g =>
    '<div><i style="background:' + colorOf(g) + '"></i>' + g + '</div>').join('') +
    (all.length > groups.length ? '<div class="hint">+' + (all.length - groups.length) + ' 组</div>' : '') +
    '<div class="hint">拖拽移动 · 拖空白平移 · 滚轮缩放 · 双击固定<br>单击节点看上下游链路（绿=依赖，橙=被依赖）<br>按 / 搜索 · Esc 取消选中</div>';
}

fetch('./assets/deps.json')
  .then(r => { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
  .then(data => {
    const raw = data || {};
    const list = Array.isArray(raw.nodes) ? raw.nodes : [];
    if (!list.length) throw new Error('empty');
    const maxIn = Math.max(1, ...list.map(n => n.imported_by || 0));
    nodes = list.map(n => ({
      id: n.id, path: n.path, name: n.name, group: n.group || 'other',
      imports: n.imports || 0, imported_by: n.imported_by || 0,
      r: 5 + Math.sqrt((n.imported_by || 0) / maxIn) * 13,
      x: 0, y: 0, vx: 0, vy: 0, pinned: false
    }));
    edges = (Array.isArray(raw.edges) ? raw.edges : []).filter(e =>
      nodes[e.source] && nodes[e.target]);
    document.getElementById('stats').textContent =
      nodes.length + ' 个模块 · ' + edges.length + ' 条依赖 · 扫描 ' + (raw.files_scanned || nodes.length) + ' 个文件';
    resize(); assignGroupColors(); layout(); renderLegend(); loop();
  })
  .catch(err => {
    document.getElementById('stats').textContent = '无数据';
    document.getElementById('empty').style.display = 'flex';
    console.warn('deps.json load failed:', err);
  });

resize();
</script>
</body>
</html>
"####;
