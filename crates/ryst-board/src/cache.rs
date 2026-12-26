//! 版面缓存：`.BOARDS` 的内存副本 + 每版 `getlastpost` 结果。
//!
//! **不存在要兼容的 `bcache` 磁盘文件**：YTHT 的 `bcache` 是 SysV 共享内存
//! （`src/bcache.c` 的 `attach_shm`，靠 `shmkey` 在进程间共享），不是落盘结构。
//! 所以 Ryst 只复刻它的**语义**：
//!
//! - `.BOARDS` 变了（mtime 变）就整体重读，否则一直用缓存；
//! - 每个版带 `lastpost` / `total`，由 `getlastpost`（`libythtbbs/board.c:150`）算出。
//!
//! `getlastpost` 有两个容易写错的地方，这里逐条对照 C：
//!
//! 1. `total = st_size / sizeof(struct fileheader)`，**把洞算进去**。它不是“文章数”，
//!    是“槽位数”。列表页要显示非空条数就得另算（`Board::articles`）。
//! 2. `lastpost = 最后一条记录的 edittime，若为 0 则取 filetime`。是“最后改动时间”，
//!    不是“最后一帖的发帖时间”——改过的老帖会把 `lastpost` 往前推。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ryst_records::RecordError;
use ryst_records::board::BoardHeader;

use crate::Site;

/// 一个版面的缓存条目。
#[derive(Clone, Debug)]
pub struct BoardMeta {
    /// `.BOARDS` 里的头部（原样）。
    pub header: BoardHeader,
    /// 最后改动时间（秒）。
    pub lastpost: i32,
    /// `.DIR` 槽位数（含洞）。
    pub total: i32,
}

/// `.BOARDS` 的内存缓存。
#[derive(Debug)]
pub struct BoardCache {
    root: PathBuf,
    stamp: Option<SystemTime>,
    boards: Vec<BoardMeta>,
}

impl BoardCache {
    /// 绑定站点目录（首次访问才读盘）。
    #[must_use]
    pub fn new(site: &Site) -> Self {
        Self {
            root: site.root().to_path_buf(),
            stamp: None,
            boards: Vec::new(),
        }
    }

    /// mtime 变了才重读。
    pub fn refresh(&mut self) -> Result<&[BoardMeta], RecordError> {
        let path = self.root.join(".BOARDS");
        let stamp = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok();
        if stamp.is_some() && stamp == self.stamp {
            return Ok(&self.boards);
        }
        let table = ryst_records::board::BoardTable::open(&path)?;
        let mut boards = Vec::with_capacity(table.len());
        for header in table.iter() {
            let name = String::from_utf8_lossy(header.name()).into_owned();
            let (lastpost, total) = last_post(&self.root, &name)?;
            boards.push(BoardMeta {
                header,
                lastpost,
                total,
            });
        }
        self.boards = boards;
        self.stamp = stamp;
        Ok(&self.boards)
    }

    /// 按名字找（大小写不敏感，和 `getbcache` 的 `strncasecmp` 一致）。
    pub fn find(&mut self, name: &str) -> Result<Option<&BoardMeta>, RecordError> {
        let boards = self.refresh()?;
        Ok(boards
            .iter()
            .find(|meta| String::from_utf8_lossy(meta.header.name()).eq_ignore_ascii_case(name)))
    }

    /// 发帖/删帖后强制让某版重算 `lastpost`/`total`（`.BOARDS` 本身没变）。
    pub fn touch_board(&mut self, name: &str) -> Result<(), RecordError> {
        let (lastpost, total) = last_post(&self.root, name)?;
        if let Some(meta) = self
            .boards
            .iter_mut()
            .find(|meta| String::from_utf8_lossy(meta.header.name()).eq_ignore_ascii_case(name))
        {
            meta.lastpost = lastpost;
            meta.total = total;
        }
        Ok(())
    }
}

/// `getlastpost()` 的等价物。
pub fn last_post(root: &Path, board: &str) -> Result<(i32, i32), RecordError> {
    let path = root.join("boards").join(board).join(".DIR");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok((0, 0)),
        Err(source) => {
            return Err(RecordError::Io {
                path: path.display().to_string(),
                source,
            });
        }
    };
    let total = bytes.len() / ryst_records::article::FILEHEADER_LEN;
    if total == 0 {
        return Ok((0, 0));
    }
    let last = ryst_records::article::ArticleHeader::parse(
        &bytes[(total - 1) * ryst_records::article::FILEHEADER_LEN..],
    );
    let lastpost = if last.edittime == 0 {
        last.filetime
    } else {
        last.edittime
    };
    Ok((lastpost, total as i32))
}
