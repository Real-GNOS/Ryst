//! 投票落盘格式（`libythtbbs/vote.h` 的三个结构 + `vote/` 目录布局）。
//!
//! 原版把投票放在 `vote/<board>/` 下：
//!
//! | 文件 | 内容 |
//! | --- | --- |
//! | `control` | [`VoteBal`] 数组，一个投票箱一条 |
//! | `flag.<opendate>` | [`Ballot`] 数组，一人一条 |
//! | `desc.<opendate>` | 选项说明文本（`ansimore` 直接显示） |
//! | `newlog.<opendate>` | [`VoteLog`] 数组，公开投票的投票流水 |
//! | `results` | 结果文本（`vote_results()` 直接 `ansimore`） |
//!
//! 尺寸与偏移由 `tools/vote_probe.c` 实测（gcc `-O0`，x86-64）：
//! `ballot` 256/align 4、`votelog` 48/align 8、`votebal` 1336/align 8。
//! 这里用手写序列化，字段顺序与上方完全一致，不依赖 `repr(C)` 的 Rust 猜测。

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{RecordError, StrField};

/// `struct ballot` 的尺寸（`uid[12]` + `voted` + `msg[3][80]`）。
pub const BALLOT_LEN: usize = 256;
/// `struct votelog` 的尺寸（`uid[13]` + `ip[16]` + `votetime` + `voted`，8 字节对齐）。
pub const VOTELOG_LEN: usize = 48;
/// `struct votebal` 的尺寸（含 `items[32][38]`，8 字节对齐）。
pub const VOTEBAL_LEN: usize = 1336;
/// `IDLEN`。
pub const IDLEN: usize = 12;
/// `STRLEN`。
pub const STRLEN: usize = 80;

/// 投票类型（`VOTE_YN` … `VOTE_ASKING`）。
///
/// 注意 `votebal.type` 存的是 **1..=5**，`vote_type[]` 名称表按 `type - 1` 取。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VoteKind {
    /// `VOTE_YN`：赞成／反对。
    YesNo,
    /// `VOTE_SINGLE`：单选。
    Single,
    /// `VOTE_MULTI`：多选。
    Multi,
    /// `VOTE_VALUE`：打分。
    Value,
    /// `VOTE_ASKING`：署名连署（只收建议）。
    Asking,
}

impl VoteKind {
    /// 从 `votebal.type` 的原始字节取。
    #[must_use]
    pub const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::YesNo),
            2 => Some(Self::Single),
            3 => Some(Self::Multi),
            4 => Some(Self::Value),
            5 => Some(Self::Asking),
            _ => None,
        }
    }

    /// 写回 `votebal.type`。
    #[must_use]
    pub const fn to_byte(self) -> u8 {
        match self {
            Self::YesNo => 1,
            Self::Single => 2,
            Self::Multi => 3,
            Self::Value => 4,
            Self::Asking => 5,
        }
    }

    /// `vote_type[]` 里的短名（原版 4 列宽，`%-4.4s`）。
    #[must_use]
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::YesNo => "Yn",
            Self::Single => "Sing",
            Self::Multi => "Mult",
            Self::Value => "Valu",
            Self::Asking => "Aski",
        }
    }
}

/// `struct votebal`：一个投票箱。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoteBal {
    /// 开启者。
    pub userid: StrField<13>,
    /// 主题（GBK）。
    pub title: StrField<STRLEN>,
    /// 类型原始字节（1..=5）。
    pub kind: u8,
    /// 32 个选项，每个 38 字节（GBK，`items[32][38]`）。
    pub items: [[u8; 38]; 32],
    /// 投票天数。
    pub maxdays: i32,
    /// 最多可选几项（多选用）。
    pub maxtkt: i32,
    /// 实际选项数。
    pub totalitems: i16,
    /// `VOTE_FLAG_OPENED` 等。
    pub flag: i16,
    /// 开启时间（`time_t`）。
    pub opendate: i64,
}

/// `VOTE_FLAG_OPENED`：公开投票（结束后公布 ID/IP/时间）。
pub const VOTE_FLAG_OPENED: i16 = 0x1;
/// `VOTE_FLAG_LIMITED`：只有 `<board>.validlist` 里的人能投。
pub const VOTE_FLAG_LIMITED: i16 = 0x2;
/// `VOTE_FLAG_LIMITIP`：从穿梭站连来的不能投（`invalid_voteIP()`）。
pub const VOTE_FLAG_LIMITIP: i16 = 0x4;

impl VoteBal {
    /// 是否还在收票（`VOTE_FLAG_OPENED`）。
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.flag & VOTE_FLAG_OPENED != 0
    }

    /// 是否限白名单（`VOTE_FLAG_LIMITED`）。
    #[must_use]
    pub const fn is_limited(&self) -> bool {
        self.flag & VOTE_FLAG_LIMITED != 0
    }

    /// 是否禁止穿梭站投票（`VOTE_FLAG_LIMITIP`）。
    #[must_use]
    pub const fn is_limit_ip(&self) -> bool {
        self.flag & VOTE_FLAG_LIMITIP != 0
    }

    /// 第 `index`（0 基）个选项的原始字节。
    #[must_use]
    pub fn item(&self, index: usize) -> &[u8] {
        let raw = &self.items[index];
        match raw.iter().position(|b| *b == 0) {
            Some(n) => &raw[..n],
            None => raw,
        }
    }

    /// 实际选项（`totalitems` 个，最多 32）。
    #[must_use]
    pub fn item_list(&self) -> Vec<&[u8]> {
        let total = usize::try_from(self.totalitems).unwrap_or(0).min(32);
        (0..total).map(|index| self.item(index)).collect()
    }

    /// 按磁盘顺序反序列化。
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < VOTEBAL_LEN {
            return None;
        }
        let mut userid = [0u8; 13];
        userid.copy_from_slice(&bytes[0..13]);
        let mut title = [0u8; STRLEN];
        title.copy_from_slice(&bytes[13..93]);
        let kind = bytes[93];
        let mut items = [[0u8; 38]; 32];
        for (index, slot) in items.iter_mut().enumerate() {
            let start = 94 + index * 38;
            slot.copy_from_slice(&bytes[start..start + 38]);
        }
        Some(Self {
            userid: StrField(userid),
            title: StrField(title),
            kind,
            items,
            maxdays: i32::from_le_bytes(bytes[1312..1316].try_into().ok()?),
            maxtkt: i32::from_le_bytes(bytes[1316..1320].try_into().ok()?),
            totalitems: i16::from_le_bytes(bytes[1320..1322].try_into().ok()?),
            flag: i16::from_le_bytes(bytes[1322..1324].try_into().ok()?),
            opendate: i64::from_le_bytes(bytes[1328..1336].try_into().ok()?),
        })
    }

    /// 按磁盘顺序序列化（1324..1328 是对齐填充，写 0）。
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; VOTEBAL_LEN];
        out[0..13].copy_from_slice(self.userid.raw());
        out[13..93].copy_from_slice(self.title.raw());
        out[93] = self.kind;
        for (index, slot) in self.items.iter().enumerate() {
            let start = 94 + index * 38;
            out[start..start + 38].copy_from_slice(slot);
        }
        out[1312..1316].copy_from_slice(&self.maxdays.to_le_bytes());
        out[1316..1320].copy_from_slice(&self.maxtkt.to_le_bytes());
        out[1320..1322].copy_from_slice(&self.totalitems.to_le_bytes());
        out[1322..1324].copy_from_slice(&self.flag.to_le_bytes());
        out[1328..1336].copy_from_slice(&self.opendate.to_le_bytes());
        out
    }
}

/// `struct ballot`：一个人的一票。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ballot {
    /// 投票人（`uid[IDLEN]`，12 字节，**不是 13**——原版这里没留 NUL 位）。
    pub uid: StrField<IDLEN>,
    /// 投票内容（位图或数值，看类型）。
    pub voted: u32,
    /// 三条建议（每行 80 字节 GBK）。
    pub msg: [[u8; STRLEN]; 3],
}

impl Ballot {
    /// 按磁盘顺序反序列化。
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < BALLOT_LEN {
            return None;
        }
        let mut uid = [0u8; IDLEN];
        uid.copy_from_slice(&bytes[0..IDLEN]);
        let voted = u32::from_le_bytes(bytes[12..16].try_into().ok()?);
        let mut msg = [[0u8; STRLEN]; 3];
        for (index, slot) in msg.iter_mut().enumerate() {
            let start = 16 + index * STRLEN;
            slot.copy_from_slice(&bytes[start..start + STRLEN]);
        }
        Some(Self {
            uid: StrField(uid),
            voted,
            msg,
        })
    }

    /// 按磁盘顺序序列化。
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; BALLOT_LEN];
        out[0..IDLEN].copy_from_slice(self.uid.raw());
        out[12..16].copy_from_slice(&self.voted.to_le_bytes());
        for (index, slot) in self.msg.iter().enumerate() {
            let start = 16 + index * STRLEN;
            out[start..start + STRLEN].copy_from_slice(slot);
        }
        out
    }
}

/// `struct votelog`：公开投票的投票流水。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoteLog {
    /// 投票人（13 字节，带 NUL 位）。
    pub uid: StrField<13>,
    /// 来源地址。
    pub ip: StrField<16>,
    /// 投票时间。
    pub votetime: i64,
    /// 投了什么。
    pub voted: u32,
}

impl VoteLog {
    /// 按磁盘顺序反序列化。
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < VOTELOG_LEN {
            return None;
        }
        let mut uid = [0u8; 13];
        uid.copy_from_slice(&bytes[0..13]);
        let mut ip = [0u8; 16];
        ip.copy_from_slice(&bytes[13..29]);
        Some(Self {
            uid: StrField(uid),
            ip: StrField(ip),
            votetime: i64::from_le_bytes(bytes[32..40].try_into().ok()?),
            voted: u32::from_le_bytes(bytes[40..44].try_into().ok()?),
        })
    }

    /// 按磁盘顺序序列化（29..32、44..48 是填充，写 0）。
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; VOTELOG_LEN];
        out[0..13].copy_from_slice(self.uid.raw());
        out[13..29].copy_from_slice(self.ip.raw());
        out[32..40].copy_from_slice(&self.votetime.to_le_bytes());
        out[40..44].copy_from_slice(&self.voted.to_le_bytes());
        out
    }
}

/// `<bbshome>/<board>.validlist`：限白名单投票的名单（`vote.c` 的 `valid_voter()`）。
///
/// 原版逐行 `fgets` + 去掉行尾 `\n` + `strcmp`，**大小写敏感**，空行不匹配任何人。
#[must_use]
pub fn valid_list(root: impl AsRef<Path>, board: &str) -> Vec<Vec<u8>> {
    let path = root.as_ref().join(format!("{board}.validlist"));
    let Ok(bytes) = fs::read(&path) else {
        return Vec::new();
    };
    bytes
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// 扫 `vote/` 下所有有投票目录的版面名（`b_closepolls()` 要遍历全站）。
#[must_use]
pub fn boards_with_votes(root: impl AsRef<Path>) -> Vec<String> {
    let vote = root.as_ref().join("vote");
    let Ok(entries) = fs::read_dir(&vote) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().join("control").is_file())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    names
}

/// 一个版面的投票目录 `vote/<board>/`。
#[derive(Clone, Debug)]
pub struct VoteDir {
    path: PathBuf,
}

impl VoteDir {
    /// 打开 `root/vote/<board>`；目录不存在就是 `None`（这个版没有投票箱）。
    #[must_use]
    pub fn open(root: impl AsRef<Path>, board: &str) -> Option<Self> {
        let path = root.as_ref().join("vote").join(board);
        path.is_dir().then_some(Self { path })
    }

    /// 目录本体。
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `control`：全部投票箱，按原版顺序。
    ///
    /// 原版用 `b_suckinfile`/`get_record` 一条条读，末尾半条（长度不足
    /// `sizeof(struct votebal)`）会被丢掉，这里一样。
    pub fn boxes(&self) -> Result<Vec<VoteBal>, RecordError> {
        let path = self.path.join("control");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(RecordError::Io {
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        Ok(bytes
            .chunks_exact(VOTEBAL_LEN)
            .filter_map(VoteBal::from_bytes)
            .collect())
    }

    /// `flag.<opendate>`：某个投票箱的所有选票。
    pub fn flags(&self, opendate: i64) -> Result<Vec<Ballot>, RecordError> {
        self.records(&format!("flag.{opendate}"), BALLOT_LEN, Ballot::from_bytes)
    }

    /// `newlog.<opendate>`：投票流水。
    pub fn newlog(&self, opendate: i64) -> Result<Vec<VoteLog>, RecordError> {
        self.records(
            &format!("newlog.{opendate}"),
            VOTELOG_LEN,
            VoteLog::from_bytes,
        )
    }

    /// 某人是否已经投过这个箱子。
    pub fn has_voted(&self, opendate: i64, userid: &[u8]) -> Result<bool, RecordError> {
        Ok(self
            .flags(opendate)?
            .iter()
            .any(|ballot| ballot.uid.as_bytes().eq_ignore_ascii_case(userid)))
    }

    /// 写入某人的选票（原版 `search_record` + `substitute_record`，找不到就 `append_record`）。
    ///
    /// 代号比较用 ASCII 大小写不敏感，和登录一致。末尾不足一条的残片会被丢掉——
    /// 原版 `get_record` 也是整条读、读不满就当你没投过，这里顺手把文件修整齐。
    pub fn put_ballot(&self, opendate: i64, ballot: &Ballot) -> Result<(), RecordError> {
        let path = self.path.join(format!("flag.{opendate}"));
        let mut bytes = fs::read(&path).unwrap_or_default();
        let uid = ballot.uid.as_bytes();
        let mut replaced = false;
        for chunk in bytes.chunks_exact_mut(BALLOT_LEN) {
            if chunk[..IDLEN].eq_ignore_ascii_case(uid) {
                chunk.copy_from_slice(&ballot.to_bytes());
                replaced = true;
                break;
            }
        }
        if !replaced {
            bytes.truncate(bytes.len() - bytes.len() % BALLOT_LEN);
            bytes.extend_from_slice(&ballot.to_bytes());
        }
        fs::write(&path, &bytes).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    /// 追加一条投票流水 `newlog.<opendate>`（只有 `VOTE_FLAG_OPENED` 的箱子要记）。
    pub fn append_log(&self, opendate: i64, log: &VoteLog) -> Result<(), RecordError> {
        let path = self.path.join(format!("newlog.{opendate}"));
        let mut bytes = fs::read(&path).unwrap_or_default();
        bytes.truncate(bytes.len() - bytes.len() % VOTELOG_LEN);
        bytes.extend_from_slice(&log.to_bytes());
        fs::write(&path, &bytes).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    /// 往 `control` 末尾追加一个投票箱（原版 `append_record()`）。
    pub fn append_box(&self, bal: &VoteBal) -> Result<(), RecordError> {
        let path = self.path.join("control");
        let mut bytes = fs::read(&path).unwrap_or_default();
        // 先截掉上次写坏的半条，别把它续在中间。
        bytes.truncate(bytes.len() - bytes.len() % VOTEBAL_LEN);
        bytes.extend_from_slice(&bal.to_bytes());
        fs::write(&path, &bytes).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    /// 写 `desc.<opendate>`（选项说明/建箱时编辑的正文）。
    pub fn write_desc(&self, opendate: i64, bytes: &[u8]) -> Result<(), RecordError> {
        self.write_named(&format!("desc.{opendate}"), bytes)
    }

    /// 从 `control` 里删掉一个投票箱，并删掉它的 `flag.N`/`desc.N`/`newlog.N`。
    ///
    /// 原版是 `delete_record()` 按第几条删、再 `deltree()` 这三个文件；这里按
    /// `opendate` 匹配（一票箱一开启时间，不会重）。返回剩下几个箱。
    pub fn remove_box(&self, opendate: i64) -> Result<usize, RecordError> {
        let path = self.path.join("control");
        let bytes = fs::read(&path).unwrap_or_default();
        let mut kept = Vec::with_capacity(bytes.len());
        for chunk in bytes.chunks_exact(VOTEBAL_LEN) {
            match VoteBal::from_bytes(chunk) {
                Some(bal) if bal.opendate == opendate => {}
                Some(_) => kept.extend_from_slice(chunk),
                None => {}
            }
        }
        fs::write(&path, &kept).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })?;
        for name in [
            format!("flag.{opendate}"),
            format!("desc.{opendate}"),
            format!("newlog.{opendate}"),
        ] {
            let _ = fs::remove_file(self.path.join(name));
        }
        Ok(kept.len() / VOTEBAL_LEN)
    }

    /// `results`：结果文本（GBK，原样返回给 `ansimore`）。
    #[must_use]
    pub fn results(&self) -> Option<Vec<u8>> {
        fs::read(self.path.join("results")).ok()
    }

    /// 打开，目录不存在就建（首次开箱用；`control` 还是空的）。
    #[must_use]
    pub fn create(root: &Path, board: &str) -> Option<Self> {
        fs::create_dir_all(root.join("vote").join(board)).ok()?;
        Self::open(root, board)
    }

    /// `log`：公开投票的参与情况（按投票人）。
    #[must_use]
    pub fn log(&self) -> Option<Vec<u8>> {
        fs::read(self.path.join("log")).ok()
    }

    /// `slog`：同上，按 IP 排序。
    #[must_use]
    pub fn slog(&self) -> Option<Vec<u8>> {
        fs::read(self.path.join("slog")).ok()
    }

    /// 写 `results`（开票结果，`mk_result()` 的产物）。
    pub fn write_results(&self, bytes: &[u8]) -> Result<(), RecordError> {
        self.write_named("results", bytes)
    }

    /// 写 `log`（公开投票的参与情况，按投票人顺序）。
    pub fn write_log(&self, bytes: &[u8]) -> Result<(), RecordError> {
        self.write_named("log", bytes)
    }

    /// 写 `slog`（同上，按 IP 排序）。
    pub fn write_slog(&self, bytes: &[u8]) -> Result<(), RecordError> {
        self.write_named("slog", bytes)
    }

    /// `desc.<opendate>`：没有就当空（开票时拼标题用，缺文件不该让开票失败）。
    #[must_use]
    pub fn desc_or_empty(&self, opendate: i64) -> Vec<u8> {
        self.desc(opendate).unwrap_or_default()
    }

    fn write_named(&self, name: &str, bytes: &[u8]) -> Result<(), RecordError> {
        let path = self.path.join(name);
        fs::write(&path, bytes).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    /// `desc.<opendate>`：选项说明文本。
    #[must_use]
    pub fn desc(&self, opendate: i64) -> Option<Vec<u8>> {
        fs::read(self.path.join(format!("desc.{opendate}"))).ok()
    }

    /// 按固定宽度读记录文件，文件不存在就是空表。
    fn records<T>(
        &self,
        name: &str,
        len: usize,
        parse: fn(&[u8]) -> Option<T>,
    ) -> Result<Vec<T>, RecordError> {
        let path = self.path.join(name);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(RecordError::Io {
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        Ok(bytes.chunks_exact(len).filter_map(parse).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_c_probe() {
        assert_eq!(BALLOT_LEN, 256);
        assert_eq!(VOTELOG_LEN, 48);
        assert_eq!(VOTEBAL_LEN, 1336);
    }

    /// 偏移逐条对上 `tools/vote_probe.c` 的输出，序列化后再解析必须一模一样。
    #[test]
    fn roundtrip_keeps_offsets() {
        let mut ballot = Ballot {
            uid: StrField::new(b"alice"),
            voted: 0b1010,
            msg: [[0u8; STRLEN]; 3],
        };
        ballot.msg[0][..2].copy_from_slice(b"ok");
        let bytes = ballot.to_bytes();
        assert_eq!(bytes.len(), BALLOT_LEN);
        assert_eq!(&bytes[12..16], &0b1010u32.to_le_bytes());
        assert_eq!(Ballot::from_bytes(&bytes), Some(ballot));

        let log = VoteLog {
            uid: StrField::new(b"bob"),
            ip: StrField::new(b"10.0.0.1"),
            votetime: 1_700_000_000,
            voted: 7,
        };
        let bytes = log.to_bytes();
        assert_eq!(&bytes[32..40], &1_700_000_000i64.to_le_bytes());
        assert_eq!(VoteLog::from_bytes(&bytes), Some(log));

        let mut bal = VoteBal {
            userid: StrField::new(b"sysop"),
            title: StrField::new(b"test"),
            kind: VoteKind::Single.to_byte(),
            items: [[0u8; 38]; 32],
            maxdays: 3,
            maxtkt: 1,
            totalitems: 2,
            flag: 1,
            opendate: 1_700_000_000,
        };
        bal.items[0][..1].copy_from_slice(b"A");
        bal.items[1][..1].copy_from_slice(b"B");
        let bytes = bal.to_bytes();
        assert_eq!(bytes.len(), VOTEBAL_LEN);
        assert_eq!(bytes[93], 2, "type 在偏移 93");
        assert_eq!(&bytes[94..96], b"A\0", "items[0] 在偏移 94");
        assert_eq!(&bytes[1312..1316], &3i32.to_le_bytes());
        assert_eq!(&bytes[1328..1336], &1_700_000_000i64.to_le_bytes());
        assert_eq!(VoteBal::from_bytes(&bytes), Some(bal));
        assert_eq!(bal.item_list(), vec![&b"A"[..], &b"B"[..]]);
        assert!(bal.is_open());
    }

    #[test]
    fn remove_box_drops_record_and_files() {
        let dir = std::env::temp_dir().join(format!("ryst-vote-rm-{}", std::process::id()));
        let vote_root = dir.join("vote").join("Test");
        fs::create_dir_all(&vote_root).unwrap();
        let mut raw = Vec::new();
        for opendate in [100i64, 200] {
            let mut bal = VoteBal {
                userid: StrField::new(b"sysop"),
                title: StrField::new(b"t"),
                kind: VoteKind::Single.to_byte(),
                items: [[0u8; 38]; 32],
                maxdays: 3,
                maxtkt: 1,
                totalitems: 1,
                flag: 1,
                opendate,
            };
            bal.items[0][..1].copy_from_slice(b"A");
            raw.extend_from_slice(&bal.to_bytes());
        }
        fs::write(vote_root.join("control"), &raw).unwrap();
        for name in ["flag.100", "desc.100", "newlog.100"] {
            fs::write(vote_root.join(name), b"x").unwrap();
        }

        let vote = VoteDir::open(&dir, "Test").unwrap();
        assert_eq!(vote.remove_box(100).unwrap(), 1, "删完还剩一个箱");
        let boxes = vote.boxes().unwrap();
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0].opendate, 200);
        for name in ["flag.100", "desc.100", "newlog.100"] {
            assert!(!vote_root.join(name).exists(), "{name} 要一起删掉");
        }
        // 别人的文件不能碰。
        assert!(vote_root.join("control").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vote_dir_reads_an_empty_board() {
        let dir = std::env::temp_dir().join(format!("ryst-vote-{}", std::process::id()));
        let _ = fs::create_dir_all(dir.join("vote").join("Test"));
        let vote = VoteDir::open(&dir, "Test").unwrap();
        assert!(vote.boxes().unwrap().is_empty());
        assert!(vote.flags(1234).unwrap().is_empty());
        assert!(!vote.has_voted(1234, b"alice").unwrap());
        assert!(vote.results().is_none());
        assert!(VoteDir::open(&dir, "NoSuchBoard").is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
