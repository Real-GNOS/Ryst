//! 开版 / 改版 / 删版：`maintain.c:405 m_newbrd()`、`:624 m_editbrd()`、`delete.c:28 d_board()`。
//!
//! 三件事都只动 `.BOARDS`（512 字节定长记录）与两个目录（`boards/<名>`、`vote/<名>`），
//! 不碰任何文章正文——删版在原版里也是 `deltree()` 整个目录，**文章一起消失**，
//! 所以这里保留同一语义（不回收站、不软删），但把「墓碑」写进记录：原版删完之后
//! `memset` 一条新记录，只填 `title = " << '<名>'被 <userid> 删除 >>"`、`level = PERM_SYSOP`，
//! `filename` 留空 → 版面列表里看不见（`Site::boards()` 过滤 `filename[0] == 0`）。
//!
//! ## 字段覆盖范围（有意裁剪，不是遗漏）
//!
//! `m_newbrd`/`m_editbrd` 一共问 10 多个开关，其中这几项 Ryst 目前**不落值**：
//! `secnumber1`/`sec1`、`secnumber2`/`sec2`（分区树 Ryst 还没有界面）、`clubnum` 与
//! 三个俱乐部位、`INNBBSD_FLAG`/`NJUINN_FLAG`（转信，Ryst 没有 inn 那一层）、
//! `IS1984_FLAG`（内容审查器）。保留原值（改版）或 0（开版），字节位一个不臆造。
//! 落值的是真正影响读写的五个：`filename`、`title`、`type`、`limitchar`（发文上限）、
//! `ANONY_FLAG`（匿名版）。

use std::path::{Path, PathBuf};

use ryst_board::display;
use ryst_records::article::BoardDir;
use ryst_records::board::{BOARDHEADER_LEN, BoardHeader, BoardTable};

/// `board.h` 里的属性位（`include/bbs.h:160-178`）。
pub mod flags {
    /// `VOTE_FLAG`。
    pub const VOTE: u8 = 0x1;
    /// `NOZAP_FLAG`。
    pub const NOZAP: u8 = 0x2;
    /// `CLOSECLUB_FLAG`。
    pub const CLOSECLUB: u8 = 0x4;
    /// `ANONY_FLAG`：匿名版。
    pub const ANONY: u8 = 0x8;
    /// `CLUBLEVEL_FLAG`。
    pub const CLUBLEVEL: u8 = 0x10;
    /// `INNBBSD_FLAG`。
    pub const INNBBSD: u8 = 0x20;
    /// `IS1984_FLAG`。
    pub const IS1984: u8 = 0x40;
    /// `POLITICAL_FLAG`。
    pub const POLITICAL: u8 = 0x80;
}

/// 版务操作失败的原因。
#[derive(Debug, PartialEq, Eq)]
pub enum BoardAdminError {
    /// 版面名不合法（`valid_brdname()`：首字符必须是字母/数字/下划线，其余同）。
    BadName,
    /// 已经有这个版面。
    Exists,
    /// 没有这个版面。
    NotFound,
    /// 目录/文件层面的错误。
    Io(String),
}

impl std::fmt::Display for BoardAdminError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadName => write!(f, "invalid board name"),
            Self::Exists => write!(f, "board already exists"),
            Self::NotFound => write!(f, "no such board"),
            Self::Io(error) => write!(f, "io: {error}"),
        }
    }
}

/// `maintain.c:269 valid_brdname()`：首字符 `isalnum` 或 `_`，其余同，且非空。
///
/// C 的 `isalnum` 在 C locale 下只管 ASCII，所以 `>0x7F` 一律不合法——这条要照抄，
/// 否则中文版面名会进 `.BOARDS` 的 24 字节 `filename`，老程序按字节比较认不出来。
#[must_use]
pub fn valid_brdname(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 23 {
        return false;
    }
    name.iter()
        .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

/// 开版要填的东西。
#[derive(Debug)]
pub struct NewBoard<'a> {
    /// 版面目录名（ASCII）。
    pub name: &'a str,
    /// 版面中文名（**已经是站点编码 GBK 字节**，≤23 字节）。
    pub title: &'a [u8],
    /// `type[0]`：版面类别字符（`b`/`[b]` 那一列）。
    pub kind: char,
    /// `limitchar`：3 天旧文上限 ÷ 100，0 表示用站点默认。
    pub limit: u8,
    /// 匿名版。
    pub anonymous: bool,
    /// 显示版名（任意字符，UTF-8）。`None`／空白＝不写旁挂，回落到中文名。
    ///
    /// 不落 `.BOARDS`：`filename` 必须 ASCII（老程序按字节比），`title` 只有 24 字节
    /// GBK。见 [`ryst_board::display`]。
    pub display: Option<&'a str>,
}

/// 改版要改的东西；`None` 表示这一栏不动（原版「直接按 Return 不修改此栏资讯」）。
#[derive(Debug, Default)]
pub struct EditBoard<'a> {
    /// 新版面名（改目录名）。
    pub name: Option<&'a str>,
    /// 新中文名（GBK 字节）。
    pub title: Option<&'a [u8]>,
    /// 新类别字符。
    pub kind: Option<char>,
    /// 新发文上限（÷100）。
    pub limit: Option<u8>,
    /// 新匿名位。
    pub anonymous: Option<bool>,
    /// 显示版名怎么改。
    pub display: DisplayName<'a>,
}

/// 显示版名的三种改法（"不改" 与 "清空" 必须能分开，所以不能用 `Option<Option<_>>` 硬凑）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayName<'a> {
    /// 这一栏不动。
    #[default]
    Keep,
    /// 改成这个（空白等同 [`Self::Clear`]）。
    Set(&'a str),
    /// 删掉旁挂文件，回落到中文名。
    Clear,
}

fn open_table(root: &Path) -> Result<BoardTable, BoardAdminError> {
    BoardTable::open(root.join(".BOARDS")).map_err(|error| BoardAdminError::Io(error.to_string()))
}

fn save_table(table: &BoardTable) -> Result<(), BoardAdminError> {
    table
        .save()
        .map_err(|error| BoardAdminError::Io(error.to_string()))
}

fn board_dir(root: &Path, name: &str) -> PathBuf {
    root.join("boards").join(name)
}

fn vote_dir(root: &Path, name: &str) -> PathBuf {
    root.join("vote").join(name)
}

/// 把一个版面的目录与投票目录建起来（`m_newbrd` 的 `mkdir` 三段）。
///
/// `boards/.backnumbers/<名>` 原版也建，Ryst 没有回数功能，不建空目录。
fn make_dirs(root: &Path, name: &str) -> Result<(), BoardAdminError> {
    let board = board_dir(root, name);
    std::fs::create_dir_all(&board).map_err(|error| BoardAdminError::Io(error.to_string()))?;
    std::fs::create_dir_all(vote_dir(root, name))
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;
    // 空 `.DIR` 就是「没有文章」的合法表示（`ryst init` 建站时也是这么写的）。
    let dir = BoardDir::from_bytes(board.join(".DIR").display().to_string(), Vec::new())
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;
    dir.save()
        .map_err(|error| BoardAdminError::Io(error.to_string()))
}

/// 开版（`m_newbrd`）。
pub fn create(root: &Path, new: &NewBoard<'_>) -> Result<(), BoardAdminError> {
    if !valid_brdname(new.name.as_bytes()) {
        return Err(BoardAdminError::BadName);
    }
    let path = root.join(".BOARDS");
    let mut table = open_table(root)?;
    if table.find_by_name(new.name.as_bytes()).is_some() {
        return Err(BoardAdminError::Exists);
    }
    if board_dir(root, new.name).exists() {
        // 原版是 `getbnum(...) > 0 || mkdir(...) == -1` 一起判，目录残留也算冲突。
        return Err(BoardAdminError::Exists);
    }
    make_dirs(root, new.name)?;
    if let Some(text) = new.display {
        if let Err(error) = display::write(root, new.name, Some(text)) {
            // 目录刚建，写旁挂失败就别留半成品（残留目录会让下次开版报 Exists）。
            let _ = std::fs::remove_dir_all(board_dir(root, new.name));
            let _ = std::fs::remove_dir_all(vote_dir(root, new.name));
            return Err(BoardAdminError::Io(error.to_string()));
        }
    }

    let now = i32::try_from(time::OffsetDateTime::now_utc().unix_timestamp()).unwrap_or(0);
    let mut header = BoardHeader {
        board_ctime: now,
        board_mtime: now,
        limitchar: new.limit,
        ..BoardHeader::default()
    };
    put_str(&mut header.filename, new.name.as_bytes());
    put_str(&mut header.title, new.title);
    put_str(&mut header.type_, &[new.kind as u8]);
    if new.anonymous {
        header.flag |= flags::ANONY;
    }

    // 追加一条：`BoardTable::set` 只覆盖已存在的槽位，所以先补一段 0 再 set。
    let mut raw = table.as_bytes().to_vec();
    let index = table.len();
    raw.resize(raw.len() + BOARDHEADER_LEN, 0);
    table = BoardTable::from_bytes(path.display().to_string(), raw)
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;
    table
        .set(index, &header)
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;
    save_table(&table)
}

/// 改版（`m_editbrd`）。改名会把 `boards/<旧>`、`vote/<旧>` 一起 rename。
pub fn edit(root: &Path, name: &str, edit: &EditBoard<'_>) -> Result<(), BoardAdminError> {
    let mut table = open_table(root)?;
    let index = table
        .find_by_name(name.as_bytes())
        .ok_or(BoardAdminError::NotFound)?;
    let mut header = table
        .get(index)
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;

    let mut current = name.to_owned();
    if let Some(new_name) = edit.name
        && new_name != name
    {
        if !valid_brdname(new_name.as_bytes()) {
            return Err(BoardAdminError::BadName);
        }
        if table.find_by_name(new_name.as_bytes()).is_some() || board_dir(root, new_name).exists() {
            return Err(BoardAdminError::Exists);
        }
        for (from, to) in [
            (board_dir(root, name), board_dir(root, new_name)),
            (vote_dir(root, name), vote_dir(root, new_name)),
        ] {
            if from.exists() {
                std::fs::rename(&from, &to)
                    .map_err(|error| BoardAdminError::Io(error.to_string()))?;
            }
        }
        header.filename = [0; 24];
        put_str(&mut header.filename, new_name.as_bytes());
        // 旁挂文件在目录里，rename 已经把它带到新目录了。
        current = new_name.to_owned();
    }
    match edit.display {
        DisplayName::Keep => {}
        DisplayName::Set(text) => display::write(root, &current, Some(text))
            .map_err(|error| BoardAdminError::Io(error.to_string()))?,
        DisplayName::Clear => display::write(root, &current, None)
            .map_err(|error| BoardAdminError::Io(error.to_string()))?,
    }
    if let Some(title) = edit.title {
        header.title = [0; 24];
        put_str(&mut header.title, title);
    }
    if let Some(kind) = edit.kind {
        header.type_ = [0; 5];
        put_str(&mut header.type_, &[kind as u8]);
    }
    if let Some(limit) = edit.limit {
        header.limitchar = limit;
    }
    if let Some(anonymous) = edit.anonymous {
        if anonymous {
            header.flag |= flags::ANONY;
        } else {
            header.flag &= !flags::ANONY;
        }
    }
    header.board_mtime =
        i32::try_from(time::OffsetDateTime::now_utc().unix_timestamp()).unwrap_or(0);
    table
        .set(index, &header)
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;
    save_table(&table)
}

/// 删版（`d_board`）：删两个目录，记录改成墓碑。
pub fn delete(root: &Path, name: &str, by: &str) -> Result<(), BoardAdminError> {
    let mut table = open_table(root)?;
    let index = table
        .find_by_name(name.as_bytes())
        .ok_or(BoardAdminError::NotFound)?;
    // 原版 `deltree()`：目录不在了也不报错（删一半的站还能收尾）。
    let _ = std::fs::remove_dir_all(board_dir(root, name));
    let _ = std::fs::remove_dir_all(vote_dir(root, name));

    // `delete.c:105-110`：`memset` 一条新记录，只留墓碑标题与 `PERM_SYSOP`。
    // 标题是 24 字节定长，原版 `strsncpy` 直接按字节截——这里按 GBK 字符边界截，
    // 免得半个汉字落盘（老程序读出来是乱码，Ryst 读出来是 `�`）。
    let tomb = gbk_fit(&format!(" << '{name}'被 {by} 删除 >>"), 24);
    let mut header = BoardHeader {
        level: ryst_admin::perms::PERM_SYSOP,
        board_mtime: i32::try_from(time::OffsetDateTime::now_utc().unix_timestamp()).unwrap_or(0),
        ..BoardHeader::default()
    };
    header.title[..tomb.len()].copy_from_slice(&tomb);
    table
        .set(index, &header)
        .map_err(|error| BoardAdminError::Io(error.to_string()))?;
    save_table(&table)
}

/// 把一段 UTF-8 文本编成站点编码，按字符边界截到 `width` 字节以内。
pub fn gbk_fit(text: &str, width: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for ch in text.chars() {
        let bytes = encoding_rs::GBK
            .encode(ch.to_string().as_str())
            .0
            .into_owned();
        if out.len() + bytes.len() > width {
            break;
        }
        out.extend_from_slice(&bytes);
    }
    out
}

/// 往定长字节字段里写：截断到 `field.len()`（C 侧 `strsncpy` 同一口径）。
fn put_str(field: &mut [u8], value: &[u8]) {
    let take = value.len().min(field.len());
    field[..take].copy_from_slice(&value[..take]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ryst-brdadmin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("boards")).unwrap();
        std::fs::create_dir_all(dir.join("vote")).unwrap();
        std::fs::write(dir.join(".BOARDS"), "").unwrap();
        dir
    }

    fn gbk(text: &str) -> Vec<u8> {
        encoding_rs::GBK.encode(text).0.into_owned()
    }

    #[test]
    fn valid_brdname_matches_upstream() {
        assert!(valid_brdname(b"Test"));
        assert!(valid_brdname(b"a_1"));
        assert!(!valid_brdname(b""));
        assert!(valid_brdname(b"_x"), "C 侧首字符允许 `_`");
        assert!(!valid_brdname(b"Te st"));
        assert!(!valid_brdname("测试".as_bytes()), "非 ASCII 不合法");
        assert!(!valid_brdname(&[b'a'; 24]), ">23 字节放不进 filename[24]");
    }

    #[test]
    fn create_writes_record_and_dirs() {
        let dir = site("create");
        create(
            &dir,
            &NewBoard {
                name: "Music",
                title: &gbk("音乐版"),
                kind: 'b',
                limit: 30,
                anonymous: false,
                display: None,
            },
        )
        .unwrap();
        let table = BoardTable::open(dir.join(".BOARDS")).unwrap();
        assert_eq!(table.len(), 1);
        let header = table.get(0).unwrap();
        assert_eq!(header.name(), b"Music");
        assert_eq!(header.title_bytes(), gbk("音乐版"));
        assert_eq!(header.kind(), 'b');
        assert_eq!(header.post_limit(), Some(3000));
        assert_eq!(header.flag & flags::ANONY, 0);
        assert!(dir.join("boards/Music/.DIR").is_file());
        assert!(dir.join("vote/Music").is_dir());
        // 重名 / 目录残留都算冲突。
        let again = create(
            &dir,
            &NewBoard {
                name: "Music",
                title: b"x",
                kind: 'b',
                limit: 0,
                anonymous: false,
                display: None,
            },
        );
        assert_eq!(again, Err(BoardAdminError::Exists));
    }

    #[test]
    fn edit_renames_dirs_and_keeps_articles() {
        let dir = site("edit");
        create(
            &dir,
            &NewBoard {
                name: "Old",
                title: &gbk("旧版"),
                kind: 'b',
                limit: 0,
                anonymous: false,
                display: None,
            },
        )
        .unwrap();
        std::fs::write(dir.join("boards/Old/M.1.A"), b"body").unwrap();
        edit(
            &dir,
            "Old",
            &EditBoard {
                name: Some("New"),
                title: Some(&gbk("新版")),
                kind: Some('t'),
                limit: Some(10),
                anonymous: Some(true),
                display: DisplayName::Keep,
            },
        )
        .unwrap();
        assert!(!dir.join("boards/Old").exists());
        assert_eq!(
            std::fs::read(dir.join("boards/New/M.1.A")).unwrap(),
            b"body"
        );
        let header = BoardTable::open(dir.join(".BOARDS"))
            .unwrap()
            .get(0)
            .unwrap();
        assert_eq!(header.name(), b"New");
        assert_eq!(header.title_bytes(), gbk("新版"));
        assert_eq!(header.kind(), 't');
        assert_eq!(header.limitchar, 10);
        assert_ne!(header.flag & flags::ANONY, 0);
        // 改成已存在的名字要被拦。
        create(
            &dir,
            &NewBoard {
                name: "Taken",
                title: b"x",
                kind: 'b',
                limit: 0,
                anonymous: false,
                display: None,
            },
        )
        .unwrap();
        assert_eq!(
            edit(
                &dir,
                "New",
                &EditBoard {
                    name: Some("Taken"),
                    ..EditBoard::default()
                }
            ),
            Err(BoardAdminError::Exists)
        );
    }

    #[test]
    fn delete_removes_dirs_and_writes_tombstone() {
        let dir = site("delete");
        create(
            &dir,
            &NewBoard {
                name: "Gone",
                title: &gbk("要删的版"),
                kind: 'b',
                limit: 0,
                anonymous: false,
                display: None,
            },
        )
        .unwrap();
        std::fs::write(dir.join("boards/Gone/M.1.A"), b"body").unwrap();
        delete(&dir, "Gone", "Picknine").unwrap();
        assert!(!dir.join("boards/Gone").exists());
        assert!(!dir.join("vote/Gone").exists());
        let header = BoardTable::open(dir.join(".BOARDS"))
            .unwrap()
            .get(0)
            .unwrap();
        assert!(header.name().is_empty(), "filename 清零，列表里看不见");
        let tomb = ryst_board::decode_gbk(header.title_bytes());
        assert_eq!(tomb, " << 'Gone'被 Picknine 删", "24 字节不够，尾巴被截");
        assert!(!tomb.contains('\u{fffd}'), "不能切出半个汉字");
        assert_eq!(header.level, ryst_admin::perms::PERM_SYSOP);
        assert_eq!(delete(&dir, "Gone", "x"), Err(BoardAdminError::NotFound));
    }

    #[test]
    fn display_name_hangs_off_the_board_dir() {
        let dir = site("display");
        create(
            &dir,
            &NewBoard {
                name: "Music",
                title: &gbk("音乐版"),
                kind: 'b',
                limit: 0,
                anonymous: false,
                display: Some("🎵 音乐天地"),
            },
        )
        .unwrap();
        // `.BOARDS` 里仍然是 ASCII 名 + 24 字节 GBK 中文名，一个字节没动。
        let header = BoardTable::open(dir.join(".BOARDS"))
            .unwrap()
            .get(0)
            .unwrap();
        assert_eq!(header.name(), b"Music");
        assert_eq!(header.title_bytes(), gbk("音乐版"));
        assert_eq!(display::read(&dir, "Music").as_deref(), Some("🎵 音乐天地"));
        // 改名后旁挂跟着目录走。
        edit(
            &dir,
            "Music",
            &EditBoard {
                name: Some("Music2"),
                display: DisplayName::Keep,
                ..EditBoard::default()
            },
        )
        .unwrap();
        assert!(!dir.join("boards/Music").exists());
        assert_eq!(
            display::read(&dir, "Music2").as_deref(),
            Some("🎵 音乐天地")
        );
        // Clear 之后回落到中文名。
        edit(
            &dir,
            "Music2",
            &EditBoard {
                display: DisplayName::Clear,
                ..EditBoard::default()
            },
        )
        .unwrap();
        assert_eq!(display::read(&dir, "Music2"), None);
        assert_eq!(
            display::label(&dir, "Music2", &ryst_board::decode_gbk(&gbk("音乐版"))),
            "音乐版"
        );
        // 删版把旁挂一起带走（目录整个没了）。
        delete(&dir, "Music2", "Picknine").unwrap();
        assert!(!dir.join("boards/Music2").exists());
    }
}
