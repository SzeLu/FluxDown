//! 影视刮削的纯数据模型与发布名清洗规则。
//!
//! 雷达拿到的是 BT 发布名（`Show.Name.S02E05.1080p.WEB-DL.x265-GROUP`），不是影视标题。
//! 这里把发布参数剥掉，给出可供影视库搜索的候选标题；真正的查询与结果显示在 daemon /
//! 客户端完成。本模块不联网、不依赖 i18n。

use serde::{Deserialize, Serialize};

/// 刮削得到的媒体类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    /// 电影。
    Movie,
    /// 电视剧。
    #[default]
    Tv,
    /// 动画（TMDB 的动画剧集也归这里）。
    Anime,
}

impl MediaType {
    /// wire / i18n 短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Tv => "tv",
            Self::Anime => "anime",
        }
    }
}

/// 刮削来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSource {
    /// 未指定。
    #[default]
    Unknown,
    /// The Movie Database。
    Tmdb,
    /// 豆瓣。
    Douban,
}

impl MediaSource {
    /// wire / i18n 短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Tmdb => "tmdb",
            Self::Douban => "douban",
        }
    }
}

/// 一条影视刮削结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// 中文标题（用于列表主标题）。
    pub title_zh: String,
    /// 原语言标题。
    pub original_title: String,
    /// 首播 / 上映年份。
    pub year: Option<u16>,
    /// 影视类型。
    pub media_type: MediaType,
    /// 简介（可能为空）。
    pub overview: String,
    /// 来源。
    pub source: MediaSource,
    /// 来源站点上的条目 ID。
    pub external_id: String,
}

impl MediaInfo {
    /// 用 JSON 文本保存（DB 的 `media_json` 列与导出文件共用）。
    pub fn to_json(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    /// 从 JSON 文本解析；坏数据当没有刮削过。
    pub fn from_json(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// 发布名里常见的技术参数 / 发布组标记：这些 token 一定不是标题的一部分。
const NOISE_TOKENS: &[&str] = &[
    "bluray",
    "blu-ray",
    "bdrip",
    "brrip",
    "bd25",
    "bd50",
    "remux",
    "web-dl",
    "webdl",
    "webrip",
    "web",
    "hdtv",
    "hdtvrip",
    "dvdrip",
    "dvd",
    "hdrip",
    "cam",
    "hdcam",
    "ts",
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "h.264",
    "h.265",
    "av1",
    "vp9",
    "xvid",
    "divx",
    "2160p",
    "1080p",
    "1080i",
    "720p",
    "720i",
    "480p",
    "4k",
    "uhd",
    "fhd",
    "hd",
    "sd",
    "10bit",
    "8bit",
    "hdr",
    "dv",
    "atmos",
    "truehd",
    "dts",
    "dts-hd",
    "dts-hdma",
    "dts-x",
    "ac3",
    "eac3",
    "dd",
    "ddp",
    "aac",
    "flac",
    "opus",
    "mp3",
    "lpcm",
    "pcm",
    "dd5",
    "ddp5",
    "flac",
    "lossless",
    "320kbps",
    "320k",
    "multi",
    "multilingual",
    "subbed",
    "dubbed",
    "chinese",
    "english",
    "japanese",
    "korean",
    "russian",
    "french",
    "german",
    "spanish",
    "complete",
    "internal",
    "repack",
    "proper",
    "extended",
    "unrated",
    "directors",
    "cut",
    "limited",
    "authentic",
    "readnfo",
    "sample",
    "proof",
    "group",
    "rar-bg",
    "ntb",
    "rarbg",
    "eztv",
    "yify",
    "yts",
    "psa",
    "galaxytv",
    "speed",
    "loki",
    "sva",
    "ion10",
    "playweb",
    "dl",
    "h",
    "season",
    "episode",
    "set",
    "box",
    "dir",
    "sub",
    "subs",
    "hi",
    "eng",
    "chi",
];

/// 从 BT 发布名里提取最多 4 个影视库搜索候选标题。
///
/// 规则（按优先级）：
/// 1. 括号里的字幕组 / 发布组标记丢弃，但如果括号里是纯中文 / 日文标题则保留；
/// 2. 去掉 `S02E05` / `1x05` / 年份 / 分辨率 / 编码 / 音轨 / 发布组等参数；
/// 3. 完整清洗结果优先，其次每个独立片段（例如 `[片名][年份]` 里的片名）。
pub fn search_candidates(name: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    push_unique(&mut candidates, clean_fragment(name));

    // 方括号 / 圆括号里的片段：通常是标题或字幕组名，分别试试。
    for segment in bracket_segments(name) {
        let cleaned = clean_fragment(segment);
        push_unique(&mut candidates, cleaned);
    }

    // 点 / 空格 / 下划线分隔的片段里，挑像标题的那一段（连续字母或 CJK）。
    let mut longest = String::new();
    for segment in name.split(|ch: char| {
        !ch.is_alphanumeric() && !matches!(ch, ' ' | '\'' | '’' | '-' | ':' | '，' | '、' | '。')
    }) {
        let cleaned = clean_fragment(segment);
        if cleaned.chars().count() >= 2 && cleaned.chars().count() > longest.chars().count() {
            longest = cleaned;
        }
    }
    push_unique(&mut candidates, longest);

    candidates.truncate(4);
    candidates
}

/// 去掉发布参数，清洗成一个搜索片段。
fn clean_fragment(raw: &str) -> String {
    let lower = raw.to_lowercase();
    let mut words: Vec<&str> = Vec::new();
    for token in lower
        .split(|ch: char| {
            !(ch.is_alphanumeric() || matches!(ch, '\'' | '’' | '&' | '+' | ':' | '，' | '、'))
        })
        .filter(|token| !token.is_empty())
    {
        let trimmed = token.trim_matches(|ch: char| ch == '-' || ch == '_' || ch == '.');
        if trimmed.is_empty() || is_noise(trimmed) {
            continue;
        }
        // 用原串对应位置的切片保留大小写（模型搜索时大小写不敏感，但中文名要原样）。
        words.push(trimmed);
    }
    let mut joined = String::new();
    for word in words {
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(word);
    }
    joined.trim().to_owned()
}

/// 判断一个 token 是不是发布参数。
fn is_noise(token: &str) -> bool {
    if token.len() == 4 && token.chars().all(|ch| ch.is_ascii_digit()) {
        let Ok(year) = token.parse::<u16>() else {
            return false;
        };
        return (1900..=2099).contains(&year);
    }
    if token.ends_with('p') || token.ends_with('i') {
        if let Some(digits) = token.get(..token.len() - 1)
            && !digits.is_empty()
            && digits.chars().all(|ch| ch.is_ascii_digit())
        {
            return true;
        }
    }
    if token.len() <= 3 && token.chars().all(|ch| ch.is_ascii_digit()) {
        return true;
    }
    // S01E02 / S01 / E02 / 1x05 / EP02。
    if let Some((left, right)) = token.split_once('e')
        && !left.is_empty()
        && right.len() <= 3
        && left.chars().all(|ch| ch.is_ascii_digit() || ch == 's')
        && left.starts_with('s')
        && right.chars().all(|ch| ch.is_ascii_digit())
    {
        return true;
    }
    if let Some((left, right)) = token.split_once('x')
        && !left.is_empty()
        && right.len() <= 3
        && left.chars().all(|ch| ch.is_ascii_digit())
        && right.chars().all(|ch| ch.is_ascii_digit())
    {
        return true;
    }
    // 中文「第05集 / 第一季」交给 CJK 分支，这里不处理。
    NOISE_TOKENS.contains(&token)
}

/// 提取各种括号里的片段。
fn bracket_segments(name: &str) -> Vec<&str> {
    const PAIRS: [(char, char); 4] = [('[', ']'), ('【', '】'), ('(', ')'), ('（', '）')];
    let mut segments = Vec::new();
    let chars: Vec<(usize, char)> = name.char_indices().collect();
    for (open, close) in PAIRS {
        let mut cursor = 0usize;
        while cursor < chars.len() {
            if chars[cursor].1 != open {
                cursor += 1;
                continue;
            }
            let start = chars[cursor].0 + open.len_utf8();
            let mut end = None;
            for (index, ch) in &chars[cursor + 1..] {
                if *ch == close {
                    end = Some(*index);
                    break;
                }
            }
            let Some(end) = end else {
                cursor += 1;
                continue;
            };
            if let Some(segment) = name.get(start..end) {
                segments.push(segment);
            }
            cursor = chars
                .iter()
                .position(|(index, _)| *index > end)
                .unwrap_or(chars.len());
        }
    }
    segments.sort_by_key(|segment| std::cmp::Reverse(segment.chars().count()));
    segments
}

fn push_unique(target: &mut Vec<String>, candidate: String) {
    if candidate.len() < 2 || candidate.chars().count() > 120 {
        return;
    }
    if target
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&candidate))
    {
        return;
    }
    target.push(candidate);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_movie_name_is_cleaned() {
        assert_eq!(
            search_candidates("Холодное сердце 2013 BDRip 1080p x264 DTS-RARBG"),
            vec!["холодное сердце"]
        );
    }

    #[test]
    fn english_series_name_is_cleaned() {
        let candidates = search_candidates("The.Last.of.Us.S02E03.1080p.WEB-DL.DDP5.1.H.264-NTb");
        assert_eq!(
            candidates.first().map(String::as_str),
            Some("the last of us")
        );
    }

    #[test]
    fn chinese_and_japanese_names_survive_release_noise() {
        let chinese = search_candidates("三体 第一季 第08集 4K WEB-DL H265");
        assert!(
            chinese.iter().any(|name| name.contains("三体")),
            "{chinese:?}"
        );
        let japanese = search_candidates("【アニメ】葬送のフリーレン 第10話 1080p HEVC");
        assert!(
            japanese.iter().any(|name| name.contains("葬送")),
            "{japanese:?}"
        );
    }

    #[test]
    fn mcdonald_and_dodds_release_name_is_cleaned() {
        let candidates =
            search_candidates("McDonald.And.Dodds.S01E01.1080p.WEB-DL.DDP5.1.H.264-RARBG");
        assert_eq!(
            candidates.first().map(String::as_str),
            Some("mcdonald and dodds")
        );
    }

    #[test]
    fn harry_potter_chamber_of_secrets_release_name_is_cleaned() {
        let candidates = search_candidates("Harry.Potter.and.the.Chamber.of.Secrets.2002.Extended");
        assert_eq!(
            candidates.first().map(String::as_str),
            Some("harry potter and the chamber of secrets"),
            "年份与 Extended 版本后缀都不该进入搜索词"
        );
    }

    #[test]
    fn bracketed_title_is_kept() {
        let candidates = search_candidates("[Frozen.2013][1080p][Bluray][RARBG]");
        assert_eq!(candidates.first().map(String::as_str), Some("frozen"));
    }

    #[test]
    fn media_info_json_round_trip() {
        let info = MediaInfo {
            title_zh: "冰雪奇缘".to_owned(),
            original_title: "Frozen".to_owned(),
            year: Some(2013),
            media_type: MediaType::Movie,
            overview: ".".to_owned(),
            source: MediaSource::Tmdb,
            external_id: "123".to_owned(),
        };
        let json = info.to_json().expect("json");
        assert_eq!(MediaInfo::from_json(&json), Some(info));
        assert_eq!(MediaInfo::from_json("not json"), None);
    }
}
