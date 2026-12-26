# Ryst — English catalog. Translations follow zh-CN, which is the source.

ryst-title = Ryst
ryst-about = A Rust rewrite of YTHT: keep the protocols and the on-disk format, drop the duplicated work.
ryst-greeting = Hello, { $user }.

locale-current = Language: { $locale }
locale-available = Available: { $list }

board-unread = { $count ->
    [0] No unread posts
    [one] 1 unread post
   *[other] { $count } unread posts
}

mail-unread = { $count ->
    [0] No unread messages
    [one] 1 unread message
   *[other] { $count } unread messages
}

pager-hint = Space for a page, j/k for a line, q to quit
session-goodbye = Goodbye, { $user }.

check-passwd = User records: { $abi }, { $users } entries
check-boards = Boards: { $boards }
check-board = { $board }: { $articles } articles, { $holes } holes
check-failed = Check failed: { $error }

ryst-banner-fallback = Welcome to Ryst.
cli-usage = Usage: ryst serve [--config PATH] [--listen ADDR]; ryst --check bbshome for a read-only check.
serve-start = Starting Ryst: bbshome={ $path }, listening on { $listen }
serve-failed = Start failed: { $error }
