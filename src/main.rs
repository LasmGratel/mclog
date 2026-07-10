pub mod parser;

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tantivy::collector::{Count, TopDocs};
use tantivy::directory::MmapDirectory;
use tantivy::doc;
use tantivy::query::QueryParser;
use tantivy::schema::{DateOptions, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, Value};
use tantivy::tokenizer::*;
use tantivy::{DateTime, Index};

use flate2::read::GzDecoder;
use indicatif::{ParallelProgressIterator, ProgressBar, ProgressStyle};
use rayon::prelude::*;
use walkdir::WalkDir;

use crate::parser::LogParser;

#[derive(Parser)]
#[command(about = "Minecraft 聊天日志工具")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 扫描日志目录并建立 Tantivy 索引
    Index {
        /// 日志目录路径
        logs_dir: PathBuf,

        /// Tantivy 索引目录路径（默认：tantivy_db）
        #[arg(short, long, default_value = "tantivy_db")]
        index_dir: PathBuf,
    },
    /// 在 Tantivy 索引中搜索聊天记录
    Search {
        /// 搜索关键词
        query: String,

        /// Tantivy 索引目录路径（默认：tantivy_db）
        #[arg(short, long, default_value = "tantivy_db")]
        index_dir: PathBuf,

        /// 最多返回结果数（默认：20）
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },
    /// 启动 HTTP API 服务（搜索 + 排行榜）
    Serve {
        /// Tantivy 索引目录路径（默认：tantivy_db）
        #[arg(short, long, default_value = "tantivy_db")]
        index_dir: PathBuf,

        /// 监听地址（默认：127.0.0.1:3001）
        #[arg(short, long, default_value = "127.0.0.1:3001")]
        bind: String,
    },
}

fn build_schema() -> Schema {
    let mut schema_builder = Schema::builder();
    schema_builder.add_date_field("timestamp", DateOptions::default().set_stored().set_fast());
    schema_builder.add_text_field(
        "player",
        TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("default")
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
            .set_stored(),
    );
    schema_builder.add_text_field(
        "message",
        TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("jieba")
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
            .set_stored(),
    );
    schema_builder.build()
}

fn register_tokenizer(index: &Index) {
    let tokenizer = tantivy_jieba::JiebaTokenizer::new();
    let analyzer = TextAnalyzer::builder(tokenizer)
        .filter(RemoveLongFilter::limit(40))
        .filter(LowerCaser)
        .filter(Stemmer::default())
        .build();
    index.tokenizers().register("jieba", analyzer);
}

fn cmd_index(logs_dir: PathBuf, index_dir: PathBuf) {
    let schema = build_schema();
    let timestamp_field = schema.get_field("timestamp").unwrap();
    let player_field = schema.get_field("player").unwrap();
    let message_field = schema.get_field("message").unwrap();

    let index = Index::open_or_create(MmapDirectory::open(&index_dir).unwrap(), schema).unwrap();
    register_tokenizer(&index);

    let index_writer = Mutex::new(index.writer(50_000_000).unwrap());

    // 先收集所有符合条件的文件，以便显示总进度
    let abs_logs_dir = logs_dir.canonicalize().unwrap_or(logs_dir);
    let files: Vec<_> = WalkDir::new(&abs_logs_dir)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter(|e| {
            e.path().parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some("logs")
        })
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let ctime = meta.created().or_else(|_| meta.modified()).ok()?;
            let log_date = parser::determine_log_date(e.path(), ctime);
            Some((e.path().to_owned(), log_date))
        })
        .collect();

    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(
        ProgressStyle::with_template("{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {pos}/{len} ({eta})")
            .unwrap()
            .progress_chars("#>-"),
    );

    files
        .par_iter()
        .progress_with(pb.clone())
        .filter_map(|(path, log_date)| {
            let mut s = String::new();
            if path.extension().and_then(|ext| ext.to_str()) == Some("gz") {
                GzDecoder::new(std::fs::File::open(path).ok()?).read_to_string(&mut s).ok()?;
            } else {
                std::fs::File::open(path).ok()?.read_to_string(&mut s).ok()?;
            }
            Some((s, *log_date))
        })
        .for_each(|(s, date)| {
            let mut parser = LogParser::new(date);

            let messages: Vec<_> = s
                .lines()
                .filter_map(|line| parser.parse(line))
                .map(|msg| (
                    msg.timestamp,
                    msg.player.to_owned(),
                    msg.message.to_owned(),
                ))
                .collect();

            if messages.is_empty() {
                return;
            }

            let writer = index_writer.lock().unwrap();
            for (timestamp, player, message) in messages {
                let ts = DateTime::from_timestamp_secs(timestamp.timestamp());
                writer
                    .add_document(doc!(
                        timestamp_field => ts,
                        player_field => player,
                        message_field => message,
                    ))
                    .unwrap();
            }
        });

    index_writer.lock().unwrap().commit().unwrap();
    pb.finish_with_message("索引完成");
}

fn cmd_search(query: String, index_dir: PathBuf, limit: usize) {
    let index = Index::open_in_dir(&index_dir).unwrap();
    register_tokenizer(&index);

    let schema = index.schema();
    let timestamp_field = schema.get_field("timestamp").unwrap();
    let player_field = schema.get_field("player").unwrap();
    let message_field = schema.get_field("message").unwrap();

    let reader = index.reader().unwrap();
    let searcher = reader.searcher();

    let query_parser = QueryParser::for_index(&index, vec![player_field, message_field]);
    let query = query_parser.parse_query(&query).unwrap();

    let top_docs = searcher.search(&query, &TopDocs::with_limit(limit).order_by_score()).unwrap();

    if top_docs.is_empty() {
        println!("无结果。");
        return;
    }

    for (_score, doc_address) in top_docs {
        let doc: tantivy::TantivyDocument = searcher.doc(doc_address).unwrap();

        let timestamp = doc.get_first(timestamp_field)
            .and_then(|v| v.as_datetime())
            .map(|dt| {
                let secs = dt.into_timestamp_secs();
                chrono::DateTime::from_timestamp(secs, 0)
                    .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            })
            .unwrap_or_else(|| "unknown".to_string());

        let player = doc.get_first(player_field)
            .and_then(|v| v.as_str())
            .unwrap_or("?");

        let message = doc.get_first(message_field)
            .and_then(|v| v.as_str())
            .unwrap_or("");

        println!("[{timestamp}] <{player}> {message}");
    }
}

// ---- HTTP API ----

struct AppState {
    index: Index,
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    page: Option<usize>,
    per_page: Option<usize>,
}

#[derive(Serialize)]
struct SearchResponse {
    total: usize,
    page: usize,
    per_page: usize,
    results: Vec<SearchHit>,
}

#[derive(Serialize)]
struct SearchHit {
    timestamp: String,
    player: String,
    message: String,
    score: f32,
}

async fn handle_search(
    State(state): State<Arc<AppState>>,
    Query(params): Query<SearchParams>,
) -> Json<SearchResponse> {
    let page = params.page.unwrap_or(1).max(1);
    let per_page = params.per_page.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * per_page;

    let reader = state.index.reader().unwrap();
    let searcher = reader.searcher();
    let schema = state.index.schema();
    let timestamp_field = schema.get_field("timestamp").unwrap();
    let player_field = schema.get_field("player").unwrap();
    let message_field = schema.get_field("message").unwrap();

    let query_parser = QueryParser::for_index(&state.index, vec![player_field, message_field]);
    let query = match query_parser.parse_query(&params.q) {
        Ok(q) => q,
        Err(_) => {
            return Json(SearchResponse { total: 0, page, per_page, results: vec![] });
        }
    };

    let collector = TopDocs::with_limit(per_page).and_offset(offset).order_by_score();
    let top_docs = searcher.search(&query, &collector).unwrap_or_default();
    let total = searcher.search(&query, &Count).unwrap_or(0);

    let results = top_docs
        .into_iter()
        .map(|(score, doc_addr)| {
            let doc: tantivy::TantivyDocument = searcher.doc(doc_addr).unwrap();

            let timestamp = doc
                .get_first(timestamp_field)
                .and_then(|v| v.as_datetime())
                .map(|dt| {
                    let secs = dt.into_timestamp_secs();
                    chrono::DateTime::from_timestamp(secs, 0)
                        .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
                        .unwrap_or_else(|| "unknown".to_string())
                })
                .unwrap_or_else(|| "unknown".to_string());

            let player = doc.get_first(player_field)
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();

            let message = doc.get_first(message_field)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            SearchHit { timestamp, player, message, score }
        })
        .collect();

    Json(SearchResponse { total, page, per_page, results })
}

#[derive(Deserialize)]
struct LeaderboardParams {
    limit: Option<usize>,
}

#[derive(Serialize)]
struct PlayerCount {
    player: String,
    count: u64,
}

async fn handle_leaderboard(
    State(state): State<Arc<AppState>>,
    Query(params): Query<LeaderboardParams>,
) -> Json<Vec<PlayerCount>> {
    let limit = params.limit.unwrap_or(20).clamp(1, 200);

    let reader = state.index.reader().unwrap();
    let searcher = reader.searcher();
    let schema = state.index.schema();
    let player_field = schema.get_field("player").unwrap();

    // 使用 term 字典高效统计每位玩家的消息数（doc_freq = 该 term 所在文档数）
    let mut counts: HashMap<String, u64> = HashMap::new();
    for segment_reader in searcher.segment_readers() {
        if let Ok(inv) = segment_reader.inverted_index(player_field) {
            if let Ok(mut stream) = inv.terms().stream() {
                while stream.advance() {
                    let doc_freq = stream.value().doc_freq;
                    if let Ok(term) = std::str::from_utf8(stream.key()) {
                        if !term.is_empty() {
                            *counts.entry(term.to_string()).or_insert(0) += doc_freq as u64;
                        }
                    }
                }
            }
        }
    }

    let mut result: Vec<PlayerCount> = counts
        .into_iter()
        .map(|(player, count)| PlayerCount { player, count })
        .collect();
    result.sort_by(|a, b| b.count.cmp(&a.count));
    result.truncate(limit);

    Json(result)
}

async fn cmd_serve(index_dir: PathBuf, bind: String) {
    let index = Index::open_in_dir(&index_dir).unwrap();
    register_tokenizer(&index);

    let state = Arc::new(AppState { index });

    let app = Router::new()
        .route("/api/search", get(handle_search))
        .route("/api/leaderboard", get(handle_leaderboard))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&bind).await.unwrap();
    println!("监听于 http://{bind}");
    println!("  GET /api/search?q=<关键词>&page=1&per_page=20");
    println!("  GET /api/leaderboard?limit=20");
    axum::serve(listener, app).await.unwrap();
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Index { logs_dir, index_dir } => cmd_index(logs_dir, index_dir),
        Commands::Search { query, index_dir, limit } => cmd_search(query, index_dir, limit),
        Commands::Serve { index_dir, bind } => cmd_serve(index_dir, bind).await,
    }
}
