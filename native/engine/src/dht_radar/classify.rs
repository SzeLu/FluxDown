//! 种子名的离线识别：判断语言与内容类型，并解析发布名里的季集、年份、清晰度等参数。
//!
//! DHT 雷达采到的资源名是「作品名 + 一堆发布参数」的混合体，语言五花八门（俄语、日语、
//! 韩语、英语……）。这里全部用纯字符串规则判断：不联网、不带词典、不依赖 i18n——
//! 认不出来就返回 [`Language::Unknown`] / [`Kind::Unknown`]，客户端只显示原名。
//!
//! 识别结果只用于展示与筛选（[`NameTags`] 全部是 `Copy` 的小值），不参与下载逻辑。

/// 名称里出现的文字系统判定出的语言。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    /// 中文（有汉字且没有假名 / 谚文）。
    Chinese,
    /// 日文（含平假名 / 片假名）。
    Japanese,
    /// 韩文（含谚文）。
    Korean,
    /// 俄文。
    Russian,
    /// 乌克兰文（西里尔字母里出现 і / ї / є / ґ）。
    Ukrainian,
    /// 英文。
    English,
    /// 西班牙文。
    Spanish,
    /// 法文。
    French,
    /// 德文。
    German,
    /// 葡萄牙文。
    Portuguese,
    /// 波兰文。
    Polish,
    /// 土耳其文。
    Turkish,
    /// 越南文。
    Vietnamese,
    /// 泰文。
    Thai,
    /// 阿拉伯文。
    Arabic,
    /// 希伯来文。
    Hebrew,
    /// 希腊文。
    Greek,
    /// 印地文（天城文）。
    Hindi,
    /// 名称里没有任何可判定的文字。
    #[default]
    Unknown,
}

impl Language {
    /// wire 与 i18n 用的短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::Russian => "ru",
            Self::Ukrainian => "uk",
            Self::English => "en",
            Self::Spanish => "es",
            Self::French => "fr",
            Self::German => "de",
            Self::Portuguese => "pt",
            Self::Polish => "pl",
            Self::Turkish => "tr",
            Self::Vietnamese => "vi",
            Self::Thai => "th",
            Self::Arabic => "ar",
            Self::Hebrew => "he",
            Self::Greek => "el",
            Self::Hindi => "hi",
            Self::Unknown => "unknown",
        }
    }

    /// 由 wire 短码解析；未知值返回 `None`。
    pub fn parse(code: &str) -> Option<Self> {
        Some(match code {
            "zh" => Self::Chinese,
            "ja" => Self::Japanese,
            "ko" => Self::Korean,
            "ru" => Self::Russian,
            "uk" => Self::Ukrainian,
            "en" => Self::English,
            "es" => Self::Spanish,
            "fr" => Self::French,
            "de" => Self::German,
            "pt" => Self::Portuguese,
            "pl" => Self::Polish,
            "tr" => Self::Turkish,
            "vi" => Self::Vietnamese,
            "th" => Self::Thai,
            "ar" => Self::Arabic,
            "he" => Self::Hebrew,
            "el" => Self::Greek,
            "hi" => Self::Hindi,
            "unknown" => Self::Unknown,
            _ => return None,
        })
    }
}

/// 内容类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// 电影。
    Movie,
    /// 剧集 / 综艺。
    Series,
    /// 动漫。
    Anime,
    /// 音乐（专辑、单曲、无损、演唱会）。
    Music,
    /// 软件（含破解包）。
    Software,
    /// 游戏。
    Game,
    /// 电子书 / 漫画。
    Ebook,
    /// 课程 / 教程。
    Course,
    /// 图片 / 写真 / 图包。
    Pictures,
    /// 认不出类型。
    #[default]
    Unknown,
}

impl Kind {
    /// wire 与 i18n 用的短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
            Self::Anime => "anime",
            Self::Music => "music",
            Self::Software => "software",
            Self::Game => "game",
            Self::Ebook => "ebook",
            Self::Course => "course",
            Self::Pictures => "pictures",
            Self::Unknown => "unknown",
        }
    }

    /// 由 wire 短码解析；未知值返回 `None`。
    pub fn parse(code: &str) -> Option<Self> {
        Some(match code {
            "movie" => Self::Movie,
            "series" => Self::Series,
            "anime" => Self::Anime,
            "music" => Self::Music,
            "software" => Self::Software,
            "game" => Self::Game,
            "ebook" => Self::Ebook,
            "course" => Self::Course,
            "pictures" => Self::Pictures,
            "unknown" => Self::Unknown,
            _ => return None,
        })
    }
}

/// 分辨率。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// 2160p / 4K / UHD。
    Uhd2160,
    /// 1080p / FHD。
    Fhd1080,
    /// 720p / HD。
    Hd720,
    /// 480p。
    Sd480,
    /// 更低的 360p / 240p。
    Low,
}

impl Resolution {
    /// wire 与 i18n 用的短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::Uhd2160 => "2160p",
            Self::Fhd1080 => "1080p",
            Self::Hd720 => "720p",
            Self::Sd480 => "480p",
            Self::Low => "low",
        }
    }
}

/// 片源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// BluRay / BDRip 等蓝光源。
    BluRay,
    /// Remux（蓝光原盘无损重封装）。
    Remux,
    /// WEB-DL / WEBRip 等流媒体源。
    Web,
    /// HDTV 录制。
    Hdtv,
    /// DVD 源。
    Dvd,
    /// 枪版 / 摄录。
    Cam,
}

impl Source {
    /// wire 与 i18n 用的短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::BluRay => "bluray",
            Self::Remux => "remux",
            Self::Web => "web",
            Self::Hdtv => "hdtv",
            Self::Dvd => "dvd",
            Self::Cam => "cam",
        }
    }
}

/// 视频编码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// H.264 / AVC / x264。
    H264,
    /// H.265 / HEVC / x265。
    H265,
    /// AV1。
    Av1,
    /// VP9。
    Vp9,
    /// XviD / DivX 等旧编码。
    Mpeg4,
}

impl Codec {
    /// wire 与 i18n 用的短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::H265 => "h265",
            Self::Av1 => "av1",
            Self::Vp9 => "vp9",
            Self::Mpeg4 => "mpeg4",
        }
    }
}

/// 音轨编码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audio {
    /// DTS 系列（含 DTS-HD / DTS:X）。
    Dts,
    /// Dolby Digital / AC3 / EAC3 / DD+。
    Dolby,
    /// Dolby Atmos。
    Atmos,
    /// Dolby TrueHD。
    TrueHd,
    /// AAC。
    Aac,
    /// FLAC 无损。
    Flac,
    /// Opus。
    Opus,
    /// MP3。
    Mp3,
    /// 未压缩 PCM / LPCM。
    Pcm,
}

impl Audio {
    /// wire 与 i18n 用的短码。
    pub fn code(self) -> &'static str {
        match self {
            Self::Dts => "dts",
            Self::Dolby => "dolby",
            Self::Atmos => "atmos",
            Self::TrueHd => "truehd",
            Self::Aac => "aac",
            Self::Flac => "flac",
            Self::Opus => "opus",
            Self::Mp3 => "mp3",
            Self::Pcm => "pcm",
        }
    }
}

/// 一条种子名的识别结果。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NameTags {
    /// 语言。
    pub language: Language,
    /// 内容类型。
    pub kind: Kind,
    /// 季（`S02` / `第2季` / `Season 2`）。
    pub season: Option<u16>,
    /// 集（`E05` / `EP05` / `第5集`）。
    pub episode: Option<u16>,
    /// 年份。
    pub year: Option<u16>,
    /// 分辨率。
    pub resolution: Option<Resolution>,
    /// 片源。
    pub source: Option<Source>,
    /// 视频编码。
    pub codec: Option<Codec>,
    /// 音轨。
    pub audio: Option<Audio>,
}

/// 识别一条种子名。
pub fn classify(name: &str) -> NameTags {
    let lower = name.to_lowercase();
    let language = detect_language(name);
    let (season, episode) = parse_season_episode(&lower);
    let mut tags = NameTags {
        language,
        season,
        episode,
        year: parse_year(&lower),
        resolution: parse_resolution(&lower),
        source: parse_source(&lower),
        codec: parse_codec(&lower),
        audio: parse_audio(&lower),
        kind: Kind::Unknown,
    };
    tags.kind = detect_kind(&lower, &tags);
    tags
}

/// 判定名称的语言。
///
/// 顺序即优先级：假名 / 谚文是决定性证据；只有汉字时按中文处理（日文纯汉字的标题
/// 极少见，认成中文也不会误导）；西里尔字母再看有没有乌克兰语特有字母；拉丁字母
/// 则靠各语言的专属变音字母打分，都没有就当英文（发布名以英文为主）。
pub fn detect_language(name: &str) -> Language {
    let mut han = 0usize;
    let mut kana = 0usize;
    let mut hangul = 0usize;
    let mut cyrillic = 0usize;
    let mut ukrainian_letters = 0usize;
    let mut thai = 0usize;
    let mut arabic = 0usize;
    let mut hebrew = 0usize;
    let mut greek = 0usize;
    let mut devanagari = 0usize;
    let mut latin = 0usize;
    for ch in name.chars() {
        match u32::from(ch) {
            0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9D => kana += 1,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF21..=0xFF5A => han += 1,
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => hangul += 1,
            0x0400..=0x04FF => {
                cyrillic += 1;
                if matches!(ch, 'і' | 'ї' | 'є' | 'ґ' | 'І' | 'Ї' | 'Є' | 'Ґ') {
                    ukrainian_letters += 1;
                }
            }
            0x0E00..=0x0E7F => thai += 1,
            0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF => arabic += 1,
            0x0590..=0x05FF => hebrew += 1,
            0x0370..=0x03FF | 0x1F00..=0x1FFF => greek += 1,
            0x0900..=0x097F => devanagari += 1,
            // 拉丁字母：基本区 + 拉丁扩展（变音字母）。
            0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F | 0x1E00..=0x1EFF => latin += 1,
            _ => {}
        }
    }
    if kana > 0 {
        return Language::Japanese;
    }
    if hangul > 0 {
        return Language::Korean;
    }
    if han > 0 {
        return Language::Chinese;
    }
    if cyrillic > 0 {
        return if ukrainian_letters > 0 {
            Language::Ukrainian
        } else {
            Language::Russian
        };
    }
    if thai > 0 {
        return Language::Thai;
    }
    if arabic > 0 {
        return Language::Arabic;
    }
    if hebrew > 0 {
        return Language::Hebrew;
    }
    if greek > 0 {
        return Language::Greek;
    }
    if devanagari > 0 {
        return Language::Hindi;
    }
    if latin == 0 {
        return Language::Unknown;
    }
    european_language(name)
}

/// 拉丁字母名称的语种打分：命中各自专属的变音字母最多者胜，并列时按表内顺序。
///
/// 只用「几乎不会串味」的字母：`ç` 在法 / 葡 / 土里都有，就不拿来判分；
/// 一个变音字母都没有时按英文处理。
fn european_language(name: &str) -> Language {
    const MARKERS: &[(Language, &[char])] = &[
        (
            Language::Vietnamese,
            &[
                'ơ', 'ư', 'đ', 'ạ', 'ả', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ', 'ế',
                'ề', 'ể', 'ễ', 'ệ', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ', 'ứ', 'ừ',
                'ử', 'ữ', 'ự', 'ỳ', 'ỵ', 'ỷ', 'ỹ',
            ],
        ),
        (Language::Polish, &['ą', 'ć', 'ę', 'ł', 'ń', 'ś', 'ź', 'ż']),
        (Language::Turkish, &['ı', 'ş', 'ğ']),
        (Language::German, &['ä', 'ö', 'ü', 'ß']),
        (Language::Portuguese, &['ã', 'õ']),
        (Language::Spanish, &['ñ', '¿', '¡']),
        (
            Language::French,
            &[
                'œ', 'æ', 'à', 'â', 'è', 'é', 'ê', 'ë', 'î', 'ï', 'ô', 'ù', 'û', 'ÿ',
            ],
        ),
    ];
    let lower = name.to_lowercase();
    let mut best: Option<(Language, usize)> = None;
    for (language, markers) in MARKERS {
        let hits = lower.chars().filter(|ch| markers.contains(ch)).count();
        if hits == 0 {
            continue;
        }
        match best {
            Some((_, top)) if hits <= top => {}
            _ => best = Some((*language, hits)),
        }
    }
    best.map(|(language, _)| language)
        .unwrap_or(Language::English)
}

/// 把名称切成小写 token：字母数字与连字符算 token 的一部分（`web-dl`、`x265-10bit`），
/// 其余字符（点、空格、下划线、各种括号）都是分隔符。
fn tokens(lower: &str) -> Vec<&str> {
    lower
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
        .filter(|token| !token.is_empty())
        .collect()
}

/// 名称末尾的扩展名（小写、只保留字母数字）。
fn extension(lower: &str) -> Option<&str> {
    let (_, ext) = lower.rsplit_once('.')?;
    let ext = ext.trim();
    if !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        Some(ext)
    } else {
        None
    }
}

fn parse_resolution(lower: &str) -> Option<Resolution> {
    for token in tokens(lower) {
        // `1080p`、`1080p-x265` 都算；只认前缀。
        let head = token.split('-').next().unwrap_or(token);
        let resolution = match head {
            "2160p" | "4k" | "uhd" => Resolution::Uhd2160,
            "1080p" | "1080i" | "fhd" => Resolution::Fhd1080,
            "720p" | "720i" | "hd" => Resolution::Hd720,
            "480p" | "480i" | "sd" => Resolution::Sd480,
            "360p" | "240p" => Resolution::Low,
            _ => continue,
        };
        return Some(resolution);
    }
    None
}

fn parse_source(lower: &str) -> Option<Source> {
    for token in tokens(lower) {
        let source = match token {
            "bluray" | "blu-ray" | "bdrip" | "brrip" | "bd25" | "bd50" | "bdremux" => {
                Source::BluRay
            }
            "remux" => Source::Remux,
            "web-dl" | "webdl" | "webrip" | "web" | "web-dlrip" => Source::Web,
            "hdtv" | "hdtvrip" | "pdtv" | "dsr" => Source::Hdtv,
            "dvdrip" | "dvd" | "dvd5" | "dvd9" | "hdrip" => Source::Dvd,
            "cam" | "hdcam" | "camrip" | "telesync" => Source::Cam,
            _ => continue,
        };
        return Some(source);
    }
    None
}

fn parse_codec(lower: &str) -> Option<Codec> {
    // `h.264` / `h.265` 里的点会被 token 切开，先看原始串。
    if lower.contains("h.265") {
        return Some(Codec::H265);
    }
    if lower.contains("h.264") {
        return Some(Codec::H264);
    }
    for token in tokens(lower) {
        let head = token.split('-').next().unwrap_or(token);
        let codec = match head {
            "x264" | "h264" | "avc" => Codec::H264,
            "x265" | "h265" | "hevc" => Codec::H265,
            "av1" => Codec::Av1,
            "vp9" => Codec::Vp9,
            "xvid" | "divx" | "mpeg2" | "mpeg4" => Codec::Mpeg4,
            _ => continue,
        };
        return Some(codec);
    }
    None
}

fn parse_audio(lower: &str) -> Option<Audio> {
    // 复合写法（`dd5.1`、`ddp5.1`、`dts-hd`）里的点会被 token 切开，先按整串看。
    const COMPOUND: &[(&str, Audio)] = &[
        ("atmos", Audio::Atmos),
        ("truehd", Audio::TrueHd),
        ("dts-hd", Audio::Dts),
        ("dts-x", Audio::Dts),
        ("eac3", Audio::Dolby),
        ("ddp5", Audio::Dolby),
        ("dd5", Audio::Dolby),
        ("ac3", Audio::Dolby),
        ("flac", Audio::Flac),
        ("opus", Audio::Opus),
        ("lpcm", Audio::Pcm),
    ];
    for (needle, audio) in COMPOUND {
        if lower.contains(needle) {
            return Some(*audio);
        }
    }
    for token in tokens(lower) {
        let audio = match token {
            "dts" | "dtshd" => Audio::Dts,
            "ac3" | "eac3" | "dd" | "ddp" => Audio::Dolby,
            "aac" | "aac2" | "aac5" => Audio::Aac,
            "flac" => Audio::Flac,
            "opus" => Audio::Opus,
            "mp3" | "320kbps" | "320k" => Audio::Mp3,
            "pcm" | "lpcm" => Audio::Pcm,
            _ => continue,
        };
        return Some(audio);
    }
    None
}

/// 解析季集：`S02E05`、`1x05`、`Season 2`、`第 2 季`、`EP05`、`E05`、`第5集`。
fn parse_season_episode(lower: &str) -> (Option<u16>, Option<u16>) {
    let bytes = lower.as_bytes();
    // `sNN eNN`：s 前必须是 token 边界，避免命中 subsplease / season 这类单词。
    for index in 0..bytes.len() {
        if bytes[index] != b's' || !boundary(bytes, index) {
            continue;
        }
        let mut cursor = index + 1;
        let season_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == season_start || cursor >= bytes.len() || bytes[cursor] != b'e' {
            continue;
        }
        let episode_start = cursor + 1;
        let mut end = episode_start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end == episode_start {
            continue;
        }
        // 切片起点都是 ASCII 数字 / 字母，索引一定落在字符边界；仍用 get 兜底，
        // 避免异常名字触发 UTF-8 边界 panic。
        let (Some(season_text), Some(episode_text)) = (
            lower.get(season_start..cursor),
            lower.get(episode_start..end),
        ) else {
            continue;
        };
        let season = parse_number(season_text);
        let episode = parse_number(episode_text);
        return (season, episode);
    }
    // `1x05`：左右两段数字都必须是完整 token（`x265` 这种编码名不算）。
    for index in 0..bytes.len() {
        if bytes[index] != b'x' {
            continue;
        }
        let mut left = index;
        while left > 0 && bytes[left - 1].is_ascii_digit() {
            left -= 1;
        }
        if left == index || !boundary(bytes, left) {
            continue;
        }
        let mut right = index + 1;
        while right < bytes.len() && bytes[right].is_ascii_digit() {
            right += 1;
        }
        if right == index + 1 || right < bytes.len() && bytes[right].is_ascii_alphanumeric() {
            continue;
        }
        let (Some(season_text), Some(episode_text)) =
            (lower.get(left..index), lower.get(index + 1..right))
        else {
            continue;
        };
        return (parse_number(season_text), parse_number(episode_text));
    }
    let season = cjk_number(lower, '第', &['季']).or_else(|| token_number(lower, "season"));
    let episode = cjk_number(lower, '第', &['集', '话', '話'])
        .or_else(|| token_number(lower, "episode"))
        .or_else(|| token_number(lower, "ep"))
        .or_else(|| token_number(lower, "e"));
    (season, episode)
}

/// 位置 `index` 前一个字符是不是分隔符（或开头）。
fn boundary(bytes: &[u8], index: usize) -> bool {
    index == 0 || !bytes[index - 1].is_ascii_alphanumeric()
}

/// 解析 `第NN季` / `第NN集` / `第十二集` 这类写法。
fn cjk_number(lower: &str, prefix: char, suffixes: &[char]) -> Option<u16> {
    for (start, ch) in lower.char_indices() {
        if ch != prefix {
            continue;
        }
        let Some(rest) = lower.get(start + ch.len_utf8()..) else {
            continue;
        };
        let Some((value, consumed)) = leading_number(rest) else {
            continue;
        };
        if let Some(after) = rest.get(consumed..).and_then(|tail| tail.chars().next())
            && suffixes.contains(&after)
        {
            return Some(value);
        }
    }
    None
}

/// 取字符串开头的数字（阿拉伯数字或「一…九十九」），返回 `(值, 消耗的字节数)`。
fn leading_number(text: &str) -> Option<(u16, usize)> {
    let ascii_len = text
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .map(|(index, ch)| index + ch.len_utf8())
        .last()
        .unwrap_or(0);
    if ascii_len > 0 {
        return text
            .get(..ascii_len)
            .and_then(parse_number)
            .map(|value| (value, ascii_len));
    }
    chinese_number(text)
}

/// 解析开头的「一…九十九」中文数字。
fn chinese_number(text: &str) -> Option<(u16, usize)> {
    let mut pending: Option<u16> = None;
    let mut value = 0u16;
    let mut saw_ten = false;
    let mut consumed = 0usize;
    for (offset, ch) in text.char_indices() {
        let digit = match ch {
            '一' => 1,
            '二' => 2,
            '三' => 3,
            '四' => 4,
            '五' => 5,
            '六' => 6,
            '七' => 7,
            '八' => 8,
            '九' => 9,
            '十' => {
                if saw_ten {
                    break;
                }
                saw_ten = true;
                value = pending.take().unwrap_or(1) * 10;
                consumed = offset + ch.len_utf8();
                continue;
            }
            _ => break,
        };
        if saw_ten {
            // `十Y`
            value += digit;
            consumed = offset + ch.len_utf8();
            return Some((value, consumed));
        }
        if pending.is_some() {
            break;
        }
        pending = Some(digit);
        consumed = offset + ch.len_utf8();
    }
    if !saw_ten {
        value = pending?;
    }
    (value > 0).then_some((value, consumed))
}

/// 解析 `season 2` / `ep 05` / `e05` 这类写法。
fn token_number(lower: &str, keyword: &str) -> Option<u16> {
    let mut tokens = tokens(lower).into_iter();
    while let Some(token) = tokens.next() {
        if token == keyword {
            if let Some(next) = tokens.next()
                && let Some(value) = parse_number(next)
            {
                return Some(value);
            }
            continue;
        }
        // `season2` / `ep05` / `e05`
        if let Some(rest) = token.strip_prefix(keyword)
            && let Some(value) = parse_number(rest)
        {
            return Some(value);
        }
    }
    None
}

fn parse_number(text: &str) -> Option<u16> {
    if text.is_empty() || !text.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>().ok().filter(|value| *value <= 999)
}

fn parse_year(lower: &str) -> Option<u16> {
    for token in tokens(lower) {
        if token.len() != 4 {
            continue;
        }
        let Ok(value) = token.parse::<u16>() else {
            continue;
        };
        if (1900..=2099).contains(&value) {
            return Some(value);
        }
    }
    None
}

/// 内容类型的关键词表；顺序即并列时的优先级。
const KIND_KEYWORDS: &[(Kind, &[&str])] = &[
    (
        Kind::Music,
        &[
            "ost",
            "soundtrack",
            "discography",
            "album",
            "albums",
            "flac",
            "lossless",
            "320kbps",
            "320k",
            "concert",
            "live",
            "vinyl",
            "专辑",
            "單曲",
            "单曲",
            "无损",
            "無損",
            "音乐",
            "音樂",
            "演唱会",
            "演唱會",
        ],
    ),
    (
        Kind::Ebook,
        &[
            "ebook",
            "epub",
            "mobi",
            "azw3",
            "djvu",
            "cbz",
            "cbr",
            "comic",
            "manga",
            "电子书",
            "電子書",
            "漫画",
            "漫畫",
            "书籍",
            "書籍",
        ],
    ),
    (
        Kind::Course,
        &[
            "course",
            "tutorial",
            "udemy",
            "coursera",
            "pluralsight",
            "skillshare",
            "training",
            "lecture",
            "lessons",
            "教程",
            "课程",
            "課程",
            "公开课",
            "公開課",
            "教学",
            "教學",
        ],
    ),
    (
        Kind::Software,
        &[
            "setup",
            "portable",
            "crack",
            "cracked",
            "keygen",
            "activator",
            "license",
            "licence",
            "x64",
            "x86",
            "win64",
            "win32",
            "multilingual",
            "adobe",
            "office",
            "autocad",
            "破解",
            "免安装",
            "綠色版",
            "绿色版",
        ],
    ),
    (
        Kind::Game,
        &[
            "gog", "fitgirl", "repack", "skidrow", "plaza", "rune", "codex", "cpy", "empress",
            "elamigos", "steam", "ps4", "ps5", "switch", "xbox", "游戏", "遊戲", "免dvd",
        ],
    ),
    (
        Kind::Anime,
        &[
            "anime",
            "ncop",
            "nced",
            "raws",
            "字幕组",
            "字幕組",
            "动漫",
            "動漫",
            "动画",
            "動畫",
            "番剧",
            "番劇",
        ],
    ),
    (
        Kind::Pictures,
        &[
            "photos",
            "photo",
            "pictures",
            "picture",
            "wallpaper",
            "wallpapers",
            "写真",
            "寫真",
            "套图",
            "套圖",
            "图包",
            "圖包",
        ],
    ),
];

/// 扩展名 → 内容类型（比关键词更硬的证据）。
const EXTENSION_KINDS: &[(&str, Kind)] = &[
    ("flac", Kind::Music),
    ("mp3", Kind::Music),
    ("wav", Kind::Music),
    ("ape", Kind::Music),
    ("m4a", Kind::Music),
    ("dsf", Kind::Music),
    ("epub", Kind::Ebook),
    ("mobi", Kind::Ebook),
    ("azw3", Kind::Ebook),
    ("pdf", Kind::Ebook),
    ("djvu", Kind::Ebook),
    ("cbz", Kind::Ebook),
    ("cbr", Kind::Ebook),
    ("exe", Kind::Software),
    ("msi", Kind::Software),
    ("dmg", Kind::Software),
    ("pkg", Kind::Software),
    ("apk", Kind::Software),
    ("ipa", Kind::Software),
    ("deb", Kind::Software),
    ("rpm", Kind::Software),
    ("appimage", Kind::Software),
    ("iso", Kind::Software),
    ("mkv", Kind::Movie),
    ("mp4", Kind::Movie),
    ("avi", Kind::Movie),
    ("rmvb", Kind::Movie),
    ("ts", Kind::Movie),
    ("m2ts", Kind::Movie),
];

/// 判定内容类型：关键词命中数 + 扩展名；都没有时用季集 / 年份 + 分辨率兜底。
fn detect_kind(lower: &str, tags: &NameTags) -> Kind {
    let token_list = tokens(lower);
    let mut best = (Kind::Unknown, 0u32);
    for (kind, keywords) in KIND_KEYWORDS {
        let mut score = 0u32;
        for keyword in *keywords {
            // 含空格或非 ASCII 的关键词（中文、词组）按子串匹配，其余必须整 token 相等，
            // 否则 `cam` 会命中 `camera` 这类误报。
            let hit = if keyword.chars().any(|ch| !ch.is_ascii()) || keyword.contains(' ') {
                lower.contains(keyword)
            } else {
                token_list.iter().any(|token| token == keyword)
            };
            if hit {
                score += 2;
            }
        }
        if score > best.1 {
            best = (*kind, score);
        }
    }
    if let Some(ext) = extension(lower)
        && let Some((_, kind)) = EXTENSION_KINDS.iter().find(|(name, _)| *name == ext)
    {
        // 扩展名是硬证据，压过关键词里的弱命中。
        return *kind;
    }
    if best.1 > 0 {
        return best.0;
    }
    if tags.season.is_some() || tags.episode.is_some() {
        return Kind::Series;
    }
    if tags.year.is_some() && tags.resolution.is_some() {
        return Kind::Movie;
    }
    Kind::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_movie_is_recognized() {
        let tags = classify("Холодное сердце 2013 BDRip 1080p x264 DTS");
        assert_eq!(tags.language, Language::Russian);
        assert_eq!(tags.kind, Kind::Movie);
        assert_eq!(tags.year, Some(2013));
        assert_eq!(tags.resolution, Some(Resolution::Fhd1080));
        assert_eq!(tags.source, Some(Source::BluRay));
        assert_eq!(tags.codec, Some(Codec::H264));
        assert_eq!(tags.audio, Some(Audio::Dts));
    }

    #[test]
    fn japanese_anime_episode_is_recognized() {
        let tags = classify("【アニメ】葬送のフリーレン 第10話 1080p HEVC");
        assert_eq!(tags.language, Language::Japanese);
        assert_eq!(tags.resolution, Some(Resolution::Fhd1080));
        assert_eq!(tags.episode, Some(10));
        assert_eq!(tags.codec, Some(Codec::H265));
    }

    #[test]
    fn chinese_series_is_recognized() {
        let tags = classify("三体 第一季 第08集 4K WEB-DL H265");
        assert_eq!(tags.language, Language::Chinese);
        assert_eq!(tags.kind, Kind::Series);
        assert_eq!(tags.episode, Some(8));
        assert_eq!(tags.resolution, Some(Resolution::Uhd2160));
        assert_eq!(tags.source, Some(Source::Web));
        assert_eq!(tags.codec, Some(Codec::H265));
    }

    #[test]
    fn korean_name_is_recognized() {
        let tags = classify("오징어 게임 시즌2 E05 1080p WEB-DL");
        assert_eq!(tags.language, Language::Korean);
        assert_eq!(tags.episode, Some(5));
        assert_eq!(tags.source, Some(Source::Web));
    }

    #[test]
    fn english_series_parses_season_episode() {
        let tags = classify("The.Last.of.Us.S02E03.1080p.WEB-DL.DDP5.1.H.264-NTb");
        assert_eq!(tags.language, Language::English);
        assert_eq!(tags.kind, Kind::Series);
        assert_eq!(tags.season, Some(2));
        assert_eq!(tags.episode, Some(3));
        assert_eq!(tags.resolution, Some(Resolution::Fhd1080));
        assert_eq!(tags.audio, Some(Audio::Dolby));
        assert_eq!(tags.codec, Some(Codec::H264));
    }

    #[test]
    fn cross_notation_season_episode_is_parsed() {
        let tags = classify("Show.1x05.720p.HDTV.x264");
        assert_eq!(tags.season, Some(1));
        assert_eq!(tags.episode, Some(5));
        assert_eq!(tags.resolution, Some(Resolution::Hd720));
        assert_eq!(tags.source, Some(Source::Hdtv));
    }

    #[test]
    fn music_and_software_are_told_apart() {
        let music = classify("Pink Floyd - The Wall (1979) [FLAC]");
        assert_eq!(music.kind, Kind::Music);
        assert_eq!(music.year, Some(1979));
        assert_eq!(music.audio, Some(Audio::Flac));

        let software = classify("Adobe Photoshop 2024 v25.3.1 (x64) Multilingual");
        assert_eq!(software.kind, Kind::Software);
        assert_eq!(software.year, Some(2024));
    }

    #[test]
    fn game_and_course_keywords_win() {
        assert_eq!(classify("Cyberpunk 2077 [FitGirl Repack]").kind, Kind::Game);
        assert_eq!(
            classify("Udemy - Complete Rust Course 2024").kind,
            Kind::Course
        );
        assert_eq!(classify("Some Book (2019) [EPUB]").kind, Kind::Ebook);
    }

    #[test]
    fn european_languages_use_distinctive_letters() {
        assert_eq!(
            detect_language("Amélie Poulain 2001 1080p BluRay"),
            Language::French
        );
        assert_eq!(
            detect_language("Das weiße Band 2009 1080p"),
            Language::German
        );
        assert_eq!(detect_language("Biéłły 2019 PL 720p"), Language::Polish);
        assert_eq!(detect_language("Gülşah 2018 720p"), Language::Turkish);
    }

    #[test]
    fn ukrainian_is_split_from_russian() {
        assert_eq!(detect_language("Лісова пісня 2019"), Language::Ukrainian);
        assert_eq!(detect_language("Холодное сердце"), Language::Russian);
    }

    #[test]
    fn plain_names_stay_unknown() {
        // 纯拉丁字母但没有内容线索：语言按英文算，类型认不出。
        let tags = classify("magnet-dump");
        assert_eq!(tags.language, Language::English);
        assert_eq!(tags.kind, Kind::Unknown);
        // 没有字母：语言未知。
        assert_eq!(classify("1234567890").language, Language::Unknown);
    }

    #[test]
    fn codes_round_trip() {
        for code in ["zh", "ja", "ko", "ru", "uk", "en", "unknown"] {
            let language = Language::parse(code).expect("language code");
            assert_eq!(language.code(), code);
        }
        for code in [
            "movie", "series", "anime", "music", "software", "game", "ebook",
        ] {
            let kind = Kind::parse(code).expect("kind code");
            assert_eq!(kind.code(), code);
        }
    }

    #[test]
    fn season_episode_does_not_match_words() {
        let (season, episode) = parse_season_episode("subsplease.1080p.season");
        assert_eq!(season, None);
        assert_eq!(episode, None);
    }
}
