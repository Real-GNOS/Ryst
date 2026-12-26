# Ryst — 繁體中文目錄。以 zh-CN 為源語言同步。

ryst-title = Ryst
ryst-about = YTHT 的 Rust 重寫：保留協定與資料格式，刪掉重複勞動。
ryst-greeting = 你好，{ $user }。

locale-current = 目前語言：{ $locale }
locale-available = 可用語言：{ $list }

board-unread = { $count ->
    [0] 沒有未讀文章
   *[other] { $count } 篇未讀
}

mail-unread = { $count ->
    [0] 沒有未讀信件
   *[other] { $count } 封未讀信件
}

pager-hint = 空白鍵整頁，j/k 一行，q 離開
session-goodbye = 再見，{ $user }。

check-passwd = 使用者記錄：{ $abi }，{ $users } 筆
check-boards = 看板：{ $boards } 個
check-board = { $board }：{ $articles } 篇文章，{ $holes } 個空洞
check-failed = 檢查失敗：{ $error }

ryst-banner-fallback = 歡迎來到 Ryst。
cli-usage = 用法：ryst serve [--config 路徑] [--listen 位址]；ryst --check bbshome 唯讀自檢。
serve-start = 啟動 Ryst：bbshome={ $path }，監聽 { $listen }
serve-failed = 啟動失敗：{ $error }
