pub mod parser;

use tantivy::collector::TopDocs;
use tantivy::doc;
use tantivy::query::QueryParser;
use tantivy::schema::{DateOptions, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, Value};
use tantivy::tokenizer::*;
use tantivy::Index;
use tantivy::TantivyDocument;
use std::io::Read;

use flate2::read::GzDecoder;
use rayon::prelude::*;
use walkdir::WalkDir;

use crate::parser::LogParser;

const SCAN_ROOT: &str = "/home/lasm/.local/share/PrismLauncher/instances/26.2/minecraft/logs/";

enum FileType {
    Plain, Gzip
}

fn main() {
        // Build schema
    let mut schema_builder = Schema::builder();
    let timestamp_field = schema_builder
    .add_date_field("timestamp", 
    DateOptions::default().set_stored());
    let name = schema_builder.add_text_field(
        "name",
        TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("jieba")
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
            .set_stored(),
    );
    let schema = schema_builder.build();
    // Register tantivy tokenizer
    let tokenizer = tantivy_jieba::JiebaTokenizer::new();
    let index = Index::create_in_dir("tantivy_db", schema)
    .unwrap();
    let analyzer = TextAnalyzer::builder(tokenizer)
        .filter(RemoveLongFilter::limit(40))
        .filter(LowerCaser)
        .filter(Stemmer::default())
        .build();
    index.tokenizers().register("jieba", analyzer);

    // Index some documents
    let mut index_writer = index.writer(50_000_000).unwrap();
    index_writer.add_document(doc!(name => "Hello World")).unwrap();
    index_writer.commit().unwrap();
    WalkDir::new(SCAN_ROOT)
        .into_iter()
        .par_bridge()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            let ctime = entry.metadata().ok()?.created().ok()?;
            let log_date = parser::determine_log_date(path, ctime);
            if path.is_file() {
                let mut s = String::new();
                if path.extension().and_then(|ext| ext.to_str()) == Some("gz") {
                    GzDecoder::new(std::fs::File::open(path).ok()?).read_to_string(&mut s).ok()?;
                } else {
                    std::fs::File::open(path).ok()?.read_to_string(&mut s).ok()?;
                }
                Some((s, log_date))
            } else {
                None
            }
        })
        .for_each(|(s, date)| {
            let mut parser = LogParser::new(date);

            s.lines().filter_map(|line| parser.parse(line))
            .for_each(|msg| {
                println!("{:?}", msg);
            });
        });
    println!("Hello, world!");
}
