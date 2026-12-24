# FG Search

专为 **Flux Graph**（[GESK360/project-graph](https://github.com/GESK360/project-graph)）`.prg` 文件打造的高速全文检索桌面工具。

## 核心特性

- **零乱码语义解析**：同时支持 `.prg v3.0.0`（SQLite WAL 只读并发读取，正在编辑中的文件也可零冲突检索）与 `.prg v2.x`（ZIP + MessagePack），自动过滤 `pen_stroke` 笔迹和附件二进制噪音。
- **中文毫秒级零漏检**：持久化 SQLite FTS5 (`trigram`) + 内存热缓存并行检索，完美覆盖 1~2 字中文、多关键词 `AND`、`OR` (`|`)、`-排除`、`title:` / `path:` / `content:` 前缀与正则表达式。
- **Everything 式多独立窗口 + 多搜索标签页**：单进程共享索引与 `notify` 实时文件监听，支持 `Ctrl+N` 新建独立窗口、`Ctrl+T` 新建搜索标签页。
- **三区联动阅读界面**：
  - 左侧：可排序、可调列宽、支持内联表头筛选、自定义显示/隐藏列的文件结果表；
  - 右上：清洗后的 `.prg` 结构化全文预览，精确 UTF-16 高亮与右侧命中位置刻度尺；
  - 右下：命中条目列表（点击即精准跳转到预览对应位置）、文件信息与分组/类型分布统计。
- **原生深链接跳转**：一键通过 `prg://open?path=...&doc=...&target=<uuid>` 在 Flux Graph 中打开并定位到对应节点。

## 开发与构建

```powershell
pnpm install
pnpm type-check
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
```

### 测试版与正式版隔离

- 正式版 `identifier`: `gesk360.fg-search`，索引数据位于 `%LOCALAPPDATA%\FG Search`。
- 测试版可将编译产物放到 `D:\Program Files D\FG Search test\fg-search.exe`（并使用 `TAURI_CONFIG` 覆盖为 `gesk360.fg-search.test`），索引数据自动隔离在该目录的 `data\` 下。
