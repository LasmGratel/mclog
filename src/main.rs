mod api;
mod indexer;
mod mcsm;
mod parser;
mod schema;
mod search;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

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
    /// 扫描 MCSManager 实例并按服务器名称标记聊天记录出处
    Mcsm {
        /// MCSManager 数据目录，必须包含 InstanceData 和 InstanceConfig
        root_dir: PathBuf,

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

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Index {
            logs_dir,
            index_dir,
        } => indexer::cmd_index(logs_dir, index_dir),
        Commands::Mcsm {
            root_dir,
            index_dir,
        } => mcsm::cmd_mcsm(root_dir, index_dir),
        Commands::Search {
            query,
            index_dir,
            limit,
        } => search::cmd_search(query, index_dir, limit),
        Commands::Serve { index_dir, bind } => api::cmd_serve(index_dir, bind).await,
    }
}
