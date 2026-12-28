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

login-userid = 使用者名稱（直接按 Enter＝訪客）：
login-password = 密碼：
login-failed = 沒有這個使用者，或者密碼不對。
login-full = 本站人數已滿，請稍後再來。
login-des = 這個帳號用的是舊的 DES 密碼，Ryst 還沒支援；請找站長改密碼。
login-welcome = 歡迎，{ $user }（{ $level }）。
guest-name = 訪客

board-list-title = 看板列表（{ $count } 個）
board-list-empty = 站點還沒有看板。
article-list-title = { $board }：{ $count } 篇
article-list-empty = 這個看板沒有文章。
article-missing = 正文檔案讀不出來。

list-hint = 回車翻頁 數字進入 p發帖 m信箱 x聊天 t對聊 M訊息 N閱讀 W畫面 w列表 q返回
read-hint = 空白鍵下一頁，r 回覆，d 刪除，E 修改，q 返回

# 刪帖/改帖（只有作者本人；版主刪帖走 M3 的權限層）
article-guest = 訪客不能刪改文章。
article-delete-ask = 刪除文章 [{ $title }]？（y 確認，其他鍵取消）
article-deleted = 已刪除。
article-delete-failed = 刪除失敗：{ $error }
article-delete-denied = 只能刪除自己的文章。
article-edit-title = 新標題（Enter＝不改）：
article-edit-body = 改正文（不改內容直接 Ctrl-Q 保留原正文）
article-edited = 已修改。
article-edit-failed = 修改失敗：{ $error }
article-edit-denied = 只能修改自己的文章。
site-error = 站點資料讀不出來：{ $error }
enter-hint = 按任意鍵繼續
post-title = 標題：
post-body = 正文編輯器：Ctrl-W 存盤返回，Ctrl-Q 放棄，Ctrl-K 刪到行尾
post-ok = 已發表，filetime={ $filetime }。按任意鍵繼續
post-failed = 發文失敗：{ $error }。按任意鍵繼續
post-guest = 訪客不能發文。按任意鍵繼續
reply-prefix = Re:

mail-list-title = 信箱：{ $count } 封
mail-list-empty = 信箱是空的。
mail-list-hint = 數字讀信，s 寫信，c 撤回，J 揀垃圾，q 返回
mail-read-hint = 空格下一頁，r 回信，f 轉寄，d 刪信，q 返回
mail-send-to = 收信人（多人用空格或逗號分隔）：
mail-no-user = 沒有這個用戶：{ $user }
mail-sent = 已寄給 { $user }，filetime={ $filetime }。
mail-send-failed = 寄信失敗：{ $error }
mail-guest = 訪客沒有信箱。按任意鍵繼續

mail-list-title-unread = 信箱：{ $count } 封（未讀 { $unread } 封）
mail-ask-delete = 刪除信件 [{ $title }]？（y 確認，其他鍵取消）
mail-delete-failed = 刪信失敗：{ $error }
mail-unread-line = { $count } 封未讀信件
mail-sent-many = 已寄給 { $count } 人。
mail-send-skip = 跳過不存在的收信人：{ $users }
mail-forward-to = 轉寄給：
mail-forwarded = 已轉寄給 { $user }。
mail-forward-failed = 轉寄失敗：{ $error }
mail-recall-to = 撤回給誰的信件：
mail-recall-none = 沒有找到可以撤回的信件。
mail-recall-ask = 您要撤回郵件<{ $title }>嗎？（y 確認）
mail-recalled = 已撤回 { $count } 封。
mail-recall-failed = 撤回失敗：{ $error }
mail-junk-none = 哎呀，這年頭垃圾也難找……
mail-junk-picked = 哦，揀了 { $count } 封垃圾回來。
chat-id-prompt = 請輸入聊天代號（輸入 * 離開）：
chat-id-exists = 這個代號已經有人用了。
chat-id-invalid = 這個代號是錯誤的。
chat-hint = 直接 Enter 說話，/h 說明，/b 離開
chat-enter = * { $chatid } 進入聊天室
chat-leave = * { $chatid } 離開聊天室
chat-topic = * 話題：{ $topic }
chat-rename = * { $old } 改名為 { $new }
chat-say = { $chatid }: { $text }
chat-help-b = /b            離開聊天室
chat-help-c = /c            清屏
chat-help-n = /n <代號>      換個聊天代號
chat-help-r = /r <房間號>    換房間（1 國際會議廳，2 咖啡紅茶館，3 版主會議室，4 管理者會議室）
chat-help-t = /t <話題>      改本房間的話題
chat-help-d = /d            看站點時間
chat-time = { $time }
edit-status = 【 】【   】 Ctrl-W 存盤 Ctrl-Q 放棄 狀態 [Ins][{ $row },{ $col }] 時間【{ $time }】
edit-abort-ask = 正文改過了，確定放棄？（y 放棄，其他鍵繼續編輯）
msg-to = 送訊息給（直接回車放棄）：
msg-body = 訊息內容（直接回車放棄，最多 79 個漢字）：
msg-sent = 訊息已送給 { $user }
msg-failed = 訊息沒送出去：{ $error }
msg-user-missing = 沒有這個帳號：{ $user }
msg-none = 沒有未讀訊息。
msg-header = { $user } 給你的訊息（{ $time }）：
msg-unread = 有 { $count } 條未讀訊息（N 閱讀）

talk-ask = 跟誰聊天：
talk-calling = 呼叫 { $user } 中…（Ctrl-D 結束）
talk-accepted = { $user } 答應了
talk-refused = { $user } 說：{ $reason }
talk-busy = 對方已經在對聊裡
talk-offline = 對方不在線
talk-myself = 不能跟自已聊天
talk-mid = { $a } 和 { $b } 正在暢談中
talk-hangup = 對方已離開
talk-page = ** { $user } 正在呼叫你
talk-accept-ask = 想跟 { $user } 聊聊天嗎？（y 答應，n 拒絕）
talk-hint = 輸入後回車，Ctrl-D 結束
talk-guest = 遊客不能跟人聊天
talk-refuse-reason = 現在沒空
talk-ended = 通話結束
msg-rejected = 對方已經拒收你的訊息
msg-backlog = 對方尚有一些訊息未處理
talk-rejected = 對方已經拒收你的呼叫
talk-pager-off = 對方呼叫器已關閉
chatd-start = 聊天伺服器監聽 { $listen }，四個房間佔 { $port }–{ $last }
elevate-ask = 目前不是 root，正在用 sudo 提權……
elevate-failed = 提權失敗：{ $error }

# 等级（libythtbbs/user.c 的 cuserexp/cperf 文案）
level-exp-none = 沒等級
level-exp-newbie = 新手上路
level-exp-ordinary = 一般站友
level-exp-intermediate = 中級站友
level-exp-senior = 高級站友
level-exp-veteran = 老站友
level-exp-elder = 長老級
level-exp-founder = 本站元老
level-exp-legend = 開國大老
level-perf-none = 沒等級
level-perf-hurry-up = 趕快加油
level-perf-trying = 努力中
level-perf-decent = 還不錯
level-perf-good = 很好
level-perf-honours = 優等生
level-perf-excellent = 太優秀了
level-perf-pillar = 本站支柱
level-perf-deity = 神～～
level-perf-robot = 機器人！

banner-anykey = 輸入代號登入，直接 Enter＝遊客，輸入 new 註冊
welcome-more = -- 按任意鍵繼續 --
welcome-missing = 本站還沒有進站畫面。按任意鍵繼續
welcome-title = 觀看進站畫面
welcome-choose = (1)特殊進站公佈欄  (2)本站進站畫面 ? : 
reg-title = 註冊新帳號（代號用字母開頭，3-12 位字母或數字）
reg-userid = 代號：
reg-password = 口令（至少 4 位）：
reg-password2 = 再輸一次口令：
reg-nick = 暱稱：
reg-bad-userid = 代號不合法：首字元字母，其餘字母或數字，2-13 位元組；中文請寫在暱稱裡。按任意鍵重來
reg-mismatch = 兩次口令不一致。按任意鍵重來
reg-ok = 註冊成功，歡迎 { $user }。新號要等站長審核後才能發文。按任意鍵進站
reg-failed = 註冊失敗：{ $error }。按任意鍵重來
post-denied = 你沒有發文權限。按任意鍵繼續
post-board-full = 本版文章已達上限（{ $count } 篇），沒法再發。按任意鍵繼續

# ---- 使用者列表与动态（list.c / modetype.c）----
mode-idle = 發呆
mode-talk = 對聊
mode-new = 新站友註冊
mode-readnew = 覽新文章
mode-posting = 文豪揮筆
mode-mail = 處理信箋
mode-lausers = 探視網友
mode-lusers = 環顧四方
mode-smail = 寄語信鴿
mode-rmail = 閱覽信箋
mode-mmenu = 主選單
mode-tmenu = 聊天選單
mode-xmenu = 系統資訊
mode-reading = 品味文章
mode-page = 呼叫中
mode-admin = 管理者選單
mode-readbrd = 覽遍天下
mode-select = 選擇討論區
mode-login = 進入本站
mode-monitor = 探視民情
mode-chat1 = 國際會議廳
mode-chat2 = 糊塗聊天室
mode-chat3 = 版主會議室
mode-chat4 = 站務會議室
mode-query = 查詢網友
mode-voting = 投票
mode-ircchat = 會談 IRC
mode-bbsnet = BBSNET
mode-digest = 瀏覽精華區
mode-friend = 尋找好友
mode-dict = 翻查字典
mode-lockscreen = 螢幕鎖定
mode-msg = 訊息中
mode-edit = 修改文章
mode-editann = 編修精華
mode-userdef = 自訂參數
mode-unknown = 去了那裡!?
userlist-title = 環顧四方
userlist-col-index = 編號
userlist-col-userid = 使用者代號
userlist-col-nick = 使用者暱稱
userlist-col-from = 來自
userlist-col-mode = 動態
userlist-col-idle = 時:分
userlist-empty = 現在沒有別人在線。
userlist-hint = 第 { $page }/{ $pages } 頁 c好友 a排序 數字選 k踢 o加 d刪 /查找 q返回
kicked-out = 你已被站務請出本站。按任意鍵結束
userlist-friend-empty = 目前無好友上線。
userlist-search-none = 沒有找到符合的人。
userlist-no-select = 先用數字選一個人。
userlist-kick-self = 不能踢自己。
userlist-kick-denied = 只有站長可以把別人踢出站外。
userlist-kick-ask = 你要把 { $user } 踢出站外嗎？
userlist-kick-done = { $user } 已被踢出站外。
userlist-kick-failed = { $user } 已經不在線了。
userlist-friend-add-ask = 確定要把 { $user } 加入好友名單嗎？
userlist-friend-add-done = { $user } 列入好友名單。
userlist-friend-add-already = { $user } 已在好友名單。
userlist-friend-del-ask = 確定要把 { $user } 從好友名單刪除嗎？
userlist-friend-del-done = { $user } 已從好友名單移除。
userlist-friend-del-none = { $user } 本來就不在好友名單中。
userlist-guest-denied = 遊客不能改好友名單。
userlist-search-way = 查找方式:(A)ID (B)暱稱 (C)IP [A]:
userlist-search-id = 搜尋的 ID: 
userlist-search-nick = 搜尋的暱稱: 
userlist-search-ip = 搜尋的來源 IP: 
ask-yn = （回車＝是／n＝否）

admin-denied = 你不是站務，不能進站務選單。按任意鍵返回
admin-menu-title = 站務選單
admin-menu-body = (1) 更改使用者權限（封禁／解封）
    (2) 踢出站外
    (3) 全站廣播
    (4) 審核註冊（新號轉正）
    (5) 刪除使用者帳號
    (6) 設定站務密碼（etc/.syspasswd）
    (7) 開啟新討論區
    (8) 修改討論區資訊
    (9) 刪除討論區
admin-menu-hint = 1/2/3/4/5/6/7/8/9 選擇  q 返回
brdnew-title = 開啟新討論區
brdnew-name = ◆ 討論區名稱（英文/數字/底線）: 
brdnew-bad-name = 不合法名稱：只能用字母、數字、底線（≤23 位元組）。
brdnew-exists = 錯誤：這個討論區已經存在。
brdnew-cn = ◆ 討論區中文名: 
brdnew-display = ◆ 顯示版名（任意字元，最多 40 字，Enter＝用中文名）: 
brdnew-kind = ◆ 討論區分類（4 字以內，Enter 預設 b）: 
brdnew-limit = ◆ 3 天舊文章數上限（0 則預設 3000）: 
brdnew-anon = ◆ 是否匿名版 (Y/N) [N]: 
brdnew-done = 新討論區「{ $board }」已建立。
brdedit-title = 修改討論區資訊
brdedit-prompt = 輸入討論區名稱: 
brdedit-missing = 錯誤的討論區名稱。
brdedit-now = 現在：名稱 { $name }／中文名 { $title }／顯示名 { $display }／分類 { $kind }／上限 { $limit }／匿名 { $anon }
brdedit-new-name = ◆ 新討論區名稱（Enter 不改）: 
brdedit-new-title = ◆ 新討論區中文名（Enter 不改）: 
brdedit-new-display = ◆ 新顯示版名（任意字元／Enter 不改／- 清除）: 
brdedit-new-kind = ◆ 新分類（Enter 不改）: 
brdedit-new-limit = ◆ 新上限（Enter 不改）: 
brdedit-new-anon = ◆ 匿名版 (Y/N/Enter 不改): 
brdedit-confirm = ◆ 確定要更改嗎? (Y/N) [N]: 
brdedit-done = 討論區已更新。
brddel-title = 刪除討論區
brddel-prompt = 請輸入討論區: 
brddel-missing = 不正確的討論區。
brddel-confirm = 你確定要刪除討論區「{ $board }」嗎？文章會一起刪除。(Yes, or No) [N]
brddel-done = 本討論區已經刪除。
brd-cancelled = 取消操作。
brd-yes = 是
brd-no = 否
brd-none-display = （未設定，用中文名）
deluser-title = 刪除使用者帳號
deluser-prompt = 請輸入欲刪除的使用者代號: 
deluser-confirm = 真的要刪除使用者「{ $user }」嗎？(Yes, or No) [N]
deluser-missing = 錯誤的使用者代號。
deluser-protected = 無法刪除：站長帳號不能刪。
deluser-done = 已刪除使用者「{ $user }」，該槽位已清零，家目錄保留。
deluser-cancelled = 取消刪除使用者。
syspw-title = 設定站務密碼（etc/.syspasswd）
syspw-sysop-only = 只有站長（PERM_SYSOP 權限）能改站務密碼。
syspw-current = 請輸入現在的系統密碼: 
syspw-wrong = 錯誤的系統密碼。
syspw-legacy = etc/.syspasswd 是老格式（DES 密文），Ryst 不認；請用 ryst init 重設。
syspw-new = 請輸入新的系統密碼（1-19 位元組）: 
syspw-again = 確認新的系統密碼: 
syspw-mismatch = 兩次輸入不一致，站務密碼未改動。
syspw-done = 站務密碼已更新（etc/.syspasswd，0600）。
admin-user-prompt = 輸入欲更改的使用者帳號: 
admin-user-missing = 沒有 { $user } 這個使用者。按任意鍵返回
admin-level-title = 設定使用者「{ $user }」的基本權限
admin-level-body = (1) 封禁發表文章權利       (A) 恢復發表文章權利
    (2) 取消基本上站權利       (B) 恢復基本上站權利
    (3) 禁止進入聊天室         (C) 恢復進入聊天室權利
    (4) 禁止呼叫他人聊天       (D) 恢復呼叫他人聊天權利
    (5) 禁止整理個人精華區     (E) 恢復整理個人精華區
    (6) 禁止發送信件           (F) 恢復發信權利（原版位寬溢出，Ryst 映射到 bit 30）
    (7) 禁止使用簽名檔         (G) 恢復使用簽名檔權利
admin-level-hint = 請輸入你的處理: 
admin-level-done = { $user } 的權限已更新。按任意鍵返回
admin-level-nowhere = 這一項在原版裡就寫不進去：PERM_DENYMAIL 是 2^33，塞不進 32 位 userlevel。按任意鍵返回
admin-level-failed = 讀寫 .PASSWDS 失敗。按任意鍵返回
admin-kick-prompt = 輸入要踢出站外的人: 
admin-kick-done = { $user } 已被請出本站。按任意鍵返回
admin-kick-missing = { $user } 不在使用者列表上。按任意鍵返回
admin-wall-prompt = 全站廣播的內容: 
admin-check-title = 審核註冊
admin-check-line = { $user }（{ $nick }）註冊於 { $date }
admin-check-ask = 接受這個帳號？(Y) 接受 (n) 跳過 (d) 拒絕並清權限 [Y]: 
admin-check-none = 沒有待審核的註冊。按任意鍵返回
admin-check-done = 審核完畢：接受了 { $count } 個帳號。按任意鍵返回
admin-wall-done = 已廣播：{ $text }。按任意鍵返回

vote-none = 抱歉，目前並沒有任何投票舉行。按任意鍵返回
vote-title = [投票箱列表]
vote-hint = [a]開新投票 [o]開票 [d]關箱 [R]看結果 [e,q]離開  高亮度表示尚未投票
vote-list-empty = （本版還沒有投票箱）
login-welcome-guest = 歡迎，{ $user }。

vote-need-login = 對不起，您還沒有通過註冊呢。按任意鍵返回
vote-too-young = 對不起，開這個投票時您註冊還沒滿 7 天，沒有資格參加哦！按任意鍵返回
vote-public-hint = 請注意，該投票結束後將公佈投票ID、IP、投票時間。按任意鍵繼續
vote-kind-yn = 是非
vote-kind-single = 單選
vote-kind-multi = 複選
vote-kind-value = 數字
vote-kind-asking = 問答
vote-tickets = 可投票數: { $count } 票
vote-modify-mark =  (修改前次投票)
vote-ends-at = 投票將結束於: { $date }  { $tickets }{ $modify }
vote-topic = 投票主題是: { $title }類型: { $kind } 
vote-has-voted = 您已經投了 { $count } 票。
vote-modify-hint = 修改前次投票：先選相同選項取消原投票，然後重新選擇所要的選項。
vote-set-hint = 請按下你要的代碼來設定選票，按 Enter 結束.
vote-choose = 選擇(ENTER 結束): 
vote-value-max = 此次作答的值不能超過 { $max }
vote-value-prompt = 請輸入一個值? [0]: 
vote-over-limit = 超過上限，請重新輸入。按任意鍵繼續
vote-asking-prompt = 請填入您的作答(三行):
vote-sug-prompt = 請填入您寶貴的意見(三行):
vote-line-prefix = : 
vote-done = 已經幫您投入票箱中...按任意鍵繼續
vote-saved = 保留 【{ $title }】原來的的投票。按任意鍵繼續
vote-failed = 投票失敗! 請通知站長參加那一個選項投票。按任意鍵繼續

vote-help = 投票箱列表：輸入編號進箱投票；R 看歷次結果；o 結束並開票（版主）；d 強制關箱（版主）；q 離開。按任意鍵返回
vote-not-bm = 只有本版版主或站長才能開票、關箱。按任意鍵返回
vote-results-none = 目前沒有任何投票的結果。按任意鍵返回
vote-pick-box = 要操作第幾個投票箱？輸入編號後按 Enter，直接按 Enter 取消：
vote-tally-confirm = 確定現在結束並開票嗎？開完票這個投票箱會被刪掉，結果寫進 vote/ 目錄。【{ $title }】(y/n)
vote-tally-done = 已開票，這個版還剩 { $count } 個投票箱。按任意鍵返回
vote-close-confirm = 確定強制關閉這個投票箱嗎？不會產生結果，票也一起刪掉。【{ $title }】(y/n)
vote-close-done = 已關閉，這個版還剩 { $count } 個投票箱。按任意鍵返回
vote-op-failed = 操作失敗：{ $error }。按任意鍵返回

vote-from-shuttle = 對不起，您從穿梭站連來，不能投票。按任意鍵返回
vote-no-electorate = 對不起，您沒有選舉權。按任意鍵返回

vote-main-kind = [建立投票箱] (1)是非, (2)單選, (3)複選, (4)數值 (5)問答 (6)取消 ? :
vote-main-cancel = 取消此次投票。按任意鍵返回
vote-main-open = 此次投票結果是否公開
vote-main-limitip = 此次投票是否限制穿梭 IP
vote-main-limited = 此次投票是否限制投票人? (需要先由系統維護生成名單)
vote-main-desc = 請按任何鍵開始編輯此次 [投票的描述]（逐行輸入，空行結束）:
vote-main-days = 此次投票持續幾天 (預設1天):
vote-main-days-bad = 這是變態...
vote-main-subject = 投票箱的標題:
vote-main-items = 請依次輸入各個選項（至少兩項，空行結束）:
vote-main-item = { $letter }) 
vote-main-need-two = 至少要輸入兩個選項。
vote-main-maxtkt = 一個人最多幾票? [2]:
vote-main-maxval = 輸入數值最大不得超過 [100] :
vote-main-ok = 投票箱開好了。按任意鍵返回
vote-main-yn0 = 贊成  （是的）
vote-main-yn1 = 不贊成（不是）
vote-main-yn2 = 沒意見（不清楚）

init-done = 站點已建好：{ $path }
init-sysop =   站務：{ $id } / { $password }
init-guest =   遊客：{ $id }（免密，登入畫面的口令也填 { $id }）
init-boards =   看板：{ $list }
init-banner =   標語：{ $path }（改完不用重啟）
init-next = 下一步：ryst serve
init-where =   站點資料在 { $bbshome }，設定放 { $config }（讀不到就用內建預設值）。
init-secret-once =   口令只顯示這一次：先登入，再改成自己的。
init-failed = ryst init 失敗：{ $error }

# ---- `ryst init -i` 精靈 ----
init-wizard-title = 建站精靈
init-step = 第 { $now } 步 / 共 { $total } 步
init-welcome-title = 這一步會建什麼
init-welcome-body = 會在 { $path } 寫一份完整的站點：
    資料：.PASSWDS（站務 + 遊客）、.BOARDS（Test/SYSOP/vote）
    看板：每個看板一份空 .DIR
    畫面：進站畫面、離站畫面、註冊須知
    其他：站務的 home 目錄、標語檔
   按 Enter 繼續。
init-continue = Enter 繼續，q 取消
init-default = 目前值 / 預設：{ $value }
init-hint-value = Enter＝用目前值，直接打字＝改成新的，q＝取消
init-hint-id = 只能用英文字母或數字，1-13 位元組
init-hint-password = Enter＝用上面這個口令（只顯示這一次），q＝取消
init-yes-no = y＝是，n＝否，Enter＝目前值，q＝取消
init-ask-bbshome = 站點資料目錄
init-ask-sitename = 站點名稱（進站畫面顯示的名字）
init-ask-domain = 網域
init-ask-sysop = 站務代號
init-ask-password = 站務口令
init-ask-banner = 標語檔
init-ask-demo = 放兩篇示範文章？
init-ask-force = 目錄非空時清掉重建？
init-summary-title = 確認一下
init-summary-line = { $key }：{ $value }
init-confirm = Enter＝開始建站，q＝取消
init-cancelled = 已取消，什麼都沒寫。
init-needs-tty = `-i` 需要一個終端；腳本裡請直接用參數（--bbshome / --sysop / --password）。
init-bad-id = 「{ $value }」不能當代號：只能用英文字母或數字，1-13 位元組。

# ---- 登入畫面狀態列（`login_query()` 的那幾行）----
login-stat-online = 歡迎光臨 { $site } 目前上站人數 [{ $now }/{ $max }] 總用戶[{ $users }]
login-stat-uptime = 系統持續運行 [{ $days }天{ $hours }小時{ $minutes }分鐘] 最高人數記錄 [{ $max }] 本日最高人數 [{ $today }]
