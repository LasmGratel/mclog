use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use chrono::NaiveDate;
use flate2::read::GzDecoder;
use indicatif::{ParallelProgressIterator, ProgressBar, ProgressStyle};
use rayon::prelude::*;
use tantivy::directory::MmapDirectory;
use tantivy::{DateTime, Index, doc};
use walkdir::WalkDir;

use crate::parser::{self, LogParser};
use crate::schema::{
    MESSAGE_FIELD, PLAYER_FIELD, SERVER_NAME_FIELD, TIMESTAMP_FIELD, build_schema,
    register_tokenizer,
};

#[derive(Clone)]
pub struct LogFileEntry {
    pub path: PathBuf,
    pub log_date: NaiveDate,
    pub server_name: String,
}

pub fn collect_log_files(logs_dir: &Path, server_name: &str) -> Vec<LogFileEntry> {
    let abs_logs_dir = logs_dir
        .canonicalize()
        .unwrap_or_else(|_| logs_dir.to_path_buf());

    WalkDir::new(&abs_logs_dir)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter(|e| {
            e.path()
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some("logs")
        })
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let ctime = meta.created().or_else(|_| meta.modified()).ok()?;
            let log_date = parser::determine_log_date(e.path(), ctime);
            Some(LogFileEntry {
                path: e.path().to_owned(),
                log_date,
                server_name: server_name.to_string(),
            })
        })
        .collect()
}

pub fn index_log_files(index_dir: PathBuf, files: Vec<LogFileEntry>) {
    let files = dedupe_log_files(files);
    if files.is_empty() {
        eprintln!("未发现可索引的日志文件。");
        return;
    }

    let schema = build_schema();

    let index = Index::open_or_create(MmapDirectory::open(&index_dir).unwrap(), schema).unwrap();
    register_tokenizer(&index);

    let schema = index.schema();
    let timestamp_field = schema.get_field(TIMESTAMP_FIELD).unwrap();
    let player_field = schema.get_field(PLAYER_FIELD).unwrap();
    let message_field = schema.get_field(MESSAGE_FIELD).unwrap();
    let server_name_field = schema.get_field(SERVER_NAME_FIELD).unwrap_or_else(|_| {
        panic!(
            "索引 schema 缺少 server_name 字段，请删除旧索引目录或使用新的 --index-dir 后重新建立索引"
        )
    });

    let writer = index.writer(50_000_000).unwrap();
    writer.delete_all_documents().unwrap();
    let index_writer = Mutex::new(writer);
    let seen_file_hashes = Mutex::new(HashSet::new());
    let skipped_duplicate_hashes = AtomicUsize::new(0);

    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    files
        .par_iter()
        .progress_with(pb.clone())
        .filter_map(|entry| {
            let mut s = String::new();
            if entry.path.extension().and_then(|ext| ext.to_str()) == Some("gz") {
                GzDecoder::new(std::fs::File::open(&entry.path).ok()?)
                    .read_to_string(&mut s)
                    .ok()?;
            } else {
                std::fs::File::open(&entry.path)
                    .ok()?
                    .read_to_string(&mut s)
                    .ok()?;
            }
            let hash = blake3::hash(s.as_bytes());

            if !seen_file_hashes.lock().unwrap().insert(hash) {
                skipped_duplicate_hashes.fetch_add(1, Ordering::Relaxed);
                return None;
            }

            Some((s, entry.log_date, entry.server_name.clone()))
        })
        .for_each(|(s, date, server_name)| {
            let mut parser = LogParser::new(date);

            let messages: Vec<_> = s
                .lines()
                .filter_map(|line| parser.parse(line))
                .map(|msg| (msg.timestamp, msg.player.to_owned(), msg.message.to_owned()))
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
                        server_name_field => server_name.clone(),
                    ))
                    .unwrap();
            }
        });

    let skipped = skipped_duplicate_hashes.load(Ordering::Relaxed);
    if skipped > 0 {
        eprintln!("跳过 {skipped} 个内容重复的日志文件。");
    }

    index_writer.lock().unwrap().commit().unwrap();
    pb.finish_with_message("索引完成");
}

pub fn cmd_index(logs_dir: PathBuf, index_dir: PathBuf) {
    let files = collect_log_files(&logs_dir, "");
    index_log_files(index_dir, files);
}

fn dedupe_log_files(files: Vec<LogFileEntry>) -> Vec<LogFileEntry> {
    let original_len = files.len();
    let mut seen = HashSet::new();
    let mut deduped = Vec::with_capacity(files.len());

    for entry in files {
        let path_key = entry
            .path
            .canonicalize()
            .unwrap_or_else(|_| entry.path.clone());
        let key = (entry.server_name.clone(), path_key);
        if seen.insert(key) {
            deduped.push(entry);
        }
    }

    let skipped = original_len.saturating_sub(deduped.len());
    if skipped > 0 {
        eprintln!("跳过 {skipped} 个重复日志文件。");
    }

    deduped
}
