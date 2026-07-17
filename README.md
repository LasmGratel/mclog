# mclog

Minecraft 聊天日志全文检索工具。解析服务器 `logs/` 目录下的日志文件（支持 `.log` 和 `.log.gz`），使用 [Tantivy](https://github.com/quickwit-oss/tantivy) 建立全文索引，并提供命令行搜索与 HTTP API 服务。消息字段采用结巴分词（jieba），适合中文内容检索。

## 功能

- **索引**：递归扫描日志目录，解析聊天消息并写入 Tantivy 索引（支持并行处理 + 进度条）
- **MCSManager 实例索引**：读取实例配置中的服务器名称与工作目录，并把聊天记录出处写入 `server_name`
- **搜索**：命令行全文检索，按相关度排序输出结果
- **HTTP 服务**：提供搜索与发言排行榜 REST API，可配合前端使用

## 安装

需要 [Rust](https://rustup.rs/) 工具链（edition 2024）。

```bash
cargo build --release
```

编译产物位于 `target/release/mclog`。

## 用法

### 建立索引

```bash
mclog index <日志目录> [--index-dir <索引目录>]
```

- `<日志目录>`：Minecraft 服务器根目录或其 `logs/` 的上级目录，工具会自动在最多 4 层深度内查找名为 `logs` 的子目录中的日志文件。
- `--index-dir`（`-i`）：Tantivy 索引的存储目录，默认为 `tantivy_db`。

示例：

```bash
mclog index /path/to/minecraft-server
mclog index /path/to/minecraft-server --index-dir ./my_index
```

### 建立 MCSManager 实例索引

```bash
mclog mcsm <MCSManager数据目录> [--index-dir <索引目录>]
```

`<MCSManager数据目录>` 必须包含 `InstanceData/` 和 `InstanceConfig/`。工具会读取 `InstanceConfig/*.json`，从每个配置的 `nickname` 获取服务器名称，从 `cwd` 获取服务器目录，并索引对应服务器目录下的日志；写入索引时会把 `nickname` 保存为 `server_name` 字段。

示例：

```bash
mclog mcsm /path/to/mcsmanager
mclog mcsm /path/to/mcsmanager --index-dir ./mcsm_index
```

### 搜索

```bash
mclog search <关键词> [--index-dir <索引目录>] [--limit <数量>]
```

- `--limit`（`-l`）：最多返回结果数，默认 `20`。

示例：

```bash
mclog search "你好世界"
mclog search "Steve" --limit 50
```

### 启动 HTTP 服务

```bash
mclog serve [--index-dir <索引目录>] [--bind <地址>]
```

- `--bind`（`-b`）：监听地址，默认 `127.0.0.1:3001`。

示例：

```bash
mclog serve
mclog serve --bind 0.0.0.0:8080
```

## HTTP API

服务启动后提供以下接口：

### `GET /api/search`

全文搜索聊天记录。

| 参数 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `q` | string | 必填 | 搜索关键词（支持 Tantivy 查询语法） |
| `page` | int | `1` | 页码 |
| `per_page` | int | `20` | 每页条数，上限 `100` |

响应示例：

```json
{
  "total": 42,
  "page": 1,
  "per_page": 20,
  "results": [
    {
      "timestamp": "2024-01-15 20:30:00",
      "server_name": "生存服",
      "player": "Steve",
      "message": "你好世界",
      "score": 1.23
    }
  ]
}
```

### `GET /api/leaderboard`

按发言数量统计玩家排行榜。

| 参数 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `limit` | int | `20` | 返回玩家数，上限 `200` |

响应示例：

```json
[
  { "player": "Steve", "count": 1024 },
  { "player": "Alex", "count": 768 }
]
```

## 前端（mclog-web）

`mclog-web/` 目录包含基于 Vue 3 + TypeScript + Vite 的前端项目，可连接 HTTP API 提供可视化搜索界面。

```bash
cd mclog-web
pnpm install
pnpm dev
```

## 技术栈

| 组件 | 库 |
|------|----|
| 全文索引 | [tantivy](https://github.com/quickwit-oss/tantivy) |
| 中文分词 | [tantivy-jieba](https://github.com/zhiiker/tantivy-jieba) |
| HTTP 服务 | [axum](https://github.com/tokio-rs/axum) + [tokio](https://tokio.rs/) |
| 命令行解析 | [clap](https://github.com/clap-rs/clap) |
| 并行处理 | [rayon](https://github.com/rayon-rs/rayon) |
| 压缩日志 | [flate2](https://github.com/rust-lang/flate2-rs)（gzip） |
| 进度条 | [indicatif](https://github.com/console-rs/indicatif) |
| 前端 | Vue 3 + TypeScript + Vite |
