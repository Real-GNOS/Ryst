//! `<bbshome>/boards/.BOARDS`：`struct boardheader`，512 字节定长记录。
//!
//! C 定义：`libythtbbs/board.h:8`；字段表与实测偏移：`docs/records/boards.md`。

use crate::RecordError;
use crate::le;

/// `boardheader` 的字节宽度。
pub const BOARDHEADER_LEN: usize = 512;

/// 每个版面最多 16 个版主（C 侧 `board.h:7` 的 `BMNUM`）。
pub const BMNUM: usize = 16;

/// 版主 ID 字段宽度：`IDLEN + 1` = 13。
pub const BM_LEN: usize = 13;

/// `struct boardheader` 的字节精确镜像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardHeader {
    /// 版面目录名，也是命令/URL 里用的名字。
    pub filename: [u8; 24],
    /// 版面标题（站点编码）。
    pub title: [u8; 24],
    /// 所属俱乐部号，0 表示不属于任何俱乐部。
    pub clubnum: i32,
    /// 读权限等级，与用户 `userlevel` 比较。
    pub level: u32,
    /// 属性位（位定义散落在 `board.c`/`boards.c`，M1 不解释，只透传）。
    pub flag: u8,
    /// 一级分区号。
    pub secnumber1: u8,
    /// 二级分区号。
    pub secnumber2: u8,
    /// 版面类型字符串。
    pub type_: [u8; 5],
    /// 版主 ID ×16，空位全零；与 `hiretime` 同下标。
    pub bm: [[u8; BM_LEN]; BMNUM],
    /// 各版主任期，与 `bm` 同下标。
    pub hiretime: [i32; BMNUM],
    /// 创建时间。
    pub board_ctime: i32,
    /// 最后修改时间。
    pub board_mtime: i32,
    /// 分区相关保留。
    pub sec1: [u8; 4],
    /// 分区相关保留。
    pub sec2: [u8; 4],
    /// 发文上限，单位 100 篇；0 表示不限（`board.h:24` 注释 `upper limit/100`）。
    pub limitchar: u8,
    /// 第二组属性位。
    pub flag2: u8,
    /// 对齐填充。
    pub nouse: [u8; 2],
    /// 保留 156 字节，写回原样。
    pub unused: [u8; 156],
}

impl Default for BoardHeader {
    fn default() -> Self {
        Self {
            filename: [0; 24],
            title: [0; 24],
            clubnum: 0,
            level: 0,
            flag: 0,
            secnumber1: 0,
            secnumber2: 0,
            type_: [0; 5],
            bm: [[0; BM_LEN]; BMNUM],
            hiretime: [0; BMNUM],
            board_ctime: 0,
            board_mtime: 0,
            sec1: [0; 4],
            sec2: [0; 4],
            limitchar: 0,
            flag2: 0,
            nouse: [0; 2],
            unused: [0; 156],
        }
    }
}

impl BoardHeader {
    /// 从 512 字节解析。
    #[must_use]
    pub fn parse(buf: &[u8]) -> Self {
        debug_assert_eq!(buf.len(), BOARDHEADER_LEN);
        let mut filename = [0u8; 24];
        filename.copy_from_slice(&buf[0..24]);
        let mut title = [0u8; 24];
        title.copy_from_slice(&buf[24..48]);
        let mut type_ = [0u8; 5];
        type_.copy_from_slice(&buf[59..64]);
        let mut bm = [[0u8; BM_LEN]; BMNUM];
        for (i, slot) in bm.iter_mut().enumerate() {
            slot.copy_from_slice(&buf[64 + i * BM_LEN..64 + (i + 1) * BM_LEN]);
        }
        let mut hiretime = [0i32; BMNUM];
        for (i, slot) in hiretime.iter_mut().enumerate() {
            *slot = le::i32_at(buf, 272 + i * 4);
        }
        let mut sec1 = [0u8; 4];
        sec1.copy_from_slice(&buf[344..348]);
        let mut sec2 = [0u8; 4];
        sec2.copy_from_slice(&buf[348..352]);
        let mut nouse = [0u8; 2];
        nouse.copy_from_slice(&buf[354..356]);
        let mut unused = [0u8; 156];
        unused.copy_from_slice(&buf[356..512]);
        Self {
            filename,
            title,
            clubnum: le::i32_at(buf, 48),
            level: le::u32_at(buf, 52),
            flag: buf[56],
            secnumber1: buf[57],
            secnumber2: buf[58],
            type_,
            bm,
            hiretime,
            board_ctime: le::i32_at(buf, 336),
            board_mtime: le::i32_at(buf, 340),
            sec1,
            sec2,
            limitchar: buf[352],
            flag2: buf[353],
            nouse,
            unused,
        }
    }

    /// 写回 512 字节。
    pub fn write_to(&self, buf: &mut [u8]) {
        debug_assert_eq!(buf.len(), BOARDHEADER_LEN);
        buf[0..24].copy_from_slice(&self.filename);
        buf[24..48].copy_from_slice(&self.title);
        le::put_i32(buf, 48, self.clubnum);
        le::put_u32(buf, 52, self.level);
        buf[56] = self.flag;
        buf[57] = self.secnumber1;
        buf[58] = self.secnumber2;
        buf[59..64].copy_from_slice(&self.type_);
        for (i, slot) in self.bm.iter().enumerate() {
            buf[64 + i * BM_LEN..64 + (i + 1) * BM_LEN].copy_from_slice(slot);
        }
        for (i, v) in self.hiretime.iter().enumerate() {
            le::put_i32(buf, 272 + i * 4, *v);
        }
        le::put_i32(buf, 336, self.board_ctime);
        le::put_i32(buf, 340, self.board_mtime);
        buf[344..348].copy_from_slice(&self.sec1);
        buf[348..352].copy_from_slice(&self.sec2);
        buf[352] = self.limitchar;
        buf[353] = self.flag2;
        buf[354..356].copy_from_slice(&self.nouse);
        buf[356..512].copy_from_slice(&self.unused);
    }

    /// 版面名（按第一个 NUL 截断）。
    #[must_use]
    pub fn name(&self) -> &[u8] {
        cut(&self.filename)
    }

    /// 标题原始字节。
    #[must_use]
    pub fn title_bytes(&self) -> &[u8] {
        cut(&self.title)
    }

    /// 版面类别字符（`boardheader.type[0]`，`boards.c` 的 `bptr->header.type`）。
    ///
    /// 老站点里有 `type` 为 0 或空格的历史数据，统一折成 `b`（讨论版）以免把控制字符
    /// 打进终端。
    #[must_use]
    pub fn kind(&self) -> char {
        let c = self.type_[0] as char;
        if c.is_ascii_graphic() { c } else { 'b' }
    }

    /// 第一版主 userid（`bm[0]`），版面列表的“管理员”列用它。
    #[must_use]
    pub fn first_moderator(&self) -> &[u8] {
        cut(&self.bm[0])
    }

    /// 非空版主 ID 列表（保持原下标顺序）。
    #[must_use]
    pub fn moderators(&self) -> Vec<(&[u8], i32)> {
        self.bm
            .iter()
            .zip(self.hiretime.iter())
            .filter_map(|(id, hired)| {
                let id = cut(id);
                if id.is_empty() {
                    None
                } else {
                    Some((id, *hired))
                }
            })
            .collect()
    }

    /// 发文上限：`limitchar * 100`，0 表示不限。
    #[must_use]
    pub fn post_limit(&self) -> Option<u32> {
        if self.limitchar == 0 {
            None
        } else {
            Some(u32::from(self.limitchar) * 100)
        }
    }
}

fn cut(s: &[u8]) -> &[u8] {
    match s.iter().position(|b| *b == 0) {
        Some(n) => &s[..n],
        None => s,
    }
}

/// `.BOARDS` 文件：整块字节 + 按记录访问。
#[derive(Clone)]
pub struct BoardTable {
    path: String,
    bytes: Vec<u8>,
}

impl BoardTable {
    /// 从内存字节构造，校验长度。
    pub fn from_bytes(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, RecordError> {
        let path = path.into();
        if bytes.len() % BOARDHEADER_LEN != 0 {
            return Err(RecordError::BadLength {
                path,
                len: bytes.len() as u64,
            });
        }
        Ok(Self { path, bytes })
    }

    /// 读文件。
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, RecordError> {
        let path = path.as_ref();
        let bytes =
            std::fs::read(path).map_err(|e| RecordError::io(path.display().to_string(), e))?;
        Self::from_bytes(path.display().to_string(), bytes)
    }

    /// 版面数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len() / BOARDHEADER_LEN
    }

    /// 是否没有版面。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 取一个版面。
    pub fn get(&self, index: usize) -> Result<BoardHeader, RecordError> {
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let off = index * BOARDHEADER_LEN;
        Ok(BoardHeader::parse(&self.bytes[off..off + BOARDHEADER_LEN]))
    }

    /// 覆盖一个版面。
    pub fn set(&mut self, index: usize, bh: &BoardHeader) -> Result<(), RecordError> {
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let off = index * BOARDHEADER_LEN;
        bh.write_to(&mut self.bytes[off..off + BOARDHEADER_LEN]);
        Ok(())
    }

    /// 按名字查版面（大小写敏感，与 C 侧 `getboardbyname()` 一致）。
    #[must_use]
    pub fn find_by_name(&self, name: &[u8]) -> Option<usize> {
        (0..self.len()).find(|i| {
            let off = i * BOARDHEADER_LEN;
            cut(&self.bytes[off..off + 24]) == name
        })
    }

    /// 遍历所有版面。
    pub fn iter(&self) -> impl Iterator<Item = BoardHeader> + '_ {
        (0..self.len()).filter_map(move |i| self.get(i).ok())
    }

    /// 写回文件。
    pub fn save(&self) -> Result<(), RecordError> {
        std::fs::write(&self.path, &self.bytes).map_err(|e| RecordError::io(self.path.clone(), e))
    }

    /// 原始字节。
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}
