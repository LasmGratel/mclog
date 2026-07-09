use chrono::{
    DateTime,
    Duration,
    Local,
    LocalResult,
    NaiveDate,
    NaiveTime,
    TimeZone,
};
use regex::Regex;
use std::{path::Path, sync::OnceLock, time::SystemTime};

pub struct LogParser {
    current_date: NaiveDate,
    last_time: Option<NaiveTime>,
    line_number: usize,
}

#[derive(Debug)]
pub struct ChatMessage<'a> {
    pub timestamp: DateTime<Local>,
    pub line_number: usize,
    pub player: &'a str,
    pub message: &'a str,
}

pub fn determine_log_date(
    path: &Path,
    modified_time: SystemTime,
) -> NaiveDate {
    static RE: OnceLock<Regex> = OnceLock::new();

    let re = RE.get_or_init(|| {
        Regex::new(r"(\d{4}-\d{2}-\d{2})-\d+\.log(?:\.gz)?$")
            .unwrap()
    });

    if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
        if let Some(cap) = re.captures(name) {
            if let Ok(date) =
                NaiveDate::parse_from_str(&cap[1], "%Y-%m-%d")
            {
                return date;
            }
        }
    }

    let modified: DateTime<Local> = modified_time.into();
    modified.date_naive()
}

impl LogParser {
    pub fn new(created: NaiveDate) -> Self {
        Self {
            current_date: created,
            last_time: None,
            line_number: 0,
        }
    }

    pub fn parse<'a>(&mut self, line: &'a str) -> Option<ChatMessage<'a>> {
             static TIME_RE: OnceLock<Regex> = OnceLock::new();

        let re = TIME_RE.get_or_init(|| {
            Regex::new(r"^\[(\d{2}:\d{2}:\d{2})\]").unwrap()
        });

        // ---------- 提取时间 ----------
        let caps = re.captures(line)?;
        let time = NaiveTime::parse_from_str(
            caps.get(1)?.as_str(),
            "%H:%M:%S",
        ).ok()?;

        if let Some(last) = self.last_time {
            if time < last {
                self.current_date += Duration::days(1);
            }
        }
        self.last_time = Some(time);

        // ---------- 定位聊天内容 ----------
        //
        // 必须存在 ": <"
        //
        let start = line.rfind(": <")?;

        // 去掉 ": "
        let chat = &line[start + 2..];

        // 必须以 "<" 开头
        if !chat.starts_with('<') {
            return None;
        }

        // 找到 >
        let end = chat.find('>')?;

        let player = &chat[1..end];

        // 玩家名不能为空
        if player.is_empty() {
            return None;
        }

        // 消息
        let message = chat[end + 1..]
            .strip_prefix(' ')
            .unwrap_or(&chat[end + 1..]);

        // 如果时间倒退，说明跨天
        if let Some(last) = self.last_time {
            if time < last {
                self.current_date += Duration::days(1);
            }
        }

        self.last_time = Some(time);

        let naive = self.current_date.and_time(time);

        let timestamp = match Local.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt,
            LocalResult::Ambiguous(dt, _) => dt,
            LocalResult::None => return None,
        };

        let last_line_number = self.line_number;
        self.line_number += 1;

        Some(ChatMessage {
            timestamp,
            player,
            message,
            line_number: last_line_number,
        })
    }
}