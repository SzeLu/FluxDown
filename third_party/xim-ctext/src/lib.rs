//! COMPOUND_TEXT en/decoder.
//!
//! FluxDown 补丁（2026-12-09）：上游 0.3.0 只解 UTF-8 / ISO-2022-JP，遇到 IBus XIM 提交中文时
//! 使用的 `ESC $ ( A`（GB2312-1980，G0 94x94）或韩文 `ESC $ ( C`（KSC5601）直接返回
//! `UnsupportedEncoding`；`zed-xim` 在 `client.rs` 里 `.expect("Encoding Error")`，于是输入中文时
//! 整个 GPUI 进程 panic、窗口消失。这里补上：
//! - `ESC $ ( A` / `ESC $ ) A` → GB2312（用 GBK 解码，GB2312 是其子集）；
//! - `ESC $ ( C` / `ESC $ ) C` → KSC5601（用 EUC-KR 解码）；
//! - `ESC ( X`（ASCII / Latin-1 等单字节复位）、`ESC % @`（UTF-8 复位）与混合段；
//! - 去掉 UTF-8 段按固定 3 字节尾部切片的越界 panic。
//! 其余行为与上游一致；上游修复后删除本副本。

#![no_std]

extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

#[cfg(feature = "std")]
use std::io::{self, Write};

const UTF8_START: &[u8] = &[0x1B, 0x25, 0x47];
const UTF8_END: &[u8] = &[0x1B, 0x25, 0x40];

/// Wrapper for reduce allocation
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct CText<'s> {
    utf8: &'s str,
}

impl<'s> fmt::Debug for CText<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.utf8)
    }
}

impl<'s> fmt::Display for CText<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.utf8)
    }
}

impl<'s> CText<'s> {
    pub const fn new(utf8: &'s str) -> Self {
        Self { utf8 }
    }

    pub const fn len(self) -> usize {
        self.utf8.len() + UTF8_START.len() + UTF8_END.len()
    }

    #[cfg(feature = "std")]
    pub fn write(self, mut out: impl Write) -> io::Result<usize> {
        let mut writed = 0;
        writed += out.write(UTF8_START)?;
        writed += out.write(self.utf8.as_bytes())?;
        writed += out.write(UTF8_END)?;
        Ok(writed)
    }
}

/// Encoding utf8 to COMPOUND_TEXT with utf8 escape
pub fn utf8_to_compound_text(text: &str) -> Vec<u8> {
    let mut ret = Vec::with_capacity(text.len() + 6);
    ret.extend_from_slice(UTF8_START);
    ret.extend_from_slice(text.as_bytes());
    ret.extend_from_slice(UTF8_END);
    ret
}

#[derive(Debug, Clone)]
pub enum DecodeError {
    InvalidEncoding,
    UnsupportedEncoding,
    Utf8Error(alloc::string::FromUtf8Error),
}

impl From<alloc::string::FromUtf8Error> for DecodeError {
    fn from(err: alloc::string::FromUtf8Error) -> Self {
        DecodeError::Utf8Error(err)
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding => write!(f, "Invalid compound text"),
            Self::UnsupportedEncoding => write!(f, "This encoding is not supported yet"),
            Self::Utf8Error(e) => write!(f, "Not a valid utf8 {}", e),
        }
    }
}

macro_rules! decode {
    ($decoder:expr, $out:expr, $bytes:expr, $last:expr) => {
        loop {
            let (ret, _, _) = $decoder.decode_to_string($bytes, $out, $last);

            match ret {
                encoding_rs::CoderResult::InputEmpty => break,
                encoding_rs::CoderResult::OutputFull => {
                    $out.reserve(
                        $decoder
                            .max_utf8_buffer_length($bytes.len())
                            .unwrap_or_default(),
                    );
                }
            }
        }
    };
}

/// 在下一个 ESC（新段）处切开。
fn split_at_escape(bytes: &[u8]) -> (&[u8], &[u8]) {
    match bytes.iter().position(|&byte| byte == 0x1B) {
        Some(index) => bytes.split_at(index),
        None => (bytes, &[]),
    }
}

fn decode_with(
    body: &[u8],
    encoding: &'static encoding_rs::Encoding,
) -> Result<String, DecodeError> {
    let mut decoder = encoding.new_decoder_without_bom_handling();
    let mut out = String::new();
    decode!(decoder, &mut out, body, true);
    Ok(out)
}

/// G0 94x94（7-bit）段：每字节置 0x80 后即为 EUC 字节。
fn decode_g0(body: &[u8], encoding: &'static encoding_rs::Encoding) -> Result<String, DecodeError> {
    let mut euc = Vec::with_capacity(body.len());
    for &byte in body {
        euc.push(if (0x21..=0x7E).contains(&byte) {
            byte | 0x80
        } else {
            byte
        });
    }
    decode_with(&euc, encoding)
}

fn decode_g0_then(
    rest: &[u8],
    encoding: &'static encoding_rs::Encoding,
) -> Result<String, DecodeError> {
    let (body, tail) = split_at_escape(rest);
    let mut out = decode_g0(body, encoding)?;
    out.push_str(&compound_text_to_utf8(tail)?);
    Ok(out)
}

fn decode_g1_then(
    rest: &[u8],
    encoding: &'static encoding_rs::Encoding,
) -> Result<String, DecodeError> {
    let (body, tail) = split_at_escape(rest);
    let mut out = decode_with(body, encoding)?;
    out.push_str(&compound_text_to_utf8(tail)?);
    Ok(out)
}

/// ISO-2022-JP 段（保留上游逻辑：把标记连同剩余字节交给有状态解码器）。
fn decode_iso_2022_jp(prefix: &[u8], rest: &[u8]) -> Result<String, DecodeError> {
    let mut decoder = encoding_rs::ISO_2022_JP.new_decoder_without_bom_handling();
    let mut out = String::new();

    decode!(decoder, &mut out, prefix, false);
    decode!(decoder, &mut out, rest, true);

    Ok(out)
}

pub fn compound_text_to_utf8(bytes: &[u8]) -> Result<String, DecodeError> {
    let Some(&first) = bytes.first() else {
        return Ok(String::new());
    };
    if first != 0x1B {
        // 未转义段（UTF-8 / ASCII）到下一个 ESC 为止；非法字节按替换字符处理，绝不 panic。
        let (body, tail) = split_at_escape(bytes);
        let mut out = String::from_utf8_lossy(body).into_owned();
        out.push_str(&compound_text_to_utf8(tail)?);
        return Ok(out);
    }

    let mut iter = bytes.iter();
    iter.next(); // ESC
    match (iter.next(), iter.next()) {
        // UTF-8: ESC % G <utf8>（到下一个 ESC 为止）
        (Some(0x25), Some(0x47)) => {
            let (body, tail) = split_at_escape(iter.as_slice());
            let mut out = String::from_utf8_lossy(body).into_owned();
            out.push_str(&compound_text_to_utf8(tail)?);
            Ok(out)
        }
        // UTF-8 复位
        (Some(0x25), Some(0x40)) => compound_text_to_utf8(iter.as_slice()),
        // G0 单字节字符集复位（ESC ( B / ESC ( J / ESC ( A …）
        (Some(0x28), Some(_)) => compound_text_to_utf8(iter.as_slice()),
        // G0 94x94 双字节字符集
        (Some(0x24), Some(0x28)) => match iter.next() {
            // X11 的 `ESC $ ( B` 对应 ISO-2022-JP 的 `ESC $ B`（`(` 是 compound text 的指定标记）。
            Some(0x42) => decode_iso_2022_jp(&[0x1B, 0x24, 0x42], iter.as_slice()),
            Some(0x41) => decode_g0_then(iter.as_slice(), encoding_rs::GBK),
            Some(0x43) => decode_g0_then(iter.as_slice(), encoding_rs::EUC_KR),
            // 未知字符集：跳过该段，剩余按 UTF-8 宽松解码（宁可丢字，也不能 panic 掉整个进程）。
            _ => Ok(String::from_utf8_lossy(iter.as_slice()).into_owned()),
        },
        // G1 8-bit 双字节字符集
        (Some(0x24), Some(0x29)) => match iter.next() {
            Some(0x42) => decode_g1_then(iter.as_slice(), encoding_rs::EUC_JP),
            Some(0x41) => decode_g1_then(iter.as_slice(), encoding_rs::GBK),
            Some(0x43) => decode_g1_then(iter.as_slice(), encoding_rs::EUC_KR),
            _ => Ok(String::from_utf8_lossy(iter.as_slice()).into_owned()),
        },
        // 旧式 JIS X 0208 指定（ESC $ @ / ESC $ B）
        (Some(0x24), Some(0x40)) => decode_iso_2022_jp(&[0x1B, 0x24, 0x40], iter.as_slice()),
        (Some(0x24), Some(0x42)) => decode_iso_2022_jp(&[0x1B, 0x24, 0x42], iter.as_slice()),
        // 其他转义序列：跳过并宽松解码剩余内容，保证错误输入不会让调用方 panic。
        _ => Ok(String::from_utf8_lossy(iter.as_slice()).into_owned()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn korean() {
        const UTF8: &str = "가나다";
        const COMP: &[u8] = &[
            27, 37, 71, 234, 176, 128, 235, 130, 152, 235, 139, 164, 27, 37, 64,
        ];
        assert_eq!(crate::utf8_to_compound_text(UTF8), COMP);
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn iso_2011_jp() {
        const UTF8: &str = "東京";
        const COMP: &[u8] = &[27, 36, 40, 66, 69, 108, 53, 126];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn chinese_gb2312() {
        // 中文 = D6 D0 CE C4（GB2312）；G0 94x94 段把每字节去掉最高位。
        const COMP: &[u8] = &[27, 36, 40, 65, 0x56, 0x50, 0x4E, 0x44];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), "中文");
    }

    #[test]
    fn chinese_gb2312_with_ascii_reset() {
        // ESC $ ( A 中 ESC ( B a  →  "中a"
        const COMP: &[u8] = &[27, 36, 40, 65, 0x56, 0x50, 27, 40, 66, b'a'];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), "中a");
    }

    #[test]
    fn chinese_g1_euc_bytes() {
        // ESC $ ) A 后直接是 EUC-CN 8-bit 字节。
        const COMP: &[u8] = &[27, 36, 41, 65, 0xD6, 0xD0, 0xCE, 0xC4];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), "中文");
    }

    #[test]
    fn korean_ksc5601_g0() {
        // 가나다 = B0 A1 B3 AA B4 D9（EUC-KR）；G0 段去最高位后为 30 21 33 2A 34 59。
        const COMP: &[u8] = &[27, 36, 40, 67, 0x30, 0x21, 0x33, 0x2A, 0x34, 0x59];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), "가나다");
    }

    #[test]
    fn truncated_utf8_escape_does_not_panic() {
        // 只有 ESC % G，没有正文 / 复位：上游按固定 3 字节尾部切片会下溢 panic。
        assert_eq!(crate::compound_text_to_utf8(&[27, 37, 71]).unwrap(), "");
    }
}
