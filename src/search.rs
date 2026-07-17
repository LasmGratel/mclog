use std::path::PathBuf;

use tantivy::Index;
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::Value;

use crate::schema::{
    MESSAGE_FIELD, PLAYER_FIELD, SERVER_NAME_FIELD, TIMESTAMP_FIELD, default_search_fields,
    format_datetime, register_tokenizer,
};

pub fn cmd_search(query: String, index_dir: PathBuf, limit: usize) {
    let index = Index::open_in_dir(&index_dir).unwrap();
    register_tokenizer(&index);

    let schema = index.schema();
    let timestamp_field = schema.get_field(TIMESTAMP_FIELD).unwrap();
    let player_field = schema.get_field(PLAYER_FIELD).unwrap();
    let message_field = schema.get_field(MESSAGE_FIELD).unwrap();
    let server_name_field = schema.get_field(SERVER_NAME_FIELD).ok();

    let reader = index.reader().unwrap();
    let searcher = reader.searcher();

    let query_parser = QueryParser::for_index(&index, default_search_fields(&index));
    let query = query_parser.parse_query(&query).unwrap();

    let top_docs = searcher
        .search(&query, &TopDocs::with_limit(limit).order_by_score())
        .unwrap();

    if top_docs.is_empty() {
        println!("无结果。");
        return;
    }

    for (_score, doc_address) in top_docs {
        let doc: tantivy::TantivyDocument = searcher.doc(doc_address).unwrap();

        let timestamp = doc
            .get_first(timestamp_field)
            .and_then(|v| v.as_datetime())
            .map(format_datetime)
            .unwrap_or_else(|| "unknown".to_string());

        let player = doc
            .get_first(player_field)
            .and_then(|v| v.as_str())
            .unwrap_or("?");

        let message = doc
            .get_first(message_field)
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let server_name = server_name_field
            .and_then(|field| doc.get_first(field))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        if server_name.is_empty() {
            println!("[{timestamp}] <{player}> {message}");
        } else {
            println!("[{timestamp}] [{server_name}] <{player}> {message}");
        }
    }
}
