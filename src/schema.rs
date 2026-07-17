use tantivy::Index;
use tantivy::schema::{
    DateOptions, Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions,
};
use tantivy::tokenizer::*;

pub const TIMESTAMP_FIELD: &str = "timestamp";
pub const PLAYER_FIELD: &str = "player";
pub const MESSAGE_FIELD: &str = "message";
pub const SERVER_NAME_FIELD: &str = "server_name";

pub fn build_schema() -> Schema {
    let mut schema_builder = Schema::builder();
    schema_builder.add_date_field(
        TIMESTAMP_FIELD,
        DateOptions::default().set_stored().set_fast(),
    );
    schema_builder.add_text_field(PLAYER_FIELD, STRING | STORED);
    schema_builder.add_text_field(
        MESSAGE_FIELD,
        TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("jieba")
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
            .set_stored(),
    );
    schema_builder.add_text_field(SERVER_NAME_FIELD, STRING | STORED);
    schema_builder.build()
}

pub fn register_tokenizer(index: &Index) {
    let tokenizer = tantivy_jieba::JiebaTokenizer::new();
    let analyzer = TextAnalyzer::builder(tokenizer)
        .filter(RemoveLongFilter::limit(40))
        .filter(LowerCaser)
        .filter(Stemmer::default())
        .build();
    index.tokenizers().register("jieba", analyzer);
}

pub fn default_search_fields(index: &Index) -> Vec<Field> {
    let schema = index.schema();
    let player_field = schema.get_field(PLAYER_FIELD).unwrap();
    let message_field = schema.get_field(MESSAGE_FIELD).unwrap();
    let mut fields = vec![player_field, message_field];

    if let Ok(server_name_field) = schema.get_field(SERVER_NAME_FIELD) {
        fields.push(server_name_field);
    }

    fields
}

pub fn format_datetime(dt: tantivy::DateTime) -> String {
    let secs = dt.into_timestamp_secs();
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "unknown".to_string())
}
