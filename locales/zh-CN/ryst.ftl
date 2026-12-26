# Ryst —— 源语言目录。新增字符串先写在这里，再同步 en-US 与 zh-TW。
# id 规则见 AGENTS.md §4：<area>.<object>.<state>，2–4 段，全小写。

ryst-title = Ryst
ryst-about = YTHT 的 Rust 重写：保留协议与数据格式，删掉重复劳动。
ryst-greeting = 你好，{ $user }。

locale-current = 当前语言：{ $locale }
locale-available = 可用语言：{ $list }

board-unread = { $count ->
    [0] 没有未读文章
   *[other] { $count } 篇未读
}

mail-unread = { $count ->
    [0] 没有未读信件
   *[other] { $count } 封未读信件
}

pager-hint = 空格整屏，j/k 行，q 退出
session-goodbye = 再见，{ $user }。
