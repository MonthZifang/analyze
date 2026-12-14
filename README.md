# git-analyze-mcp

![commits](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/commits.svg)
![contributors](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/contributors.svg)
![stars](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/stars.svg)
![forks](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/forks.svg)
![issues](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/issues.svg)
![size](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/size.svg)
![top language](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/languages.svg)

## 📊 报告图片（19 种样式 + README 徽章，自动定时刷新）

> 以下 SVG 图片均由 Rust 生成，可直接在 GitHub Markdown 中用 `![](...)` 内联渲染。
> `.github/workflows/report.yml` 每 6 小时自动刷新。

**数据看板 Dashboard** — 提交数/贡献者/增删行/仓库体积 + 提交类型分布：

![数据看板](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/dashboard.svg)

**提交用户表 Users** — 带头像的用户表格，按提交数量排序：

![提交用户](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/users.svg)

**提交榜 Leaderboard** — 作者提交数排名（带奖牌与条形图）：

![提交榜](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/leaderboard.svg)

**贡献者列表 Contributors** — 头像 + 用户名 + 贡献占比：

![贡献者列表](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/contributors.svg)

**更新趋势 Trend** — 每日提交折线趋势图 + 主要贡献者头像：

![更新趋势](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/trend.svg)

**每日统计 Daily** — 每天提交数、最活跃用户、贡献者数：

![每日统计](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/daily.svg)

**贡献热力图 Heatmap** — GitHub 风格日历热力图：

![热力图](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/heatmap.svg)

**星期分布 Weekday** — 一周中哪天提交最多：

![星期分布](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/weekday.svg)

**时段分布 Hourly** — 一天中什么时间提交：

![时段分布](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/hourly.svg)

**累计增长 Cumulative** — 提交总量增长曲线：

![累计增长](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/cumulative.svg)

**仓库摘要 Summary** — 关键指标一屏概览：

![仓库摘要](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/summary.svg)

**模块依赖图 Deps** — 模块间的 import 关系（在线版可拖拽每个节点）：

![依赖图](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/deps.svg)

**提交记录 Commits** — 最近提交列表（标题/作者/增删行/文件数）：

![提交记录](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/commits.svg)

**文件统计 Files** — 改动最多的文件与增删行：

![文件统计](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/files.svg)

**活跃度 Activity** — 按月提交柱状图：

![活跃度](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/activity.svg)

**总览 Overview** — 提交榜 + 每次提交改了什么：

![总览](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/overview.svg)

**语言构成 Languages** — 按字节占比的语言堆叠条 + 图例：

![语言构成](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/languages.svg)

**打卡图 Punchcard** — 星期 × 时段的 7×24 提交热力网格：

![打卡图](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/punchcard.svg)

**仓库脉搏 Pulse** — stars/forks/issues 卡片 + 周节奏 + 仓库事实：

![仓库脉搏](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/pulse.svg)

在线交互版：

- 报告图片切换（19 种样式）：https://monthzifang.github.io/analyze/
- **交互式依赖图（可拖拽、平移缩放、模块搜索、上下游链路高亮）**：https://monthzifang.github.io/analyze/deps.html

一个用 **纯 Rust**（零第三方依赖）编写的 Git 仓库分析工具，通过 MCP（Model Context Protocol）对外暴露工具。 calling 这个链接 / 调用工具即可分析本地仓库或 GitHub 在线仓库（如 `https://github.com/MonthZifang/Quelmara`）的：

- **提交总次数**（含合并提交数、首次/末次提交时间、分支、HEAD）
- **提交榜（leaderboard）**：按作者统计提交数排名，含邮箱别名与活跃时间范围
- **每次提交更新了什么**：逐条提交的文件变更、增/删行数、状态（A/M/D/R…）
- 文件级变更聚合：改动最多的文件、总增删行、涉及作者

## 构建

```bash
cd /root/mindustry/git-analyze-mcp
cargo build --release
# 二进制：target/release/git-analyze-mcp
```

## 两种调用方式

### 1) MCP stdio（推荐，供 Claude Desktop / Cline / DeepSeek Harness 等宿主调用）

宿主配置片段（`mcpServers`）：

```json
{
  "mcpServers": {
    "git-analyze": {
      "command": "/root/mindustry/git-analyze-mcp/target/release/git-analyze-mcp",
      "args": []
    }
  }
}
```

默认分析「服务器进程的当前工作目录」。若要固定仓库，给服务进程设置工作目录，或在每次调用时传 `repo` 参数。

### 2) HTTP 链接（直接点链接即可调用，无需 JSON-RPC）

```bash
git-analyze-mcp --http --host 0.0.0.0 --port 8765
```

**直接链接（推荐）：**

- `GET http://<host>:8765/report?repo=/path/to/repo` — 返回 **Markdown 报告**（提交数、提交榜、每次提交改了什么），可直接在浏览器/Markdown 中查看
- `GET http://<host>:8765/analyze?repo=/path/to/repo` — 返回同样内容的 **JSON**

可选查询参数：`recent`（最近提交条数，默认 10）、`top_authors`（榜单人数，默认 10）、`since`、`until`、`rev`。省略 `repo` 时分析服务进程的工作目录。

示例（本地仓库）：
```
http://192.168.0.120:8765/report?repo=/root/Quelmara/Quelmara&recent=5
```

示例（GitHub 在线仓库，即本例）：
```
http://192.168.0.120:8765/report?repo=https://github.com/MonthZifang/Quelmara&recent=5
```

GitHub URL（`https://github.com/owner/repo`、`git@github.com:owner/repo.git`）会自动走 GitHub REST API 分析（无需 clone；服务端会自动使用已登录的 `gh` token，5000 次/小时）。本地路径则走 `git log`。

### SVG 图片样式

`/svg` 端点和 `--svg` 命令支持 19 种样式，通过 `view` 参数切换：

| view | 说明 |
| --- | --- |
| `overview` | 总览：提交榜 + 最近提交的文件变更 |
| `dashboard` | 数据看板：KPI 卡片 + 提交类型分布 |
| `users` | 提交用户表：带头像，按提交数排序 |
| `leaderboard` | 提交榜：作者排名 + 条形图 |
| `contributors` | 贡献者列表：头像 + 贡献占比 |
| `commits` | 提交记录：最近提交列表 |
| `daily` | 每日统计：每天提交数 / 最活跃用户 |
| `trend` | 更新趋势：每日提交折线图 + 主要贡献者 |
| `heatmap` | 贡献热力图：GitHub 风格日历图 |
| `weekday` | 星期分布：一周中哪天最活跃 |
| `hourly` | 时段分布：一天中何时提交 |
| `cumulative` | 累计增长：提交总量曲线 |
| `summary` | 仓库摘要：关键指标概览 |
| `deps` | 模块依赖图：import 关系（在线版可拖拽） |
| `files` | 文件统计：改动最多的文件 |
| `activity` | 活跃度：按月提交柱状图 |
| `languages` | 语言构成：按字节占比的堆叠条 + 图例 |
| `punchcard` | 打卡图：星期 × 时段的 7×24 提交热力网格 |
| `pulse` | 仓库脉搏：stars/forks/issues 卡片 + 周节奏 + 仓库事实 |

示例：
```
# HTTP
http://192.168.0.120:8765/svg?repo=https://github.com/MonthZifang/Quelmara&view=dashboard&recent=10

# CLI：渲染单个视图
git-analyze-mcp --svg --repo https://github.com/MonthZifang/Quelmara --view trend

# CLI：一次分析、批量渲染全部视图（省 API 调用）
git-analyze-mcp --analyze --repo https://github.com/MonthZifang/Quelmara --limit 10 > analysis.json
git-analyze-mcp --all-views site/assets --from-json analysis.json
```

### README 徽章（shields 风格）

内置 shields.io 扁平风格的徽章渲染，完全离线生成、可直接内联到 README：

```bash
# 一次分析后批量导出全部可用徽章到目录
git-analyze-mcp --analyze --repo https://github.com/MonthZifang/Quelmara > analysis.json
git-analyze-mcp --from-json analysis.json --badges site/assets/badges

# 或直接打印单个徽章 SVG（metric 见下表）
git-analyze-mcp --badge stars --repo https://github.com/MonthZifang/Quelmara
```

支持的指标：`commits` · `contributors` · `stars` · `forks` · `issues` · `size` · `languages` · `license` · `updated`。
分析结果缺少某项数据时，该徽章会被自动跳过（例如私有仓库没有 star 数）。

README 中这样用：

```markdown
![stars](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/stars.svg)
![commits](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/commits.svg)
![top language](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/badges/languages.svg)
```

MCP 侧对应 `repo_badges` 工具，返回结构化的 `{badges:[{metric,file,svg}]}`。

### 🏠 个人主页索引（GitHub Profile）

把某个用户的所有仓库索引、汇总成主页（profile README）里的一个区块，并配一张统计卡片图：

```bash
# 生成独立文件：profile.md / profile.svg / profile.json
git-analyze-mcp --profile MonthZifang --out /tmp/profile

# 注入到已有 README 的标记区段（保留手写内容，只替换标记之间）
git-analyze-mcp --profile MonthZifang --out assets --inject README.md \
  --svg-url https://raw.githubusercontent.com/MonthZifang/MonthZifang/main/assets/profile.svg
```

`--profile` 会生成 4 + N 个文件：`profile.svg`（封面）、`activity.svg`（4 轴活动）、`activity-5..8.svg`（多轴样式）、`contribution.svg`（活动堆叠条）、`profile.json`（原始数据）。

生成的内容分成两层，主页保持极简：

- **封面卡片** `profile.svg`：**透明背景、无标题**，直接叠在主页背景上；内容为 5 个数字卡（仓库 / 原创 / **提交次数** / Stars / 语言）+ 语言构成条 + **提交次数排行榜**（Top 5 仓库横条图）
- **活动构成十字轴** `activity.svg`：仿 GitHub 的个人活动卡片，四条轴分别显示 **Commits / Code review / Issues / Pull requests** 的占比与绿轴标记
- **多轴样式** `activity-5.svg` ~ `activity-8.svg`：同一套样式做成 5/6/7/8 个角，逐轴叠加 Stars / Repositories / Followers / Forks
- **活动构成柱状** `contribution.svg`：把上述四类活动做成堆叠条 + 计数图例（放在折叠区）
- **一行摘要**：`26 个仓库（原创 18 · 派生 8）· 3567 次提交 · 106 stars · 主力语言 …`
- **折叠索引** `<details>`：展开后才显示精选项目、全部原创项目（含提交数）、派生项目、提交次数排行榜、语言分布、最近更新

提交次数按仓库累加（`/contributors` 的贡献数之和，排除 fork），每个原创仓库一次请求；设 `GIT_ANALYZE_PROFILE_COMMITS=0` 可跳过以节省 API 配额。

活动构成的三项计数来自 GitHub 搜索接口（各 1 次请求）：`author:<user> type:pr`（拉取请求）、`author:<user> type:issue`（议题）、`reviewed-by:<user> type:pr`（代码审查）；`GIT_ANALYZE_PROFILE_ACTIVITY=0` 可跳过。占比 = 该类活动数 / 四类合计。

> 想要更彻底（只留卡片、连摘要都不要），删掉 `markdown` 里摘要那几行即可；想要卡片带项目列表，把 `svg()` 里的 `// Keep the card minimal` 段恢复。

注入依赖下面两个标记，标记之外的内容保持原样，因此可以反复刷新：

```markdown
<!-- profile:auto-start -->
…自动生成区段…
<!-- profile:auto-end -->
```

配套 `.github/workflows/profile.yml` 每 6 小时跑一次：

```yaml
- name: Regenerate project index
  env:
    GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
  run: |
    cargo run --quiet --manifest-path analyzer/Cargo.toml -- \
      --profile MonthZifang --out assets --inject README.md
```

### 依赖图

分析结果内置 `dependencies` 字段（节点 + 边），来源是仓库中 `import` / `#include` / `require` / `mod` 等语句：

```bash
# 默认扫描 std,bootstrap 两个目录（可用环境变量改）
GIT_ANALYZE_DEPS_SCOPE=std,bootstrap git-analyze-mcp --analyze --repo https://github.com/MonthZifang/Quelmara > a.json

# 导出交互图数据（供 deps.html 使用）
git-analyze-mcp --deps-json site/assets/deps.json --from-json a.json

# 静态 SVG 依赖图
git-analyze-mcp --svg --from-json a.json --view deps > deps.svg

# 关闭依赖扫描
GIT_ANALYZE_DEPS=0 git-analyze-mcp --analyze ...
```

支持的导入语法：`.qma`（`import std.str`）、`.py`、`.c/.h/.cpp`（`#include "x.h"`）、`.go`、`.js/.ts`、`.rs`（`mod x;`）。文件内容通过 `raw.githubusercontent.com` 获取，不消耗 GitHub API 配额（仅 tree 接口 1 次）。

**MCP 协议端点：**

- `GET  http://<host>:8765/mcp`  — SSE 端点（MCP 客户端连接用）
- `POST http://<host>:8765/mcp`  — 发送 JSON-RPC 消息
- `GET  http://<host>:8765/health` — 健康检查

直接发一条 JSON-RPC：

```bash
curl -s http://127.0.0.1:8765/mcp \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"analyze","arguments":{"repo":"/root/Quelmara/Quelmara"}}}'
```

## 工具列表

| 工具 | 说明 | 主要参数 |
| --- | --- | --- |
| `analyze` | **一站式分析**：仓库信息 + 提交数 + 提交榜 + 最近提交及其变更 | `repo`, `top_authors`, `recent`, `since`, `until`, `rev` |
| `repo_info` | 仓库元数据：路径、分支、HEAD、提交总数、合并数、时间范围 | `repo` |
| `count_commits` | 提交计数，可按日期/作者/路径过滤 | `repo`, `since`, `until`, `author`, `path` |
| `leaderboard` | 提交榜（按作者排名） | `repo`, `limit`, `group_by_email`, `since`, `until`, `rev` |
| `recent_commits` | 最近提交列表 + 每次提交的文件变更 | `repo`, `limit`, `skip`, `rev`, `path`, `author`, … |
| `commit_detail` | 单个提交详情（hash/分支/tag） | `hash`(必填), `repo` |
| `file_changes` | 文件级变更聚合 | `repo`, `path`, `limit`, `since`, `until`, `rev` |
| `render_svg` | 渲染单个视图为 SVG 字符串（19 种 view） | `repo`, `view`, `top_authors`, `recent`, … |
| `repo_badges` | 生成 shields 风格 README 徽章（可选指定 metrics） | `repo`, `metrics[]`, … |

所有工具都返回 MCP `content: [{type:"text", text: "<JSON>"}]` 格式，`text` 是结构化 JSON 字符串。

## 命令行快捷用法（不经过 MCP）

```bash
# 完整分析
git-analyze-mcp --analyze --repo /path/to/repo

# 提交榜
git-analyze-mcp --leaderboard --repo /path/to/repo --limit 10

# 最近提交
git-analyze-mcp --commits --repo /path/to/repo --limit 20
```

## 实现说明

- 仅依赖 `git` CLI 与 Rust 标准库，无 `serde` 等第三方 crate。
- 使用 `git log --raw -z --numstat` 单次遍历获取提交+文件统计；文件状态与 numstat 通过路径配对，能正确处理合并提交与二进制文件。
- 同时支持旧版（`2024-11-05` … `2025-11-25`）initialize/tools 握手与新式（`2026-07-28`）无状态 `_meta` 协议。
- stdout 仅用于 JSON-RPC 通信，日志走 stderr。

## 测试

```bash
cargo test
```
