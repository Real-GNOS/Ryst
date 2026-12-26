//! 版主判定：`.BOARDS` 里 `bm[BMNUM]` 名单。
//!
//! YTHT 的版主**不是**权限位，是版面记录里的一串 ID（`board.h`：`char bm[BMNUM][IDLEN]`）。
//! 所以判断"某人是不是这个版的版主"必须看版面记录，不能只看 `userlevel`。
//! 空位是全零，`BM_LEN` 是 13（`IDLEN 12` + `\0`），与 `userec.userid` 的 14 不是一回事。

use ryst_records::board::{BM_LEN, BMNUM, BoardHeader};

/// 把 `bm[]` 里的一个槽位解成 `&str`（去掉尾部 `\0` 与填充）。
fn slot(bytes: &[u8; BM_LEN]) -> &str {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(BM_LEN);
    std::str::from_utf8(&bytes[..end]).unwrap_or("")
}

/// 这个版面上挂着的所有版主（跳过空槽）。
pub fn masters_of(header: &BoardHeader) -> Vec<&str> {
    (0..BMNUM)
        .map(|i| slot(&header.bm[i]))
        .filter(|id| !id.is_empty())
        .collect()
}

/// `userid` 是不是这个版的版主。
///
/// 大小写敏感：YTHT 的 ID 存在磁盘上是原样字节，`strcmp` 比的是字节。
pub fn board_master_of(header: &BoardHeader, userid: &str) -> bool {
    if userid.is_empty() {
        // 空槽解出来也是 `""`，不挡一下会把"没登录"判成版主。
        return false;
    }
    (0..BMNUM).any(|i| slot(&header.bm[i]) == userid)
}
