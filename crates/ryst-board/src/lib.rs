//! 只读浏览层：`.BOARDS` → 版面，版面 `.DIR` → 文章列表，正文文件 → 字节。
//!
//! 这层刻意**没有任何写路径**：M1 的目标是“能登录、能读、读得和 YTHT 一模一样”，
//! 发帖/删帖属于 M2，混进来会把“只读不破磁盘”的验收搞脏。
//!
//! 路径约定全部来自 YTHT：
//!
//! | 数据 | 路径 | 出处 |
//! |---|---|---|
//! | 版面表 | `<bbshome>/.BOARDS` | `include/bbs.h:130` |
//! | 版面目录 | `<bbshome>/boards/<board>` | `src/boards.c` |
//! | 文章索引 | `<bbshome>/boards/<board>/.DIR` | `libythtbbs/article.c` |
//! | 正文 | `<bbshome>/boards/<board>/<M\|G>.<filetime>.A` | `article.c:9` `fh2fname()` |
//!
//! 正文文件里存的是**发帖时的原始文本**（含 `发信人:` 头部），所以这里不解析、不改写，
//! 直接给字节；显示层只做“站点编码 → UTF-8”的转换。

pub mod cache;
pub mod display;
pub mod post;

pub use cache::{BoardCache, BoardMeta, last_post};
pub use post::{Post, Posted, encode_gbk};

use std::path::{Path, PathBuf};

use ryst_records::RecordError;
use ryst_records::article::{ArticleHeader, BoardDir};
use ryst_records::board::{BoardHeader, BoardTable};

/// 站点：一个 `bbshome` 目录。
#[derive(Clone, Debug)]
pub struct Site {
    root: PathBuf,
}

impl Site {
    /// 绑定一个站点目录（不做校验，`ryst serve` 启动时已经查过 `.PASSWDS`）。
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// 站点根。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 读整张 `.BOARDS`：顺序就是 YTHT 的版面顺序，登录后的列表直接照它排。
    ///
    /// **空槽要跳过**：`.BOARDS` 是定长数组，删版之后槽位留空（`filename[0] == 0`），
    /// 老站搬过来一定带空洞。不过滤的话列表里会冒出几行没有名字的「版面」。
    pub fn boards(&self) -> Result<Vec<BoardHeader>, RecordError> {
        let table = BoardTable::open(self.root.join(".BOARDS"))?;
        Ok(table
            .iter()
            .filter(|header| header.filename.first().is_some_and(|byte| *byte != 0))
            .collect())
    }

    /// 按名字打开一个版面。
    ///
    /// 名字大小写不敏感（YTHT 的 `board` 名在命令行里被 `strcasecmp` 比较过），
    /// 但落盘路径用 `.BOARDS` 里的真实拼写——否则大小写不敏感的文件系统上
    /// 会命中另一份 `.DIR`。
    pub fn board(&self, name: &str) -> Result<Board, RecordError> {
        let table = BoardTable::open(self.root.join(".BOARDS"))?;
        let mut real = None;
        for header in table.iter() {
            let candidate = String::from_utf8_lossy(header.name()).into_owned();
            if candidate.eq_ignore_ascii_case(name) {
                real = Some((candidate, header));
                break;
            }
        }
        let Some((name, header)) = real else {
            return Err(RecordError::Io {
                path: format!("{}/{name}: .BOARDS 里没有这个版面", self.root.display()),
                source: std::io::Error::new(std::io::ErrorKind::NotFound, "no such board"),
            });
        };
        let dir_path = self.root.join("boards").join(&name).join(".DIR");
        let dir = BoardDir::open(&dir_path)?;
        Ok(Board {
            root: self.root.clone(),
            name,
            header,
            dir,
        })
    }
}

/// 一个版面：头部 + `.DIR`。
#[derive(Clone)]
pub struct Board {
    root: PathBuf,
    name: String,
    header: BoardHeader,
    dir: BoardDir,
}

impl Board {
    /// 站点根目录（写盘路径拼装用）。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 版面名（磁盘上的真实拼写）。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `.BOARDS` 里的头部。
    #[must_use]
    pub fn header(&self) -> &BoardHeader {
        &self.header
    }

    /// 版面名（原始字节，写发信头用）。
    #[must_use]
    pub fn name_bytes(&self) -> Vec<u8> {
        crate::post::encode_gbk(&self.name).unwrap_or_default()
    }

    /// 版面标题（原始 GBK 字节）。
    #[must_use]
    pub fn title_bytes(&self) -> &[u8] {
        self.header.title_bytes()
    }

    /// 版面标题（已解码，供显示）。
    #[must_use]
    pub fn title(&self) -> String {
        decode_gbk(self.title_bytes())
    }

    /// 列表/标题里真正该显示的名字：显示版名（`boards/<名>/.ryst-display`）
    /// → 中文名 → ASCII 名。见 [`display`]。
    #[must_use]
    pub fn display(&self) -> String {
        display::label(&self.root, &self.name, &self.title())
    }

    /// 全部文章头，**跳过全零洞**。顺序与 `.DIR` 一致（YTHT 就是按槽位显示的）。
    pub fn articles(&self) -> Result<Vec<ArticleHeader>, RecordError> {
        let mut out = Vec::with_capacity(self.dir.len());
        for index in 0..self.dir.len() {
            let raw = &self.dir.as_bytes()[index * 128..(index + 1) * 128];
            if raw.iter().all(|b| *b == 0) {
                continue;
            }
            out.push(self.dir.get(index)?);
        }
        Ok(out)
    }

    /// 正文字节（原始，未解码）。文件缺失就是 `NotFound`，由上层决定怎么提示。
    pub fn body(&self, article: &ArticleHeader) -> Result<Vec<u8>, RecordError> {
        let path = self
            .root
            .join("boards")
            .join(&self.name)
            .join(article.body_filename());
        std::fs::read(&path).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    /// 正文文本（GBK → UTF-8）。YTHT 站点数据一律 GBK，这里的转换是显示层的责任。
    pub fn body_text(&self, article: &ArticleHeader) -> Result<String, RecordError> {
        Ok(decode_gbk(&self.body(article)?))
    }
}

/// 站点编码 → UTF-8。
///
/// 用 `encoding_rs::GBK`（即 GB18030 的超集实现），非法字节替换成 U+FFFD 而不是报错：
/// 十年老站点里出现半个汉字是常态，一个坏字节不该让整篇文章打不开。
#[must_use]
pub fn decode_gbk(bytes: &[u8]) -> String {
    let (text, _, _) = encoding_rs::GBK.decode(bytes);
    text.trim_end_matches(['\0', '\n', '\r', ' ']).to_owned()
}

/// 终端输入 / 站点文本文件 → UTF-8：**先试 UTF-8**，不是合法 UTF-8 才按 GBK。
///
/// 现在的终端基本都是 UTF-8，注册时敲的昵称、`etc/register` 这类站点文件都是 UTF-8
/// 字节；拿 GBK 去解会变成一串乱码，再编码回 GBK 就彻底坏掉。
/// 反过来，老 GBK 终端发来的字节几乎不可能同时是合法 UTF-8：GBK 双字节的首字节
/// 落在 `0x81..=0xFE`，其中符合 UTF-8 前导（`0xC2..=0xDF` 且续字节 `0x80..=0xBF`）
/// 的组合极少，可接受。
///
/// **记录字段不要用这个函数**：`.PASSWDS` 的昵称、文章标题、投票主题按磁盘契约
/// 就是 GBK，一律走 [`decode_gbk`]。
#[must_use]
pub fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_end_matches(['\0', '\n', '\r', ' ']).to_owned(),
        Err(_) => decode_gbk(bytes),
    }
}

/// 文章标题（去掉尾部填充空格后解码）。
#[must_use]
pub fn title_of(article: &ArticleHeader) -> String {
    let raw = &article.title;
    let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    decode_gbk(&raw[..end])
}

/// 作者名（匿名帖已由 `real_author()` 取真名）。
#[must_use]
pub fn author_of(article: &ArticleHeader) -> String {
    decode_gbk(article.real_author())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_text_prefers_utf8_and_falls_back_to_gbk() {
        // UTF-8 的「测试」。
        assert_eq!(decode_text("测试".as_bytes()), "测试");
        // GBK 的「测试」不是合法 UTF-8，回落到 GBK。
        assert_eq!(decode_text(&[0xB2, 0xE2, 0xCA, 0xD4]), "测试");
        // 纯 ASCII 两条路一样。
        assert_eq!(decode_text(b"alice  "), "alice");
        assert_eq!(decode_text(b""), "");
    }

    #[test]
    fn gbk_decodes_to_chinese() {
        // 「测试」的 GBK 编码。
        assert_eq!(decode_gbk(&[0xB2, 0xE2, 0xCA, 0xD4]), "测试");
        // 非法字节不 panic，替换为 U+FFFD。
        assert!(decode_gbk(&[0xFF]).contains('\u{FFFD}'));
    }
}
