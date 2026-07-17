use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use serde::{Deserialize, Serialize};
use tantivy::collector::{Count, TopDocs};
use tantivy::query::QueryParser;
use tantivy::schema::Value;
use tantivy::{DateTime, DocAddress, Index, Order};

use crate::schema::{
    MESSAGE_FIELD, PLAYER_FIELD, SERVER_NAME_FIELD, TIMESTAMP_FIELD, default_search_fields,
    format_datetime, register_tokenizer,
};

struct AppState {
    index: Index,
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    page: Option<usize>,
    per_page: Option<usize>,
    sort: Option<SearchSort>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
enum SearchSort {
    #[default]
    Relevance,
    TimeAsc,
    TimeDesc,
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
    server_name: String,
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
    let sort = params.sort.unwrap_or_default();

    let reader = state.index.reader().unwrap();
    let searcher = reader.searcher();
    let schema = state.index.schema();
    let timestamp_field = schema.get_field(TIMESTAMP_FIELD).unwrap();
    let player_field = schema.get_field(PLAYER_FIELD).unwrap();
    let message_field = schema.get_field(MESSAGE_FIELD).unwrap();
    let server_name_field = schema.get_field(SERVER_NAME_FIELD).ok();

    let query_parser = QueryParser::for_index(&state.index, default_search_fields(&state.index));
    let query = match query_parser.parse_query(&params.q) {
        Ok(q) => q,
        Err(_) => {
            return Json(SearchResponse {
                total: 0,
                page,
                per_page,
                results: vec![],
            });
        }
    };

    let total = searcher.search(&query, &Count).unwrap_or(0);

    let doc_hits: Vec<(f32, DocAddress)> = match sort {
        SearchSort::Relevance => {
            let collector = TopDocs::with_limit(per_page)
                .and_offset(offset)
                .order_by_score();
            searcher.search(&query, &collector).unwrap_or_default()
        }
        SearchSort::TimeAsc => {
            let collector = TopDocs::with_limit(per_page)
                .and_offset(offset)
                .order_by_fast_field::<DateTime>(TIMESTAMP_FIELD, Order::Asc);
            searcher
                .search(&query, &collector)
                .unwrap_or_default()
                .into_iter()
                .map(|(_, doc_addr)| (0.0, doc_addr))
                .collect()
        }
        SearchSort::TimeDesc => {
            let collector = TopDocs::with_limit(per_page)
                .and_offset(offset)
                .order_by_fast_field::<DateTime>(TIMESTAMP_FIELD, Order::Desc);
            searcher
                .search(&query, &collector)
                .unwrap_or_default()
                .into_iter()
                .map(|(_, doc_addr)| (0.0, doc_addr))
                .collect()
        }
    };

    let results = doc_hits
        .into_iter()
        .map(|(score, doc_addr)| {
            let doc: tantivy::TantivyDocument = searcher.doc(doc_addr).unwrap();

            let timestamp = doc
                .get_first(timestamp_field)
                .and_then(|v| v.as_datetime())
                .map(format_datetime)
                .unwrap_or_else(|| "unknown".to_string());

            let player = doc
                .get_first(player_field)
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();

            let message = doc
                .get_first(message_field)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let server_name = server_name_field
                .and_then(|field| doc.get_first(field))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            SearchHit {
                timestamp,
                server_name,
                player,
                message,
                score,
            }
        })
        .collect();

    Json(SearchResponse {
        total,
        page,
        per_page,
        results,
    })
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
    let player_field = schema.get_field(PLAYER_FIELD).unwrap();

    // 使用 term 字典高效统计每位玩家的消息数（doc_freq = 该 term 所在文档数）
    let mut counts: HashMap<String, u64> = HashMap::new();
    for segment_reader in searcher.segment_readers() {
        if let Ok(inv) = segment_reader.inverted_index(player_field)
            && let Ok(mut stream) = inv.terms().stream()
        {
            while stream.advance() {
                let doc_freq = stream.value().doc_freq;
                if let Ok(term) = std::str::from_utf8(stream.key())
                    && !term.is_empty()
                {
                    *counts.entry(term.to_string()).or_insert(0) += doc_freq as u64;
                }
            }
        }
    }

    let mut result: Vec<PlayerCount> = counts
        .into_iter()
        .map(|(player, count)| PlayerCount { player, count })
        .collect();
    result.sort_by_key(|b| std::cmp::Reverse(b.count));
    result.truncate(limit);

    Json(result)
}

pub async fn cmd_serve(index_dir: PathBuf, bind: String) {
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
