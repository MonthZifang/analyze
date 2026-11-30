# git-analyze-mcp

![Quelmara 仓库分析报告](https://raw.githubusercontent.com/MonthZifang/analyze/main/site/assets/analysis.svg)

> 上图为自动生成并定时刷新的仓库分析报告（SVG），在 GitHub Markdown 中直接内联渲染。
> 由 `.github/workflows/report.yml` 每 6 小时更新一次。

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

GitHub URL（`https://github.com/owner/repo`、`git@github.com:owner/repo.git`）会自动走 GitHub REST API 分析（无需 clone；注意未认证 API 限 60 次/小时，每次分析约需 3+N 次请求，N 为 `recent` 条数）。本地路径则走 `git log`。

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
