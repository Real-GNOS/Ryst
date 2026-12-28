//! 显示版名：给版面起一个**任意字符**的外显名字，文件放在
//! `boards/<版名>/.ryst-display`（UTF-8，单行）。
//!
//! 为什么不能塞进 `.BOARDS`：
//!
//! - `filename[24]` 是目录名，YTHT 老程序按字节 `strncasecmp` 比对，必须是 ASCII
//!   （`maintain.c:269 valid_brdname()` 的 `isalnum` 在 C locale 下只管 ASCII）。
//! - `title[24]` 是 GBK 定长 24 字节，最多 12 个汉字，还占着「中文名」这个原版语义。
//!
//! 所以显示版名走旁挂文件（AGENTS.md §1：新字段走 `*.ryst` 旁挂，不动 512 字节记录）。
//! 副作用是生命周期天然跟目录走：改版 rename 目录带走，删版 `remove_dir_all` 带走，
//! 不需要在 `.BOARDS` 里留任何标记。
//!
//! YTHT 原程序不会读到它：`boards.c` / `article.c` 只按 `.DIR` 里列出的文件名
//! 打开发文，从不扫目录内容。

use std::io;
use std::path::{Path, PathBuf};

/// 旁挂文件名。
pub const FILE: &str = ".ryst-display";

/// 显示版名最多保留多少个**字符**（不是字节）。版面列表一行 66 cell，
/// 留 40 给名字，剩下给未读数和末尾标记。
pub const MAX_CHARS: usize = 40;

/// `boards/<版名>/.ryst-display` 的路径。
#[must_use]
pub fn path(root: &Path, name: &str) -> PathBuf {
    root.join("boards").join(name).join(FILE)
}

/// 读显示版名。文件不存在、读不动、不是合法 UTF-8、内容为空白，一律 `None`
/// （回落到中文名/ASCII 名，不猜、不挽尊）。
#[must_use]
pub fn read(root: &Path, name: &str) -> Option<String> {
    let raw = std::fs::read(path(root, name)).ok()?;
    let text = String::from_utf8(raw).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_CHARS).collect())
}

/// 写显示版名；`None` 或全空白就是删除旁挂文件（不存在也算成功）。
pub fn write(root: &Path, name: &str, value: Option<&str>) -> io::Result<()> {
    let file = path(root, name);
    let text = value.map(str::trim).unwrap_or_default();
    if text.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
    }
    let clipped: String = text.chars().take(MAX_CHARS).collect();
    std::fs::write(&file, format!("{clipped}\n"))
}

/// 列表里最终显示什么：显示版名 → 中文名（`title`，GBK 解码后的）→ ASCII 名。
#[must_use]
pub fn label(root: &Path, name: &str, title: &str) -> String {
    if let Some(display) = read(root, name) {
        return display;
    }
    if title.trim().is_empty() {
        return name.to_owned();
    }
    title.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ryst-display-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("boards").join("Music")).unwrap();
        dir
    }

    #[test]
    fn absent_is_none_and_label_falls_back() {
        let root = temp("absent");
        assert_eq!(read(&root, "Music"), None);
        assert_eq!(label(&root, "Music", "音乐版"), "音乐版");
        assert_eq!(label(&root, "Music", ""), "Music");
    }

    #[test]
    fn roundtrip_and_clear() {
        let root = temp("roundtrip");
        write(&root, "Music", Some("🎵 音乐天地 ")).unwrap();
        assert_eq!(read(&root, "Music").as_deref(), Some("🎵 音乐天地"));
        assert_eq!(label(&root, "Music", "音乐版"), "🎵 音乐天地");
        write(&root, "Music", None).unwrap();
        assert_eq!(read(&root, "Music"), None);
    }

    #[test]
    fn clips_by_chars_not_bytes() {
        let root = temp("clip");
        let long = "音".repeat(MAX_CHARS + 5);
        write(&root, "Music", Some(&long)).unwrap();
        assert_eq!(read(&root, "Music").unwrap().chars().count(), MAX_CHARS);
    }

    #[test]
    fn invalid_utf8_is_none() {
        let root = temp("badutf8");
        std::fs::write(path(&root, "Music"), b"\xd2\xf4\xc0\xd6").unwrap(); // GBK
        assert_eq!(read(&root, "Music"), None);
    }
}
