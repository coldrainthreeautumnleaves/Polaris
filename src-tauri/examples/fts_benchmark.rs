use rusqlite::Connection;
use std::time::Instant;

const DOCUMENT_COUNT: usize = 2_000;
const QUERIES: &[&str] = &[
    "周报",
    "借用检查器",
    "全文检索",
    "知识库",
    "长期记忆",
    "向量检索",
    "内存安全",
    "memory notes",
    "Rust",
];

fn corpus() -> Vec<String> {
    let templates = [
        "项目周报：本周完成了第{n}个模块的中文全文检索优化，并把周报提交给团队。",
        "Rust 借用检查器与所有权模型保证了内存安全，向量检索测试通过，编号 {n}。",
        "用户偏好：每周五下午提交周报，知识库文档需要标注来源，记录 {n}。",
        "会议纪要：讨论了长期记忆、知识库切块、检索排序和上下文预算，议题 {n}。",
        "English memory notes: review the full text search index and embedding fallback #{n}.",
    ];
    (0..DOCUMENT_COUNT)
        .map(|index| templates[index % templates.len()].replace("{n}", &index.to_string()))
        .collect()
}

fn main() {
    let docs = corpus();
    println!(
        "documents={} bytes={} queries={}",
        docs.len(),
        docs.iter().map(|doc| doc.len()).sum::<usize>(),
        QUERIES.len()
    );
    for tokenizer in ["unicode61", "trigram"] {
        let conn = Connection::open_in_memory().unwrap();
        let sqlite_version: String = conn
            .query_row("SELECT sqlite_version()", [], |row| row.get(0))
            .unwrap();
        let build_started = Instant::now();
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE docs_fts USING fts5(content, tokenize='{tokenizer}')"
        ))
        .unwrap();
        {
            let tx = conn.unchecked_transaction().unwrap();
            let mut insert = tx
                .prepare("INSERT INTO docs_fts(content) VALUES (?1)")
                .unwrap();
            for doc in &docs {
                insert.execute([doc]).unwrap();
            }
            drop(insert);
            tx.commit().unwrap();
        }
        let build_ms = build_started.elapsed().as_secs_f64() * 1000.0;
        let pages: i64 = conn
            .query_row("SELECT page_count FROM pragma_page_count", [], |row| {
                row.get(0)
            })
            .unwrap();
        let page_size: i64 = conn
            .query_row("PRAGMA page_size", [], |row| row.get(0))
            .unwrap();
        let query_started = Instant::now();
        let mut total_hits = 0_i64;
        let mut queries_with_hits = 0_usize;
        let mut short_hits = 0_i64;
        for query in QUERIES {
            let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
            let count: i64 = conn
                .query_row(
                    "SELECT count(*) FROM docs_fts WHERE docs_fts MATCH ?1",
                    [&fts_query],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if count > 0 {
                queries_with_hits += 1;
            }
            total_hits += count;
            if query.chars().count() < 3 {
                short_hits += count;
            }
        }
        let query_ms = query_started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "tokenizer={tokenizer} sqlite={sqlite_version} build_ms={build_ms:.2} index_bytes={} query_total_ms={query_ms:.2} query_avg_ms={:.3} total_hits={total_hits} queries_with_hits={queries_with_hits} short_query_hits={short_hits}",
            pages * page_size,
            query_ms / QUERIES.len() as f64
        );
    }
}
