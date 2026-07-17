use chrono::{
    DateTime, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone,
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
    #[allow(dead_code)]
    pub line_number: usize,
    pub player: &'a str,
    pub message: &'a str,
}

pub fn determine_log_date(path: &Path, modified_time: SystemTime) -> NaiveDate {
    static RE: OnceLock<Regex> = OnceLock::new();

    let re = RE.get_or_init(|| Regex::new(r"(\d{4}-\d{2}-\d{2})-\d+\.log(?:\.gz)?$").unwrap());

    if let Some(name) = path.file_name().and_then(|s| s.to_str())
        && let Some(cap) = re.captures(name)
        && let Ok(date) = NaiveDate::parse_from_str(&cap[1], "%Y-%m-%d")
    {
        return date;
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
        let naive = self.parse_timestamp(line)?;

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

    fn parse_timestamp(&mut self, line: &str) -> Option<NaiveDateTime> {
        if let Some(naive) = parse_new_timestamp(line) {
            self.current_date = naive.date();
            self.last_time = Some(naive.time());
            return Some(naive);
        }

        let time = parse_old_timestamp(line)?;

        if let Some(last) = self.last_time
            && time < last
        {
            self.current_date += Duration::days(1);
        }
        self.last_time = Some(time);

        Some(self.current_date.and_time(time))
    }
}

fn parse_old_timestamp(line: &str) -> Option<NaiveTime> {
    static OLD_TIME_RE: OnceLock<Regex> = OnceLock::new();

    let re = OLD_TIME_RE.get_or_init(|| Regex::new(r"^\[(\d{2}:\d{2}:\d{2})\]").unwrap());
    let caps = re.captures(line)?;
    NaiveTime::parse_from_str(caps.get(1)?.as_str(), "%H:%M:%S").ok()
}

fn parse_new_timestamp(line: &str) -> Option<NaiveDateTime> {
    static NEW_TIME_RE: OnceLock<Regex> = OnceLock::new();

    let re = NEW_TIME_RE.get_or_init(|| {
        Regex::new(r"^\[(\d{2})([A-Za-z]{3})(\d{4}) (\d{2}:\d{2}:\d{2})(?:\.\d+)?\]").unwrap()
    });
    let caps = re.captures(line)?;

    let day = caps.get(1)?.as_str().parse().ok()?;
    let month = month_number(caps.get(2)?.as_str())?;
    let year = caps.get(3)?.as_str().parse().ok()?;
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    let time = NaiveTime::parse_from_str(caps.get(4)?.as_str(), "%H:%M:%S").ok()?;

    Some(date.and_time(time))
}

fn month_number(month: &str) -> Option<u32> {
    match month.to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, Timelike};

    #[test]
    fn parses_old_timestamp_chat_line() {
        let mut parser = LogParser::new(NaiveDate::from_ymd_opt(2026, 6, 4).unwrap());

        let msg = parser
            .parse("[15:04:44] [Server thread/INFO]: <Steve> hello")
            .unwrap();

        assert_eq!(msg.timestamp.year(), 2026);
        assert_eq!(msg.timestamp.month(), 6);
        assert_eq!(msg.timestamp.day(), 4);
        assert_eq!(msg.timestamp.hour(), 15);
        assert_eq!(msg.timestamp.minute(), 4);
        assert_eq!(msg.timestamp.second(), 44);
        assert_eq!(msg.player, "Steve");
        assert_eq!(msg.message, "hello");
    }

    #[test]
    fn parses_new_timestamp_chat_line() {
        let mut parser = LogParser::new(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());

        let msg = parser
            .parse("[04Jun2026 15:04:44.195] [Server thread/INFO] [minecraft/MinecraftServer/]: <Alex> hello")
            .unwrap();

        assert_eq!(msg.timestamp.year(), 2026);
        assert_eq!(msg.timestamp.month(), 6);
        assert_eq!(msg.timestamp.day(), 4);
        assert_eq!(msg.timestamp.hour(), 15);
        assert_eq!(msg.timestamp.minute(), 4);
        assert_eq!(msg.timestamp.second(), 44);
        assert_eq!(msg.player, "Alex");
        assert_eq!(msg.message, "hello");
    }

    #[test]
    fn ignores_new_timestamp_non_chat_line() {
        let mut parser = LogParser::new(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());

        let msg = parser.parse("[04Jun2026 15:04:44.195] [Server thread/INFO] [net.minecraft.server.MinecraftServer/]: TheRealKamisama joined the game");

        assert!(msg.is_none());
    }
}
