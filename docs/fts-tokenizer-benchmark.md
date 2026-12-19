# FTS5 中文 tokenizer 基准（v1.0）

运行日期：2026-12-19  
环境：Windows，rusqlite 0.44.0 bundled SQLite 3.55.0

## 方法

`src-tauri/examples/fts_benchmark.rs` 生成 2,000 条、共 196,090 字节的中英混合文档，分别用
`unicode61` 与 `trigram` 建立 FTS5 索引，再执行 9 个查询：

`周报`、`借用检查器`、`全文检索`、`知识库`、`长期记忆`、`向量检索`、`内存安全`、`memory notes`、`Rust`

每个查询使用 FTS5 短语匹配 `MATCH '"query"'`，统计命中数与耗时，没有命中时不计 LIKE 回退。

复现命令：

```powershell
cd src-tauri
cargo run --example fts_benchmark
```

## 结果

| tokenizer | 建索引 | 索引大小 | 9 个查询总耗时 | 平均查询 | 有命中查询 | 总命中 |
|---|---:|---:|---:|---:|---:|---:|
| unicode61 | 21.76 ms | 331,776 B | 0.71 ms | 0.079 ms | 2 / 9 | 800 |
| trigram | 17.29 ms | 552,960 B | 0.78 ms | 0.086 ms | 8 / 9 | 3,600 |

说明：2 个字符的“周报”在两种 FTS tokenizer 下都没有命中（trigram 需要至少 3 个字符），目前由
`search_memory_rows` / `search_knowledge_rows` 的 LIKE 回退处理。unicode61 对无空格中文只能匹配
整段 token，因此纯 FTS 查询只有 2 个命中。

## 选型

选择 **trigram** 作为 `memories_fts` 与 `doc_chunks_fts` 的 FTS5 tokenizer，并保留 <3 字符查询的
LIKE 回退。原因：

- 中文 3 字符及以上子串可直接走 FTS5 并按 bm25 排序，9 个查询的命中覆盖从 2 个提升到 8 个；
- 索引开销在该 196 KB 语料上从 332 KB 增至 553 KB（约 +67%），对本地桌面语料可接受；
- 查询平均耗时与 unicode61 接近（0.086 ms vs 0.079 ms）。

迁移方案记录在 `src-tauri/src/db.rs`：旧 `unicode61` FTS 表在启动时重建为 trigram 并回填内容，
迁移前会自动生成 `agent-before-migration-*.db` 备份。
