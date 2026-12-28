# Ryst —— 源语言目录。新增字符串先写在这里，再同步 en-US 与 zh-TW。
# id 规则见 AGENTS.md §4：连字符分级（ryst-title），2–4 段，全小写，**不许用点号**。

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

check-passwd = 用户记录：{ $abi }，{ $users } 条
check-boards = 版面：{ $boards } 个
check-board = { $board }：{ $articles } 篇文章，{ $holes } 个空洞
check-failed = 检查失败：{ $error }

ryst-banner-fallback = 欢迎来到 Ryst。
cli-usage = 用法：ryst serve [--config 路径] [--listen 地址]；ryst --check bbshome 只读自检。
serve-start = 启动 Ryst：bbshome={ $path }，监听 { $listen }
serve-failed = 启动失败：{ $error }

login-userid = 用户名（直接回车＝游客）：
login-password = 口令：
login-failed = 没有这个用户，或者口令不对。
login-full = 本站人数已满，请稍后再来。
login-des = 这个账号用的是老的 DES 口令，Ryst 还没支持；请找站长改口令。
login-welcome = 欢迎，{ $user }（{ $level }）。
guest-name = 游客

board-list-title = 版面列表（{ $count } 个）
board-list-empty = 站点还没有版面。
article-list-title = { $board }：{ $count } 篇
article-list-empty = 这个版面没有文章。
article-missing = 正文文件读不出来。

list-hint = 回车翻页 数字进入 p发帖 m信箱 x聊天 t对聊 M讯息 N阅读 W画面 w列表 q返回
read-hint = 空格下一页，r 回复，d 删除，E 修改，q 返回

# 删帖/改帖（只有作者本人；版主删帖走 M3 的权限层）
article-guest = 游客不能删改文章。
article-delete-ask = 删除文章 [{ $title }]？（y 确认，其他键取消）
article-deleted = 已删除。
article-delete-failed = 删除失败：{ $error }
article-delete-denied = 只能删除自己的文章。
article-edit-title = 新标题（回车＝不改）：
article-edit-body = 改正文（不改内容直接 Ctrl-Q 保留原正文）
article-edited = 已修改。
article-edit-failed = 修改失败：{ $error }
article-edit-denied = 只能修改自己的文章。
site-error = 站点数据读不出来：{ $error }
enter-hint = 按任意键继续
post-title = 标题：
post-body = 正文编辑器：Ctrl-W 存盘返回，Ctrl-Q 放弃，Ctrl-K 删到行尾
post-ok = 已发表，filetime={ $filetime }。按任意键继续
post-failed = 发帖失败：{ $error }。按任意键继续
post-guest = 游客不能发帖。按任意键继续
reply-prefix = Re:

mail-list-title = 信箱：{ $count } 封
mail-list-empty = 信箱是空的。
mail-list-hint = 数字读信，s 写信，c 撤回，J 拣垃圾，q 返回
mail-read-hint = 空格下一页，r 回信，f 转寄，d 删信，q 返回
mail-send-to = 收信人（多人用空格或逗号分隔）：
mail-no-user = 没有这个用户：{ $user }
mail-sent = 已寄给 { $user }，filetime={ $filetime }。
mail-send-failed = 寄信失败：{ $error }
mail-guest = 游客没有信箱。按任意键继续

mail-list-title-unread = 信箱：{ $count } 封（未读 { $unread } 封）
mail-ask-delete = 删除信件 [{ $title }]？（y 确认，其他键取消）
mail-delete-failed = 删信失败：{ $error }
mail-unread-line = { $count } 封未读信件
mail-sent-many = 已寄给 { $count } 人。
mail-send-skip = 跳过不存在的收信人：{ $users }
mail-forward-to = 转寄给：
mail-forwarded = 已转寄给 { $user }。
mail-forward-failed = 转寄失败：{ $error }
mail-recall-to = 撤回给谁的信件：
mail-recall-none = 没有找到可以撤回的信件。
mail-recall-ask = 您要撤回邮件<{ $title }>吗？（y 确认）
mail-recalled = 已撤回 { $count } 封。
mail-recall-failed = 撤回失败：{ $error }
mail-junk-none = 哎呀，这年头垃圾也难找……
mail-junk-picked = 哦，拣了 { $count } 封垃圾回来。
chat-id-prompt = 请输入聊天代号（输入 * 退出）：
chat-id-exists = 这个代号已经有人用了。
chat-id-invalid = 这个代号是错误的。
chat-hint = 直接回车说话，/h 帮助，/b 退出
chat-enter = * { $chatid } 进入聊天室
chat-leave = * { $chatid } 离开聊天室
chat-topic = * 话题：{ $topic }
chat-rename = * { $old } 改名为 { $new }
chat-say = { $chatid }: { $text }
chat-help-b = /b            离开聊天室
chat-help-c = /c            清屏
chat-help-n = /n <代号>      换个聊天代号
chat-help-r = /r <房间号>    换房间（1 国际会议厅，2 咖啡红茶馆，3 版主会议室，4 管理者会议室）
chat-help-t = /t <话题>      改本房间的话题
chat-help-d = /d            看站点时间
chat-time = { $time }
edit-status = 【 】【   】 Ctrl-W 存盘 Ctrl-Q 放弃 状态 [Ins][{ $row },{ $col }] 时间【{ $time }】
edit-abort-ask = 正文改过了，确定放弃？（y 放弃，其他键继续编辑）
msg-to = 送讯息给（直接回车放弃）：
msg-body = 讯息内容（直接回车放弃，最多 79 个汉字）：
msg-sent = 讯息已送给 { $user }
msg-failed = 讯息没送出去：{ $error }
msg-user-missing = 没有这个帐号：{ $user }
msg-none = 没有未读讯息。
msg-header = { $user } 给你的讯息（{ $time }）：
msg-unread = 有 { $count } 条未读讯息（N 阅读）

talk-ask = 跟谁聊天：
talk-calling = 呼叫 { $user } 中…（Ctrl-D 结束）
talk-accepted = { $user } 答应了
talk-refused = { $user } 说：{ $reason }
talk-busy = 对方已经在对聊里
talk-offline = 对方不在线
talk-myself = 不能跟自已聊天
talk-mid = { $a } 和 { $b } 正在畅谈中
talk-hangup = 对方已离开
talk-page = ** { $user } 正在呼叫你
talk-accept-ask = 想跟 { $user } 聊聊天吗？（y 答应，n 拒绝）
talk-hint = 输入后回车，Ctrl-D 结束
talk-guest = 游客不能跟人聊天
talk-refuse-reason = 现在没空
talk-ended = 通话结束
msg-rejected = 对方已经拒收你的讯息
msg-backlog = 对方尚有一些讯息未处理
talk-rejected = 对方已经拒收你的呼叫
talk-pager-off = 对方呼叫器已关闭
chatd-start = 聊天服务器监听 { $listen }，四个房间占 { $port }–{ $last }
elevate-ask = 当前不是 root，正在用 sudo 提权……
elevate-failed = 提权失败：{ $error }

# 等级（libythtbbs/user.c 的 cuserexp/cperf 文案）
level-exp-none = 没等级
level-exp-newbie = 新手上路
level-exp-ordinary = 一般站友
level-exp-intermediate = 中级站友
level-exp-senior = 高级站友
level-exp-veteran = 老站友
level-exp-elder = 长老级
level-exp-founder = 本站元老
level-exp-legend = 开国大老
level-perf-none = 没等级
level-perf-hurry-up = 赶快加油
level-perf-trying = 努力中
level-perf-decent = 还不错
level-perf-good = 很好
level-perf-honours = 优等生
level-perf-excellent = 太优秀了
level-perf-pillar = 本站支柱
level-perf-deity = 神～～
level-perf-robot = 机器人！

banner-anykey = 输入代号登录，直接回车＝游客，输入 new 注册
welcome-more = -- 按任意键继续 --
welcome-missing = 本站还没有进站画面。按任意键继续
welcome-title = 观看进站画面
welcome-choose = (1)特殊进站公布栏  (2)本站进站画面 ? : 
reg-title = 注册新账号（代号用字母开头，3-12 位字母或数字）
reg-userid = 代号：
reg-password = 口令（至少 4 位）：
reg-password2 = 再输一次口令：
reg-nick = 昵称：
reg-bad-userid = 代号不合法：首字符字母，其余字母或数字，2-13 字节；中文请写在昵称里。按任意键重来
reg-mismatch = 两次口令不一致。按任意键重来
reg-ok = 注册成功，欢迎 { $user }。新号要等站长审核后才能发帖。按任意键进站
reg-failed = 注册失败：{ $error }。按任意键重来
post-denied = 你没有发帖权限。按任意键继续
post-board-full = 本版文章已达上限（{ $count } 篇），没法再发。按任意键继续

# ---- 使用者列表与动态（list.c / modetype.c）----
mode-idle = 发呆
mode-talk = 对聊
mode-new = 新站友注册
mode-readnew = 览新文章
mode-posting = 文豪挥笔
mode-mail = 处理信笺
mode-lausers = 探视网友
mode-lusers = 环顾四方
mode-smail = 寄语信鸽
mode-rmail = 阅览信笺
mode-mmenu = 主选单
mode-tmenu = 聊天选单
mode-xmenu = 系统资讯
mode-reading = 品味文章
mode-page = 呼叫中
mode-admin = 管理者选单
mode-readbrd = 览遍天下
mode-select = 选择讨论区
mode-login = 进入本站
mode-monitor = 探视民情
mode-chat1 = 国际会议厅
mode-chat2 = 糊涂聊天室
mode-chat3 = 版主会议室
mode-chat4 = 站务会议室
mode-query = 查询网友
mode-voting = 投票
mode-ircchat = 会谈 IRC
mode-bbsnet = BBSNET
mode-digest = 浏览精华区
mode-friend = 寻找好友
mode-dict = 翻查字典
mode-lockscreen = 荧幕锁定
mode-msg = 讯息中
mode-edit = 修改文章
mode-editann = 编修精华
mode-userdef = 自订参数
mode-unknown = 去了那里!?
userlist-title = 环顾四方
userlist-col-index = 编号
userlist-col-userid = 使用者代号
userlist-col-nick = 使用者昵称
userlist-col-from = 来自
userlist-col-mode = 动态
userlist-col-idle = 时:分
userlist-empty = 现在没有别人在线。
userlist-hint = 第 { $page }/{ $pages } 页 c好友 a排序 数字选 k踢 o加 d删 /查找 q返回
kicked-out = 你已被站务请出本站。按任意键结束
userlist-friend-empty = 目前无好友上线。
userlist-search-none = 没有找到符合的人。
userlist-no-select = 先用数字选一个人。
userlist-kick-self = 不能踢自己。
userlist-kick-denied = 只有站长可以把别人踢出站外。
userlist-kick-ask = 你要把 { $user } 踢出站外吗？
userlist-kick-done = { $user } 已被踢出站外。
userlist-kick-failed = { $user } 已经不在线了。
userlist-friend-add-ask = 确定要把 { $user } 加入好友名单吗？
userlist-friend-add-done = { $user } 列入好友名单。
userlist-friend-add-already = { $user } 已在好友名单。
userlist-friend-del-ask = 确定要把 { $user } 从好友名单删除吗？
userlist-friend-del-done = { $user } 已从好友名单移除。
userlist-friend-del-none = { $user } 本来就不在好友名单中。
userlist-guest-denied = 游客不能改好友名单。
userlist-search-way = 查找方式:(A)ID (B)昵称 (C)IP [A]:
userlist-search-id = 搜寻的 ID: 
userlist-search-nick = 搜寻的昵称: 
userlist-search-ip = 搜寻的来源 IP: 
ask-yn = （回车＝是／n＝否）

admin-denied = 你不是站务，不能进站务菜单。按任意键返回
admin-menu-title = 站务菜单
admin-menu-body = (1) 更改使用者权限（封禁／解封）
    (2) 踢出站外
    (3) 全站广播
    (4) 审核注册（新号转正）
    (5) 删除使用者帐号
    (6) 设置站务密码（etc/.syspasswd）
    (7) 开启新讨论区
    (8) 修改讨论区资讯
    (9) 删除讨论区
admin-menu-hint = 1/2/3/4/5/6/7/8/9 选择  q 返回
brdnew-title = 开启新讨论区
brdnew-name = ◆ 讨论区名称（英文/数字/下划线）: 
brdnew-bad-name = 不合法名称：只能用字母、数字、下划线（≤23 字节）。
brdnew-exists = 错误：这个讨论区已经存在。
brdnew-cn = ◆ 讨论区中文名: 
brdnew-display = ◆ 显示版名（任意字符，最多 40 字，回车＝用中文名）: 
brdnew-kind = ◆ 讨论区分类（4 字以内，回车默认 b）: 
brdnew-limit = ◆ 3 天旧文章数上限（0 则默认 3000）: 
brdnew-anon = ◆ 是否匿名版 (Y/N) [N]: 
brdnew-done = 新讨论区「{ $board }」已建立。
brdedit-title = 修改讨论区资讯
brdedit-prompt = 输入讨论区名称: 
brdedit-missing = 错误的讨论区名称。
brdedit-now = 现在：名称 { $name }／中文名 { $title }／显示名 { $display }／分类 { $kind }／上限 { $limit }／匿名 { $anon }
brdedit-new-name = ◆ 新讨论区名称（回车不改）: 
brdedit-new-title = ◆ 新讨论区中文名（回车不改）: 
brdedit-new-display = ◆ 新显示版名（任意字符／回车不改／- 清除）: 
brdedit-new-kind = ◆ 新分类（回车不改）: 
brdedit-new-limit = ◆ 新上限（回车不改）: 
brdedit-new-anon = ◆ 匿名版 (Y/N/回车不改): 
brdedit-confirm = ◆ 确定要更改吗? (Y/N) [N]: 
brdedit-done = 讨论区已更新。
brddel-title = 删除讨论区
brddel-prompt = 请输入讨论区: 
brddel-missing = 不正确的讨论区。
brddel-confirm = 你确定要删除讨论区「{ $board }」吗？文章会一起删除。(Yes, or No) [N]
brddel-done = 本讨论区已经删除。
brd-cancelled = 取消操作。
brd-yes = 是
brd-no = 否
brd-none-display = （未设置，用中文名）
deluser-title = 删除使用者帐号
deluser-prompt = 请输入欲删除的使用者代号: 
deluser-confirm = 真的要删除使用者「{ $user }」吗？(Yes, or No) [N]
deluser-missing = 错误的使用者代号。
deluser-protected = 无法删除：站长帐号不能删。
deluser-done = 已删除使用者「{ $user }」，该槽位已清零，家目录保留。
deluser-cancelled = 取消删除使用者。
syspw-title = 设置站务密码（etc/.syspasswd）
syspw-sysop-only = 只有站长（PERM_SYSOP 权限）能改站务密码。
syspw-current = 请输入现在的系统密码: 
syspw-wrong = 错误的系统密码。
syspw-legacy = etc/.syspasswd 是老格式（DES 密文），Ryst 不认；请用 ryst init 重设。
syspw-new = 请输入新的系统密码（1-19 字节）: 
syspw-again = 确认新的系统密码: 
syspw-mismatch = 两次输入不一致，站务密码未改动。
syspw-done = 站务密码已更新（etc/.syspasswd，0600）。
admin-user-prompt = 输入欲更改的使用者帐号: 
admin-user-missing = 没有 { $user } 这个使用者。按任意键返回
admin-level-title = 设定使用者「{ $user }」的基本权限
admin-level-body = (1) 封禁发表文章权利       (A) 恢复发表文章权利
    (2) 取消基本上站权利       (B) 恢复基本上站权利
    (3) 禁止进入聊天室         (C) 恢复进入聊天室权利
    (4) 禁止呼叫他人聊天       (D) 恢复呼叫他人聊天权利
    (5) 禁止整理个人精华区     (E) 恢复整理个人精华区
    (6) 禁止发送信件           (F) 恢复发信权利（原版位宽溢出，Ryst 映射到 bit 30）
    (7) 禁止使用签名档         (G) 恢复使用签名档权利
admin-level-hint = 请输入你的处理: 
admin-level-done = { $user } 的权限已更新。按任意键返回
admin-level-nowhere = 这一项在原版里就写不进去：PERM_DENYMAIL 是 2^33，塞不进 32 位 userlevel。按任意键返回
admin-level-failed = 读写 .PASSWDS 失败。按任意键返回
admin-kick-prompt = 输入要踢出站外的人: 
admin-kick-done = { $user } 已被请出本站。按任意键返回
admin-kick-missing = { $user } 不在使用者列表上。按任意键返回
admin-wall-prompt = 全站广播的内容: 
admin-check-title = 审核注册
admin-check-line = { $user }（{ $nick }）注册于 { $date }
admin-check-ask = 接受这个账号？(Y) 接受 (n) 跳过 (d) 拒绝并清权限 [Y]: 
admin-check-none = 没有待审核的注册。按任意键返回
admin-check-done = 审核完毕：接受了 { $count } 个账号。按任意键返回
admin-wall-done = 已广播：{ $text }。按任意键返回

vote-none = 抱歉，目前并没有任何投票举行。按任意键返回
vote-title = [投票箱列表]
vote-hint = [a]开新投票 [o]开票 [d]关箱 [R]看结果 [e,q]离开  高亮度表示尚未投票
vote-list-empty = （本版还没有投票箱）
login-welcome-guest = 欢迎，{ $user }。

vote-need-login = 对不起，您还没有通过注册呢。按任意键返回
vote-too-young = 对不起，开这个投票时您注册还没满 7 天，没有资格参加哦！按任意键返回
vote-public-hint = 请注意，该投票结束后将公布投票ID、IP、投票时间。按任意键继续
vote-kind-yn = 是非
vote-kind-single = 单选
vote-kind-multi = 复选
vote-kind-value = 数字
vote-kind-asking = 问答
vote-tickets = 可投票数: { $count } 票
vote-modify-mark =  (修改前次投票)
vote-ends-at = 投票将结束于: { $date }  { $tickets }{ $modify }
vote-topic = 投票主题是: { $title }类型: { $kind } 
vote-has-voted = 您已经投了 { $count } 票。
vote-modify-hint = 修改前次投票：先选相同选项取消原投票，然后重新选择所要的选项。
vote-set-hint = 请按下你要的代码来设定选票，按 Enter 结束.
vote-choose = 选择(ENTER 结束): 
vote-value-max = 此次作答的值不能超过 { $max }
vote-value-prompt = 请输入一个值? [0]: 
vote-over-limit = 超过上限，请重新输入。按任意键继续
vote-asking-prompt = 请填入您的作答(三行):
vote-sug-prompt = 请填入您宝贵的意见(三行):
vote-line-prefix = : 
vote-done = 已经帮您投入票箱中...按任意键继续
vote-saved = 保留 【{ $title }】原来的的投票。按任意键继续
vote-failed = 投票失败! 请通知站长参加那一个选项投票。按任意键继续

vote-help = 投票箱列表：输入编号进箱投票；R 看历次结果；o 结束并开票（版主）；d 强制关箱（版主）；q 离开。按任意键返回
vote-not-bm = 只有本版版主或站长才能开票、关箱。按任意键返回
vote-results-none = 目前没有任何投票的结果。按任意键返回
vote-pick-box = 要操作第几个投票箱？输入编号后回车，直接回车取消：
vote-tally-confirm = 确定现在结束并开票吗？开完票这个投票箱会被删掉，结果写进 vote/ 目录。【{ $title }】(y/n)
vote-tally-done = 已开票，这个版还剩 { $count } 个投票箱。按任意键返回
vote-close-confirm = 确定强制关闭这个投票箱吗？不会生成结果，票也一起删掉。【{ $title }】(y/n)
vote-close-done = 已关闭，这个版还剩 { $count } 个投票箱。按任意键返回
vote-op-failed = 操作失败：{ $error }。按任意键返回

vote-from-shuttle = 对不起，您从穿梭站连来，不能投票。按任意键返回
vote-no-electorate = 对不起，您没有选举权。按任意键返回

vote-main-kind = [建立投票箱] (1)是非, (2)单选, (3)复选, (4)数值 (5)问答 (6)取消 ? :
vote-main-cancel = 取消此次投票。按任意键返回
vote-main-open = 此次投票结果是否公开
vote-main-limitip = 此次投票是否限制穿梭 IP
vote-main-limited = 此次投票是否限制投票人? (需要先由系统维护生成名单)
vote-main-desc = 请按任何键开始编辑此次 [投票的描述]（逐行输入，空行结束）:
vote-main-days = 此次投票持续几天 (默认1天):
vote-main-days-bad = 这是变态...
vote-main-subject = 投票箱的标题:
vote-main-items = 请依次输入各个选项（至少两项，空行结束）:
vote-main-item = { $letter }) 
vote-main-need-two = 至少要输两个选项。
vote-main-maxtkt = 一个人最多几票? [2]:
vote-main-maxval = 输入数值最大不得超过 [100] :
vote-main-ok = 投票箱开好了。按任意键返回
vote-main-yn0 = 赞成  （是的）
vote-main-yn1 = 不赞成（不是）
vote-main-yn2 = 没意见（不清楚）

init-done = 站点已建好：{ $path }
init-sysop =   站务：{ $id } / { $password }
init-guest =   游客：{ $id }（免密，登录屏口令也填 { $id }）
init-boards =   版面：{ $list }
init-banner =   标语：{ $path }（改完不用重启）
init-next = 下一步：ryst serve
init-where =   站点数据在 { $bbshome }，配置放 { $config }（读不到就用内置默认值）。
init-secret-once =   口令只显示这一次：先登录，再改成自己的。
init-failed = ryst init 失败：{ $error }

# ---- `ryst init -i` 向导 ----
init-wizard-title = 建站向导
init-step = 第 { $now } 步 / 共 { $total } 步
init-welcome-title = 这一步会建什么
init-welcome-body = 会在 { $path } 写一份完整的站点：
    数据：.PASSWDS（站务 + 游客）、.BOARDS（Test/SYSOP/vote）
    版面：每个版面一份空 .DIR
    画面：进站画面、离站画面、注册须知
    其他：站务的 home 目录、标语文件
   按回车继续。
init-continue = 回车继续，q 取消
init-default = 当前值 / 默认：{ $value }
init-hint-value = 回车＝用当前值，直接打字＝改成新的，q＝取消
init-hint-id = 只能用英文字母或数字，1-13 字节
init-hint-password = 回车＝用上面这个口令（只显示这一次），q＝取消
init-yes-no = y＝是，n＝否，回车＝当前值，q＝取消
init-ask-bbshome = 站点数据目录
init-ask-sitename = 站点名（进站画面里显示的名字）
init-ask-domain = 域名
init-ask-sysop = 站务代号
init-ask-password = 站务口令
init-ask-banner = 标语文件
init-ask-demo = 塞两篇演示帖？
init-ask-force = 目录非空时清掉重建？
init-summary-title = 确认一下
init-summary-line = { $key }：{ $value }
init-confirm = 回车＝开始建站，q＝取消
init-cancelled = 已取消，什么都没写。
init-needs-tty = `-i` 需要一个终端；脚本里请直接用参数（--bbshome / --sysop / --password）。
init-bad-id = 「{ $value }」不能当代号：只能用英文字母或数字，1-13 字节。

# ---- 登录屏状态块（`login_query()` 的那几行）----
login-stat-online = 欢迎光临 { $site } 目前上站人数 [{ $now }/{ $max }] 总用户[{ $users }]
login-stat-uptime = 系统持续运行 [{ $days }天{ $hours }小时{ $minutes }分钟] 最高人数记录 [{ $max }] 本日最高人数 [{ $today }]
