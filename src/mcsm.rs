use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

use crate::indexer::{collect_log_files, index_log_files};

#[derive(Deserialize)]
struct McsmInstanceConfig {
    nickname: String,
    cwd: PathBuf,
}

pub fn cmd_mcsm(root_dir: PathBuf, index_dir: PathBuf) {
    let root_dir = root_dir.canonicalize().unwrap_or(root_dir);
    let instance_data_dir = root_dir.join("InstanceData");
    let instance_config_dir = root_dir.join("InstanceConfig");

    if !instance_data_dir.is_dir() {
        panic!(
            "目录校验失败：未找到 InstanceData 目录：{}",
            instance_data_dir.display()
        );
    }

    if !instance_config_dir.is_dir() {
        panic!(
            "目录校验失败：未找到 InstanceConfig 目录：{}",
            instance_config_dir.display()
        );
    }

    let mut files = Vec::new();
    let config_entries = fs::read_dir(&instance_config_dir)
        .unwrap_or_else(|err| panic!("读取 InstanceConfig 失败：{err}"));

    for entry in config_entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }

        let file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(err) => {
                eprintln!("跳过配置 {}：无法打开文件：{err}", path.display());
                continue;
            }
        };

        let config: McsmInstanceConfig = match serde_json::from_reader(file) {
            Ok(config) => config,
            Err(err) => {
                eprintln!("跳过配置 {}：JSON 解析失败：{err}", path.display());
                continue;
            }
        };

        let server_name = config.nickname.trim();
        if server_name.is_empty() {
            eprintln!("跳过配置 {}：nickname 为空", path.display());
            continue;
        }

        let cwd = if config.cwd.is_relative() {
            root_dir.join(config.cwd)
        } else {
            config.cwd
        };

        if !cwd.is_dir() {
            eprintln!(
                "跳过实例 {server_name}：cwd 不存在或不是目录：{}",
                cwd.display()
            );
            continue;
        }

        let mut instance_files = collect_log_files(&cwd, server_name);
        println!(
            "实例 {server_name}：发现 {} 个日志文件",
            instance_files.len()
        );
        files.append(&mut instance_files);
    }

    if files.is_empty() {
        eprintln!("未发现可索引的 MCSManager 实例日志。");
        return;
    }

    index_log_files(index_dir, files);
}
