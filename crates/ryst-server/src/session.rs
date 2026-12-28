//! 会话循环：登录 → 版面列表 → 文章列表 → 读文章，全程 80×24 cell 全屏重绘。
//!
//! 这一层只做**交互外壳**，磁盘语义全在 `ryst-records` / `ryst-board`：
//!
//! - 登录只认 `.PASSWDS` 里的 `salt`+`passwd`（`ryst_records::crypt`）；DES 老账号
//!   明确拒绝并提示，不猜、不降级。
//! - 显示宽度的唯一依据是 `ryst_tui::cell_width`；每行用 `fit_cells` 补满定长，
//!   所以全屏重绘不需要“清到行尾”。
//! - 站点数据是 GBK，显示前统一转 UTF-8；**上屏就是 UTF-8**（见下方“已知偏差”）。
//!
//! ## 已知偏差（M1 刻意接受，记在 ROADMAP 风险表）
//!
//! YTHT 往终端发的是 GBK 字节。Ryst 现在发 UTF-8：现代客户端（Windows Terminal、
//! iTerm2、手机 telnet 客户端）默认都是 UTF-8，GBK 上屏反而是乱码。等 M3 做
//! “站点编码”配置项时再让老客户端能选 GBK 输出。
//!
//! ## 为什么会话层自己管输入
//!
//! `TelnetCodec` 只把“数据”和“协商”分开，不认行、不认键。这里加一层最小的
//! `Conn`：从 codec 取数据字节进队列，行模式读 `\r`/`\n`（带退格），键模式读单字节。
//! 这样分页器（键）和登录（行）能共用同一条流，测试也只需要一个 `TcpStream`。

use std::io;
use std::time::Duration;

use ryst_board::Site;
use ryst_i18n::I18n;
use ryst_records::crypt::{PasswordCheck, check_password};
use ryst_records::passwd::PasswdFile;
use ryst_telnet::{Event, TelnetCodec};
use ryst_tui::{PagerKey, cell_width, fit_cells, wrap_cells, ytht};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::Banner;

/// 会话里所有要显示给用户的固定文案，**在进程启动时按语言渲染好**。
///
/// 为什么不在会话里直接查 Fluent：`I18n` 内部持有 `fluent-bundle` 的 `type_map`，
/// 不是 `Send`，而每个连接都被 `tokio::spawn` 到多线程运行时。把文案预渲染成
/// `String` 是最省事的解（也顺手把每连接一次 Fluent 查找的开销去掉了）。
#[derive(Clone, Debug)]
pub struct SessionText {
    /// 站点标题。
    pub title: String,
    /// 用户名提示。
    pub login_userid: String,
    /// 口令提示。
    pub login_password: String,
    /// 用户名/口令不对。
    pub login_failed: String,
    /// 站点满员（`etc/loginfull` 缺文件时的兜底）。
    pub login_full: String,
    /// DES 老账号。
    pub login_des: String,
    /// 欢迎语模板，`{user}` 会被替换。
    pub welcome: String,
    /// 游客的欢迎语（没有等级，别印「（没等级）」）。
    pub welcome_guest: String,
    /// 游客显示名。
    pub guest_name: String,
    /// 版面列表标题模板，`{count}`。
    /// 经验头衔 9 档（`ExpLevel` 的判别值当下标）。
    pub exp_levels: [String; 9],
    /// 表现评语 10 档（`PerfLevel` 的判别值当下标）。
    pub perf_levels: [String; 10],
    pub board_list_title: String,
    /// 站点没有版面。
    pub board_list_empty: String,
    /// 文章列表标题模板，`{board}`、`{count}`。
    pub article_list_title: String,
    /// 版面没有文章。
    pub article_list_empty: String,
    /// 正文读不出来。
    pub article_missing: String,
    /// 列表底部操作提示。
    pub list_hint: String,
    /// 阅读页底部操作提示。
    pub read_hint: String,
    /// 游客删改帖子时的拒绝语。
    pub article_guest: String,
    /// 删帖确认，`{title}`。
    pub article_delete_ask: String,
    /// 删帖成功。
    pub article_deleted: String,
    /// 删帖失败，`{error}`。
    pub article_delete_failed: String,
    /// 不是作者，不能删。
    pub article_delete_denied: String,
    /// 改帖的新标题提示。
    pub article_edit_title: String,
    /// 改帖的新正文提示。
    pub article_edit_body: String,
    /// 改帖成功。
    pub article_edited: String,
    /// 改帖失败，`{error}`。
    pub article_edit_failed: String,
    /// 不是作者，不能改。
    pub article_edit_denied: String,
    /// 转寄收信人提示。
    pub mail_forward_to: String,
    /// 转寄成功，`{user}`。
    pub mail_forwarded: String,
    /// 转寄失败，`{error}`。
    pub mail_forward_failed: String,
    /// 撤回：问撤给谁。
    pub mail_recall_to: String,
    /// 没有可撤回的信。
    pub mail_recall_none: String,
    /// 撤回确认，`{title}`。
    pub mail_recall_ask: String,
    /// 撤回结果，`{count}`。
    pub mail_recalled: String,
    /// 撤回失败，`{error}`。
    pub mail_recall_failed: String,
    /// 群里没有垃圾。
    pub mail_junk_none: String,
    /// 拣回垃圾的封数，`{count}`。
    pub mail_junk_picked: String,
    /// 群发成功，`{count}`。
    pub mail_sent_many: String,
    /// 群发时跳过的收信人，`{users}`。
    pub mail_send_skip: String,
    /// 聊天室代号提示（`chat.c` “请输入聊天代号”）。
    pub chat_id_prompt: String,
    /// 代号被别人占了。
    pub chat_id_exists: String,
    /// 代号不合法。
    pub chat_id_invalid: String,
    /// 聊天室提示行：`/b` 退出等。
    pub chat_hint: String,
    /// 别人进来的系统行，`{chatid}`。
    pub chat_enter: String,
    /// 别人离开的系统行，`{chatid}`。
    pub chat_leave: String,
    /// 改话题的系统行，`{topic}`。
    pub chat_topic: String,
    /// 改代号的系统行，`{old}`、`{new}`。
    pub chat_rename: String,
    /// 一句发言，`{chatid}`、`{text}`。
    pub chat_say: String,
    /// 帮助文本（一行一条）。
    pub chat_help: Vec<String>,
    /// `/d` 的报时，`{time}`。
    pub chat_time: String,
    /// 站点数据错误模板，`{error}`。
    pub site_error: String,
    /// “按任意键继续”。
    pub enter_hint: String,
    /// 退出语模板，`{user}`。
    pub goodbye: String,
    /// banner 缺失时的兜底文案。
    pub banner_fallback: String,
    /// banner 末尾的「按任意键继续」。
    pub banner_anykey: String,
    /// 登录屏状态块第一行（上站人数 / 总用户）。
    pub login_stat_online: String,
    /// 登录屏状态块第二行（持续运行 / 最高人数 / 本日最高）。
    pub login_stat_uptime: String,
    /// 进站画面还有下一屏。
    pub welcome_more: String,
    /// 没有进站画面文件。
    pub welcome_missing: String,
    /// 选看哪一份进站画面。
    pub welcome_title: String,
    pub welcome_choose: String,
    /// 注册页标题。
    pub reg_title: String,
    /// 问代号。
    pub reg_userid: String,
    /// 问口令。
    pub reg_password: String,
    /// 再问一次口令。
    pub reg_password2: String,
    /// 问昵称。
    pub reg_nick: String,
    /// 两次口令不一致。
    pub reg_bad_userid: String,
    pub reg_mismatch: String,
    /// 注册成功。
    pub reg_ok: String,
    /// 注册失败。
    pub reg_failed: String,
    /// `mode-*` 的译文表（在线表的“动态”列用，key 是 Fluent id）。
    pub mode_names: std::collections::HashMap<String, String>,
    /// 被站务踢出本站。
    pub kicked_out: String,
    /// 好友模式下没人在线。
    pub userlist_friend_empty: String,
    /// 搜索结果为空。
    pub userlist_search_none: String,
    /// 还没选人。
    pub userlist_no_select: String,
    /// 不能踢自己。
    pub userlist_kick_self: String,
    /// 没有站务权限却想踢人。
    pub userlist_kick_denied: String,
    /// 踢人确认，`{user}`。
    pub userlist_kick_ask: String,
    /// 踢成功，`{user}`。
    pub userlist_kick_done: String,
    /// 踢失败，`{user}`。
    pub userlist_kick_failed: String,
    /// 加好友确认，`{user}`。
    pub userlist_friend_add_ask: String,
    /// 加好友成功，`{user}`。
    pub userlist_friend_add_done: String,
    /// 已在好友名单，`{user}`。
    pub userlist_friend_add_already: String,
    /// 删好友确认，`{user}`。
    pub userlist_friend_del_ask: String,
    /// 删好友成功，`{user}`。
    pub userlist_friend_del_done: String,
    /// 本来就不在好友名单，`{user}`。
    pub userlist_friend_del_none: String,
    /// 游客不能改好友名单。
    pub userlist_guest_denied: String,
    /// 查找方式提示。
    pub userlist_search_way: String,
    /// 按 ID 查。
    pub userlist_search_id: String,
    /// 按昵称查。
    pub userlist_search_nick: String,
    /// 按 IP 查。
    pub userlist_search_ip: String,
    /// `askyn()` 的后缀：`（回车＝是／n＝否）`。
    pub ask_yn: String,
    /// 站务菜单：没权限。
    pub admin_denied: String,
    /// 站务菜单标题。
    pub admin_menu_title: String,
    /// 站务菜单项（多行）。
    pub admin_menu_body: String,
    /// 站务菜单提示行。
    pub admin_menu_hint: String,
    /// 删账号：标题。
    pub deluser_title: String,
    /// 删账号：问代号。
    pub deluser_prompt: String,
    /// 删账号：确认（`{user}`）。
    pub deluser_confirm: String,
    /// 删账号：没这个人。
    pub deluser_missing: String,
    /// 删账号：站长不能删。
    pub deluser_protected: String,
    /// 删账号：删完了（`{user}`）。
    pub deluser_done: String,
    /// 删账号：取消。
    pub deluser_cancelled: String,
    /// 站务密码：标题。
    pub syspw_title: String,
    /// 站务密码：只有 SYSOP 能改。
    pub syspw_sysop_only: String,
    /// 站务密码：问当前密码。
    pub syspw_current: String,
    /// 站务密码：当前密码错。
    pub syspw_wrong: String,
    /// 站务密码：老 DES 文件。
    pub syspw_legacy: String,
    /// 站务密码：问新密码。
    pub syspw_new: String,
    /// 站务密码：再问一遍。
    pub syspw_again: String,
    /// 站务密码：两次不一致。
    pub syspw_mismatch: String,
    /// 站务密码：改完了。
    pub syspw_done: String,
    /// 版务（开版/改版/删版）那一组文案。
    pub brd: BoardAdminText,
    /// 问要改谁。
    pub admin_user_prompt: String,
    /// 查无此人。
    pub admin_user_missing: String,
    /// 权限表标题。
    pub admin_level_title: String,
    /// 权限表正文（多行）。
    pub admin_level_body: String,
    /// 权限表提示行。
    pub admin_level_hint: String,
    /// 权限改好了。
    pub admin_level_done: String,
    /// 第 (6) 项不做。
    pub admin_level_nowhere: String,
    /// `.PASSWDS` 读写失败。
    pub admin_level_failed: String,
    /// 问要踢谁。
    pub admin_kick_prompt: String,
    /// 踢掉了。
    pub admin_kick_done: String,
    /// 不在线。
    pub admin_kick_missing: String,
    /// 问广播内容。
    pub admin_wall_prompt: String,
    /// 广播完了。
    pub admin_wall_done: String,
    /// 这个版没有投票箱。
    pub vote_none: String,
    /// 投票箱列表标题。
    pub vote_title: String,
    /// 投票箱列表提示行。
    pub vote_hint: String,
    /// 投票：还没通过注册。
    pub vote_need_login: String,
    /// 投票：注册不满 7 天。
    pub vote_too_young: String,
    /// 投票：公开投票的 ID/IP/时间提醒。
    pub vote_public_hint: String,
    /// 投票：从穿梭站连来不能投。
    pub vote_from_shuttle: String,
    /// 投票：不在白名单里，没有选举权。
    pub vote_no_electorate: String,
    /// 投票类型中文名（1..=5，同 `vote_type[]`）。
    pub vote_kinds: [String; 5],
    /// `投票将结束于: {date}  {tickets}{modify}`。
    pub vote_ends_at: String,
    /// `可投票数: N 票`。
    pub vote_tickets: String,
    /// ` (修改前次投票)`。
    pub vote_modify_mark: String,
    /// `投票主题是: {title}类型: {kind}`。
    pub vote_topic: String,
    /// `您已经投了 N 票。`
    pub vote_has_voted: String,
    /// 改票提示（原版绿字）。
    pub vote_modify_hint: String,
    /// `请按下你要的代码来设定选票，按 Enter 结束.`
    pub vote_set_hint: String,
    /// `选择(ENTER 结束):`
    pub vote_choose: String,
    /// `此次作答的值不能超过 N`。
    pub vote_value_max: String,
    /// `请输入一个值? [0]:`
    pub vote_value_prompt: String,
    /// 数值超上限。
    pub vote_over_limit: String,
    /// 问答式投票的作答提示。
    pub vote_asking_prompt: String,
    /// 普通投票的意见提示。
    pub vote_sug_prompt: String,
    /// 作答行的 `: ` 前缀。
    pub vote_line_prefix: String,
    /// 投票完成。
    pub vote_done: String,
    /// 没改票，保留原来的。
    pub vote_saved: String,
    /// 写盘失败。
    pub vote_failed: String,
    /// 投票箱列表为空那一行。
    pub vote_list_empty: String,
    /// 建箱：类型选择行。
    pub vote_main_kind: String,
    /// 建箱：取消。
    pub vote_main_cancel: String,
    /// 建箱：结果是否公开。
    pub vote_main_open: String,
    /// 建箱：是否限制穿梭 IP。
    pub vote_main_limitip: String,
    /// 建箱：是否限制投票人（白名单）。
    pub vote_main_limited: String,
    /// 建箱：描述正文的提示。
    pub vote_main_desc: String,
    /// 建箱：持续天数。
    pub vote_main_days: String,
    /// 建箱：999 天的吐槽。
    pub vote_main_days_bad: String,
    /// 建箱：标题。
    pub vote_main_subject: String,
    /// 建箱：选项录入说明。
    pub vote_main_items: String,
    /// 建箱：选项行前缀。
    pub vote_main_item: String,
    /// 建箱：至少两项。
    pub vote_main_need_two: String,
    /// 建箱：多选最多几票。
    pub vote_main_maxtkt: String,
    /// 建箱：数值上限。
    pub vote_main_maxval: String,
    /// 建箱：开好了。
    pub vote_main_ok: String,
    /// 建箱：是非投票的三个固定选项。
    pub vote_main_yn0: String,
    pub vote_main_yn1: String,
    pub vote_main_yn2: String,
    /// 投票箱列表的帮助（`h`）。
    pub vote_help: String,
    /// 不是版主/站长就不能开票关箱。
    pub vote_not_bm: String,
    /// 还没开过票：没有结果。
    pub vote_results_none: String,
    /// 问要开/关哪一个投票箱。
    pub vote_pick_box: String,
    /// 开票确认（带主题）。
    pub vote_tally_confirm: String,
    /// 开完票。
    pub vote_tally_done: String,
    /// 关箱确认（带主题）。
    pub vote_close_confirm: String,
    /// 关完箱。
    pub vote_close_done: String,
    /// 开票/关箱/写盘出错。
    pub vote_op_failed: String,
    /// 审核注册的标题。
    pub admin_check_title: String,
    /// 一条待审核账号：代号 / 昵称 / 注册时间。
    pub admin_check_line: String,
    /// 审核问句。
    pub admin_check_ask: String,
    /// 没有待审核的。
    pub admin_check_none: String,
    /// 审核完了。
    pub admin_check_done: String,
    /// 排序方式：按代号。
    pub sort_id: String,
    /// 排序方式：按来源。
    pub sort_ip: String,
    /// 排序方式：按动态。
    pub sort_mode: String,
    /// 使用者列表标题。
    pub userlist_title: String,
    /// 使用者列表列标题：编号。
    pub userlist_col_index: String,
    /// 使用者列表列标题：代号。
    pub userlist_col_userid: String,
    /// 使用者列表列标题：昵称。
    pub userlist_col_nick: String,
    /// 使用者列表列标题：来自。
    pub userlist_col_from: String,
    /// 使用者列表列标题：动态。
    pub userlist_col_mode: String,
    /// 使用者列表列标题：时间。
    pub userlist_col_idle: String,
    /// 没人在线。
    pub userlist_empty: String,
    /// 使用者列表提示行，`{page}` / `{pages}`。
    pub userlist_hint: String,
    /// 没有发帖权限。
    pub post_denied: String,
    /// 版面发文数到上限。
    pub post_board_full: String,
    /// 标题提示。
    pub post_title: String,
    /// 正文编辑器第一帧的状态行提示。
    pub post_body: String,
    /// 编辑器状态行模板，`{row}` / `{col}` / `{time}`。
    pub edit_status: String,
    /// 编辑器放弃确认。
    pub edit_abort_ask: String,
    /// 讯息收件人提示。
    pub msg_to: String,
    /// 讯息正文提示。
    pub msg_body: String,
    /// 讯息发出模板，`{user}`。
    pub msg_sent: String,
    /// 讯息发送失败模板，`{error}`。
    pub msg_failed: String,
    /// 收件人不存在模板，`{user}`。
    pub msg_user_missing: String,
    /// 没有未读讯息。
    pub msg_none: String,
    /// 讯息头模板，`{user}` / `{time}`。
    pub msg_header: String,
    /// 未读讯息计数，`{count}`。
    pub msg_unread: String,
    /// 讯息被黑名单拒收。
    pub msg_rejected: String,
    /// 讯息被积压上限拒收。
    pub msg_backlog: String,
    /// 对聊：问对方代号。
    pub talk_ask: String,
    /// 对聊：呼叫中，`{user}`。
    pub talk_calling: String,
    /// 对聊：对方答应，`{user}`。
    pub talk_accepted: String,
    /// 对聊：对方拒绝，`{user}` / `{reason}`。
    pub talk_refused: String,
    /// 对聊：对方正忙。
    pub talk_busy: String,
    /// 对聊：对方不在线。
    pub talk_offline: String,
    /// 对聊：不能跟自己聊。
    pub talk_myself: String,
    /// 对聊中线，`{a}` / `{b}`。
    pub talk_mid: String,
    /// 对聊：对方已离开。
    pub talk_hangup: String,
    /// 列表页的呼叫提示，`{user}`。
    pub talk_page: String,
    /// 应答提问，`{user}`。
    pub talk_accept_ask: String,
    /// 对聊输入提示。
    pub talk_hint: String,
    /// 游客不能对聊。
    pub talk_guest: String,
    /// 拒绝时给出的默认理由。
    pub talk_refuse_reason: String,
    /// 对聊结束。
    pub talk_ended: String,
    /// 对聊被黑名单拒收。
    pub talk_rejected: String,
    /// 对方呼叫器关了。
    pub talk_pager_off: String,
    /// 发帖成功模板，`{filetime}`。
    pub post_ok: String,
    /// 发帖失败模板，`{error}`。
    pub post_failed: String,
    /// 游客不能发帖。
    pub post_guest: String,
    /// 回复标题前缀。
    pub reply_prefix: String,
    /// 信箱列表标题模板，`{count}`。
    pub mail_list_title: String,
    /// 信箱是空的。
    pub mail_list_empty: String,
    /// 信箱底部提示。
    pub mail_list_hint: String,
    /// 读信页底部提示。
    pub mail_read_hint: String,
    /// 收信人提示。
    pub mail_send_to: String,
    /// 收信人不存在模板，`{user}`。
    pub mail_no_user: String,
    /// 寄信成功模板，`{user}`、`{filetime}`。
    pub mail_sent: String,
    /// 寄信失败模板，`{error}`。
    pub mail_send_failed: String,
    /// 游客没有信箱。
    pub mail_guest: String,
    /// 信箱列表标题模板（含未读），`{count}`、`{unread}`。
    pub mail_list_title_unread: String,
    /// 未读信数模板，`{count}`。
    pub mail_unread: String,
    /// 删信确认模板，`{title}`。
    pub mail_ask_delete: String,
    /// 删信失败模板，`{error}`。
    pub mail_delete_failed: String,
}

/// 把 `mode-*` 全取出来做一张表：在线表的“动态”列是运行期才决定用哪一条。
fn mode_names(i18n: &I18n) -> std::collections::HashMap<String, String> {
    const IDS: [&str; 37] = [
        "mode-idle",
        "mode-talk",
        "mode-new",
        "mode-readnew",
        "mode-posting",
        "mode-mail",
        "mode-lausers",
        "mode-lusers",
        "mode-smail",
        "mode-rmail",
        "mode-mmenu",
        "mode-tmenu",
        "mode-xmenu",
        "mode-reading",
        "mode-page",
        "mode-admin",
        "mode-readbrd",
        "mode-select",
        "mode-login",
        "mode-monitor",
        "mode-chat1",
        "mode-chat2",
        "mode-chat3",
        "mode-chat4",
        "mode-query",
        "mode-voting",
        "mode-ircchat",
        "mode-bbsnet",
        "mode-digest",
        "mode-friend",
        "mode-dict",
        "mode-lockscreen",
        "mode-msg",
        "mode-edit",
        "mode-editann",
        "mode-userdef",
        "mode-unknown",
    ];
    IDS.iter()
        .map(|id| ((*id).to_owned(), i18n.text(id, None)))
        .collect()
}

impl SessionText {
    /// 某条 `mode-*` 的译文；表里没有就退回 `mode-unknown`。
    #[must_use]
    pub fn mode_text(&self, id: &str) -> String {
        self.mode_names
            .get(id)
            .or_else(|| self.mode_names.get("mode-unknown"))
            .cloned()
            .unwrap_or_default()
    }

    /// 从已加载的 i18n 渲染一份（每进程一次）。
    #[must_use]
    pub fn from_i18n(i18n: &I18n) -> Self {
        Self {
            title: i18n.text("ryst-title", None),
            login_userid: i18n.text("login-userid", None),
            login_password: i18n.text("login-password", None),
            login_failed: i18n.text("login-failed", None),
            login_full: i18n.text("login-full", None),
            login_des: i18n.text("login-des", None),
            welcome: {
                // 两个占位（用户名 + 等级）都要先被 Fluent 渲染成字面量 `{name}`。
                let mut args = fluent_bundle::FluentArgs::new();
                args.set("user", "{user}");
                args.set("level", "{level}");
                i18n.text("login-welcome", Some(&args))
            },
            welcome_guest: i18n.text("login-welcome-guest", Some(&placeholder("user"))),
            guest_name: i18n.text("guest-name", None),
            exp_levels: [
                i18n.text("level-exp-none", None),
                i18n.text("level-exp-newbie", None),
                i18n.text("level-exp-ordinary", None),
                i18n.text("level-exp-intermediate", None),
                i18n.text("level-exp-senior", None),
                i18n.text("level-exp-veteran", None),
                i18n.text("level-exp-elder", None),
                i18n.text("level-exp-founder", None),
                i18n.text("level-exp-legend", None),
            ],
            perf_levels: [
                i18n.text("level-perf-none", None),
                i18n.text("level-perf-hurry-up", None),
                i18n.text("level-perf-trying", None),
                i18n.text("level-perf-decent", None),
                i18n.text("level-perf-good", None),
                i18n.text("level-perf-honours", None),
                i18n.text("level-perf-excellent", None),
                i18n.text("level-perf-pillar", None),
                i18n.text("level-perf-deity", None),
                i18n.text("level-perf-robot", None),
            ],
            board_list_title: i18n.text("board-list-title", Some(&placeholder("count"))),
            board_list_empty: i18n.text("board-list-empty", None),
            article_list_title: i18n.text(
                "article-list-title",
                Some(&args(&[("board", "{board}"), ("count", "{count}")])),
            ),
            article_list_empty: i18n.text("article-list-empty", None),
            article_missing: i18n.text("article-missing", None),
            list_hint: i18n.text("list-hint", None),
            read_hint: i18n.text("read-hint", None),
            article_guest: i18n.text("article-guest", None),
            article_delete_ask: i18n.text("article-delete-ask", Some(&placeholder("title"))),
            article_deleted: i18n.text("article-deleted", None),
            article_delete_failed: i18n.text("article-delete-failed", Some(&placeholder("error"))),
            article_delete_denied: i18n.text("article-delete-denied", None),
            article_edit_title: i18n.text("article-edit-title", None),
            article_edit_body: i18n.text("article-edit-body", None),
            article_edited: i18n.text("article-edited", None),
            article_edit_failed: i18n.text("article-edit-failed", Some(&placeholder("error"))),
            article_edit_denied: i18n.text("article-edit-denied", None),
            mail_forward_to: i18n.text("mail-forward-to", None),
            mail_forwarded: i18n.text("mail-forwarded", Some(&placeholder("user"))),
            mail_forward_failed: i18n.text("mail-forward-failed", Some(&placeholder("error"))),
            mail_recall_to: i18n.text("mail-recall-to", None),
            mail_recall_none: i18n.text("mail-recall-none", None),
            mail_recall_ask: i18n.text("mail-recall-ask", Some(&placeholder("title"))),
            mail_recalled: i18n.text("mail-recalled", Some(&placeholder("count"))),
            mail_recall_failed: i18n.text("mail-recall-failed", Some(&placeholder("error"))),
            mail_junk_none: i18n.text("mail-junk-none", None),
            mail_junk_picked: i18n.text("mail-junk-picked", Some(&placeholder("count"))),
            mail_sent_many: i18n.text("mail-sent-many", Some(&placeholder("count"))),
            mail_send_skip: i18n.text("mail-send-skip", Some(&placeholder("users"))),
            chat_id_prompt: i18n.text("chat-id-prompt", None),
            chat_id_exists: i18n.text("chat-id-exists", None),
            chat_id_invalid: i18n.text("chat-id-invalid", None),
            chat_hint: i18n.text("chat-hint", None),
            chat_enter: i18n.text("chat-enter", Some(&placeholder("chatid"))),
            chat_leave: i18n.text("chat-leave", Some(&placeholder("chatid"))),
            chat_topic: i18n.text("chat-topic", Some(&placeholder("topic"))),
            chat_rename: i18n.text(
                "chat-rename",
                Some(&args(&[("old", "{old}"), ("new", "{new}")])),
            ),
            chat_say: i18n.text(
                "chat-say",
                Some(&args(&[("chatid", "{chatid}"), ("text", "{text}")])),
            ),
            chat_help: vec![
                i18n.text("chat-help-b", None),
                i18n.text("chat-help-c", None),
                i18n.text("chat-help-n", None),
                i18n.text("chat-help-r", None),
                i18n.text("chat-help-t", None),
                i18n.text("chat-help-d", None),
            ],
            chat_time: i18n.text("chat-time", Some(&placeholder("time"))),
            site_error: i18n.text("site-error", Some(&placeholder("error"))),
            enter_hint: i18n.text("enter-hint", None),
            goodbye: i18n.text("session-goodbye", Some(&placeholder("user"))),
            banner_fallback: i18n.text(crate::BANNER_FALLBACK_KEY, None),
            banner_anykey: i18n.text("banner-anykey", None),
            login_stat_online: i18n.text(
                "login-stat-online",
                Some(&args(&[
                    ("site", "{site}"),
                    ("now", "{now}"),
                    ("max", "{max}"),
                    ("users", "{users}"),
                ])),
            ),
            login_stat_uptime: i18n.text(
                "login-stat-uptime",
                Some(&args(&[
                    ("days", "{days}"),
                    ("hours", "{hours}"),
                    ("minutes", "{minutes}"),
                    ("max", "{max}"),
                    ("today", "{today}"),
                ])),
            ),
            welcome_more: i18n.text("welcome-more", None),
            welcome_missing: i18n.text("welcome-missing", None),
            welcome_title: i18n.text("welcome-title", None),
            welcome_choose: i18n.text("welcome-choose", None),
            reg_title: i18n.text("reg-title", None),
            reg_userid: i18n.text("reg-userid", None),
            reg_password: i18n.text("reg-password", None),
            reg_password2: i18n.text("reg-password2", None),
            reg_nick: i18n.text("reg-nick", None),
            reg_bad_userid: i18n.text("reg-bad-userid", None),
            reg_mismatch: i18n.text("reg-mismatch", None),
            reg_ok: i18n.text("reg-ok", Some(&placeholder("user"))),
            reg_failed: i18n.text("reg-failed", Some(&placeholder("error"))),
            kicked_out: i18n.text("kicked-out", None),
            userlist_friend_empty: i18n.text("userlist-friend-empty", None),
            userlist_search_none: i18n.text("userlist-search-none", None),
            userlist_no_select: i18n.text("userlist-no-select", None),
            userlist_kick_self: i18n.text("userlist-kick-self", None),
            userlist_kick_denied: i18n.text("userlist-kick-denied", None),
            userlist_kick_ask: i18n.text("userlist-kick-ask", Some(&placeholder("user"))),
            userlist_kick_done: i18n.text("userlist-kick-done", Some(&placeholder("user"))),
            userlist_kick_failed: i18n.text("userlist-kick-failed", Some(&placeholder("user"))),
            userlist_friend_add_ask: i18n
                .text("userlist-friend-add-ask", Some(&placeholder("user"))),
            userlist_friend_add_done: i18n
                .text("userlist-friend-add-done", Some(&placeholder("user"))),
            userlist_friend_add_already: i18n
                .text("userlist-friend-add-already", Some(&placeholder("user"))),
            userlist_friend_del_ask: i18n
                .text("userlist-friend-del-ask", Some(&placeholder("user"))),
            userlist_friend_del_done: i18n
                .text("userlist-friend-del-done", Some(&placeholder("user"))),
            userlist_friend_del_none: i18n
                .text("userlist-friend-del-none", Some(&placeholder("user"))),
            userlist_guest_denied: i18n.text("userlist-guest-denied", None),
            userlist_search_way: i18n.text("userlist-search-way", None),
            userlist_search_id: i18n.text("userlist-search-id", None),
            userlist_search_nick: i18n.text("userlist-search-nick", None),
            userlist_search_ip: i18n.text("userlist-search-ip", None),
            ask_yn: i18n.text("ask-yn", None),
            admin_denied: i18n.text("admin-denied", None),
            admin_menu_title: i18n.text("admin-menu-title", None),
            admin_menu_body: i18n.text("admin-menu-body", None),
            admin_menu_hint: i18n.text("admin-menu-hint", None),
            deluser_title: i18n.text("deluser-title", None),
            deluser_prompt: i18n.text("deluser-prompt", None),
            deluser_confirm: i18n.text("deluser-confirm", Some(&placeholder("user"))),
            deluser_missing: i18n.text("deluser-missing", None),
            deluser_protected: i18n.text("deluser-protected", None),
            deluser_done: i18n.text("deluser-done", Some(&placeholder("user"))),
            deluser_cancelled: i18n.text("deluser-cancelled", None),
            syspw_title: i18n.text("syspw-title", None),
            syspw_sysop_only: i18n.text("syspw-sysop-only", None),
            syspw_current: i18n.text("syspw-current", None),
            syspw_wrong: i18n.text("syspw-wrong", None),
            syspw_legacy: i18n.text("syspw-legacy", None),
            syspw_new: i18n.text("syspw-new", None),
            syspw_again: i18n.text("syspw-again", None),
            syspw_mismatch: i18n.text("syspw-mismatch", None),
            syspw_done: i18n.text("syspw-done", None),
            brd: BoardAdminText {
                new_title: i18n.text("brdnew-title", None),
                new_name: i18n.text("brdnew-name", None),
                new_bad_name: i18n.text("brdnew-bad-name", None),
                new_exists: i18n.text("brdnew-exists", None),
                new_cn: i18n.text("brdnew-cn", None),
                new_display: i18n.text("brdnew-display", None),
                new_kind: i18n.text("brdnew-kind", None),
                new_limit: i18n.text("brdnew-limit", None),
                new_anon: i18n.text("brdnew-anon", None),
                new_done: i18n.text("brdnew-done", Some(&placeholders(&["board"]))),
                edit_title: i18n.text("brdedit-title", None),
                edit_prompt: i18n.text("brdedit-prompt", None),
                edit_missing: i18n.text("brdedit-missing", None),
                edit_now: i18n.text(
                    "brdedit-now",
                    Some(&placeholders(&[
                        "name", "title", "display", "kind", "limit", "anon",
                    ])),
                ),
                edit_new_name: i18n.text("brdedit-new-name", None),
                edit_new_title: i18n.text("brdedit-new-title", None),
                edit_new_display: i18n.text("brdedit-new-display", None),
                edit_new_kind: i18n.text("brdedit-new-kind", None),
                edit_new_limit: i18n.text("brdedit-new-limit", None),
                edit_new_anon: i18n.text("brdedit-new-anon", None),
                edit_confirm: i18n.text("brdedit-confirm", None),
                edit_done: i18n.text("brdedit-done", None),
                none_display: i18n.text("brd-none-display", None),
                del_title: i18n.text("brddel-title", None),
                del_prompt: i18n.text("brddel-prompt", None),
                del_missing: i18n.text("brddel-missing", None),
                del_confirm: i18n.text("brddel-confirm", Some(&placeholders(&["board"]))),
                del_done: i18n.text("brddel-done", None),
                cancelled: i18n.text("brd-cancelled", None),
                yes: i18n.text("brd-yes", None),
                no: i18n.text("brd-no", None),
            },
            admin_user_prompt: i18n.text("admin-user-prompt", None),
            admin_user_missing: i18n.text("admin-user-missing", Some(&placeholder("user"))),
            admin_level_title: i18n.text("admin-level-title", Some(&placeholder("user"))),
            admin_level_body: i18n.text("admin-level-body", None),
            admin_level_hint: i18n.text("admin-level-hint", None),
            admin_level_done: i18n.text("admin-level-done", Some(&placeholder("user"))),
            admin_level_nowhere: i18n.text("admin-level-nowhere", None),
            admin_level_failed: i18n.text("admin-level-failed", None),
            admin_kick_prompt: i18n.text("admin-kick-prompt", None),
            admin_kick_done: i18n.text("admin-kick-done", Some(&placeholder("user"))),
            admin_kick_missing: i18n.text("admin-kick-missing", Some(&placeholder("user"))),
            admin_wall_prompt: i18n.text("admin-wall-prompt", None),
            admin_wall_done: i18n.text("admin-wall-done", Some(&placeholder("text"))),
            vote_none: i18n.text("vote-none", None),
            vote_title: i18n.text("vote-title", None),
            vote_hint: i18n.text("vote-hint", None),
            vote_need_login: i18n.text("vote-need-login", None),
            vote_too_young: i18n.text("vote-too-young", None),
            vote_public_hint: i18n.text("vote-public-hint", None),
            vote_from_shuttle: i18n.text("vote-from-shuttle", None),
            vote_no_electorate: i18n.text("vote-no-electorate", None),
            vote_kinds: [
                i18n.text("vote-kind-yn", None),
                i18n.text("vote-kind-single", None),
                i18n.text("vote-kind-multi", None),
                i18n.text("vote-kind-value", None),
                i18n.text("vote-kind-asking", None),
            ],
            vote_ends_at: i18n.text(
                "vote-ends-at",
                Some(&args(&[
                    ("date", "{date}"),
                    ("tickets", "{tickets}"),
                    ("modify", "{modify}"),
                ])),
            ),
            vote_tickets: i18n.text("vote-tickets", Some(&placeholder("count"))),
            vote_modify_mark: i18n.text("vote-modify-mark", None),
            vote_topic: i18n.text(
                "vote-topic",
                Some(&args(&[("title", "{title}"), ("kind", "{kind}")])),
            ),
            vote_has_voted: i18n.text("vote-has-voted", Some(&placeholder("count"))),
            vote_modify_hint: i18n.text("vote-modify-hint", None),
            vote_set_hint: i18n.text("vote-set-hint", None),
            vote_choose: i18n.text("vote-choose", None),
            vote_value_max: i18n.text("vote-value-max", Some(&placeholder("max"))),
            vote_value_prompt: i18n.text("vote-value-prompt", None),
            vote_over_limit: i18n.text("vote-over-limit", None),
            vote_asking_prompt: i18n.text("vote-asking-prompt", None),
            vote_sug_prompt: i18n.text("vote-sug-prompt", None),
            vote_line_prefix: i18n.text("vote-line-prefix", None),
            vote_done: i18n.text("vote-done", None),
            vote_saved: i18n.text("vote-saved", Some(&placeholder("title"))),
            vote_failed: i18n.text("vote-failed", None),
            vote_list_empty: i18n.text("vote-list-empty", None),
            vote_main_kind: i18n.text("vote-main-kind", None),
            vote_main_cancel: i18n.text("vote-main-cancel", None),
            vote_main_open: i18n.text("vote-main-open", None),
            vote_main_limitip: i18n.text("vote-main-limitip", None),
            vote_main_limited: i18n.text("vote-main-limited", None),
            vote_main_desc: i18n.text("vote-main-desc", None),
            vote_main_days: i18n.text("vote-main-days", None),
            vote_main_days_bad: i18n.text("vote-main-days-bad", None),
            vote_main_subject: i18n.text("vote-main-subject", None),
            vote_main_items: i18n.text("vote-main-items", None),
            vote_main_item: i18n.text("vote-main-item", Some(&placeholder("letter"))),
            vote_main_need_two: i18n.text("vote-main-need-two", None),
            vote_main_maxtkt: i18n.text("vote-main-maxtkt", None),
            vote_main_maxval: i18n.text("vote-main-maxval", None),
            vote_main_ok: i18n.text("vote-main-ok", None),
            vote_main_yn0: i18n.text("vote-main-yn0", None),
            vote_main_yn1: i18n.text("vote-main-yn1", None),
            vote_main_yn2: i18n.text("vote-main-yn2", None),
            vote_help: i18n.text("vote-help", None),
            vote_not_bm: i18n.text("vote-not-bm", None),
            vote_results_none: i18n.text("vote-results-none", None),
            vote_pick_box: i18n.text("vote-pick-box", None),
            vote_tally_confirm: i18n.text("vote-tally-confirm", Some(&placeholder("title"))),
            vote_tally_done: i18n.text("vote-tally-done", Some(&placeholder("count"))),
            vote_close_confirm: i18n.text("vote-close-confirm", Some(&placeholder("title"))),
            vote_close_done: i18n.text("vote-close-done", Some(&placeholder("count"))),
            vote_op_failed: i18n.text("vote-op-failed", Some(&placeholder("error"))),
            admin_check_title: i18n.text("admin-check-title", None),
            admin_check_line: i18n.text(
                "admin-check-line",
                Some(&args(&[
                    ("user", "{user}"),
                    ("nick", "{nick}"),
                    ("date", "{date}"),
                ])),
            ),
            admin_check_ask: i18n.text("admin-check-ask", None),
            admin_check_none: i18n.text("admin-check-none", None),
            admin_check_done: i18n.text("admin-check-done", Some(&placeholder("count"))),
            sort_id: i18n.text("sort-id", None),
            sort_ip: i18n.text("sort-ip", None),
            sort_mode: i18n.text("sort-mode", None),
            mode_names: mode_names(i18n),
            userlist_title: i18n.text("userlist-title", None),
            userlist_col_index: i18n.text("userlist-col-index", None),
            userlist_col_userid: i18n.text("userlist-col-userid", None),
            userlist_col_nick: i18n.text("userlist-col-nick", None),
            userlist_col_from: i18n.text("userlist-col-from", None),
            userlist_col_mode: i18n.text("userlist-col-mode", None),
            userlist_col_idle: i18n.text("userlist-col-idle", None),
            userlist_empty: i18n.text("userlist-empty", None),
            userlist_hint: i18n.text("userlist-hint", Some(&placeholders(&["page", "pages"]))),
            post_denied: i18n.text("post-denied", None),
            post_board_full: i18n.text("post-board-full", Some(&placeholder("count"))),
            post_title: i18n.text("post-title", None),
            post_body: i18n.text("post-body", None),
            edit_status: i18n.text(
                "edit-status",
                Some(&args(&[
                    ("row", "{row}"),
                    ("col", "{col}"),
                    ("time", "{time}"),
                ])),
            ),
            edit_abort_ask: i18n.text("edit-abort-ask", None),
            msg_to: i18n.text("msg-to", None),
            msg_body: i18n.text("msg-body", None),
            msg_sent: i18n.text("msg-sent", Some(&placeholder("user"))),
            msg_failed: i18n.text("msg-failed", Some(&placeholder("error"))),
            msg_user_missing: i18n.text("msg-user-missing", Some(&placeholder("user"))),
            msg_none: i18n.text("msg-none", None),
            msg_header: i18n.text(
                "msg-header",
                Some(&args(&[("user", "{user}"), ("time", "{time}")])),
            ),
            msg_unread: i18n.text("msg-unread", Some(&placeholder("count"))),
            msg_rejected: i18n.text("msg-rejected", None),
            msg_backlog: i18n.text("msg-backlog", None),
            talk_ask: i18n.text("talk-ask", None),
            talk_calling: i18n.text("talk-calling", Some(&placeholder("user"))),
            talk_accepted: i18n.text("talk-accepted", Some(&placeholder("user"))),
            talk_refused: i18n.text(
                "talk-refused",
                Some(&args(&[("user", "{user}"), ("reason", "{reason}")])),
            ),
            talk_busy: i18n.text("talk-busy", None),
            talk_offline: i18n.text("talk-offline", None),
            talk_myself: i18n.text("talk-myself", None),
            talk_mid: i18n.text("talk-mid", Some(&args(&[("a", "{a}"), ("b", "{b}")]))),
            talk_hangup: i18n.text("talk-hangup", None),
            talk_page: i18n.text("talk-page", Some(&placeholder("user"))),
            talk_accept_ask: i18n.text("talk-accept-ask", Some(&placeholder("user"))),
            talk_hint: i18n.text("talk-hint", None),
            talk_guest: i18n.text("talk-guest", None),
            talk_refuse_reason: i18n.text("talk-refuse-reason", None),
            talk_ended: i18n.text("talk-ended", None),
            talk_rejected: i18n.text("talk-rejected", None),
            talk_pager_off: i18n.text("talk-pager-off", None),
            post_ok: i18n.text("post-ok", Some(&placeholder("filetime"))),
            post_failed: i18n.text("post-failed", Some(&placeholder("error"))),
            post_guest: i18n.text("post-guest", None),
            reply_prefix: i18n.text("reply-prefix", None),
            mail_list_title: i18n.text("mail-list-title", Some(&placeholder("count"))),
            mail_list_empty: i18n.text("mail-list-empty", None),
            mail_list_hint: i18n.text("mail-list-hint", None),
            mail_read_hint: i18n.text("mail-read-hint", None),
            mail_send_to: i18n.text("mail-send-to", None),
            mail_no_user: i18n.text("mail-no-user", Some(&placeholder("user"))),
            mail_sent: i18n.text(
                "mail-sent",
                Some(&args(&[("user", "{user}"), ("filetime", "{filetime}")])),
            ),
            mail_send_failed: i18n.text("mail-send-failed", Some(&placeholder("error"))),
            mail_guest: i18n.text("mail-guest", None),
            mail_list_title_unread: i18n.text(
                "mail-list-title-unread",
                Some(&args(&[("count", "{count}"), ("unread", "{unread}")])),
            ),
            // 不能用 `mail-unread`：那是 select 复数消息，运行期只能替换**字面量**占位符，
            // 传字符串会让 Fluent 选不中分支、渲染成空串。这里用不带 select 的一行版。
            mail_unread: i18n.text("mail-unread-line", Some(&placeholder("count"))),
            mail_ask_delete: i18n.text("mail-ask-delete", Some(&placeholder("title"))),
            mail_delete_failed: i18n.text("mail-delete-failed", Some(&placeholder("error"))),
        }
    }

    /// 把 `{name}` 占位符替换成实际值。
    pub(crate) fn fill(&self, template: &str, pairs: &[(&str, &str)]) -> String {
        let mut out = template.to_owned();
        for (key, value) in pairs {
            out = out.replace(&format!("{{{key}}}"), value);
        }
        out
    }
}

/// 让 Fluent 把 `{ $user }` 渲染成字面量 `{user}`，运行期再替换成真名。
///
/// 这样每个连接的文案不用再碰 `I18n`（它 `!Send`），语言差异也留在 Fluent 里。
fn placeholder(name: &'static str) -> fluent_bundle::FluentArgs<'static> {
    let literal: &'static str = match name {
        "user" => "{user}",
        "count" => "{count}",
        "error" => "{error}",
        "filetime" => "{filetime}",
        "title" => "{title}",
        "users" => "{users}",
        "board" => "{board}",
        "chatid" => "{chatid}",
        "topic" => "{topic}",
        "new" => "{new}",
        "text" => "{text}",
        "time" => "{time}",
        "reason" => "{reason}",
        "a" => "{a}",
        "b" => "{b}",
        "listen" => "{listen}",
        "port" => "{port}",
        "last" => "{last}",
        "level" => "{level}",
        "page" => "{page}",
        "pages" => "{pages}",
        "max" => "{max}",
        "letter" => "{letter}",
        _ => "{value}",
    };
    args(&[(name, literal)])
}

/// 一次预置多个占位符（`userlist-hint` 同时要 `{ $page }` 和 `{ $pages }`）。
fn placeholders(names: &[&'static str]) -> fluent_bundle::FluentArgs<'static> {
    let mut args = fluent_bundle::FluentArgs::new();
    for name in names {
        let literal: &'static str = match *name {
            "page" => "{page}",
            "pages" => "{pages}",
            "board" => "{board}",
            "name" => "{name}",
            "title" => "{title}",
            "kind" => "{kind}",
            "limit" => "{limit}",
            "anon" => "{anon}",
            "display" => "{display}",
            _ => "{value}",
        };
        args.set(*name, literal);
    }
    args
}

fn args(pairs: &[(&'static str, &'static str)]) -> fluent_bundle::FluentArgs<'static> {
    let mut args = fluent_bundle::FluentArgs::new();
    for (key, value) in pairs {
        args.set(*key, *value);
    }
    args
}

/// 带 telnet 解码的读端：数据字节进队列，窗口大小随 `NAWS` 更新。
pub(crate) struct Conn<S> {
    stream: S,
    codec: TelnetCodec,
    queue: Vec<u8>,
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    eof: bool,
    /// 上一个字节是 `\r`，下一个若是 `\n`/`\0` 就吞掉（telnet NVT 的 CR LF / CR NUL）。
    pending_cr: bool,
    /// 空闲上限（`IDLE_TIMEOUT`）；`None` 表示不设（`PERM_NOTIMEOUT`）。
    idle: Option<Duration>,
    /// 上一次等输入是不是因为空闲到点而结束的（不是对端关闭）。
    timed_out: bool,
    /// `Idle timeout exceeded! Booting...` 只打一次。
    idle_note_printed: bool,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Conn<S> {
    fn new(stream: S) -> Self {
        Self {
            stream,
            codec: TelnetCodec::new(),
            queue: Vec::new(),
            cols: ryst_tui::COLS,
            rows: ryst_tui::ROWS,
            eof: false,
            pending_cr: false,
            idle: None,
            timed_out: false,
            idle_note_printed: false,
        }
    }

    async fn write_str(&mut self, text: &str) -> io::Result<()> {
        self.write_bytes(text.as_bytes()).await
    }

    /// 写出一段字节，先把 `0xFF` 翻成 `IAC IAC`（`src/io.c:116-156`）。
    ///
    /// telnet 里 `0xFF` 是命令引导，正文出现必须双写；现在只发 UTF-8 撞不上，
    /// 但 GBK 站编码 / 二进制粘贴一生效就会撞上，这条按原版先补齐。
    async fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        let escaped = ryst_telnet::escape_out(bytes);
        self.stream.write_all(&escaped).await?;
        self.stream.flush().await
    }

    /// 读一轮字节。返回 `false` 表示对端已关闭。
    async fn pump(&mut self) -> io::Result<bool> {
        let mut buf = [0u8; 1024];
        let read = match self.idle {
            Some(limit) => match tokio::time::timeout(limit, self.stream.read(&mut buf)).await {
                Ok(read) => read,
                Err(_) => {
                    // `hit_alarm_clock()`：空闲到点，打一行**英文**原话（原版就是字面量，
                    // 不走站点语言）再断开。
                    self.timed_out = true;
                    if !self.idle_note_printed {
                        self.idle_note_printed = true;
                        self.write_str("\r\nIdle timeout exceeded! Booting...\r\n")
                            .await?;
                    }
                    return Ok(false);
                }
            },
            None => self.stream.read(&mut buf).await,
        };
        let n = read?;
        if n == 0 {
            self.eof = true;
            return Ok(false);
        }
        for event in self.codec.feed(&buf[..n]) {
            match event {
                Event::Data(bytes) => self.queue.extend_from_slice(&bytes),
                // codec 已按 `do_naws()` 夹好（80..240 列、24..100 行），这里原样收。
                Event::WindowSize { cols, rows } => {
                    self.cols = usize::from(cols);
                    self.rows = usize::from(rows);
                }
                Event::TerminalType(_) | Event::Option { .. } => {}
            }
        }
        let replies = self.codec.take_replies();
        if !replies.is_empty() {
            self.stream.write_all(&replies).await?;
            self.stream.flush().await?;
        }
        Ok(true)
    }

    pub(crate) async fn read_byte(&mut self) -> io::Result<Option<u8>> {
        loop {
            while self.queue.is_empty() {
                if !self.pump().await? {
                    return Ok(None);
                }
            }
            let byte = self.queue.remove(0);
            // telnet 的 NVT 规定回车是 `CR LF` 或 `CR NUL`，而真实客户端（netkit
            // telnet）在行模式下就是发 `\r\n`。`\r` 已经被行模式当行尾消费掉了，
            // 后面那个 `\n` 必须在这里吞掉：留着它，下一次读取会立刻得到一个空行，
            // 表现为「一屏还没看清就自己翻页」「刚输完代号就被判不合法」——
            // 实测 telnet 注册时就是这样连吃三次非法代号的。
            if self.pending_cr {
                self.pending_cr = false;
                if byte == b'\n' || byte == 0 {
                    continue;
                }
            }
            if byte == b'\r' {
                self.pending_cr = true;
            }
            return Ok(Some(byte));
        }
    }

    /// 吃掉行尾 `\r` 后面那个 `\n`（telnet 的 CR LF）或 `\0`（CR NUL）。
    ///
    /// 不做这一步，`\r\n\r\n` 就会变成“一行 + 一个空行”：登录时用户名吃掉 `\r`，
    /// 残留的 `\n` 让口令行**立刻**读到空串，客户端就永远登不上（实测踩过）。
    /// 只从已到的缓冲里取，不阻塞等下一个字节。
    fn eat_line_tail(&mut self) {
        if matches!(self.queue.first(), Some(b'\n' | 0)) {
            self.queue.remove(0);
        }
    }

    /// 行模式：读到 `\r`/`\n` 为止。`echo` 为真时回显（口令行必须关掉）。
    async fn read_line(&mut self, echo: bool) -> io::Result<Option<Vec<u8>>> {
        let mut line = Vec::new();
        loop {
            let Some(byte) = self.read_byte().await? else {
                return Ok(if line.is_empty() { None } else { Some(line) });
            };
            match byte {
                b'\r' | b'\n' => {
                    self.eat_line_tail();
                    if echo {
                        self.write_str("\r\n").await?;
                    }
                    return Ok(Some(line));
                }
                0x7f | 0x08 => {
                    if line.pop().is_some() && echo {
                        self.write_str("\x08 \x08").await?;
                    }
                }
                other => {
                    line.push(other);
                    if echo {
                        self.write_bytes(&[other]).await?;
                        self.stream.flush().await?;
                    }
                }
            }
        }
    }

    /// 命令模式：行为同 [`Conn::read_line`]，但 `q` **不用回车**就立即生效。
    ///
    /// YTHT 的列表页就是这个手感：`q` 是“退出”，按下去就该走，而不是等一个回车。
    async fn read_command(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut line = Vec::new();
        loop {
            let Some(byte) = self.read_byte().await? else {
                return Ok(if line.is_empty() { None } else { Some(line) });
            };
            match byte {
                // `q`/`p` 是单键命令，不需要回车（YTHT 的列表页就是这个手感）。
                b'q' | b'Q' if line.is_empty() => return Ok(Some(vec![b'q'])),
                b'p' | b'P' if line.is_empty() => return Ok(Some(vec![b'p'])),
                // `W` = 观看进站画面，和 `q`/`p` 一样单键生效。
                b'W' if line.is_empty() => return Ok(Some(vec![b'W'])),
                // `A` = 站务菜单，原版主菜单里也是单键进。
                b'A' if line.is_empty() => return Ok(Some(vec![b'A'])),
                b'\r' | b'\n' => {
                    self.eat_line_tail();
                    self.write_str("\r\n").await?;
                    return Ok(Some(line));
                }
                0x7f | 0x08 => {
                    if line.pop().is_some() {
                        self.write_str("\x08 \x08").await?;
                    }
                }
                other => {
                    line.push(other);
                    self.write_bytes(&[other]).await?;
                    self.stream.flush().await?;
                }
            }
        }
    }

    /// 投票箱列表那种"字母是单键命令、数字要回车"的屏用这个。
    ///
    /// 原版 `vote_key()` 整个列表页都是单键（`R` 看结果、`o` 开票、`d` 关箱、
    /// `h` 帮助），只有选中哪一箱靠光标。Ryst 用数字选箱，所以两套并存：
    /// 还没输入任何字符时的这几个字母立即生效，其余字符攒到回车为止。
    async fn read_vote_key(&mut self) -> io::Result<Option<VoteKey>> {
        let mut line = Vec::new();
        loop {
            let Some(byte) = self.read_byte().await? else {
                return Ok(None);
            };
            match byte {
                b'\r' | b'\n' => {
                    self.eat_line_tail();
                    self.write_str("\r\n").await?;
                    return Ok(Some(VoteKey::Line(
                        String::from_utf8_lossy(&line).into_owned(),
                    )));
                }
                b'q' | b'Q' | b'e' | b'E' | b'h' | b'H' | b'R' | b'o' | b'O' | b'd' | b'D'
                | b'a' | b'A'
                    if line.is_empty() =>
                {
                    return Ok(Some(VoteKey::Key(byte)));
                }
                0x7f | 0x08 => {
                    if line.pop().is_some() {
                        self.write_str("\x08 \x08").await?;
                    }
                }
                other => {
                    line.push(other);
                    self.write_bytes(&[other]).await?;
                    self.stream.flush().await?;
                }
            }
        }
    }

    /// 全屏重绘，长行先按 `cols` 折开（错误信息那种一句话几十列的最需要）。
    ///
    /// 带 SGR 的行不折：`wrap_cells` 会把转义序列当成可见字符量宽度。
    pub(crate) async fn draw_wrapped(&mut self, lines: &[String]) -> io::Result<()> {
        let mut flat = Vec::with_capacity(lines.len());
        for line in lines {
            if line.is_empty() || line.contains('\x1b') {
                flat.push(line.clone());
                continue;
            }
            flat.extend(ryst_tui::wrap_cells(line, self.cols));
        }
        self.draw(&flat).await
    }

    /// 全屏重绘：清屏 + `rows` 行定长。
    pub(crate) async fn draw(&mut self, lines: &[String]) -> io::Result<()> {
        let mut out = String::from("\x1b[2J\x1b[H");
        for row in 0..self.rows {
            let line = lines.get(row).map_or("", String::as_str);
            out.push_str(&fit_cells(line, self.cols));
            // 最后一行不能带换行：`rows` 个 `\r\n` 会让真终端滚一屏，
            // 屏幕顶那一行（banner 首行）被顶掉，用户永远看不到。
            if row + 1 < self.rows {
                out.push_str("\r\n");
            }
        }
        // 末行写满 `cols` 会让真终端进入"待换行"（pending wrap）状态：下一个字符
        // 先滚一行，屏幕上那行 banner 就被顶掉了。显式把光标移到末行**提示文字之后**，
        // 既取消 pending wrap，也让接下来的输入接在提示后面而不是盖住提示。
        // 光标落在**最后一个有内容的行**的末尾（提示行通常在那一行，不在第 24 行）。
        let mut cursor_row = self.rows;
        let mut cursor_col = 1;
        for row in (0..self.rows).rev() {
            let Some(line) = lines.get(row) else { continue };
            if line.is_empty() {
                continue;
            }
            cursor_row = row + 1;
            let width = ryst_tui::cell_width(&ryst_tui::truncate_cells(line, self.cols));
            cursor_col = width.min(self.cols.saturating_sub(1)) + 1;
            break;
        }
        out.push_str(&format!("\x1b[{};{}H", cursor_row, cursor_col));
        self.write_str(&out).await
    }
}

/// 登录后的身份。
#[derive(Clone, Debug)]
pub struct SessionUser {
    /// userid（`.PASSWDS` 里的原样字节）。
    pub userid: String,
    /// 昵称（`userec.username`），写进发信头。
    pub nick: String,
    /// 游客：能看不能发。
    pub guest: bool,
    /// `.PASSWDS` 里的 `userec.userlevel`，权限位见 `ryst_admin::perms`。
    pub userlevel: u32,
    /// 登录那一刻算出来的经验头衔（`countexp()` + `cuserexp()`）。
    pub level: ryst_admin::ExpLevel,
}

/// 开版/改版/删版（`m_newbrd`/`m_editbrd`/`d_board`）的文案。
///
/// 单独拎出来是因为这一组有 20 多条，全塞进 [`SessionText`] 会把那个结构撑爆。
#[derive(Clone, Debug, Default)]
pub struct BoardAdminText {
    /// 开版：标题。
    pub new_title: String,
    /// 开版：问名称。
    pub new_name: String,
    /// 开版：名称不合法。
    pub new_bad_name: String,
    /// 开版：同名已存在。
    pub new_exists: String,
    /// 开版：问中文名。
    pub new_cn: String,
    /// 开版：问显示版名（任意字符）。
    pub new_display: String,
    /// 开版：问分类。
    pub new_kind: String,
    /// 开版：问旧文上限。
    pub new_limit: String,
    /// 开版：问匿名。
    pub new_anon: String,
    /// 开版：建好了（`{board}`）。
    pub new_done: String,
    /// 改版：标题。
    pub edit_title: String,
    /// 改版：问名称。
    pub edit_prompt: String,
    /// 改版：没这个版。
    pub edit_missing: String,
    /// 改版：现况（`{name}`/`{title}`/`{kind}`/`{limit}`/`{anon}`）。
    pub edit_now: String,
    /// 改版：问新名称。
    pub edit_new_name: String,
    /// 改版：问新中文名。
    pub edit_new_title: String,
    /// 改版：问新显示版名。
    pub edit_new_display: String,
    /// 改版：问新分类。
    pub edit_new_kind: String,
    /// 改版：问新上限。
    pub edit_new_limit: String,
    /// 改版：问新匿名。
    pub edit_new_anon: String,
    /// 改版：确认。
    pub edit_confirm: String,
    /// 改版：改完了。
    pub edit_done: String,
    /// 改版：显示名没设时的占位（`brd-none-display`）。
    pub none_display: String,
    /// 删版：标题。
    pub del_title: String,
    /// 删版：问名称。
    pub del_prompt: String,
    /// 删版：没这个版。
    pub del_missing: String,
    /// 删版：确认（`{board}`）。
    pub del_confirm: String,
    /// 删版：删完了。
    pub del_done: String,
    /// 取消。
    pub cancelled: String,
    /// 显示用的「是」。
    pub yes: String,
    /// 显示用的「否」。
    pub no: String,
}

/// 站点身份信息（发信头里的 `MY_BBS_NAME` / `MY_BBS_DOMAIN`）。
#[derive(Clone, Debug, Default)]
pub struct SiteInfo {
    /// 站点名。
    pub name: String,
    /// 站点域名。
    pub domain: String,
}

/// 一个连接的完整生命周期。`banner` 是按 mtime 热重读的登录标语。
/// 全站共享状态：聊天室 [`ryst_chat::Hub`] + 在线表 [`ryst_chat::talk::Talks`]。
///
/// 原版这两样都在 SysV 共享内存（`bbsinfo.utmpshm`）里，跨进程；Ryst 由 `ryst serve`
/// 一个进程持有，`ryst servchat` 是另一套（见 `docs/chatd.md` §4）。
#[derive(Clone)]
pub struct Shared {
    /// 聊天室。
    pub hub: std::sync::Arc<tokio::sync::Mutex<ryst_chat::Hub>>,
    /// 在线表 + 对聊配对。
    pub talks: std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    /// 进程内计数（原版 `utmpshm` 的 `activeuser`/`maxuser`/`maxtoday`）。
    pub stats: std::sync::Arc<tokio::sync::Mutex<crate::stats::Stats>>,
    /// 可选 PostgreSQL 旁路（没配就是空壳）。
    pub pg: crate::stats::Pg,
    /// 在线人数上限（`config.max_active`，原版 `MAXACTIVERUN`）。
    pub max_active: usize,
    /// 登录屏要不要打状态块（`config.login_status`）。
    pub show_login_status: bool,
    /// 登录屏等待秒数（`config.login_timeout`，0＝不限）。
    pub login_timeout: u64,
    /// 空闲秒数（`config.idle_timeout`，0＝不限）。
    pub idle_timeout: u64,
}

pub async fn run_session<S>(
    stream: S,
    from: String,
    site: Site,
    text: SessionText,
    mut banner: Banner,
    info: SiteInfo,
    shared: Shared,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let talks = &shared.talks;
    let mut conn = Conn::new(stream);
    conn.stream.write_all(&conn.codec.greeting()).await?;
    // 给客户端 300ms 把 NAWS/TTYPE 送过来；拿不到就按 80×24。
    let _ = tokio::time::timeout(Duration::from_millis(300), conn.pump()).await;
    // 登录阶段先挂登录超时（`src/main.c:425-428` 的 `alarm(LOGIN_TIMEOUT)`）。
    conn.idle = match shared.login_timeout {
        0 => None,
        secs => Some(Duration::from_secs(secs)),
    };

    // 登录屏，自顶向下拼：
    //
    // 1. `etc/issue`——原版 `login_query()` 第一件事
    //    （`ansimore2("etc/issue", NA, 0, 20)`），站务编辑的登录公告，占屏顶 20 行；
    // 2. banner（`/etc/ryst/banner`，缺了就 i18n 兜底文案）；
    // 3. 末行固定是「怎么登录」那句提示，然后**直接**问代号：不再有"按任意键"那一关。
    //    原来那一关会把用户打的第一个字符当按键吃掉（`guest` 变 `uest`，用户只看到
    //    「没有这个用户，或者口令不对」），这是实测抓到的真 bug。
    let cols = conn.cols;
    let rows = conn.rows.max(2);
    let mut lines = crate::issue::screen_lines(
        site.root(),
        cols,
        // 末行留给提示，所以顶多 `rows - 2` 行（24 行终端下就是原版的 20 行）。
        crate::issue::ISSUE_LINES.min(rows - 2),
    )
    .unwrap_or_default();
    let banner_lines = banner
        .lines(cols)
        .unwrap_or_else(|| wrap_cells(&text.banner_fallback, cols));
    // 状态块（原版 `move(t_lines - 4, 0)` 打的那两行）贴在底部、提示行的上面。
    // 关掉 `login_status` 就整个不出现，banner 照常填满。
    let now_ts = time::OffsetDateTime::now_utc().unix_timestamp();
    let active = talks.lock().await.online_peers().len() + 1; // 含本次连接（原版 `activeuser`）
    // `src/main.c:486-490`：`activeuser >= MAXACTIVERUN` → 放 `etc/loginfull` → 睡 1 秒 → 退站。
    if active > shared.max_active {
        let full = site.root().join("etc/loginfull");
        let message = std::fs::read(&full).map_or_else(
            |_| text.login_full.clone(),
            |bytes| crate::decode_site_text(&bytes),
        );
        conn.draw(&message.lines().map(str::to_owned).collect::<Vec<_>>())
            .await?;
        tokio::time::sleep(Duration::from_secs(1)).await;
        return Ok(());
    }
    let users = PasswdFile::open(site.root().join(".PASSWDS")).map_or(0, |file| file.len());
    let status = {
        let mut stats = shared.stats.lock().await;
        stats.observe(active, now_ts);
        if shared.show_login_status {
            crate::stats::status_lines(
                &text,
                &stats,
                &crate::stats::Snapshot {
                    site: &info.name,
                    active,
                    max_active: shared.max_active,
                    users,
                    now: now_ts,
                },
            )
        } else {
            Vec::new()
        }
    };
    // 提示必须落在最后一行（原版 `move(t_lines - 1, 0)` 在那儿问帐号），
    // 所以 banner 只能填到状态块上面为止。
    let last = rows - 1 - status.len();
    for line in banner_lines {
        if lines.len() >= last {
            break;
        }
        lines.push(line);
    }
    lines.resize(last, String::new());
    lines.extend(status);
    lines.push(text.banner_anykey.clone());
    conn.draw(&lines).await?;

    let Some(user) = login(&mut conn, &site, &text, true, &from).await? else {
        return Ok(());
    };
    // 登录后换成空闲超时（`IDLE_TIMEOUT`）；`PERM_NOTIMEOUT` / `idle_timeout=0` 不设。
    conn.idle =
        if shared.idle_timeout == 0 || user.userlevel & ryst_admin::perms::PERM_NOTIMEOUT != 0 {
            None
        } else {
            Some(Duration::from_secs(shared.idle_timeout))
        };
    let login_start = time::OffsetDateTime::now_utc().unix_timestamp();
    if !user.guest {
        shared.pg.send(crate::stats::Event::Login {
            userid: user.userid.clone(),
            host: from.clone(),
            now: login_start,
        });
    }
    let display = if user.guest {
        text.guest_name.clone()
    } else {
        user.userid.clone()
    };

    // 在线表就是“谁能被呼叫”：对聊靠它判断对方在不在，下线时解除配对。
    // 登记放在 Welcome2 **之前**：原版 `login.c` 也是先进 utmp 再放欢迎画面，
    // 这样别人看到的上站人数把「正在看 Welcome2 的人」也算进去。
    if !user.guest {
        let nick = if user.nick.is_empty() {
            user.userid.clone()
        } else {
            user.nick.clone()
        };
        talks.lock().await.enter(
            &user.userid,
            &nick,
            &from,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        );
    }

    // `main.c`：`if (file_exist("Welcome2")) ansimore2("Welcome2", 1, 0, 24);`
    // 登录后自动放一次进站画面，路径相对 bbshome 根，缺文件就静默跳过。
    crate::welcome::show_file(
        &mut conn,
        &site.root().join(crate::welcome::ROOT_WELCOME2),
        &text,
    )
    .await?;

    board_loop(&mut conn, &site, &text, &user, &info, &shared).await?;
    talks.lock().await.leave(&user.userid);

    // `Q_Goodbye()`：先放离站画面（自己的 `notes`/`logout`，退到全站 `etc/logout`），
    // 等一个键，再把本次在线时间累进 `stay`、记 `lastlogout`。站上没有画面文件时
    // 才退回那句一行的「再见」。
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let record = if user.guest {
        None
    } else {
        PasswdFile::open(site.root().join(".PASSWDS"))
            .ok()
            .and_then(|file| {
                let index = find_user(&file, user.userid.as_bytes())?;
                file.get(index).ok()
            })
    };
    let exp_name = text
        .exp_levels
        .get(user.level as usize)
        .cloned()
        .unwrap_or_default();
    match crate::goodbye::pick(&crate::goodbye::Screen {
        root: site.root(),
        userid: &user.userid,
        guest: user.guest,
        record: record.as_ref(),
        exp_name: &exp_name,
        bbs_name: &info.name,
        now,
        login_start,
    }) {
        Some(lines) => {
            conn.draw(&lines).await?;
            let _ = conn.read_byte().await?;
        }
        None => {
            let bye = text.fill(&text.goodbye, &[("user", &display)]);
            conn.draw(&[bye]).await?;
        }
    }
    if let Some(record) = record.as_ref() {
        if let Ok(mut file) = PasswdFile::open(site.root().join(".PASSWDS")) {
            if let Some(index) = find_user(&file, record.userid.as_bytes()) {
                if let Ok(mut latest) = file.get(index) {
                    latest.stay += (now - record.lastlogin).max(0);
                    latest.lastlogout = now;
                    if file.set(index, &latest).is_ok() {
                        let _ = file.save();
                    }
                }
            }
        }
    }
    if !user.guest {
        shared.pg.send(crate::stats::Event::Logout {
            userid: user.userid.clone(),
            now,
        });
        // 退站顺手写一次日快照：重启后「最高人数记录」还能读回来。
        let stats = shared.stats.lock().await;
        shared.pg.send(crate::stats::Event::Day {
            day: now.div_euclid(86_400),
            max_user: i32::try_from(stats.max_user()).unwrap_or(i32::MAX),
            max_today: i32::try_from(stats.max_today()).unwrap_or(i32::MAX),
            active: i32::try_from(active.saturating_sub(1)).unwrap_or(i32::MAX),
            total: i64::try_from(users).unwrap_or(i64::MAX),
        });
    }
    let _ = conn.stream.shutdown().await;
    Ok(())
}

/// 登录：最多三次。游客返回 `guest = true`，放弃/断开返回 `None`。
async fn login<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    keep_screen: bool,
    from: &str,
) -> io::Result<Option<SessionUser>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    for attempt in 0..3 {
        // 第一次可以保留 banner 屏（`keep_screen`）；重试时才清屏，
        // 免得上一次的错误提示越堆越高。
        if attempt > 0 || !keep_screen {
            conn.draw(std::slice::from_ref(&text.title)).await?;
        }
        conn.write_str(&text.login_userid).await?;
        let Some(line) = conn.read_line(true).await? else {
            return Ok(None);
        };
        let userid = trim(&line);
        // 空回车 = 游客；直接打 `guest` 也是游客，且**不问口令**
        // （`etc/issue` 就是这么教用户的："试用请输入 'guest'"）。
        if userid.is_empty() || userid.eq_ignore_ascii_case(b"guest") {
            return Ok(Some(SessionUser {
                userid: String::new(),
                nick: text.guest_name.clone(),
                guest: true,
                userlevel: 0,
                level: ryst_admin::ExpLevel::None,
            }));
        }

        // `new` 是注册入口（原版 `src/register.c`），不是用户名。
        if userid.eq_ignore_ascii_case(b"new") {
            if let Some(user) = register_flow(conn, site, text).await? {
                return Ok(Some(user));
            }
            continue;
        }

        let passwd_path = site.root().join(".PASSWDS");
        let file = match PasswdFile::open(&passwd_path) {
            Ok(file) => file,
            Err(error) => {
                let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
                conn.draw_wrapped(&[message]).await?;
                return Ok(None);
            }
        };
        let Some(index) = find_user(&file, &userid) else {
            conn.draw(&[text.title.clone(), text.login_failed.clone()])
                .await?;
            continue;
        };
        let Ok(record) = file.get(index) else {
            conn.draw(&[text.title.clone(), text.login_failed.clone()])
                .await?;
            continue;
        };

        conn.write_str(&text.login_password).await?;
        let Some(password) = conn.read_line(false).await? else {
            return Ok(None);
        };
        conn.write_str("\r\n").await?;
        match check_password(&record.passwd, record.salt, &password) {
            PasswordCheck::Ok => {
                // 登录成功就把这次的位置记进 `.PASSWDS`：`lasthost`/`ip`/`lastlogin`/
                // `numlogins`。原版 `login.c` 也写这四个字段；不写的话投票的
                // `VOTEFLAG_LIMITIP` 永远拿不到 IP、参与情况的 IP 列永远是空的。
                if let Ok(mut file) = PasswdFile::open(site.root().join(".PASSWDS")) {
                    if let Some(index) = find_user(&file, record.userid.as_bytes()) {
                        if let Ok(mut latest) = file.get(index) {
                            let peer = text_to_ip(from);
                            latest.lasthost = peer;
                            latest.ip = peer;
                            latest.lastlogin = time::OffsetDateTime::now_utc().unix_timestamp();
                            latest.numlogins = latest.numlogins.saturating_add(1);
                            if file.set(index, &latest).is_ok() {
                                let _ = file.save();
                            }
                        }
                    }
                }
                return Ok(Some(SessionUser {
                    userid: String::from_utf8_lossy(record.userid.as_bytes()).into_owned(),
                    nick: ryst_board::decode_gbk(record.username.as_bytes()),
                    guest: false,
                    userlevel: record.userlevel,
                    level: ryst_admin::exp_level(ryst_admin::exp(
                        &record,
                        time::OffsetDateTime::now_utc().unix_timestamp(),
                    )),
                }));
            }
            PasswordCheck::Wrong => {
                conn.draw(&[text.title.clone(), text.login_failed.clone()])
                    .await?;
            }
            PasswordCheck::LegacyDes => {
                conn.draw(&[text.title.clone(), text.login_des.clone()])
                    .await?;
            }
        }
    }
    Ok(None)
}

/// 注册新账号：代号 / 口令两遍 / 昵称。成功直接返回登录态。
async fn register_flow<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
) -> io::Result<Option<SessionUser>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // `register.c` 第一件事是 `ansimore("etc/register")`：注册须知。缺文件就跳过。
    crate::welcome::show_file(conn, &site.root().join("etc").join("register"), text).await?;

    // 任何一步失败都回到"代号："重来，而不是把用户踢回登录屏——实测被踢一次
    // 就得多按一次 `new`，很烦。
    loop {
        conn.draw(std::slice::from_ref(&text.reg_title)).await?;

        conn.write_str(&text.reg_userid).await?;
        let Some(line) = conn.read_line(true).await? else {
            return Ok(None);
        };
        conn.write_str("\r\n").await?;
        // 代号输入也要 UTF-8/GBK 双收：老终端把「星野酱」按 GBK 发过来时，
        // `from_utf8_lossy` 会打成 `星野酱`→`��`，然后一律判「代号不合法」——
        // 这是用户实测报的「名称被判 no」的同一个根因（昵称那一侧早已改 `decode_text`）。
        let userid = ryst_board::decode_text(&trim(&line));
        if !crate::register::valid_userid(&userid) {
            conn.draw(std::slice::from_ref(&text.reg_bad_userid))
                .await?;
            let _ = conn.read_byte().await?;
            continue;
        }

        conn.write_str(&text.reg_password).await?;
        let Some(first) = conn.read_line(false).await? else {
            return Ok(None);
        };
        conn.write_str("\r\n").await?;
        conn.write_str(&text.reg_password2).await?;
        let Some(second) = conn.read_line(false).await? else {
            return Ok(None);
        };
        conn.write_str("\r\n").await?;
        if first != second {
            conn.draw(std::slice::from_ref(&text.reg_mismatch)).await?;
            let _ = conn.read_byte().await?;
            continue;
        }

        conn.write_str(&text.reg_nick).await?;
        let Some(nick_line) = conn.read_line(true).await? else {
            return Ok(None);
        };
        conn.write_str("\r\n").await?;
        // 昵称：现代终端发 UTF-8，老终端发 GBK，两种都要接住再统一转成站点的 GBK
        // 落盘（`nick_bytes` 里 encode）。以前一律按 GBK 解，UTF-8 的「爱丽丝」
        // 会被解成乱码再编码成 `?`，整条注册直接被判「昵称不合法」。
        let nick = ryst_board::decode_text(&trim(&nick_line));
        let password = String::from_utf8_lossy(&first).into_owned();

        let new = crate::register::NewUser {
            userid: &userid,
            password: &password,
            nick: &nick,
        };
        match crate::register::append_user(site.root(), &new) {
            Ok(_) => {
                let message = text.fill(&text.reg_ok, &[("user", &userid)]);
                conn.draw(&[message]).await?;
                let _ = conn.read_byte().await?;
                // 新账号直接进站：`numlogins` 还是 0，等级就是「新手上路」。
                return Ok(Some(SessionUser {
                    userid: userid.clone(),
                    nick: nick.clone(),
                    guest: false,
                    // 只有 `PERM_BASIC`：能进站看，不能发帖/发信/聊天，
                    // 站长在站务菜单里审核后才有 `PERM_LOGINOK`（原版 `s_checkid`）。
                    userlevel: crate::register::PERM_NEW_USER,
                    level: ryst_admin::ExpLevel::Newbie,
                }));
            }
            Err(error) => {
                let message = text.fill(&text.reg_failed, &[("error", &error.to_string())]);
                conn.draw(&[message]).await?;
                let _ = conn.read_byte().await?;
            }
        }
    }
}

/// `.PASSWDS` 查找：先精确，再 ASCII 大小写不敏感（YTHT 的登录也接受大小写差异）。
fn find_user(file: &PasswdFile, userid: &[u8]) -> Option<usize> {
    if let Some(index) = file.find(userid) {
        return Some(index);
    }
    (0..file.len()).find(|index| {
        file.get(*index)
            .is_ok_and(|rec| rec.userid.as_bytes().eq_ignore_ascii_case(userid))
    })
}

fn trim(line: &[u8]) -> Vec<u8> {
    let start = line
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(line.len());
    let end = line
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |p| p + 1);
    line[start..end].to_vec()
}

/// 版面列表 → 版面。
async fn board_loop<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    shared: &Shared,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let hub = &shared.hub;
    let talks = &shared.talks;
    // 版面列表就是原版的 `READBRD`（览遍天下）：在线表的“动态”列读这个。
    talks.lock().await.touch(
        &user.userid,
        ryst_chat::mode::READBRD,
        time::OffsetDateTime::now_utc().unix_timestamp(),
    );
    let boards = match site.boards() {
        Ok(boards) => boards,
        Err(error) => {
            let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
            conn.draw_wrapped(&[message]).await?;
            return Ok(());
        }
    };

    if boards.is_empty() {
        conn.draw(std::slice::from_ref(&text.board_list_empty))
            .await?;
        let _ = conn.read_line(true).await?;
        return Ok(());
    }

    let display = if user.guest {
        text.guest_name.clone()
    } else {
        user.userid.clone()
    };
    let mut page = 0usize;
    loop {
        // 每次回到版面列表都算一次动作：`lasttime` 是用户列表判超时的唯一依据
        // （`list.c:998-1009`），不刷新就会把正在翻页的人当成挂机的踢掉。
        talks.lock().await.touch(
            &user.userid,
            ryst_chat::mode::READBRD,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        );
        let names: Vec<String> = boards
            .iter()
            .map(|header| String::from_utf8_lossy(header.name()).into_owned())
            .collect();
        // 显示版名（`boards/<名>/.ryst-display`）优先，没有才用中文名，再没有用 ASCII 名。
        let titles: Vec<String> = boards
            .iter()
            .zip(names.iter())
            .map(|(header, name)| {
                ryst_board::display::label(
                    site.root(),
                    name,
                    &ryst_board::decode_gbk(header.title_bytes()),
                )
            })
            .collect();
        let mut lines = vec![
            if user.guest {
                text.fill(&text.welcome_guest, &[("user", &display)])
            } else {
                text.fill(
                    &text.welcome,
                    &[
                        ("user", &display),
                        ("level", &text.exp_levels[user.level as usize]),
                    ],
                )
            },
            text.fill(
                &text.board_list_title,
                &[("count", &names.len().to_string())],
            ),
            ytht::board_header_styled(),
        ];
        if !user.guest {
            // 有未读信就在版面列表上顶一行，省得每次都要进信箱才知道（YTHT 顶栏同款）。
            let unread = ryst_mail::unread_count(site.root(), &user.userid);
            if unread > 0 {
                lines.push(text.fill(&text.mail_unread, &[("count", &unread.to_string())]));
            }
            let messages = ryst_msg::Inbox::new(site.root(), &user.userid).unread();
            if messages > 0 {
                lines.push(text.fill(&text.msg_unread, &[("count", &messages.to_string())]));
            }
        }
        // 版面列表的固定占行（标题两行 + 列名 + 提示行 + 可能的未读行）不参与翻页，
        // 否则第 24 行会被挤掉——YTHT 也是一屏 `BBS_PAGESIZE` 条。
        let rows = conn.rows.saturating_sub(lines.len() + 1).max(1);
        let pages = names.len().div_ceil(rows);
        page %= pages.max(1);
        let start = page * rows;
        for (offset, index) in (start..names.len()).take(rows).enumerate() {
            let header = &boards[index];
            let total = ryst_board::last_post(site.root(), &names[index])
                .map_or(0, |(_, total)| u32::try_from(total).unwrap_or(0));
            lines.push(
                ytht::BoardRow {
                    index: start + offset + 1,
                    name: &names[index],
                    kind: header.kind(),
                    title: &titles[index],
                    bm: &String::from_utf8_lossy(header.first_moderator()),
                    total,
                    score: 0,
                    unread: false,
                }
                .render_styled(),
            );
        }
        lines.push(ryst_tui::sgr::paint(ryst_tui::sgr::KEY, &text.list_hint));
        conn.draw(&lines).await?;

        let line = match read_command_paged(conn, talks, &user.userid).await? {
            ListInput::Eof => return Ok(()),
            ListInput::Line(line) => line,
            ListInput::Page(page) => {
                answer_page(conn, text, user, talks, &page).await?;
                continue;
            }
            ListInput::Kicked => {
                conn.draw(std::slice::from_ref(&text.kicked_out)).await?;
                let _ = conn.read_byte().await?;
                return Ok(());
            }
        };
        let input = trim(&line);
        let entry = String::from_utf8_lossy(&input).into_owned();
        if entry.eq_ignore_ascii_case("q") {
            return Ok(());
        }
        if entry.is_empty() {
            page = (page + 1) % pages;
            continue;
        }
        // `M` / `N` 必须**先**判、且区分大小写：下面的 `eq_ignore_ascii_case("m")`
        // 会把 `M` 当成信箱（踩过）。
        if entry == "M" {
            compose_message(conn, site, text, user).await?;
            continue;
        }
        if entry == "N" {
            read_messages(conn, site, text, user).await?;
            continue;
        }
        if entry.eq_ignore_ascii_case("m") {
            mail_loop(conn, site, text, user, info).await?;
            continue;
        }
        if entry.eq_ignore_ascii_case("x") {
            chat_loop(conn, hub, text, user).await?;
            continue;
        }
        if entry.eq_ignore_ascii_case("t") {
            start_talk(conn, site, text, user, talks).await?;
            continue;
        }
        // 大写 `W` 是「观看进站画面」（`bbs.c` 的 `Welcome()`）；小写留给使用者列表。
        if entry == "W" {
            crate::welcome::show_menu(conn, site.root(), text).await?;
            continue;
        }
        if entry == "w" {
            if user_list(conn, site, text, user, talks, shared.idle_timeout).await? {
                return Ok(());
            }
            continue;
        }
        // `A`：站务菜单（原版主菜单的 AdminMenu，`PERM_ADMINMENU`）。
        if entry == "A" {
            if admin_menu(conn, site, text, user, talks).await? {
                return Ok(());
            }
            continue;
        }
        let Ok(choice) = entry.parse::<usize>() else {
            continue;
        };
        let index = page * rows + choice.saturating_sub(1);
        if choice == 0 || index >= names.len() {
            continue;
        }
        let board = match site.board(&names[index]) {
            Ok(board) => board,
            Err(error) => {
                let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
                conn.draw_wrapped(&[message]).await?;
                let _ = conn.read_byte().await?;
                continue;
            }
        };
        board_view(conn, &board, text, user, info, site).await?;
    }
}

/// 一个版面：文章列表 → 正文；`p` 发新帖。
async fn board_view<S>(
    conn: &mut Conn<S>,
    board: &ryst_board::Board,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    site: &Site,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut articles = match board.articles() {
        Ok(articles) => articles,
        Err(error) => {
            let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
            conn.draw_wrapped(&[message]).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    };
    let title = board.display();
    let mut page = 0usize;
    loop {
        if articles.is_empty() {
            conn.draw(&[
                text.fill(
                    &text.article_list_title,
                    &[("board", &title), ("count", "0")],
                ),
                text.article_list_empty.clone(),
                text.list_hint.clone(),
            ])
            .await?;
        } else {
            let mut lines = vec![
                text.fill(
                    &text.article_list_title,
                    &[("board", &title), ("count", &articles.len().to_string())],
                ),
                ytht::article_header_styled(&title),
            ];
            let rows = conn.rows.saturating_sub(lines.len() + 1).max(1);
            let pages = articles.len().div_ceil(rows);
            page %= pages;
            let start = page * rows;
            for (offset, article) in articles[start..].iter().take(rows).enumerate() {
                // YTHT 的类型字符：删除 X、文摘 g（读过的 G）、其余空格。
                let kind = if article.is_deleted() {
                    'X'
                } else if article.is_digest() {
                    'g'
                } else {
                    ' '
                };
                lines.push(
                    ytht::ArticleRow {
                        index: start + offset + 1,
                        owner: &ryst_board::author_of(article),
                        date: &ytht::date_field(article.filetime),
                        title: &ryst_board::title_of(article),
                        kind,
                        attached: article.has_attachment(),
                    }
                    .render_styled(),
                );
            }
            lines.push(ryst_tui::sgr::paint(ryst_tui::sgr::KEY, &text.list_hint));
            conn.draw(&lines).await?;
        }

        let Some(line) = conn.read_command().await? else {
            return Ok(());
        };
        let input = trim(&line);
        let entry = String::from_utf8_lossy(&input).into_owned();
        if entry.eq_ignore_ascii_case("q") {
            return Ok(());
        }
        // `v`：投票箱列表（原版 `b_vote()`／`voteexp()`／`printvote()`）。
        if entry.eq_ignore_ascii_case("v") {
            vote_list(conn, site, text, user, info, board.name()).await?;
            continue;
        }
        if entry.eq_ignore_ascii_case("p") {
            if let Some(posted) = compose_and_post(conn, board, text, user, info, None).await? {
                articles.push(posted);
                page = articles.len().saturating_sub(1) / page_rows(conn.rows);
            }
            continue;
        }
        if entry.is_empty() {
            if !articles.is_empty() {
                page = (page + 1) % articles.len().div_ceil(page_rows(conn.rows));
            }
            continue;
        }
        let Ok(choice) = entry.parse::<usize>() else {
            continue;
        };
        let index = page * page_rows(conn.rows) + choice.saturating_sub(1);
        if choice == 0 || index >= articles.len() {
            continue;
        }
        let parent = articles[index];
        match read_article(conn, board, &parent, text, user, info).await? {
            ReaderOutcome::Quit => {}
            ReaderOutcome::Posted(header) => articles.push(header),
            // 删帖/改帖后 `.DIR` 已经变了（删除是把原记录打 `FH_DEL`），重新读一遍
            // 比在内存里打补丁安全。
            ReaderOutcome::Changed => {
                articles = match board.articles() {
                    Ok(articles) => articles,
                    Err(error) => {
                        let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
                        conn.draw_wrapped(&[message]).await?;
                        let _ = conn.read_byte().await?;
                        return Ok(());
                    }
                };
                if !articles.is_empty() {
                    page = page.min(articles.len().div_ceil(page_rows(conn.rows)) - 1);
                }
            }
        }
    }
}

/// 读帖页结束时的三种去向：什么都没发生、回复成功（新帖入列表）、`.DIR` 被改过
/// （删帖或改帖，列表必须重读）。
enum ReaderOutcome {
    Quit,
    Posted(ryst_records::article::ArticleHeader),
    Changed,
}

/// 把正文按 cell 宽度折行，保留空行（`more.c` 的一行一屏）。
fn wrap_body(body: &str, cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in body.split('\n') {
        let line = line.trim_end_matches('\r');
        let wrapped = wrap_cells(line, cols);
        if wrapped.is_empty() {
            lines.push(String::new());
        } else {
            lines.extend(wrapped);
        }
    }
    lines
}

/// 只读分页：`more.c` 的翻页键位，`q` 退出。信箱读信直接用它。
async fn page_body<S>(
    conn: &mut Conn<S>,
    header: &str,
    body: &str,
    hint: &str,
    extra: &[u8],
) -> io::Result<Option<u8>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let lines = wrap_body(body, conn.cols);
    let body_rows = conn.rows.saturating_sub(2).max(1);
    let max_offset = lines.len().saturating_sub(body_rows);
    let mut offset = 0usize;
    loop {
        let mut screen = vec![header.to_owned()];
        screen.extend(lines[offset..].iter().take(body_rows).cloned());
        let footer = if offset >= max_offset {
            hint.to_owned()
        } else {
            let percent = offset
                .checked_mul(100)
                .and_then(|value| value.checked_div(max_offset))
                .unwrap_or(100);
            format!("--More--({percent}%)")
        };
        screen.push(footer);
        conn.draw(&screen).await?;
        let Some(byte) = conn.read_byte().await? else {
            return Ok(None);
        };
        if extra.contains(&byte) {
            return Ok(Some(byte));
        }
        match PagerKey::from_byte(byte) {
            Some(PagerKey::Space) => {
                offset = (offset + body_rows.saturating_sub(1)).min(max_offset)
            }
            Some(PagerKey::Down) => offset = (offset + 1).min(max_offset),
            Some(PagerKey::Up) => offset = offset.saturating_sub(1),
            Some(PagerKey::PageUp) => offset = offset.saturating_sub(body_rows.saturating_sub(1)),
            Some(PagerKey::End) => offset = max_offset,
            Some(PagerKey::Home) => offset = 0,
            Some(PagerKey::Quit) => return Ok(None),
            None => continue,
        }
    }
}

/// 聊天室（`src/chat.c`）：问代号 → 进房 → 说/命令/换房/离开。
///
/// 原版把这事交给独立进程 `bbschatd` 走 TCP（`CHATPORT1..4`）；这里直接在
/// `ryst serve` 进程内共享一个 [`ryst_chat::Hub`]，多个 telnet 会话进同一房间就
/// 互相看得见。屏幕骨架照 `ent_chat()`：顶栏（房间/话题）、分隔线、20 行消息区、
/// 分隔线、`<代号>:` 输入行——逐字节冻结在 `docs/tui-style.md` §6。
///
/// 读键盘用 200ms 轮询（`tokio::time::timeout`）而不是推送：一个会话只有一条
/// 连接，`select!` 与写屏抢 `&mut conn` 反而更乱；轮询期间没有新行就不重画。
async fn chat_loop<S>(
    conn: &mut Conn<S>,
    hub: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::Hub>>,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // ---- 问代号（`chat.c:390` “请输入聊天代号(输入'*'退出)”）
    let mut chatid = loop {
        conn.draw(std::slice::from_ref(&text.chat_id_prompt))
            .await?;
        let Some(line) = conn.read_line(true).await? else {
            return Ok(());
        };
        let typed = String::from_utf8_lossy(&trim(&line)).trim().to_owned();
        if typed == "*" {
            return Ok(());
        }
        let wanted = if typed.is_empty() {
            user.userid.clone()
        } else {
            typed
        };
        let peer = ryst_chat::Peer {
            chatid: ryst_chat::fix_chatid(&wanted),
            userid: user.userid.clone(),
            nick: user.nick.clone(),
        };
        let mut guard = hub.lock().await;
        match guard.enter(1, peer) {
            Ok(id) => break id,
            Err(ryst_chat::JoinError::Exists) => {
                drop(guard);
                conn.draw(std::slice::from_ref(&text.chat_id_exists))
                    .await?;
            }
            Err(_) => {
                drop(guard);
                conn.draw(std::slice::from_ref(&text.chat_id_invalid))
                    .await?;
            }
        }
    };

    let mut room = 1u8;
    let mut buffer: Vec<u8> = Vec::new();
    let history_rows = conn.rows.saturating_sub(4).max(1);
    let (mut shown, mut seen) = {
        let guard = hub.lock().await;
        let lines: Vec<String> = guard
            .room(room)
            .map(|room_ref| {
                room_ref
                    .tail(history_rows)
                    .iter()
                    .map(|line| render_event(&line.event, text))
                    .collect()
            })
            .unwrap_or_default();
        (lines, guard.last_seq(room))
    };
    shown.push(text.chat_hint.clone());

    loop {
        // 先把 hub 里别人（和自己刚才说的）产生的新行搬进 `shown`，再整屏重画。
        {
            let guard = hub.lock().await;
            if guard.last_seq(room) > seen {
                for line in guard.room(room).map(|r| r.after(seen)).unwrap_or_default() {
                    shown.push(render_event(&line.event, text));
                }
                seen = guard.last_seq(room);
            }
        }
        let topic = {
            let guard = hub.lock().await;
            guard
                .room(room)
                .map(|room_ref| room_ref.topic().to_owned())
                .unwrap_or_default()
        };
        draw_chat(conn, room, &topic, &chatid, &shown, &buffer).await?;

        // ---- 等一个键，或者等到别人说话（200ms 一轮）
        loop {
            match tokio::time::timeout(Duration::from_millis(200), conn.read_byte()).await {
                Err(_) => {
                    // 超时：有新行就回去重画，没有就继续等，不做无谓刷屏。
                    let guard = hub.lock().await;
                    if guard.last_seq(room) > seen {
                        break;
                    }
                }
                Ok(Ok(Some(key))) => match key {
                    0x03 | 0x04 => {
                        leave_chat(hub, room, &chatid).await;
                        return Ok(());
                    }
                    0x11 => buffer.clear(), // Ctrl-Q 清输入行（`chat.c` 同款）
                    0x7f | 0x08 => {
                        // 退一个完整 UTF-8 字符
                        while let Some(byte) = buffer.pop() {
                            if byte & 0xc0 != 0x80 {
                                break;
                            }
                        }
                    }
                    b'\r' | b'\n' => {
                        conn.eat_line_tail();
                        let raw = String::from_utf8_lossy(&buffer).into_owned();
                        buffer.clear();
                        if !raw.trim().is_empty() {
                            let (flow, next_room) =
                                chat_command(hub, text, room, &mut chatid, &raw, &mut shown)
                                    .await?;
                            if next_room != room {
                                room = next_room;
                                // 换房后重新铺新房间最近的历史（原版换房也是新窗口）。
                                let guard = hub.lock().await;
                                shown = guard
                                    .room(room)
                                    .map(|room_ref| {
                                        room_ref
                                            .tail(history_rows)
                                            .iter()
                                            .map(|line| render_event(&line.event, text))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                seen = guard.last_seq(room);
                                shown.push(text.chat_hint.clone());
                            }
                            if matches!(flow, ChatFlow::Leave) {
                                leave_chat(hub, room, &chatid).await;
                                return Ok(());
                            }
                        }
                        break;
                    }
                    byte if byte >= 0x20 => buffer.push(byte),
                    _ => {}
                },
                Ok(Ok(None)) => {
                    leave_chat(hub, room, &chatid).await;
                    return Ok(());
                }
                Ok(Err(error)) => return Err(error),
            }
        }
    }
}

/// 一行命令/发言处理完之后的走向。
enum ChatFlow {
    /// 继续（下一轮重画）。
    Stay,
    /// 立刻重画（清屏之类）。
    Redraw,
    /// 离开聊天室。
    Leave,
}

/// 处理一次回车提交：命令就地执行，普通文本广播。
#[allow(clippy::too_many_arguments)]
async fn chat_command(
    hub: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::Hub>>,
    text: &SessionText,
    room: u8,
    chatid: &mut String,
    raw: &str,
    shown: &mut Vec<String>,
) -> io::Result<(ChatFlow, u8)> {
    match ryst_chat::parse(raw) {
        ryst_chat::Command::Quit => Ok((ChatFlow::Leave, room)),
        ryst_chat::Command::Clear => {
            shown.clear();
            Ok((ChatFlow::Redraw, room))
        }
        ryst_chat::Command::Say(line) | ryst_chat::Command::Unknown(line) => {
            let mut guard = hub.lock().await;
            guard.say(room, chatid, &line);
            Ok((ChatFlow::Stay, room))
        }
        ryst_chat::Command::Topic(topic) => {
            let mut guard = hub.lock().await;
            guard.set_topic(room, &topic);
            Ok((ChatFlow::Stay, room))
        }
        ryst_chat::Command::Nick(new) => {
            let mut guard = hub.lock().await;
            match guard.rename(room, chatid, &new) {
                Ok(id) => {
                    *chatid = id;
                    Ok((ChatFlow::Stay, room))
                }
                Err(ryst_chat::JoinError::Exists) => {
                    drop(guard);
                    shown.push(text.chat_id_exists.clone());
                    Ok((ChatFlow::Redraw, room))
                }
                Err(_) => {
                    drop(guard);
                    shown.push(text.chat_id_invalid.clone());
                    Ok((ChatFlow::Redraw, room))
                }
            }
        }
        ryst_chat::Command::Room(next) => {
            let mut guard = hub.lock().await;
            match guard.move_room(room, next, chatid) {
                Ok(()) => Ok((ChatFlow::Redraw, next)),
                Err(error) => {
                    drop(guard);
                    shown.push(error.to_string());
                    Ok((ChatFlow::Redraw, room))
                }
            }
        }
        ryst_chat::Command::Date => {
            shown.push(text.fill(&text.chat_time, &[("time", &chat_clock())]));
            Ok((ChatFlow::Redraw, room))
        }
        ryst_chat::Command::Help => {
            shown.extend(text.chat_help.iter().cloned());
            Ok((ChatFlow::Redraw, room))
        }
    }
}

/// 站点时间戳（`/d`；`chat.c chat_date()` 用 `ctime()` 的原样字符串）。
fn chat_clock() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let format = time::macros::format_description!(
        "[weekday repr:short] [month repr:short] [day padding:space] [hour]:[minute]:[second] [year]"
    );
    now.format(&format).unwrap_or_default()
}

/// 退出聊天室：从房间名单里摘掉，留一行 `* X 离开聊天室`。
async fn leave_chat(
    hub: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::Hub>>,
    room: u8,
    chatid: &str,
) {
    let mut guard = hub.lock().await;
    guard.leave(room, chatid);
}

/// 事件 → 一行文本（语言由 `SessionText` 决定，聊天室本身不存文案）。
fn render_event(event: &ryst_chat::Event, text: &SessionText) -> String {
    match event {
        ryst_chat::Event::Enter(chatid) => text.fill(&text.chat_enter, &[("chatid", chatid)]),
        ryst_chat::Event::Leave(chatid) => text.fill(&text.chat_leave, &[("chatid", chatid)]),
        ryst_chat::Event::Topic(topic) => text.fill(&text.chat_topic, &[("topic", topic)]),
        ryst_chat::Event::Rename(old, new) => {
            text.fill(&text.chat_rename, &[("old", old), ("new", new)])
        }
        ryst_chat::Event::Say { chatid, text: said } => {
            text.fill(&text.chat_say, &[("chatid", chatid), ("text", said)])
        }
    }
}

/// 整屏重画聊天室：顶栏 / 分隔线 / 消息区（底部对齐）/ 分隔线 / 输入行。
async fn draw_chat<S>(
    conn: &mut Conn<S>,
    room: u8,
    topic: &str,
    chatid: &str,
    shown: &[String],
    buffer: &[u8],
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let rows = conn.rows.saturating_sub(4).max(1);
    let cols = conn.cols;
    // 行太长就折行（`chat.c printchatline()` 靠终端自动换行，这里显式折，才能锁版式）。
    let mut physical: Vec<String> = Vec::new();
    for line in shown {
        physical.extend(ryst_tui::wrap_cells(line, cols));
    }
    let skip = physical.len().saturating_sub(rows);
    let mut screen = vec![ryst_tui::ytht::chat_top(
        ryst_chat::Hub::room_name(room),
        topic,
    )];
    screen.push(ryst_tui::ytht::chat_rule());
    for _ in 0..rows.saturating_sub(physical.len() - skip) {
        screen.push(String::new());
    }
    for line in physical.iter().skip(skip) {
        screen.push(line.clone());
    }
    screen.push(ryst_tui::ytht::chat_rule());
    let input = String::from_utf8_lossy(buffer);
    screen.push(ryst_tui::ytht::chat_input(chatid, &input));
    conn.draw(&screen).await?;
    Ok(())
}

/// 信箱：列表 → 读信；`s` 写信。
async fn mail_loop<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if user.guest {
        conn.draw(std::slice::from_ref(&text.mail_guest)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let mailbox = ryst_mail::Mailbox::new(site.root(), &user.userid);
    let mut page = 0usize;
    loop {
        let mails = match mailbox.mails() {
            Ok(mails) => mails,
            Err(error) => {
                let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
                conn.draw_wrapped(&[message]).await?;
                let _ = conn.read_byte().await?;
                return Ok(());
            }
        };
        // 信箱一屏的固定占行：标题 + 列名 + 提示行 = 3，正好是 `page_rows` 的假设。
        let rows = page_rows(conn.rows);
        let unread = ryst_mail::unread_count(site.root(), &user.userid);
        if mails.is_empty() {
            conn.draw(&[
                text.fill(&text.mail_list_title, &[("count", "0")]),
                text.mail_list_empty.clone(),
                text.mail_list_hint.clone(),
            ])
            .await?;
        } else {
            // 信箱列表新信在上：YTHT 的 mail 列表就是这个习惯。
            let mut lines = vec![
                text.fill(
                    &text.mail_list_title_unread,
                    &[
                        ("count", &mails.len().to_string()),
                        ("unread", &unread.to_string()),
                    ],
                ),
                ytht::mail_header_styled(),
            ];
            let start = page * rows;
            for (offset, mail) in mails.iter().rev().skip(start).take(rows).enumerate() {
                use ryst_records::article::FH_REPLIED;
                let accessed = mail.header.accessed;
                lines.push(
                    ytht::MailRow {
                        index: start + offset + 1,
                        owner: &ryst_board::author_of(&mail.header),
                        date: &ytht::date_field(mail.header.filetime),
                        title: &ryst_board::title_of(&mail.header),
                        read: accessed & ryst_records::article::FH_READ != 0,
                        replied: accessed & FH_REPLIED != 0,
                        deleted: mail.header.is_deleted(),
                        attached: mail.header.has_attachment(),
                    }
                    .render_styled(),
                );
            }
            lines.push(ryst_tui::sgr::paint(
                ryst_tui::sgr::KEY,
                &text.mail_list_hint,
            ));
            conn.draw(&lines).await?;
        }
        let pages = mails.len().div_ceil(rows).max(1);
        page %= pages;

        let Some(line) = conn.read_command().await? else {
            return Ok(());
        };
        let input = trim(&line);
        let entry = String::from_utf8_lossy(&input).into_owned();
        if entry.eq_ignore_ascii_case("q") {
            return Ok(());
        }
        if entry.eq_ignore_ascii_case("s") {
            compose_and_send(conn, site, text, user, info).await?;
            continue;
        }
        if entry.eq_ignore_ascii_case("c") {
            recall_mails(conn, site, text, user, info).await?;
            continue;
        }
        if entry == "J" || entry == "j" {
            // `Ctrl+E` 翻拣垃圾：把 `mail/.junk` 里自己的信投回信箱。
            let picked = mailbox.pick_junk(&info.name).unwrap_or(0);
            let message = if picked == 0 {
                text.mail_junk_none.clone()
            } else {
                text.fill(&text.mail_junk_picked, &[("count", &picked.to_string())])
            };
            conn.draw(&[message, text.enter_hint.clone()]).await?;
            let _ = conn.read_byte().await?;
            continue;
        }
        if entry.is_empty() {
            page = (page + 1) % pages;
            continue;
        }
        let Ok(choice) = entry.parse::<usize>() else {
            continue;
        };
        let index = mails.len().saturating_sub(page * rows + choice);
        if choice == 0 || index >= mails.len() {
            continue;
        }
        let mail = &mails[index];
        let header = format!(
            "{}  {} ({})",
            ryst_board::title_of(&mail.header),
            ryst_board::author_of(&mail.header),
            mail.header.filetime
        );
        // 读信即置 `FH_READ`（`mail.c:706`）；写回失败只记 stderr，不影响阅读。
        if let Err(error) = mailbox.mark_read(&mail.header) {
            eprintln!("ryst: 标记已读失败：{error}");
        }
        let key = page_body(conn, &header, &mail.body, &text.mail_read_hint, b"dfrR").await?;
        match key {
            Some(b'd' | b'D') => {
                let question = text.fill(
                    &text.mail_ask_delete,
                    &[("title", &ryst_board::title_of(&mail.header))],
                );
                conn.draw(&[question, text.enter_hint.clone()]).await?;
                let Some(answer) = conn.read_byte().await? else {
                    return Ok(());
                };
                if !matches!(answer, b'y' | b'Y') {
                    continue;
                }
                match mailbox.delete(&mail.header) {
                    Ok(true) => {}
                    Ok(false) => {}
                    Err(error) => {
                        let message =
                            text.fill(&text.mail_delete_failed, &[("error", &error.to_string())]);
                        conn.draw(&[message, text.enter_hint.clone()]).await?;
                        let _ = conn.read_byte().await?;
                    }
                }
            }
            Some(b'r' | b'R') => {
                reply_mail(conn, site, text, user, info, mail).await?;
            }
            Some(b'f' | b'F') => {
                forward_mail(conn, site, text, user, info, &mail.header, &mailbox).await?;
            }
            _ => {}
        }
    }
}

/// 回信：收信人固定为原信 `owner`（`fh2owner()` 已截断到 `.`/`@`/空格），
/// 标题 `Re: ...`，正文末尾附引文块（`【 在 X 的来信中提到: 】` + `: ` 前缀）。
async fn reply_mail<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    mail: &ryst_mail::Mail,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let to = String::from_utf8_lossy(ryst_board::author_of(&mail.header).as_bytes()).into_owned();
    let to = to.split(['.', '@', ' ']).next().unwrap_or("").to_owned();
    if to.is_empty() {
        conn.draw(std::slice::from_ref(&text.mail_no_user)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let title = ryst_mail::reply_title(&ryst_board::title_of(&mail.header));
    let quoted = ryst_mail::quote_block(&ryst_board::author_of(&mail.header), &mail.body, 5);

    conn.draw(&[format!("{} ({})", text.post_title, title)])
        .await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let typed = String::from_utf8_lossy(&trim(&line)).into_owned();
    // 用户没改标题就用默认的 `Re: ...`。
    let title = if typed.trim().is_empty() {
        title
    } else {
        typed.trim().to_owned()
    };

    // 引文直接铺进编辑器：用户在上面写，写不写、删不删都由他自己定。
    let Some(body) = read_body(conn, text, &quoted, &text.post_body).await? else {
        return Ok(());
    };
    let body = ensure_trailing_newline(body);

    let mailbox = ryst_mail::Mailbox::new(site.root(), &to);
    let message = match mailbox.send(&user.userid, &user.nick, &title, &body, &info.name, false) {
        Ok(filetime) => {
            if let Err(error) = ryst_mail::bump_mailsize(site.root(), &to, body.len() as u32) {
                eprintln!("ryst: 更新 mailsize 失败：{error}");
            }
            let own = ryst_mail::Mailbox::new(site.root(), &user.userid);
            if let Err(error) = own.mark_replied(&mail.header) {
                eprintln!("ryst: 标记已回信失败：{error}");
            }
            text.fill(
                &text.mail_sent,
                &[("user", &to), ("filetime", &filetime.to_string())],
            )
        }
        Err(error) => text.fill(&text.mail_send_failed, &[("error", &error.to_string())]),
    };
    conn.draw(&[message, text.enter_hint.clone()]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 写信：收信人 → 标题 → 多行正文（单独一行 `.` 结束）。
async fn compose_and_send<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.mail_send_to)).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let raw = String::from_utf8_lossy(&trim(&line)).into_owned();
    // 群发：收信人之间用空格/逗号/顿号分隔（YTHT 的群发是单独的名单界面，这里用
    // 一行多收信人代替，语义一样：每人一封独立信件）。
    let mut recipients: Vec<String> = raw
        .split([' ', '\t', ',', '，', '、'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    recipients.dedup();
    // 收信人必须存在：YTHT 在投递前 `getuser()` 查过。
    let passwd = match ryst_records::passwd::PasswdFile::open(site.root().join(".PASSWDS")) {
        Ok(passwd) => passwd,
        Err(error) => {
            let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
            conn.draw_wrapped(&[message]).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    };
    let mut skipped: Vec<String> = Vec::new();
    let mut targets: Vec<String> = Vec::new();
    for to in recipients {
        if passwd.find(to.as_bytes()).is_some() {
            targets.push(to);
        } else {
            skipped.push(to);
        }
    }
    if targets.is_empty() {
        let who = if skipped.is_empty() {
            String::new()
        } else {
            skipped.join("、")
        };
        let message = text.fill(&text.mail_no_user, &[("user", &who)]);
        conn.draw(&[message, text.enter_hint.clone()]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }

    conn.draw(std::slice::from_ref(&text.post_title)).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let title = String::from_utf8_lossy(&trim(&line)).into_owned();
    if title.is_empty() {
        return Ok(());
    }

    let Some(body) = read_body(conn, text, "", &text.post_body).await? else {
        return Ok(());
    };
    let body = ensure_trailing_newline(body);

    let mut messages = Vec::new();
    if targets.len() == 1 {
        let to = &targets[0];
        match deliver_mail(site, text, user, info, to, &title, &body) {
            Ok(message) => messages.push(message),
            Err(message) => messages.push(message),
        }
    } else {
        let mut sent = 0usize;
        for to in &targets {
            match deliver_mail(site, text, user, info, to, &title, &body) {
                Ok(_) => sent += 1,
                Err(message) => messages.push(message),
            }
        }
        messages.push(text.fill(&text.mail_sent_many, &[("count", &sent.to_string())]));
    }
    if !skipped.is_empty() {
        messages.push(text.fill(&text.mail_send_skip, &[("users", &skipped.join("、"))]));
    }
    messages.push(text.enter_hint.clone());
    conn.draw(&messages).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 投递一封信并更新收信人的 `mailsize`；成功返回回执文案，失败返回错误文案。
fn deliver_mail(
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    to: &str,
    title: &str,
    body: &str,
) -> Result<String, String> {
    let mailbox = ryst_mail::Mailbox::new(site.root(), to);
    match mailbox.send(&user.userid, &user.nick, title, body, &info.name, false) {
        Ok(filetime) => {
            // 收信人的 `mailsize` 加上这封信（`update_mailsize_up()`）。
            let size = u32::try_from(body.len()).unwrap_or(u32::MAX);
            if let Err(error) = ryst_mail::bump_mailsize(site.root(), to, size) {
                eprintln!("ryst: 更新 mailsize 失败：{error}");
            }
            Ok(text.fill(
                &text.mail_sent,
                &[("user", to), ("filetime", &filetime.to_string())],
            ))
        }
        Err(error) => Err(text.fill(&text.mail_send_failed, &[("error", &error.to_string())])),
    }
}

/// 转寄（站内）：`doforward()` 的“地址里没有 `@`/`.`”分支——标题加 `[转寄] ` 前缀，
/// 正文是原信整份内容（连原信头一起搬），投给站内收信人。
async fn forward_mail<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    header: &ryst_records::article::ArticleHeader,
    mailbox: &ryst_mail::Mailbox,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.mail_forward_to))
        .await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let to = String::from_utf8_lossy(&trim(&line)).trim().to_owned();
    if to.is_empty() {
        return Ok(());
    }
    let exists = ryst_records::passwd::PasswdFile::open(site.root().join(".PASSWDS"))
        .map(|passwd| passwd.find(to.as_bytes()).is_some())
        .unwrap_or(false);
    if !exists {
        let message = text.fill(&text.mail_no_user, &[("user", &to)]);
        conn.draw(&[message, text.enter_hint.clone()]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let original = match mailbox.read_bytes(header) {
        Ok(bytes) => ryst_mail::decode_gbk(&bytes),
        Err(error) => {
            let message = text.fill(&text.mail_forward_failed, &[("error", &error.to_string())]);
            conn.draw(&[message, text.enter_hint.clone()]).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    };
    let title = format!("[转寄] {}", ryst_board::title_of(header));
    // 标题超 59 字节会被 `send()` 拒绝；截到标题上限（按 GBK 字节算，留 `[转寄] ` 余量）。
    let title = truncate_gbk(&title, 59);
    let message = match deliver_mail(site, text, user, info, &to, &title, &original) {
        Ok(_) => text.fill(&text.mail_forwarded, &[("user", &to)]),
        Err(message) => message,
    };
    conn.draw(&[message, text.enter_hint.clone()]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 按站点编码（GBK）字节上限截断，落在字符边界上。
fn truncate_gbk(text: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let width = ryst_mail::encode_gbk(&ch.to_string())
            .map(|bytes| bytes.len())
            .unwrap_or(1);
        if used + width > max_bytes {
            break;
        }
        used += width;
        out.push(ch);
    }
    out
}

/// 撤回（`mail.c m_cancel()`）：问撤给谁 → 列出“自己寄出且对方未读”的信 → 逐封确认。
async fn recall_mails<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.mail_recall_to))
        .await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let to = String::from_utf8_lossy(&trim(&line)).trim().to_owned();
    if to.is_empty() {
        return Ok(());
    }
    let exists = ryst_records::passwd::PasswdFile::open(site.root().join(".PASSWDS"))
        .map(|passwd| passwd.find(to.as_bytes()).is_some())
        .unwrap_or(false);
    if !exists {
        let message = text.fill(&text.mail_no_user, &[("user", &to)]);
        conn.draw(&[message, text.enter_hint.clone()]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let target = ryst_mail::Mailbox::new(site.root(), &to);
    let candidates = match target.recallable(&user.userid) {
        Ok(candidates) => candidates,
        Err(error) => {
            let message = text.fill(&text.mail_recall_failed, &[("error", &error.to_string())]);
            conn.draw(&[message, text.enter_hint.clone()]).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    };
    if candidates.is_empty() {
        conn.draw(&[text.mail_recall_none.clone(), text.enter_hint.clone()])
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let mine = ryst_mail::Mailbox::new(site.root(), &user.userid);
    let mut done = 0usize;
    let mut messages = Vec::new();
    for header in candidates {
        let ask = text.fill(
            &text.mail_recall_ask,
            &[("title", &ryst_board::title_of(&header))],
        );
        conn.draw(&[ask]).await?;
        let Some(answer) = conn.read_byte().await? else {
            return Ok(());
        };
        if answer != b'y' && answer != b'Y' {
            continue;
        }
        match target.recall(&header, &user.userid, &mine, &info.name) {
            Ok(()) => done += 1,
            Err(error) => {
                messages.push(text.fill(&text.mail_recall_failed, &[("error", &error.to_string())]))
            }
        }
    }
    messages.push(text.fill(&text.mail_recalled, &[("count", &done.to_string())]));
    messages.push(text.enter_hint.clone());
    conn.draw(&messages).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 正文阅读：`more.c` 的分页语义（空格整屏减一行、`q` 返回）；`r` 回复。
async fn read_article<S>(
    conn: &mut Conn<S>,
    board: &ryst_board::Board,
    article: &ryst_records::article::ArticleHeader,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
) -> io::Result<ReaderOutcome>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let body = match board.body_text(article) {
        Ok(body) => body,
        Err(_) => text.article_missing.clone(),
    };
    let lines = wrap_body(&body, conn.cols);

    let header = format!(
        "{}  {} ({})",
        ryst_board::title_of(article),
        ryst_board::author_of(article),
        article.filetime
    );
    let body_rows = conn.rows.saturating_sub(2).max(1);
    let max_offset = lines.len().saturating_sub(body_rows);
    let mut offset = 0usize;
    loop {
        let mut screen = vec![header.clone()];
        screen.extend(lines[offset..].iter().take(body_rows).cloned());
        let hint = if offset >= max_offset {
            text.read_hint.clone()
        } else {
            let percent = offset
                .checked_mul(100)
                .and_then(|value| value.checked_div(max_offset))
                .unwrap_or(100);
            format!("--More--({percent}%)")
        };
        screen.push(hint);
        conn.draw(&screen).await?;

        let Some(byte) = conn.read_byte().await? else {
            return Ok(ReaderOutcome::Quit);
        };
        if byte == b'r' || byte == b'R' {
            // Fluent 会吃掉消息值末尾的空格，所以空格在这里补，不放进文案。
            let default_title = format!("{} {}", text.reply_prefix, ryst_board::title_of(article));
            let posted = compose_and_post(
                conn,
                board,
                text,
                user,
                info,
                Some((article, &default_title)),
            )
            .await?;
            return Ok(match posted {
                Some(header) => ReaderOutcome::Posted(header),
                None => ReaderOutcome::Quit,
            });
        }
        let owned = ryst_board::author_of(article) == user.userid;
        if byte == b'd' || byte == b'D' {
            // `article.c cancelpost()` 的权限：作者本人，或本版版主，或站长。
            // 版主删的帖子进 `.DELETED`，作者自删进 `.JUNK`（`board.c cancelpost()`）。
            if user.guest {
                conn.draw(std::slice::from_ref(&text.article_guest)).await?;
                let _ = conn.read_byte().await?;
                continue;
            }
            let perms = ryst_admin::Perms::new(user.userlevel);
            let master = perms.sysop() || ryst_admin::board_master_of(board.header(), &user.userid);
            if !owned && !master {
                conn.draw(std::slice::from_ref(&text.article_delete_denied))
                    .await?;
                let _ = conn.read_byte().await?;
                continue;
            }
            let ask = text.fill(
                &text.article_delete_ask,
                &[("title", &ryst_board::title_of(article))],
            );
            conn.draw(std::slice::from_ref(&ask)).await?;
            let Some(answer) = conn.read_byte().await? else {
                return Ok(ReaderOutcome::Quit);
            };
            if answer != b'y' && answer != b'Y' {
                continue;
            }
            match board.cancel(article, &user.userid, owned) {
                Ok(()) => {
                    conn.draw(std::slice::from_ref(&text.article_deleted))
                        .await?;
                    let _ = conn.read_byte().await?;
                    return Ok(ReaderOutcome::Changed);
                }
                Err(error) => {
                    let message = text.fill(
                        &text.article_delete_failed,
                        &[("error", &error.to_string())],
                    );
                    conn.draw(std::slice::from_ref(&message)).await?;
                    let _ = conn.read_byte().await?;
                    continue;
                }
            }
        }
        if byte == b'E' || byte == b'e' {
            if user.guest {
                conn.draw(std::slice::from_ref(&text.article_guest)).await?;
                let _ = conn.read_byte().await?;
                continue;
            }
            if !owned {
                conn.draw(std::slice::from_ref(&text.article_edit_denied))
                    .await?;
                let _ = conn.read_byte().await?;
                continue;
            }
            // 标题：回车＝不改。正文：单独一行 `.` 结束；一个字符都不打就 `.`＝保留原正文
            // （`edit.c` 的行编辑器还没做，这里先给可用的替换式编辑）。
            conn.draw(std::slice::from_ref(&text.article_edit_title))
                .await?;
            let Some(line) = conn.read_line(true).await? else {
                return Ok(ReaderOutcome::Quit);
            };
            let typed = String::from_utf8_lossy(&trim(&line)).into_owned();
            let title = if typed.is_empty() {
                ryst_board::title_of(article)
            } else {
                typed
            };
            // `body_text()` 给的是整份文件（含信头三行 + 空行）；编辑器只该看见正文，
            // 否则存盘时 `Board::edit()` 会把信头当成正文再写一遍（踩过）。
            let plain = strip_post_header(&body);
            let Some(edited_body) = read_body(conn, text, &plain, &text.article_edit_body).await?
            else {
                return Ok(ReaderOutcome::Changed);
            };
            let mut new_body = ensure_trailing_newline(edited_body);
            if new_body.is_empty() {
                new_body = body.clone();
            }
            let edited = board.edit(&ryst_board::post::Edit {
                header: article,
                author: &user.userid,
                nick: &user.nick,
                title: &title,
                body: &new_body,
                site_name: &info.name,
                domain: &info.domain,
            });
            let (message, changed) = match edited {
                Ok(_) => (text.article_edited.clone(), true),
                Err(error) => (
                    text.fill(&text.article_edit_failed, &[("error", &error.to_string())]),
                    false,
                ),
            };
            conn.draw(std::slice::from_ref(&message)).await?;
            let _ = conn.read_byte().await?;
            if changed {
                return Ok(ReaderOutcome::Changed);
            }
            continue;
        }
        let Some(key) = PagerKey::from_byte(byte) else {
            continue;
        };
        match key {
            PagerKey::Space => {
                offset = (offset + body_rows.saturating_sub(1)).min(max_offset);
            }
            PagerKey::Down => offset = (offset + 1).min(max_offset),
            PagerKey::Up => offset = offset.saturating_sub(1),
            PagerKey::PageUp => offset = offset.saturating_sub(body_rows.saturating_sub(1)),
            PagerKey::End => offset = max_offset,
            PagerKey::Home => offset = 0,
            PagerKey::Quit => return Ok(ReaderOutcome::Quit),
        }
    }
}

/// 发帖交互：标题 + 多行正文（单独一行 `.` 结束），成功后写盘并给回执。
#[allow(clippy::too_many_arguments)]
/// 一条讯息的时间：`Dec 26 16:07`（`ctime()` 的前 12 个字符）。
fn msg_clock(seconds: i64) -> String {
    let Ok(stamp) = time::OffsetDateTime::from_unix_timestamp(seconds) else {
        return String::new();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let local = stamp.to_offset(offset);
    let format =
        time::macros::format_description!("[month repr:short] [day padding:space] [hour]:[minute]");
    local.format(&format).unwrap_or_default()
}

/// 发一条站内讯息（`sendmsg.c` 的 `s_msg()`）：收件人 → 正文 → 投递。
///
/// 原版正文可以 `Ctrl+Q` 换行、并且回显在屏幕中间；这里收一行、走编辑器之外的
/// 单行输入（正文上限 `MAX_MSG_SIZE` 由 `ryst-msg` 截断）。
async fn compose_message<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if user.guest {
        conn.draw(std::slice::from_ref(&text.mail_guest)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    conn.draw(std::slice::from_ref(&text.msg_to)).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let to = String::from_utf8_lossy(&trim(&line)).into_owned();
    if to.is_empty() {
        return Ok(());
    }
    // 只能发给真实帐号（原版 `getuser()` 也是先查帐号再谈别的）。
    let exists = PasswdFile::open(site.root().join(".PASSWDS"))
        .ok()
        .and_then(|file| find_user(&file, to.as_bytes()).map(|_| ()))
        .is_some();
    if !exists {
        let message = text.fill(&text.msg_user_missing, &[("user", &to)]);
        conn.draw(&[message]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }

    conn.draw(std::slice::from_ref(&text.msg_body)).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let body = String::from_utf8_lossy(&trim(&line)).into_owned();
    if body.is_empty() {
        return Ok(());
    }
    let _guard = ryst_records::lock::PasswdLock::acquire(site.root()).ok();
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let message = match ryst_msg::deliver(site.root(), &user.userid, &to, &body, now) {
        Ok(_) => text.fill(&text.msg_sent, &[("user", &to)]),
        Err(ryst_msg::DeliverError::Rejected) => text.msg_rejected.clone(),
        Err(ryst_msg::DeliverError::Backlog) => text.msg_backlog.clone(),
        Err(error) => text.fill(&text.msg_failed, &[("error", &error.to_string())]),
    };
    conn.draw(&[message, text.enter_hint.clone()]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 读未读讯息（`r_msg2()`）：一条一屏，读完自动推进 `msgindex2` 的已读位置。
async fn read_messages<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let inbox = ryst_msg::Inbox::new(site.root(), &user.userid);
    let Some((head, body)) = inbox.next_unread() else {
        conn.draw(std::slice::from_ref(&text.msg_none)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    let mut lines = vec![text.fill(
        &text.msg_header,
        &[("user", &head.id), ("time", &msg_clock(head.time))],
    )];
    lines.extend(wrap_body(&body, conn.cols));
    lines.push(text.enter_hint.clone());
    conn.draw(&lines).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 编辑器读键的结果。
enum Input {
    /// 一个语义键。
    Key(ryst_edit::Key),
    /// 不认识的键（单独 ESC、未映射的功能键）。
    Ignore,
    /// 对端断开。
    Eof,
}

/// 从字节流读一个键（`edit.c` 的 `igetkey()` + `doEdit()` 的键位表）。
async fn read_key<S>(conn: &mut Conn<S>) -> io::Result<Input>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(first) = conn.read_byte().await? else {
        return Ok(Input::Eof);
    };
    match first {
        0x1b => read_escape(conn).await,
        b'\r' | b'\n' => {
            // telnet 的 CR LF 会带一个多余的 `\n`：不吞掉就等于按了两次回车。
            conn.eat_line_tail();
            Ok(Input::Key(ryst_edit::Key::Enter))
        }
        0x7f | 0x08 => Ok(Input::Key(ryst_edit::Key::Backspace)),
        0x09 => Ok(Input::Key(ryst_edit::Key::Char('\t'))),
        0x01 => Ok(Input::Key(ryst_edit::Key::Home)),
        0x02 => Ok(Input::Key(ryst_edit::Key::Left)),
        0x04 => Ok(Input::Key(ryst_edit::Key::Delete)),
        0x05 => Ok(Input::Key(ryst_edit::Key::End)),
        0x06 => Ok(Input::Key(ryst_edit::Key::Right)),
        0x0b => Ok(Input::Key(ryst_edit::Key::KillToEnd)),
        0x0e => Ok(Input::Key(ryst_edit::Key::Down)),
        0x10 => Ok(Input::Key(ryst_edit::Key::Up)),
        0x11 => Ok(Input::Key(ryst_edit::Key::Abort)),
        0x17 | 0x18 => Ok(Input::Key(ryst_edit::Key::Save)),
        byte if byte < 0x20 => Ok(Input::Ignore),
        byte => read_char(conn, byte).await,
    }
}

/// 把多字节 UTF-8 收齐，翻成一个字符。
async fn read_char<S>(conn: &mut Conn<S>, first: u8) -> io::Result<Input>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let need = match first {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    };
    let mut bytes = vec![first];
    while bytes.len() < need {
        match conn.read_byte().await? {
            Some(byte) => bytes.push(byte),
            None => break,
        }
    }
    match String::from_utf8_lossy(&bytes).chars().next() {
        Some(ch) => Ok(Input::Key(ryst_edit::Key::Char(ch))),
        None => Ok(Input::Ignore),
    }
}

/// 解析 `ESC [ …` / `ESC O …`：方向键、Home/End、PgUp/PgDn、Delete。
///
/// 只有一个 `ESC` 时立刻返回 `Ignore`（原版的 `ESC` 是命令前缀，这里不接命令）。
async fn read_escape<S>(conn: &mut Conn<S>) -> io::Result<Input>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut buf = Vec::new();
    loop {
        let byte = match tokio::time::timeout(Duration::from_millis(40), conn.read_byte()).await {
            Ok(Ok(Some(byte))) => byte,
            Ok(Ok(None)) => return Ok(Input::Eof),
            Ok(Err(error)) => return Err(error),
            // 40ms 内没有后续字节：就是单按 ESC。
            Err(_) => return Ok(Input::Ignore),
        };
        buf.push(byte);
        let last = *buf.last().unwrap_or(&0);
        // `ESC [ 5 ~` 这类以 `~` 结尾，`ESC [ A` 这类以字母结尾，`ESC O A` 只有两字节。
        if buf.first() == Some(&b'O')
            || last.is_ascii_alphabetic()
            || last == b'~'
            || buf.len() >= 8
        {
            break;
        }
    }
    let letters: Vec<u8> = buf
        .iter()
        .copied()
        .filter(u8::is_ascii_alphabetic)
        .collect();
    let key = match letters.first() {
        Some(b'A') => Some(ryst_edit::Key::Up),
        Some(b'B') => Some(ryst_edit::Key::Down),
        Some(b'C') => Some(ryst_edit::Key::Right),
        Some(b'D') => Some(ryst_edit::Key::Left),
        Some(b'H') => Some(ryst_edit::Key::Home),
        Some(b'F') => Some(ryst_edit::Key::End),
        _ => match buf.first() {
            Some(b'1') => Some(ryst_edit::Key::Home),
            Some(b'3') => Some(ryst_edit::Key::Delete),
            Some(b'4') => Some(ryst_edit::Key::End),
            Some(b'5') => Some(ryst_edit::Key::PageUp),
            Some(b'6') => Some(ryst_edit::Key::PageDown),
            _ => None,
        },
    };
    Ok(key.map_or(Input::Ignore, Input::Key))
}

/// 今天的 `ctime()` 片段：`Dec 26 15:18:29`（星期和年份都不要，和原版状态行同宽）。
fn ctime_clock() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let format = time::macros::format_description!(
        "[month repr:short] [day padding:space] [hour]:[minute]:[second]"
    );
    now.format(&format).unwrap_or_default()
}

/// 正文编辑器（`edit.c` 的 `editor()`）：进来读屏，`Ctrl-W`/`Ctrl-X` 存盘返回。
///
/// `initial` 是带进编辑器的初始正文（改帖、回信带引文都用得上）；`hint` 只画在第一帧
/// 的状态行上，之后状态行显示 `[行,列]`。
async fn read_body<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    initial: &str,
    hint: &str,
) -> io::Result<Option<String>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let cols = conn.cols;
    let rows = editor_rows(conn.rows);
    let mut editor = ryst_edit::Editor::new(initial, cols, rows);
    let mut first_frame = true;
    loop {
        editor.follow_cursor();
        let status = if first_frame {
            hint.to_owned()
        } else {
            let (row, col) = editor.cursor();
            text.fill(
                &text.edit_status,
                &[
                    ("row", &row.to_string()),
                    ("col", &col.to_string()),
                    ("time", &ctime_clock()),
                ],
            )
        };
        first_frame = false;
        let frame = editor.view(&status);
        conn.draw(&frame).await?;
        match read_key(conn).await? {
            Input::Eof => return Ok(None),
            Input::Ignore => {}
            Input::Key(key) => match editor.handle(key) {
                ryst_edit::Action::Continue => {}
                ryst_edit::Action::Save => return Ok(Some(editor.text())),
                ryst_edit::Action::Abort => {
                    if !editor.dirty() {
                        return Ok(None);
                    }
                    conn.draw(std::slice::from_ref(&text.edit_abort_ask))
                        .await?;
                    match read_key(conn).await? {
                        Input::Key(ryst_edit::Key::Char('y' | 'Y')) | Input::Eof => {
                            return Ok(None);
                        }
                        _ => {}
                    }
                }
            },
        }
    }
}

/// 去掉文章文件开头的信头（`发信人:`/`寄件人:` 三行 + 一个空行）。
///
/// 不是文章文件（没这两行开头）就原样返回，宁可不剥也不猜。
fn strip_post_header(text: &str) -> String {
    if !(text.starts_with("发信人:") || text.starts_with("寄信人:")) {
        return text.to_owned();
    }
    let mut rest = text;
    for _ in 0..3 {
        match rest.find('\n') {
            Some(at) => rest = &rest[at + 1..],
            None => return text.to_owned(),
        }
    }
    rest.strip_prefix('\n').unwrap_or(rest).to_owned()
}

/// 正文存盘统一以 `\n` 结尾（原版每行都带换行，最后一行也不例外）。
fn ensure_trailing_newline(body: String) -> String {
    if body.is_empty() || body.ends_with('\n') {
        body
    } else {
        format!("{body}\n")
    }
}

/// 编辑器正文区行数（状态行占一行）。
fn editor_rows(rows: usize) -> usize {
    rows.saturating_sub(1).max(1)
}

async fn compose_and_post<S>(
    conn: &mut Conn<S>,
    board: &ryst_board::Board,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    reply: Option<(&ryst_records::article::ArticleHeader, &str)>,
) -> io::Result<Option<ryst_records::article::ArticleHeader>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if user.guest {
        conn.draw(std::slice::from_ref(&text.post_guest)).await?;
        let _ = conn.read_byte().await?;
        return Ok(None);
    }
    // `PERM_POST` 没开的人本来就发不了帖（`USERPERM()` 零通配语义）。
    if !ryst_admin::Perms::new(user.userlevel).can_post() {
        conn.draw(std::slice::from_ref(&text.post_denied)).await?;
        let _ = conn.read_byte().await?;
        return Ok(None);
    }
    // 版面发文上限：`limitchar` 是「×100」的压缩值，0 表示不限。
    let limit = usize::from(board.header().limitchar) * 100;
    if limit > 0 {
        let used = board.articles().map(|a| a.len()).unwrap_or(0);
        if used >= limit {
            let message = text.fill(&text.post_board_full, &[("count", &limit.to_string())]);
            conn.draw(&[message]).await?;
            let _ = conn.read_byte().await?;
            return Ok(None);
        }
    }

    conn.draw(std::slice::from_ref(&text.post_title)).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(None);
    };
    let mut title = String::from_utf8_lossy(&trim(&line)).into_owned();
    if title.is_empty() {
        if let Some((_, default)) = reply {
            title = default.to_owned();
        } else {
            return Ok(None);
        }
    }

    let Some(body) = read_body(conn, text, "", &text.post_body).await? else {
        return Ok(None);
    };
    let body = ensure_trailing_newline(body);

    let posted = board.post(&ryst_board::Post {
        author: &user.userid,
        nick: &user.nick,
        title: &title,
        body: &body,
        site_name: &info.name,
        domain: &info.domain,
        parent: reply.map(|(parent, _)| parent),
    });
    let (message, created) = match posted {
        Ok(posted) => {
            // `post.c` 发完帖会给作者 `numposts++`；写不进去不算发帖失败（帖已经在盘上了），
            // 只把原因留在 stderr。
            if let Err(error) = ryst_board::post::bump_numposts(board.root(), &user.userid) {
                eprintln!("ryst: 更新 numposts 失败：{error}");
            }
            (
                text.fill(
                    &text.post_ok,
                    &[("filetime", &posted.header.filetime.to_string())],
                ),
                Some(posted.header),
            )
        }
        Err(error) => (
            text.fill(&text.post_failed, &[("error", &error.to_string())]),
            None,
        ),
    };
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    Ok(created)
}

/// 列表一屏能放几行条目（标题行 + 提示行各占一行）。
fn page_rows(rows: usize) -> usize {
    rows.saturating_sub(3).max(1)
}

/// 供测试断言：一屏里可见的条目数。
#[must_use]
pub fn visible_rows(rows: usize) -> usize {
    page_rows(rows)
}

// ---------------- 对聊（`src/talk.c` `ttt_talk()` / `talkreply()` / `do_talk()`） ----------------

/// 版面列表的读输入结果：一行命令、对端关闭、或者有人正在呼叫我。
enum ListInput {
    Line(Vec<u8>),
    Eof,
    Page(ryst_chat::talk::Page),
    /// 被站务踢了（`killer.c` 的 `SIGHUP` 等价物）。
    Kicked,
}

/// 跟 [`Conn::read_command`] 一样的手感，但每 200ms 抬头看一眼有没有人呼叫我。
///
/// 原版是靠信号把 `igetkey()` 捅醒（`kill(pid, SIGUSR1)`）；单进程里没有信号可捅，
/// 就退化成轮询。只有**空闲**时才检查，正在敲命令时不会被打断。
async fn read_command_paged<S>(
    conn: &mut Conn<S>,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    userid: &str,
) -> io::Result<ListInput>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut line = Vec::new();
    loop {
        match tokio::time::timeout(Duration::from_millis(200), conn.read_byte()).await {
            Ok(Ok(Some(byte))) => match byte {
                b'q' | b'Q' if line.is_empty() => return Ok(ListInput::Line(vec![b'q'])),
                b'p' | b'P' if line.is_empty() => return Ok(ListInput::Line(vec![b'p'])),
                b'W' if line.is_empty() => return Ok(ListInput::Line(vec![b'W'])),
                // 小写 `w` = 环顾四方，原版也是单键。
                b'w' if line.is_empty() => return Ok(ListInput::Line(vec![b'w'])),
                // 使用者列表的开关类键：`c` 好友模式、`a` 排序，都是单键。
                b'c' if line.is_empty() => return Ok(ListInput::Line(vec![b'c'])),
                b'a' if line.is_empty() => return Ok(ListInput::Line(vec![b'a'])),
                // `A` = 站务菜单（大写，和列表排序的小写 `a` 区分）。
                b'A' if line.is_empty() => return Ok(ListInput::Line(vec![b'A'])),
                // `/` 向下找、`?` 向上找（`deal_key` 里也是单键）。
                b'/' if line.is_empty() => return Ok(ListInput::Line(vec![b'/'])),
                b'?' if line.is_empty() => return Ok(ListInput::Line(vec![b'?'])),
                b'\r' | b'\n' => {
                    conn.eat_line_tail();
                    conn.write_str("\r\n").await?;
                    return Ok(ListInput::Line(line));
                }
                0x7f | 0x08 => {
                    if line.pop().is_some() {
                        conn.write_str("\x08 \x08").await?;
                    }
                }
                other => {
                    line.push(other);
                    conn.write_bytes(&[other]).await?;
                    conn.stream.flush().await?;
                }
            },
            Ok(Ok(None)) => return Ok(ListInput::Eof),
            Ok(Err(error)) => return Err(error),
            Err(_) => {
                let mut guard = talks.lock().await;
                if guard.kicked(userid) {
                    return Ok(ListInput::Kicked);
                }
                if let Some(page) = guard.pending(userid).cloned() {
                    return Ok(ListInput::Page(page));
                }
                // 全站广播（`wall`）：原版是直接往 tty 印一行，这里也印一行，
                // 只是在空闲轮询点上印，不打断正在敲的命令。
                let walls = guard.take_walls();
                drop(guard);
                for body in walls {
                    let line = format!("\r\n\x1b[1;33m※ {body}\x1b[m\r\n");
                    conn.write_str(&line).await?;
                }
            }
        }
    }
}

/// `printdash()`：79 个 `=`，把一行提示居中摆进去，两侧各留一个空格。
///
/// 原版按**字节**算（GBK 中文 2 字节），这里按 **cell** 算（中文 2 列），
/// 80 列下字节和列对中文是一致的。
fn dash_line(mesg: &str, cols: usize) -> String {
    let width = cols.max(2) - 1;
    let text_width = cell_width(mesg);
    if text_width + 2 > width {
        return "=".repeat(width);
    }
    let start = cols / 2 - text_width / 2;
    let lead = start.saturating_sub(1);
    let tail = width.saturating_sub(lead + 1 + text_width + 1);
    format!("{} {} {}", "=".repeat(lead), mesg, "=".repeat(tail))
}

/// 只重画一行（对聊里用：整屏重绘会把对方刚说的话闪掉）。
async fn put_row<S>(conn: &mut Conn<S>, row: usize, text: &str) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let fitted = fit_cells(text, conn.cols);
    conn.write_str(&format!("\x1b[{};1H\x1b[K{}", row + 1, fitted))
        .await
}

/// 呼叫一个人（`ttt_talk()`）：问代号 → 查在线 → 等应答。
async fn start_talk<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if user.guest {
        conn.draw(std::slice::from_ref(&text.talk_guest)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    conn.draw(std::slice::from_ref(&text.talk_ask)).await?;
    let Some(input) = conn.read_line(true).await? else {
        return Ok(());
    };
    let to = String::from_utf8_lossy(&trim(&input)).into_owned();
    if to.is_empty() {
        return Ok(());
    }
    // 帐号得真实存在（原版 `getuser()`）。
    let exists = PasswdFile::open(site.root().join(".PASSWDS"))
        .ok()
        .and_then(|file| find_user(&file, to.as_bytes()).map(|_| ()))
        .is_some();
    if !exists {
        conn.draw(std::slice::from_ref(&text.talk_offline)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    // `canmsg()`/`isreject()`：黑名单命中就别去打扰对方了。
    if ryst_records::overrides::reject_between(site.root(), user.userid.as_bytes(), to.as_bytes()) {
        conn.draw(std::slice::from_ref(&text.talk_rejected)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let refused = talks.lock().await.ask(&user.userid, &to, now).err();
    if let Some(error) = refused {
        let message = match error {
            ryst_chat::talk::AskError::Myself => text.talk_myself.clone(),
            ryst_chat::talk::AskError::Busy => text.talk_busy.clone(),
            ryst_chat::talk::AskError::Offline => text.talk_offline.clone(),
            ryst_chat::talk::AskError::PagerOff => text.talk_pager_off.clone(),
        };
        conn.draw(&[message]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let calling = text.fill(&text.talk_calling, &[("user", &to)]);
    conn.draw(std::slice::from_ref(&calling)).await?;
    let deadline = now + ryst_chat::talk::PAGE_TIMEOUT;
    loop {
        match tokio::time::timeout(Duration::from_millis(200), conn.read_byte()).await {
            Ok(Ok(Some(0x04 | 0x03))) => {
                talks.lock().await.cancel(&user.userid, &to);
                return Ok(());
            }
            Ok(Ok(Some(_))) => {}
            Ok(Ok(None)) => {
                talks.lock().await.cancel(&user.userid, &to);
                return Ok(());
            }
            Ok(Err(error)) => {
                talks.lock().await.cancel(&user.userid, &to);
                return Err(error);
            }
            Err(_) => {}
        }
        let events = talks.lock().await.take(&user.userid);
        for event in events {
            match event {
                ryst_chat::talk::TalkEvent::Accepted { from, from_nick } => {
                    return talk_loop(conn, text, user, talks, &from, &from_nick).await;
                }
                ryst_chat::talk::TalkEvent::Refused {
                    from,
                    from_nick,
                    reason,
                } => {
                    let who = format!("{from} ({from_nick})");
                    let message =
                        text.fill(&text.talk_refused, &[("user", &who), ("reason", &reason)]);
                    conn.draw(&[message]).await?;
                    let _ = conn.read_byte().await?;
                    return Ok(());
                }
                _ => {}
            }
        }
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        if now >= deadline {
            talks.lock().await.cancel(&user.userid, &to);
            conn.draw(std::slice::from_ref(&text.talk_offline)).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    }
}

/// 有人在呼叫我（`talkreply()`）：一行“正在呼叫你” + 一句“想聊吗”。回车=答应。
async fn answer_page<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    page: &ryst_chat::talk::Page,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let who = format!("{} ({})", page.from, page.from_nick);
    let notice = text.fill(&text.talk_page, &[("user", &page.from)]);
    let ask = text.fill(&text.talk_accept_ask, &[("user", &who)]);
    conn.draw(&[notice, ask]).await?;
    let Some(input) = conn.read_line(true).await? else {
        return Ok(());
    };
    // 原版 `[Y]` 是默认值：回车就答应，只有明确 n 才是拒绝。
    let accept = !matches!(trim(&input).first(), Some(b'n' | b'N'));
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let answered = talks
        .lock()
        .await
        .answer(&user.userid, accept, &text.talk_refuse_reason, now);
    match answered {
        Some(_) if accept => {
            let nick = talks
                .lock()
                .await
                .nick(&page.from)
                .map(str::to_owned)
                .unwrap_or_default();
            talk_loop(conn, text, user, talks, &page.from, &nick).await
        }
        Some(_) => {
            conn.draw(std::slice::from_ref(&text.talk_ended)).await?;
            let _ = conn.read_byte().await?;
            Ok(())
        }
        None => {
            conn.draw(std::slice::from_ref(&text.talk_hangup)).await?;
            let _ = conn.read_byte().await?;
            Ok(())
        }
    }
}

/// 半屏对聊（`do_talk()`）：上半屏自己打的字，中间一条 `=` 分隔带，
/// 下半屏对方说的话，最后一行是提示。Ctrl-D / Ctrl-C 结束。
async fn talk_loop<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    partner: &str,
    partner_nick: &str,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let rows = conn.rows.max(6);
    let mid = (rows - 1) / 2;
    let my_last = mid.saturating_sub(1);
    let its_first = mid + 1;
    let its_last = rows.saturating_sub(2).max(its_first);
    let me = if user.nick.is_empty() {
        user.userid.clone()
    } else {
        format!("{} ({})", user.userid, user.nick)
    };
    let them = if partner_nick.is_empty() {
        partner.to_owned()
    } else {
        format!("{partner} ({partner_nick})")
    };
    let middle = dash_line(
        &text.fill(&text.talk_mid, &[("a", &me), ("b", &them)]),
        conn.cols,
    );
    let mut frame = vec![String::new(); rows];
    frame[mid] = middle;
    frame[rows - 1] = text.talk_hint.clone();
    conn.draw(&frame).await?;

    let mut mine = String::new();
    let mut my_row = 0usize;
    let mut its_row = its_first;
    let mut ended = false;
    loop {
        match tokio::time::timeout(Duration::from_millis(200), conn.read_byte()).await {
            Ok(Ok(Some(byte))) => match byte {
                0x04 | 0x03 => break,
                b'\r' | b'\n' => {
                    conn.eat_line_tail();
                    if !mine.is_empty() {
                        talks.lock().await.say(&user.userid, &mine);
                    }
                    mine.clear();
                    my_row = if my_row >= my_last { 0 } else { my_row + 1 };
                    put_row(conn, my_row, "").await?;
                }
                0x7f | 0x08 => {
                    mine.pop();
                    put_row(conn, my_row, &mine).await?;
                }
                0x1b => {
                    let _ = read_escape(conn).await?;
                }
                other => {
                    if let Input::Key(ryst_edit::Key::Char(ch)) = read_char(conn, other).await?
                        && cell_width(&mine) + ryst_tui::cell_width(&ch.to_string()) <= conn.cols
                    {
                        mine.push(ch);
                        put_row(conn, my_row, &mine).await?;
                    }
                }
            },
            Ok(Ok(None)) => break,
            Ok(Err(error)) => {
                talks.lock().await.hangup(&user.userid);
                return Err(error);
            }
            Err(_) => {}
        }

        let events = talks.lock().await.take(&user.userid);
        for event in events {
            match event {
                ryst_chat::talk::TalkEvent::Line(line) => {
                    put_row(conn, its_row, &line).await?;
                    its_row = if its_row >= its_last {
                        its_first
                    } else {
                        its_row + 1
                    };
                }
                ryst_chat::talk::TalkEvent::Hangup => ended = true,
                _ => {}
            }
        }
        if ended {
            put_row(conn, rows - 1, &text.talk_hangup).await?;
            let _ = conn.read_byte().await?;
            break;
        }
    }
    talks.lock().await.hangup(&user.userid);
    Ok(())
}

/// 使用者列表的排序方式（`list.c` 的 `sortmode` / `cmpuinfo()`）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum SortMode {
    /// 按 `userid`（`sortmode == 0`）。
    Id,
    /// 按来源 IP（`sortmode == 2`）。
    Ip,
    /// 按动态（`sortmode == 3`）。
    Mode,
}

impl SortMode {
    /// `a` / Tab 轮换：`0 → 1 → 2 → 3 → 0`，`1`（字母）与 `0` 都是按 `userid`，
    /// 所以这里只保留三个有区别的档位。
    fn next(self) -> Self {
        match self {
            Self::Id => Self::Ip,
            Self::Ip => Self::Mode,
            Self::Mode => Self::Id,
        }
    }
}

/// 「环顾四方」使用者列表（`list.c` 的 `show_userlist()` / `do_userlist()` / `choose()`）。
///
/// 数据源是进程内在线表 [`ryst_chat::talk::Talks`]（原版 `utmpshm` 的等价物）。
/// 键位按 `choose()` 的模型来：屏幕上方是列表，**当前选中行**由数字决定（原版是光标
/// `num`，这里没有光标，就用“数字 + 回车”选），然后 `k`/`o`/`d` 作用在选中行上。
///
/// 返回 `Ok(true)` 表示自己已经被站务踢出，调用方要结束整个会话。
async fn user_list<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    idle_timeout: u64,
) -> io::Result<bool>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut page = 0usize;
    let mut selected: Option<usize> = None;
    let mut friend_only = false;
    let mut sort = SortMode::Id;
    let mut notice = String::new();
    let is_sysop = ryst_admin::Perms::new(user.userlevel).sysop();
    loop {
        // 自己现在在看列表。
        {
            let now = time::OffsetDateTime::now_utc().unix_timestamp();
            talks
                .lock()
                .await
                .touch(&user.userid, ryst_chat::mode::LUSERS, now);
        }
        // `list.c:998-1009`：进列表先扫一遍在线表，超过 `IDLE_TIMEOUT` 的踢掉
        // （原版 `ext_idle` 时按 ×3 算，这里统一用 `config.idle_timeout`）。
        // `PERM_NOTIMEOUT`（站务）豁免——原版 utmp 里有 `userlevel`，Ryst 的 Peer 没有，
        // 就按 `.PASSWDS` 现查，只查命中的那几个，代价可以忽略。
        if idle_timeout > 0 {
            let now = time::OffsetDateTime::now_utc().unix_timestamp();
            let limit = i64::try_from(idle_timeout).unwrap_or(i64::MAX);
            let stale: Vec<String> = {
                let table = talks.lock().await;
                table
                    .online_peers()
                    .into_iter()
                    .filter(|peer| peer.userid != user.userid)
                    .filter(|peer| now.saturating_sub(peer.lasttime) > limit)
                    .map(|peer| peer.userid)
                    .collect()
            };
            if !stale.is_empty() {
                let passwd = PasswdFile::open(site.root().join(".PASSWDS")).ok();
                let mut table = talks.lock().await;
                for id in stale {
                    let exempt = passwd.as_ref().is_some_and(|file| {
                        find_user(file, id.as_bytes())
                            .and_then(|index| file.get(index).ok())
                            .is_some_and(|record| {
                                record.userlevel & ryst_admin::perms::PERM_NOTIMEOUT != 0
                            })
                    });
                    if !exempt {
                        table.kick(&id);
                    }
                }
            }
        }
        // 好友名单每次进来读一次：`friends` 是磁盘契约，别缓存。
        let friends =
            ryst_records::overrides::open_home_file(site.root(), user.userid.as_bytes(), "friends");
        let mut peers = talks.lock().await.online_peers();
        if friend_only {
            peers.retain(|peer| {
                friends
                    .as_ref()
                    .is_some_and(|file| file.contains(peer.userid.as_bytes()))
            });
        }
        match sort {
            SortMode::Id => peers.sort_by(|a, b| a.userid.cmp(&b.userid)),
            SortMode::Ip => peers.sort_by(|a, b| a.from.cmp(&b.from).then(a.userid.cmp(&b.userid))),
            SortMode::Mode => {
                peers.sort_by(|a, b| a.mode.cmp(&b.mode).then(a.userid.cmp(&b.userid)))
            }
        }
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        // 原版 `BBS_PAGESIZE` 是 `t_lines - 4`：标题、空行、列标题、提示行各占一行。
        let per_page = conn.rows.saturating_sub(4).max(1);
        let pages = peers.len().div_ceil(per_page).max(1);
        if page >= pages {
            page = pages - 1;
        }
        if let Some(index) = selected {
            if index >= peers.len() {
                selected = None;
            } else {
                page = index / per_page;
            }
        }

        let mut lines: Vec<String> = Vec::with_capacity(per_page + 4);
        lines.push(text.userlist_title.clone());
        lines.push(String::new());
        lines.push(ryst_tui::ytht::user_header_styled_of(
            &ryst_tui::ytht::user_header_of(
                &text.userlist_col_index,
                &text.userlist_col_userid,
                &text.userlist_col_nick,
                &text.userlist_col_from,
                &text.userlist_col_mode,
                &text.userlist_col_idle,
            ),
        ));
        for (offset, peer) in peers
            .iter()
            .skip(page * per_page)
            .take(per_page)
            .enumerate()
        {
            let index = page * per_page + offset;
            let friend = friends
                .as_ref()
                .is_some_and(|file| file.contains(peer.userid.as_bytes()));
            let pager_bits = talks.lock().await.pager(&peer.userid);
            // `pagerchar()` / `msgchar()`：全开是空格，好友才有 `O`，否则 `*`。
            let pager = if pager_bits & ryst_chat::talk::ALL_PAGER != 0 {
                ' '
            } else if friend {
                'O'
            } else {
                '*'
            };
            let msg = if pager_bits & ryst_chat::talk::ALLMSG_PAGER != 0 {
                ' '
            } else if friend {
                'O'
            } else {
                '*'
            };
            let mode = text.mode_text(ryst_chat::mode::type_id(peer.mode));
            let row = ryst_tui::ytht::UserRow {
                index: index + 1,
                userid: &peer.userid,
                nick: &peer.nick,
                from: &peer.from,
                friend,
                pager,
                msg,
                mode: &mode,
                mode_color: ryst_chat::mode::color(peer.mode),
                idle: &idle_text(now - peer.lasttime),
            }
            .render_styled();
            // 选中标记画在第 0 列：原版在那儿画 `>`（`move(3 + num - page, 0)`）。
            if selected == Some(index) {
                let mut marked: String = ">".to_owned();
                marked.push_str(&row[1..]);
                lines.push(marked);
            } else {
                lines.push(row);
            }
        }
        if peers.is_empty() {
            lines.push(if friend_only {
                text.userlist_friend_empty.clone()
            } else {
                text.userlist_empty.clone()
            });
        }
        while lines.len() < conn.rows.saturating_sub(1) {
            lines.push(String::new());
        }
        let hint = if notice.is_empty() {
            text.fill(
                &text.userlist_hint,
                &[
                    ("page", &(page + 1).to_string()),
                    ("pages", &pages.to_string()),
                ],
            )
        } else {
            notice.clone()
        };
        lines.push(ryst_tui::sgr::paint(ryst_tui::sgr::KEY, &hint));
        conn.draw(&lines).await?;
        notice.clear();

        let line = match read_command_paged(conn, talks, &user.userid).await? {
            ListInput::Eof => return Ok(false),
            ListInput::Kicked => {
                conn.draw(std::slice::from_ref(&text.kicked_out)).await?;
                let _ = conn.read_byte().await?;
                return Ok(true);
            }
            ListInput::Line(line) => line,
            ListInput::Page(page) => {
                answer_page(conn, text, user, talks, &page).await?;
                continue;
            }
        };
        let input = trim(&line);
        let entry = String::from_utf8_lossy(&input).into_owned();
        match entry.as_str() {
            "q" | "Q" => return Ok(false),
            "" => {
                page = (page + 1) % pages;
                continue;
            }
            "c" | "C" => {
                friend_only = !friend_only;
                selected = None;
                page = 0;
                continue;
            }
            "a" | "A" => {
                sort = sort.next();
                selected = None;
                page = 0;
                continue;
            }
            "/" | "?" => {
                if let Some(index) = search_online(conn, text, talks, &entry == "?").await? {
                    selected = Some(index);
                    // 找到的人可能在别的页：`selected` 会在下一轮把页翻过去。
                    let peer = {
                        let talks = talks.lock().await;
                        talks.online_peers()
                    };
                    let _ = peer;
                } else {
                    notice = text.userlist_search_none.clone();
                }
                continue;
            }
            "k" | "K" => {
                let Some(index) = selected else {
                    notice = text.userlist_no_select.clone();
                    continue;
                };
                let Some(peer) = online_at(talks, index).await else {
                    selected = None;
                    continue;
                };
                if peer.userid == user.userid {
                    notice = text.userlist_kick_self.clone();
                    continue;
                }
                if !is_sysop {
                    notice = text.userlist_kick_denied.clone();
                    continue;
                }
                let ask = text.fill(&text.userlist_kick_ask, &[("user", &peer.userid)]);
                if !confirm(conn, text, &ask).await? {
                    continue;
                }
                let done = talks.lock().await.kick(&peer.userid);
                notice = text.fill(
                    if done {
                        &text.userlist_kick_done
                    } else {
                        &text.userlist_kick_failed
                    },
                    &[("user", &peer.userid)],
                );
                selected = None;
                continue;
            }
            "o" | "O" | "d" | "D" => {
                let Some(index) = selected else {
                    notice = text.userlist_no_select.clone();
                    continue;
                };
                let Some(peer) = online_at(talks, index).await else {
                    selected = None;
                    continue;
                };
                if user.guest {
                    notice = text.userlist_guest_denied.clone();
                    continue;
                }
                let adding = entry.eq_ignore_ascii_case("o");
                let ask = text.fill(
                    if adding {
                        &text.userlist_friend_add_ask
                    } else {
                        &text.userlist_friend_del_ask
                    },
                    &[("user", &peer.userid)],
                );
                if !confirm(conn, text, &ask).await? {
                    continue;
                }
                match toggle_friend(site.root(), user.userid.as_bytes(), &peer.userid, adding) {
                    Ok(true) => {
                        notice = text.fill(
                            if adding {
                                &text.userlist_friend_add_done
                            } else {
                                &text.userlist_friend_del_done
                            },
                            &[("user", &peer.userid)],
                        );
                    }
                    Ok(false) => {
                        notice = text.fill(
                            if adding {
                                &text.userlist_friend_add_already
                            } else {
                                &text.userlist_friend_del_none
                            },
                            &[("user", &peer.userid)],
                        );
                    }
                    Err(error) => {
                        notice = text.fill(&text.site_error, &[("error", &error)]);
                    }
                }
                continue;
            }
            _ => {}
        }
        // 数字：选中那一行（`choose()` 的 `number` 缓冲）。
        if let Ok(number) = entry.parse::<usize>() {
            if number >= 1 && number <= peers.len() {
                selected = Some(number - 1);
            } else {
                notice = text.userlist_no_select.clone();
            }
        }
    }
}

/// 在线表里第 `index` 个（按 `userid` 排序，和列表默认顺序一致）。
async fn online_at(
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    index: usize,
) -> Option<ryst_chat::talk::Peer> {
    talks.lock().await.online_peers().into_iter().nth(index)
}

/// `UseronlineSearch()`：问方式（A/B/C）与关键词，返回在**默认顺序**里的下标。
async fn search_online<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
    backward: bool,
) -> io::Result<Option<usize>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.userlist_search_way))
        .await?;
    conn.write_str("> ").await?;
    let Some(way) = conn.read_line(true).await? else {
        return Ok(None);
    };
    conn.write_str("\r\n").await?;
    let way = String::from_utf8_lossy(&trim(&way)).to_uppercase();
    let prompt = match way.as_str() {
        "B" => &text.userlist_search_nick,
        "C" => &text.userlist_search_ip,
        _ => &text.userlist_search_id,
    };
    conn.write_str(prompt).await?;
    let Some(query) = conn.read_line(true).await? else {
        return Ok(None);
    };
    conn.write_str("\r\n").await?;
    let query = String::from_utf8_lossy(&trim(&query)).to_lowercase();
    if query.is_empty() {
        return Ok(None);
    }
    let peers = talks.lock().await.online_peers();
    let hit = |peer: &ryst_chat::talk::Peer| match way.as_str() {
        "B" => peer.nick.to_lowercase().contains(&query),
        "C" => peer.from.to_lowercase().contains(&query),
        _ => peer.userid.to_lowercase().contains(&query),
    };
    if backward {
        peers.iter().rposition(hit)
    } else {
        peers.iter().position(hit)
    }
    .map(Some)
    .map_or(Ok(None), Ok)
}

/// `askyn()`：回车＝是，`n`＝否。
async fn confirm<S>(conn: &mut Conn<S>, text: &SessionText, question: &str) -> io::Result<bool>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let line = format!("{question}{}", text.ask_yn);
    conn.draw(&[line]).await?;
    let Some(answer) = conn.read_line(true).await? else {
        return Ok(false);
    };
    conn.write_str("\r\n").await?;
    let answer = trim(&answer);
    Ok(!answer.eq_ignore_ascii_case(b"n"))
}

/// `addtooverride()` / `deleteoverride()`：改 `home/<X>/<id>/friends`。
///
/// 返回 `Ok(true)` 表示真的改了，`Ok(false)` 表示本来就在/本来就不在。
fn toggle_friend(
    root: &std::path::Path,
    me: &[u8],
    them: &str,
    adding: bool,
) -> Result<bool, String> {
    let path = ryst_records::overrides::home_file(root, me, "friends");
    if !path.exists() {
        if !adding {
            return Ok(false);
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&path, []).map_err(|error| error.to_string())?;
    }
    let mut file =
        ryst_records::overrides::OverrideFile::open(&path).map_err(|error| error.to_string())?;
    let changed = if adding {
        file.add(them.as_bytes())
    } else {
        file.remove(them.as_bytes())
    };
    if changed {
        file.save().map_err(|error| error.to_string())?;
    }
    Ok(changed)
}

/// `idle_str()`：超过一小时 `h:mm`，超过一分钟 `m`，否则三个空格。
fn idle_text(diff: i64) -> String {
    if diff < 0 {
        return "   ".to_owned();
    }
    let hours = diff / 3600;
    let minutes = (diff / 60) % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}")
    } else if minutes > 0 {
        minutes.to_string()
    } else {
        "   ".to_owned()
    }
}

/// 投票箱列表读到的一个键：单键命令或不带命令的整行（箱号）。
enum VoteKey {
    /// 未输入任何字符时按下的命令字母。
    Key(u8),
    /// 攒到回车为止的一行。
    Line(String),
}

/// 投票箱列表（`vote.c` 的 `voteexp()` + `printvote()` + `vote_key()`）。
///
/// 版式照原版两张表：
///
/// - 表头 `\033[1;44m编号 开启投票箱者 开启日 %-37s   类别 天数 人数\033[m`
/// - 数据 `" %s%3d %-12.12s %-6.6s %-37.37s %c %-4.4s %3d  %4d"，未投票前置
///   `\033[1m`（高亮度＝还没投）
///
/// 按键照 `vote_key()`：数字进箱投票（原版是光标选中后 `v`/回车）、
/// `R` 看结果、`o` 结束并开票、`d` 强制关箱、`h` 帮助，`q`/`e` 离开。
async fn vote_list<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    info: &SiteInfo,
    board: &str,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // 目录还不存在时：版主可以现建（第一次开箱），其他人只能看一句"没有投票"。
    let Some(dir) = ryst_records::vote::VoteDir::open(site.root(), board).or_else(|| {
        can_maintain_vote(site, user, board)
            .then(|| ryst_records::vote::VoteDir::create(site.root(), board))
            .flatten()
    }) else {
        conn.draw(std::slice::from_ref(&text.vote_none)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    // 空列表也留在循环里：版主要能按 `a` 开第一个箱（原版 `vote_key` 空屏同样可 `a`）。
    loop {
        // 每轮重读：开票/关箱会改 `control`，票数也会变。
        let boxes = dir.boxes().unwrap_or_default();
        if boxes.is_empty() && !can_maintain_vote(site, user, board) {
            // 非版主看到的就是原版那句"没有投票举行"（空屏也没别的事可做）。
            conn.draw(std::slice::from_ref(&text.vote_none)).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
        let rows = conn.rows.saturating_sub(4).max(1);
        let pages = boxes.len().div_ceil(rows).max(1);
        let mut lines = vec![text.vote_title.clone(), ytht::paint_vote_header()];
        if boxes.is_empty() {
            lines.push(text.vote_list_empty.clone());
        }
        for (offset, bal) in boxes.iter().enumerate().take(rows) {
            let index = offset + 1;
            let kind = ryst_records::vote::VoteKind::from_byte(bal.kind)
                .map_or("????", ryst_records::vote::VoteKind::short_name);
            let date = vote_date(bal.opendate);
            let voted = dir
                .has_voted(bal.opendate, user.userid.as_bytes())
                .unwrap_or(false);
            let count = dir.flags(bal.opendate).map_or(0, |flags| flags.len());
            lines.push(ytht::vote_row(
                index,
                &String::from_utf8_lossy(bal.userid.as_bytes()),
                &date,
                &ryst_board::decode_gbk(bal.title.as_bytes()),
                bal.is_open(),
                kind,
                bal.maxdays,
                count,
                !voted,
            ));
        }
        lines.push(text.vote_hint.clone());
        conn.draw(&lines).await?;
        let Some(key) = conn.read_vote_key().await? else {
            return Ok(());
        };
        match key {
            VoteKey::Key(b'q' | b'Q' | b'e' | b'E') => return Ok(()),
            VoteKey::Key(b'h' | b'H') => {
                conn.draw_wrapped(std::slice::from_ref(&text.vote_help))
                    .await?;
                let _ = conn.read_byte().await?;
            }
            VoteKey::Key(b'R') => {
                vote_results_view(conn, site, text, board).await?;
            }
            VoteKey::Key(b'a' | b'A') => {
                vote_maintain_flow(conn, site, text, user, board).await?;
            }
            VoteKey::Key(b'o' | b'O') => {
                if !can_maintain_vote(site, user, board) {
                    conn.draw_wrapped(std::slice::from_ref(&text.vote_not_bm))
                        .await?;
                    let _ = conn.read_byte().await?;
                    continue;
                }
                let Some(index) = pick_vote_box(conn, text, &boxes).await? else {
                    continue;
                };
                let bal = &boxes[index];
                let question = text.fill(
                    &text.vote_tally_confirm,
                    &[("title", &ryst_board::decode_gbk(bal.title.as_bytes()))],
                );
                if !confirm(conn, text, &question).await? {
                    continue;
                }
                match tally_box(&dir, bal, site, info) {
                    Ok(()) => {
                        conn.draw_wrapped(&[text.fill(
                            &text.vote_tally_done,
                            &[("count", &dir.boxes().map_or(0, |b| b.len()).to_string())],
                        )])
                        .await?;
                    }
                    Err(error) => {
                        conn.draw_wrapped(&[text.fill(&text.vote_op_failed, &[("error", &error)])])
                            .await?;
                    }
                }
                let _ = conn.read_byte().await?;
                // 开完票箱列表可能就空了，回到循环开头重读 `control`。
            }
            VoteKey::Key(b'd' | b'D') => {
                if !can_maintain_vote(site, user, board) {
                    conn.draw_wrapped(std::slice::from_ref(&text.vote_not_bm))
                        .await?;
                    let _ = conn.read_byte().await?;
                    continue;
                }
                let Some(index) = pick_vote_box(conn, text, &boxes).await? else {
                    continue;
                };
                let bal = &boxes[index];
                let question = text.fill(
                    &text.vote_close_confirm,
                    &[("title", &ryst_board::decode_gbk(bal.title.as_bytes()))],
                );
                if !confirm(conn, text, &question).await? {
                    continue;
                }
                match dir.remove_box(bal.opendate) {
                    Ok(left) => {
                        conn.draw_wrapped(&[
                            text.fill(&text.vote_close_done, &[("count", &left.to_string())])
                        ])
                        .await?;
                    }
                    Err(error) => {
                        conn.draw_wrapped(&[
                            text.fill(&text.vote_op_failed, &[("error", &error.to_string())])
                        ])
                        .await?;
                    }
                }
                let _ = conn.read_byte().await?;
            }
            VoteKey::Line(entry) => {
                let entry = entry.trim().to_owned();
                if entry.is_empty() {
                    // 只有一页时 `回车` 也当离开（原版 `choose` 的行为）。
                    if pages <= 1 {
                        return Ok(());
                    }
                    continue;
                }
                if let Ok(number) = entry.parse::<usize>() {
                    if (1..=boxes.len()).contains(&number) {
                        user_vote(conn, site, text, user, &dir, &boxes[number - 1]).await?;
                        continue;
                    }
                }
            }
            VoteKey::Key(_) => {}
        }
    }
}

/// `vote/<board>` 的目录名就是版面名（`.validlist` 按它拼）。
fn board_name(path: &std::path::Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
}

/// `invalid_voteIP()`：来源 IP 出现在 `etc/untrust`、`etc/untrust.bbsfulllist`、
/// `etc/bbsnetA.ini`、`etc/bbsnet.ini` 任一个里就算"从穿梭站连来"。
///
/// 原版是 `memmem` 子串匹配，但要求命中处前后都不是数字（`isdigit`）——
/// 否则 `10.0.0.1` 会命中 `110.0.0.10`。这里照抄。
fn invalid_vote_ip(root: &std::path::Path, ip: &str) -> bool {
    if ip.is_empty() {
        return false;
    }
    const FILES: [&str; 4] = [
        "etc/untrust",
        "etc/untrust.bbsfulllist",
        "etc/bbsnetA.ini",
        "etc/bbsnet.ini",
    ];
    let needle = ip.as_bytes();
    FILES.iter().any(|name| {
        let Ok(bytes) = std::fs::read(root.join(name)) else {
            return false;
        };
        let mut start = 0;
        while let Some(found) = find_bytes(&bytes[start..], needle) {
            let at = start + found;
            let before_ok = at == 0 || !bytes[at - 1].is_ascii_digit();
            let after = at + needle.len();
            let after_ok = after >= bytes.len() || !bytes[after].is_ascii_digit();
            if before_ok && after_ok {
                return true;
            }
            start = at + 1;
        }
        false
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// 版主（或站长）才能开票/关箱（原版 `IScurrBM` / `PERM_OVOTE`）。
fn can_maintain_vote(site: &Site, user: &SessionUser, board: &str) -> bool {
    if user.guest {
        return false;
    }
    if ryst_admin::Perms::new(user.userlevel).sysop() {
        return true;
    }
    site.boards()
        .unwrap_or_default()
        .into_iter()
        .find(|header| String::from_utf8_lossy(header.name()).eq_ignore_ascii_case(board))
        .is_some_and(|header| ryst_admin::board_master_of(&header, &user.userid))
}

/// 让用户挑一个投票箱（原版靠光标，这里问编号）。
async fn pick_vote_box<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    boxes: &[ryst_records::vote::VoteBal],
) -> io::Result<Option<usize>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw_wrapped(std::slice::from_ref(&text.vote_pick_box))
        .await?;
    let line = conn.read_line(true).await?;
    let Some(line) = line else {
        return Ok(None);
    };
    let entry = String::from_utf8_lossy(&trim(&line)).into_owned();
    Ok(entry
        .parse::<usize>()
        .ok()
        .filter(|number| (1..=boxes.len()).contains(number))
        .map(|number| number - 1))
}

/// 结果页（`vote.c` 的 `vote_results()`：`ansimore("vote/<board>/results")`）。
async fn vote_results_view<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    board: &str,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(bytes) =
        ryst_records::vote::VoteDir::open(site.root(), board).and_then(|dir| dir.results())
    else {
        conn.draw(std::slice::from_ref(&text.vote_results_none))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    let content = ryst_board::decode_gbk(&bytes);
    let all: Vec<&str> = content.lines().collect();
    let page = conn.rows.saturating_sub(1).max(1);
    for chunk in all.chunks(page) {
        let lines: Vec<String> = chunk.iter().map(|line| (*line).to_owned()).collect();
        conn.draw(&lines).await?;
        let _ = conn.read_byte().await?;
    }
    Ok(())
}

/// 结束并开票（`vote.c` 的 `mk_result()`，不含"自动发帖到版面"）。
///
/// 原版开完票会给版面发三篇公告帖（结果／参与情况／按 IP 排序的参与情况），
/// 这里只落 `results`/`log`/`slog` 三个文件：发帖要动 `.DIR` 索引，属于
/// `ryst-migrate`/发帖链路那一批的事，记在 `docs/records/vote.md`。
fn tally_box(
    dir: &ryst_records::vote::VoteDir,
    bal: &ryst_records::vote::VoteBal,
    site: &Site,
    info: &SiteInfo,
) -> Result<(), String> {
    let ballots = dir.flags(bal.opendate).map_err(|e| e.to_string())?;
    let desc = dir.desc_or_empty(bal.opendate);
    let results = tally_results(bal, &ballots, &desc);
    dir.write_results(&results).map_err(|e| e.to_string())?;
    if bal.is_open() {
        let logs = dir.newlog(bal.opendate).map_err(|e| e.to_string())?;
        dir.write_log(&tally_log(&logs, false))
            .map_err(|e| e.to_string())?;
        dir.write_slog(&tally_log(&logs, true))
            .map_err(|e| e.to_string())?;
    }
    dir.remove_box(bal.opendate).map_err(|e| e.to_string())?;
    // 发公告帖放在删箱之后：原版也是先写 results 再 postfile 再 dele_vote，
    // 但我们不删 results，帖子正文直接读文件更省事。
    auto_post_results(site, info, board_name(dir.path()), bal);
    Ok(())
}

/// 结果文件里的类别名（`vote.c` 的 `vote_type[]`）。
///
/// 这几个字是**写进 `results` 的字节**，会被 YTHT 原程序直接 `ansimore` 显示，
/// 所以固定中文、不走 Fluent：它不是界面文案，是磁盘格式的一部分
/// （见 `docs/records/vote.md` 的"写入规则"）。
const RESULT_KINDS: [&str; 5] = ["是非", "单选", "复选", "数字", "问答"];

/// 转 GBK 并截到 `width` 字节以内，**不切断双字节字**。
fn gbk_fixed(text: &str, width: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let piece = gbk_lossy(ch.encode_utf8(&mut buf));
        if out.len() + piece.len() > width {
            break;
        }
        out.extend_from_slice(&piece);
    }
    out
}

/// 按 GBK 字节宽度右侧补空格（C 的 `%-40s`，宽度按字节不是按字）。
fn pad_gbk(text: &str, width: usize) -> Vec<u8> {
    let mut bytes = ryst_board::post::encode_gbk(text).unwrap_or_else(|_| text.as_bytes().to_vec());
    if bytes.len() < width {
        bytes.resize(width, b' ');
    }
    bytes
}

/// 统计一个投票箱并生成 `results` 的内容（`mk_result()` 的前半段）。
///
/// 结构与原版逐行对应：`⊙ 投票开启于/主题/可投票数/票选题目描述` + 描述原文 +
/// `** 投票结果:` + 每项 `(A) 选项   N 票  约占 xx%▓▓▓` + 总人数/总票数 +
/// `┤使用者建议或意见├` 横条 + 各人建议（非问答类叫"建议"，问答类叫"作答"）。
fn tally_results(
    bal: &ryst_records::vote::VoteBal,
    ballots: &[ryst_records::vote::Ballot],
    desc: &[u8],
) -> Vec<u8> {
    use ryst_records::vote::VoteKind;
    let kind = VoteKind::from_byte(bal.kind).unwrap_or(VoteKind::YesNo);
    // `result[0..32]` 每项票数、`result[31]` 数值投票的总和、`result[32]` 总人数。
    let mut result = [0u32; 33];
    let mut advice: Vec<u8> = Vec::new();
    for ballot in ballots {
        if ballot.msg[0][0] != 0 {
            let uid = String::from_utf8_lossy(&trim(ballot.uid.as_bytes())).into_owned();
            let head = if kind == VoteKind::Asking {
                format!("{uid} 的作答如下：\n")
            } else {
                format!("{uid} 的建议如下：\n")
            };
            advice.extend_from_slice(&rstyb("\x1b[1m"));
            advice.extend_from_slice(&gbk_lossy(&head));
            advice.extend_from_slice(&rstyb("\x1b[m"));
            for line in &ballot.msg {
                advice.extend_from_slice(
                    &line[..line.iter().position(|b| *b == 0).unwrap_or(line.len())],
                );
                advice.push(b'\n');
            }
        }
        result[32] += 1;
        if kind == VoteKind::Asking {
            continue;
        }
        if kind == VoteKind::Value {
            result[31] = result[31].saturating_add(ballot.voted);
            let bucket =
                (u64::from(ballot.voted) * 10) / (u64::try_from(bal.maxtkt).unwrap_or(0) + 1);
            let bucket = usize::try_from(bucket).unwrap_or(31).min(9);
            result[bucket] += 1;
        } else {
            for (index, slot) in result.iter_mut().enumerate().take(32) {
                if (ballot.voted >> index) & 1 != 0 {
                    *slot += 1;
                }
            }
        }
    }
    let bold = |s: &str| format!("\x1b[1m{s}\x1b[m");
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&gbk_lossy(&format!(
        "\x1b[1;44;36m——————————————┤使用者{}├——————————————\x1b[m\n\n\n",
        if kind == VoteKind::Asking {
            "此次的作答"
        } else {
            "建议或意见"
        }
    )));
    out.extend_from_slice(&gbk_lossy(&format!(
        "⊙ 投票开启于：{}  类别：{}\n",
        bold(&ctime24(bal.opendate)),
        bold(RESULT_KINDS[usize::from(kind.to_byte() - 1)])
    )));
    out.extend_from_slice(&gbk_lossy(&format!(
        "⊙ 主题：{}\n",
        bold(&ryst_board::decode_gbk(bal.title.as_bytes()))
    )));
    match kind {
        VoteKind::Value => out.extend_from_slice(&gbk_lossy(&format!(
            "⊙ 此次投票的值不可超过：{}\n\n",
            bold(&bal.maxtkt.to_string())
        ))),
        VoteKind::Multi => out.extend_from_slice(&gbk_lossy(&format!(
            "⊙ 此次投票的可投票数：{}\n\n",
            bold(&bal.maxtkt.to_string())
        ))),
        _ => {}
    }
    out.extend_from_slice(&gbk_lossy("⊙ 票选题目描述：\n\n"));
    out.extend_from_slice(desc);
    if !desc.ends_with(b"\n") && !desc.is_empty() {
        out.push(b'\n');
    }
    out.extend_from_slice(&gbk_lossy("\n** 投票结果:\n\n"));
    let total = match kind {
        VoteKind::Value | VoteKind::Asking => result[32],
        _ => {
            let sum: u32 = result[..usize::try_from(bal.totalitems).unwrap_or(0).min(32)]
                .iter()
                .sum();
            sum
        }
    };
    let denominator = total.max(1);
    match kind {
        VoteKind::Value => {
            let max = i64::from(bal.maxtkt);
            for i in 0..10i64 {
                let from = (i * max) / 10 + i64::from(i != 0);
                let to = ((i + 1) * max) / 10;
                let count = result[usize::try_from(i).unwrap_or(0)];
                let percent = (f64::from(count) * 100.0 / f64::from(denominator) + 0.5) as u32;
                out.extend_from_slice(&gbk_lossy(&format!(
                    "{} 到 {} 之间有 {} 票  约占 ",
                    bold(&format!("{from:4}")),
                    bold(&format!("{to:4}")),
                    bold(&format!("{count:4}"))
                )));
                out.extend_from_slice(&gbk_lossy(&format!("{percent:3}%")));
                out.extend_from_slice(&bar(percent, usize::try_from(i).unwrap_or(0)));
            }
            out.extend_from_slice(&gbk_lossy(&format!(
                "此次投票结果平均值是: {}\n",
                bold(&(result[31] / denominator).to_string())
            )));
        }
        VoteKind::Asking => {}
        _ => {
            let items = bal.item_list();
            for (index, item) in items.iter().enumerate() {
                let count = result[index];
                let percent = count * 100 / denominator;
                let mut line = Vec::new();
                line.extend_from_slice(&gbk_lossy(&format!(
                    "({}) ",
                    char::from(b'A' + index as u8)
                )));
                line.extend_from_slice(&pad_gbk(&ryst_board::decode_gbk(item), 40));
                line.extend_from_slice(&gbk_lossy(&format!("  {count:4} 票  约占 {percent:3}%")));
                out.extend_from_slice(&line);
                out.extend_from_slice(&bar(percent, index));
            }
        }
    }
    out.extend_from_slice(&gbk_lossy(&format!(
        "\n投票总人数 = {} 人\n",
        bold(&result[32].to_string())
    )));
    out.extend_from_slice(&gbk_lossy(&format!(
        "投票总票数 ={} 票\n\n",
        bold(&format!(" {}", total))
    )));
    out.extend_from_slice(&gbk_lossy(&format!(
        "\x1b[1;44;36m——————————————┤使用者{}├——————————————\x1b[m\n\n\n",
        if kind == VoteKind::Asking {
            "此次的作答"
        } else {
            "建议或意见"
        }
    )));
    out.extend_from_slice(&advice);
    out
}

/// 百分比色块（原版 `blk[]` 那套半格字符 + `\033[3Nm` 七色循环）。
fn bar(percent: u32, index: usize) -> Vec<u8> {
    const BLK: [&str; 9] = ["█", "▉", "▊", "▋", "▌", "▍", "▎", "▏", " "];
    let mut out = gbk_lossy(&format!("\x1b[3{}m", 1 + index % 7));
    for _ in 0..percent / 16 {
        out.extend_from_slice(&gbk_lossy(BLK[0]));
    }
    out.extend_from_slice(&gbk_lossy(
        BLK[8 - usize::try_from((percent % 16) / 2).unwrap_or(0)],
    ));
    out.extend_from_slice(b"\x1b[m\n");
    out
}

/// 参与情况表（`mk_result()` 里的 `log`/`slog`，`sorted` 为真时按 IP 排序）。
fn tally_log(logs: &[ryst_records::vote::VoteLog], sorted: bool) -> Vec<u8> {
    let mut rows: Vec<&ryst_records::vote::VoteLog> = logs.iter().collect();
    if sorted {
        rows.sort_by(|a, b| a.ip.as_bytes().cmp(b.ip.as_bytes()));
    }
    let mut out = gbk_lossy(&format!(
        "{:>12}   {:>16}   {:>24}\n",
        "ID", "IP", "投票时间"
    ));
    for log in rows {
        let uid = String::from_utf8_lossy(&trim(log.uid.as_bytes())).into_owned();
        let ip = String::from_utf8_lossy(&trim(log.ip.as_bytes())).into_owned();
        out.extend_from_slice(&gbk_lossy(&format!(
            "{uid:>12}   {ip:>16}   {} {}\n",
            ctime24(log.votetime),
            if log.voted == 0 { "0" } else { "" }
        )));
    }
    out
}

/// 转 GBK，编不出来的字用 `?` 顶（原版也是这么干）。
fn gbk_lossy(text: &str) -> Vec<u8> {
    ryst_board::post::encode_gbk(text).unwrap_or_else(|_| text.as_bytes().to_vec())
}

/// ASCII 转义序列（`\x1b` 在 GBK 里就是一字节，这个只是让上面读起来整齐）。
fn rstyb(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// 过期投票箱自动开票（`b_closepolls()`）。
///
/// 原版在 `main.c` 的定时器里调它：每轮把 `vote/<board>/control` 全扫一遍，
/// `opendate + maxdays * 86400 < now` 的箱子直接 `mk_result()`——注意是**开票**
/// 不是关箱，所以过期箱子会变成 `results` 文件然后从 `control` 里消失。
///
/// 这里每 60 秒扫一次（原版用共享内存里的 `pollvote` 做 300 秒节流 + 按最近
/// 关箱时间调度；单进程用不上那套）。
pub(crate) async fn poll_closed_votes(site: Site, info: SiteInfo) {
    loop {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
        for board in ryst_records::vote::boards_with_votes(site.root()) {
            let Some(dir) = ryst_records::vote::VoteDir::open(site.root(), &board) else {
                continue;
            };
            for bal in dir.boxes().unwrap_or_default() {
                let close = bal.opendate + i64::from(bal.maxdays) * 86_400;
                if now > close {
                    match tally_box(&dir, &bal, &site, &info) {
                        Ok(()) => eprintln!(
                            "投票箱到期开票：{board}/{}（开启于 {}）",
                            ryst_board::decode_gbk(bal.title.as_bytes()),
                            bal.opendate
                        ),
                        Err(error) => eprintln!("投票箱到期开票失败：{board}：{error}"),
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

/// 进入一个投票箱投票（原版 `vote.c` 的 `user_vote()`）。
///
/// 与上游一致的地方：注册没通过不能投、开箱时注册不满 7 天不能投、
/// `VOTE_FLAG_OPENED`（公开投票）先提示会公布 ID/IP/时间、
/// `desc.<opendate>` 是选项说明（先看再投）、单/多选都是"按字母切换、回车结束"、
/// 超过 `maxtkt` 的选择会被撤销、没改动就是"保留原来的投票"、只有公开投票才记
/// `newlog.<opendate>` 流水。
///
/// **与上游的一处一致但看着像 bug 的地方**：原版不检查 `VOTE_FLAG_OPENED`
/// 是否已经清掉（`b_closepolls()` 关箱后仍然能投，只是不记流水）。这里照抄，
/// 见 `docs/records/vote.md`。
async fn user_vote<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    dir: &ryst_records::vote::VoteDir,
    bal: &ryst_records::vote::VoteBal,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    use ryst_records::StrField;
    use ryst_records::vote::{Ballot, VoteKind, VoteLog};

    if !ryst_admin::Perms::new(user.userlevel).allows(ryst_admin::PERM_LOGINOK) {
        conn.draw(std::slice::from_ref(&text.vote_need_login))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    // 开箱时注册满 7 天才有资格（原版一行 `firstlogin >= opendate - 7*86400` 直接拒）。
    let record = PasswdFile::open(site.root().join(".PASSWDS"))
        .ok()
        .and_then(|file| {
            let index = file.find(user.userid.as_bytes())?;
            file.get(index).ok()
        });
    let firstlogin = record.as_ref().map_or(0, |rec| rec.firstlogin);
    if firstlogin >= bal.opendate - 7 * 86400 {
        conn.draw(std::slice::from_ref(&text.vote_too_young))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    // `VOTE_FLAG_LIMITIP`：穿梭站连来的不能投（`invalid_voteIP(realfromhost)`）。
    if bal.is_limit_ip() {
        let host = record
            .as_ref()
            .map_or(String::new(), |rec| ip_to_text(rec.lasthost));
        if invalid_vote_ip(site.root(), &host) {
            conn.draw(std::slice::from_ref(&text.vote_from_shuttle))
                .await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    }
    // `VOTE_FLAG_LIMITED`：只认 `<board>.validlist` 里的名单（`valid_voter()`，大小写敏感）。
    if bal.is_limited() {
        let listed = ryst_records::vote::valid_list(site.root(), board_name(dir.path()))
            .iter()
            .any(|line| line == user.userid.as_bytes());
        if !listed {
            conn.draw(std::slice::from_ref(&text.vote_no_electorate))
                .await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    }
    if bal.is_open() {
        conn.draw(std::slice::from_ref(&text.vote_public_hint))
            .await?;
        let _ = conn.read_byte().await?;
    }
    // `desc.<opendate>`：选项说明，`ansimore` 一屏一键。
    if let Some(bytes) = dir.desc(bal.opendate) {
        let body = ryst_board::decode_text(&bytes);
        let lines: Vec<String> = body.lines().map(str::to_owned).collect();
        let per_page = conn.rows.saturating_sub(1).max(1);
        for page in 0..lines.len().div_ceil(per_page).max(1) {
            let screen: Vec<String> = lines
                .iter()
                .skip(page * per_page)
                .take(per_page)
                .cloned()
                .collect();
            conn.draw(&screen).await?;
            if conn.read_byte().await?.is_none() {
                return Ok(());
            }
        }
    }

    let kind = VoteKind::from_byte(bal.kind).unwrap_or(VoteKind::Single);
    let existing = dir
        .flags(bal.opendate)
        .unwrap_or_default()
        .into_iter()
        .find(|ballot| {
            ballot
                .uid
                .as_bytes()
                .eq_ignore_ascii_case(user.userid.as_bytes())
        });
    let was_voted = existing.is_some();
    let mut ballot = existing.unwrap_or(Ballot {
        uid: StrField::new(user.userid.as_bytes()),
        voted: 0,
        msg: [[0u8; 80]; 3],
    });
    let before = ballot.voted;
    let before_msg = ballot.msg;

    let total = usize::try_from(bal.totalitems).unwrap_or(0).min(32);
    let maxtkt = u32::try_from(bal.maxtkt.max(1)).unwrap_or(1);
    let title = ryst_board::decode_gbk(bal.title.as_bytes());
    let items: Vec<String> = bal
        .item_list()
        .iter()
        .map(|raw| ryst_board::decode_gbk(raw))
        .collect();
    let close = bal.opendate + i64::from(bal.maxdays) * 86400;
    let kinds = &text.vote_kinds;

    match kind {
        // 数值投票：一个不超过 `maxtkt` 的数。
        VoteKind::Value => loop {
            let mut screen = vote_title(
                text,
                &VoteHead {
                    title: &title,
                    kind: &kinds[usize::from(VoteKind::Value.to_byte() - 1)],
                    tickets: "",
                    was_voted,
                    show_count: false,
                    close,
                    voted: 0,
                },
            );
            screen.push(text.fill(&text.vote_value_max, &[("max", &maxtkt.to_string())]));
            if ballot.voted != 0 {
                screen.push(format!("{}", ballot.voted));
            }
            screen.push(text.vote_value_prompt.clone());
            conn.draw(&screen).await?;
            let Some(line) = conn.read_line(true).await? else {
                return Ok(());
            };
            conn.write_str("\r\n").await?;
            let raw = String::from_utf8_lossy(&trim(&line)).into_owned();
            if raw.is_empty() {
                break;
            }
            let Ok(value) = raw.parse::<i64>() else {
                continue;
            };
            let value = value.unsigned_abs();
            if value > u64::from(maxtkt) {
                conn.draw(std::slice::from_ref(&text.vote_over_limit))
                    .await?;
                let _ = conn.read_byte().await?;
                continue;
            }
            ballot.voted = u32::try_from(value).unwrap_or(maxtkt);
            break;
        },
        // 问答 / 连署：只收三行文字。
        VoteKind::Asking => {
            let mut lastline = 0usize;
            for (index, slot) in ballot.msg.iter().enumerate() {
                if slot[0] != 0 {
                    lastline = index + 1;
                }
            }
            let mut screen = vote_title(
                text,
                &VoteHead {
                    title: &title,
                    kind: &kinds[usize::from(kind.to_byte() - 1)],
                    tickets: "",
                    was_voted,
                    show_count: false,
                    close,
                    voted: 0,
                },
            );
            screen.push(text.vote_asking_prompt.clone());
            for slot in &ballot.msg {
                screen.push(format!(
                    "{}{}",
                    text.vote_line_prefix,
                    ryst_board::decode_gbk(slot)
                ));
            }
            conn.draw(&screen).await?;
            for (index, slot) in ballot.msg.iter_mut().enumerate() {
                conn.write_str(&text.vote_line_prefix).await?;
                let Some(line) = conn.read_line(true).await? else {
                    return Ok(());
                };
                conn.write_str("\r\n").await?;
                let value = trim(&line);
                if value.is_empty() && (lastline == 0 || index + 1 == lastline) {
                    break;
                }
                let text_value = ryst_board::decode_text(&value);
                let (gbk, _, _) = encoding_rs::GBK.encode(&text_value);
                slot.fill(0);
                let len = gbk.len().min(slot.len().saturating_sub(1));
                slot[..len].copy_from_slice(&gbk[..len]);
                lastline = index + 1;
            }
        }
        // 是非 / 单选 / 复选：按字母切换，回车结束。
        _ => loop {
            let mut screen = vote_title(
                text,
                &VoteHead {
                    title: &title,
                    kind: &kinds[usize::from(kind.to_byte() - 1)],
                    tickets: &text.fill(&text.vote_tickets, &[("count", &maxtkt.to_string())]),
                    was_voted,
                    show_count: true,
                    close,
                    voted: ballot.voted,
                },
            );
            screen.push(text.vote_set_hint.clone());
            for row in 0..vote_row_count(total) {
                let mut line = String::new();
                for column in 0..2 {
                    let index = row + column * 16;
                    if index >= total {
                        if column == 0 {
                            line.push_str(&" ".repeat(40));
                        }
                        continue;
                    }
                    let mark = if ballot.voted & (1u32 << index) != 0 {
                        "□ "
                    } else {
                        "  "
                    };
                    let cell = format!(
                        "{}.{mark}{}",
                        char::from(b'A' + u8::try_from(index).unwrap_or(0)),
                        ytht::pad_cells(&items[index], 36)
                    );
                    if column == 0 {
                        line.push_str(&ytht::pad_cells(&cell, 40));
                    } else {
                        line.push_str(&cell);
                    }
                }
                screen.push(line);
            }
            screen.push(text.vote_choose.clone());
            conn.draw(&screen).await?;
            let Some(byte) = conn.read_byte().await? else {
                return Ok(());
            };
            if byte == b'\r' || byte == b'\n' {
                break;
            }
            let upper = byte.to_ascii_uppercase();
            if !upper.is_ascii_uppercase() {
                continue;
            }
            let index = usize::from(upper - b'A');
            if index >= total {
                continue;
            }
            ballot.voted ^= 1u32 << index;
            // 超过 `maxtkt` 就撤销这一下（原版 `showfunc` 返回 NA 时同样撤销）。
            if count_bits(ballot.voted) > maxtkt {
                ballot.voted ^= 1u32 << index;
            }
        },
    }

    if ballot.voted == before && ballot.msg == before_msg {
        let message = text.fill(&text.vote_saved, &[("title", &title)]);
        conn.draw(&[message]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    match dir.put_ballot(bal.opendate, &ballot) {
        Ok(()) => {
            if bal.is_open() {
                let ip = record.as_ref().map_or(0, |rec| rec.lasthost);
                let log = VoteLog {
                    uid: StrField::new(user.userid.as_bytes()),
                    ip: StrField::new(ip_to_text(ip).as_bytes()),
                    votetime: time::OffsetDateTime::now_utc().unix_timestamp(),
                    voted: ballot.voted,
                };
                let _ = dir.append_log(bal.opendate, &log);
            }
            conn.draw(std::slice::from_ref(&text.vote_done)).await?;
        }
        Err(_) => {
            conn.draw(std::slice::from_ref(&text.vote_failed)).await?;
        }
    }
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 投票界面顶部要显示的东西（原版这些全是全局量）。
struct VoteHead<'a> {
    title: &'a str,
    kind: &'a str,
    tickets: &'a str,
    was_voted: bool,
    show_count: bool,
    close: i64,
    voted: u32,
}

/// 投票界面顶部（原版 `show_voteing_title()` + `showvoteitems()` 的头两行）。
fn vote_title(text: &SessionText, head: &VoteHead<'_>) -> Vec<String> {
    let modify = if head.was_voted {
        text.vote_modify_mark.clone()
    } else {
        String::new()
    };
    let mut lines = vec![
        text.fill(
            &text.vote_ends_at,
            &[
                ("date", &ctime24(head.close)),
                ("tickets", head.tickets),
                ("modify", &modify),
            ],
        ),
        text.fill(
            &text.vote_topic,
            &[
                ("title", &ytht::pad_cells(head.title, 50)),
                ("kind", head.kind),
            ],
        ),
    ];
    // 原版 `showvoteitems()` 里 `flag == YEA`（`setperms` 固定传 1）时**总是**打印当前
    // 票数和改票提示——不是"曾经投过"才打印。所以这两行在单/多/是非里恒在。
    if head.show_count {
        lines.push(text.fill(
            &text.vote_has_voted,
            &[("count", &count_bits(head.voted).to_string())],
        ));
        lines.push(text.vote_modify_hint.clone());
    }
    lines
}

/// 选项区要画几行：左列固定最多 16 行，多出来的排右列。
fn vote_row_count(total: usize) -> usize {
    total.min(16).max(total.saturating_sub(16))
}

/// `bits` 里置了几位（原版 `vote_check()`）。
fn count_bits(bits: u32) -> u32 {
    bits.count_ones()
}

/// `ctime()` 去掉换行后的 24 列（`Www Mmm dd hh:mm:ss yyyy`）。
fn ctime24(timestamp: i64) -> String {
    let Ok(ts) = time::OffsetDateTime::from_unix_timestamp(timestamp) else {
        return " ".repeat(24);
    };
    const WEEK: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTH: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let weekday = usize::from(ts.weekday().number_days_from_sunday());
    let month = usize::from(u8::from(ts.month()));
    format!(
        "{} {} {:02} {:02}:{:02}:{:02} {}",
        WEEK[weekday],
        MONTH[month - 1],
        ts.day(),
        ts.hour(),
        ts.minute(),
        ts.second(),
        ts.year()
    )
}

/// 网络序 IPv4（存在 `unsigned long` 里的那种）→ 点分十进制。
/// `1.2.3.4` → `u32`（YTHT 的 `lasthost` 就是 32 位地址按主机序存着）。
fn text_to_ip(text: &str) -> u64 {
    text.parse::<std::net::Ipv4Addr>()
        .map_or(0, |addr| u64::from(u32::from(addr)))
}

fn ip_to_text(ip: u64) -> String {
    let value = u32::try_from(ip & 0xffff_ffff).unwrap_or(0);
    match value {
        0 => String::new(),
        _ => format!(
            "{}.{}.{}.{}",
            value >> 24,
            (value >> 16) & 0xff,
            (value >> 8) & 0xff,
            value & 0xff
        ),
    }
}

/// `ctime(opendate) + 4` 的前 6 列，即 `Mmm dd`（原版 `%-6.6s`）。
fn vote_date(opendate: i64) -> String {
    let Ok(ts) = time::OffsetDateTime::from_unix_timestamp(opendate) else {
        return "      ".to_owned();
    };
    let month = ts.month().to_string();
    format!("{} {:02}", &month[..3.min(month.len())], ts.day())
}

/// Fluent 的多行值里换行是原样保留的，画屏时要拆成一行行。
fn split_lines(block: &str) -> Vec<String> {
    block
        .split('\n')
        .map(|line| line.trim_end().to_owned())
        .collect()
}

// ---------------- 站务菜单（`sysconf` 的 AdminMenu + `xyz.c`）----------------

/// 站务菜单（原版菜单文件里 `ADMIN` 块那一组项，`PERM_ADMINMENU` 才能进）。
///
/// 原版的菜单项与键位来自 `etc/menu.ini`（`comm_lists.c` 的 `sysconf_cmdlist`
/// 只是名字到函数指针的对照表）；Ryst 固定键位，见 `docs/admin.md`。
///
/// 返回 `Ok(true)` 表示自己已经被踢，调用方要结束会话。
async fn admin_menu<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
) -> io::Result<bool>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if !ryst_admin::Perms::new(user.userlevel).admin_menu() {
        conn.draw(std::slice::from_ref(&text.admin_denied)).await?;
        let _ = conn.read_byte().await?;
        return Ok(false);
    }
    loop {
        talks.lock().await.touch(
            &user.userid,
            ryst_chat::mode::ADMIN,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        );
        let mut screen = vec![text.admin_menu_title.clone(), String::new()];
        screen.extend(split_lines(&text.admin_menu_body));
        screen.push(String::new());
        screen.push(text.admin_menu_hint.clone());
        conn.draw(&screen).await?;
        let line = match read_command_paged(conn, talks, &user.userid).await? {
            ListInput::Eof => return Ok(false),
            ListInput::Kicked => {
                conn.draw(std::slice::from_ref(&text.kicked_out)).await?;
                let _ = conn.read_byte().await?;
                return Ok(true);
            }
            ListInput::Line(line) => line,
            ListInput::Page(page) => {
                answer_page(conn, text, user, talks, &page).await?;
                continue;
            }
        };
        let input = trim(&line);
        match input.as_slice() {
            b"q" | b"Q" => {
                talks.lock().await.touch(
                    &user.userid,
                    ryst_chat::mode::READBRD,
                    time::OffsetDateTime::now_utc().unix_timestamp(),
                );
                return Ok(false);
            }
            b"1" => {
                change_level(conn, site, text, user).await?;
            }
            b"2" => {
                kick_by_name(conn, text, user, talks).await?;
            }
            b"3" => {
                wall(conn, text, talks).await?;
            }
            b"4" => {
                scan_registrations(conn, site, text).await?;
            }
            b"5" => {
                delete_user_prompt(conn, site, text, user, talks).await?;
            }
            b"6" => {
                set_systempasswd_prompt(conn, site, text, user).await?;
            }
            b"7" => {
                create_board_prompt(conn, site, text, user).await?;
            }
            b"8" => {
                edit_board_prompt(conn, site, text, user).await?;
            }
            b"9" => {
                delete_board_prompt(conn, site, text, user).await?;
            }
            _ => {}
        }
    }
}

// ---------------- 版务：开版 / 改版 / 删版 ----------------

/// 读一行并 trim 掉首尾空白；EOF 返回 `None`。
async fn read_answer<S>(conn: &mut Conn<S>) -> io::Result<Option<String>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    Ok(conn
        .read_line(true)
        .await?
        .map(|line| String::from_utf8_lossy(&trim(&line)).into_owned()))
}

/// 一屏一问：`lines` 是上面几行正文，`prompt` 是最后一行问题。
async fn ask_screen<S>(conn: &mut Conn<S>, lines: &[String], prompt: &str) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut screen = lines.to_vec();
    screen.push(prompt.to_owned());
    conn.draw(&screen).await
}

/// 画一屏再读一行：改版那种「一问接一问」用这个。
async fn ask_option<S>(
    conn: &mut Conn<S>,
    head: &[String],
    prompt: &str,
) -> io::Result<Option<String>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    ask_screen(conn, head, prompt).await?;
    read_answer(conn).await
}

/// 开版（`maintain.c:405 m_newbrd()`）。
///
/// 只问 Ryst 真正落值的五栏（名称/中文名/分类/旧文上限/匿名），
/// 其余开关见 [`crate::board_admin`] 的模块文档。
async fn create_board_prompt<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let b = &text.brd;
    let head = vec![b.new_title.clone(), String::new()];
    let chosen;
    loop {
        ask_screen(conn, &head, &b.new_name).await?;
        let Some(name) = read_answer(conn).await? else {
            return Ok(());
        };
        if name.is_empty() {
            return Ok(());
        }
        if !crate::board_admin::valid_brdname(name.as_bytes()) {
            conn.draw(std::slice::from_ref(&b.new_bad_name)).await?;
            let _ = conn.read_byte().await?;
            continue;
        }
        if site
            .boards()
            .unwrap_or_default()
            .iter()
            .any(|board| board.name() == name.as_bytes())
        {
            conn.draw(std::slice::from_ref(&b.new_exists)).await?;
            let _ = conn.read_byte().await?;
            continue;
        }
        chosen = name;
        break;
    }
    // 中文名空着就是放弃（原版 `title[0] == '\0'` → `return -1`）。
    ask_screen(conn, &head, &b.new_cn).await?;
    let Some(title) = read_answer(conn).await? else {
        return Ok(());
    };
    if title.is_empty() {
        conn.draw(std::slice::from_ref(&b.cancelled)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    // 显示版名：任意字符，回车＝不写旁挂、直接用中文名（保留老站习惯）。
    ask_screen(conn, &head, &b.new_display).await?;
    let display_line = read_answer(conn).await?.unwrap_or_default();
    let display_name = (!display_line.trim().is_empty()).then_some(display_line.as_str());
    ask_screen(conn, &head, &b.new_kind).await?;
    let kind_line = read_answer(conn).await?.unwrap_or_default();
    let kind = kind_line
        .chars()
        .next()
        .filter(char::is_ascii_graphic)
        .unwrap_or('b');
    ask_screen(conn, &head, &b.new_limit).await?;
    let limit_line = read_answer(conn).await?.unwrap_or_default();
    let limit = limit_line
        .parse::<u32>()
        .ok()
        .map_or(0, |value| u8::try_from(value / 100).unwrap_or(u8::MAX));
    ask_screen(conn, &head, &b.new_anon).await?;
    let anon_line = read_answer(conn).await?.unwrap_or_default();
    let anonymous = anon_line.starts_with(['y', 'Y']);

    let message = match crate::board_admin::create(
        site.root(),
        &crate::board_admin::NewBoard {
            name: &chosen,
            title: &crate::board_admin::gbk_fit(&title, 23),
            kind,
            limit,
            anonymous,
            display: display_name,
        },
    ) {
        Ok(()) => text.fill(&b.new_done, &[("board", &chosen)]),
        Err(crate::board_admin::BoardAdminError::BadName) => b.new_bad_name.clone(),
        Err(crate::board_admin::BoardAdminError::Exists) => b.new_exists.clone(),
        Err(error) => text.fill(&text.site_error, &[("error", &error.to_string())]),
    };
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    let _ = user;
    Ok(())
}

/// 改版（`maintain.c:624 m_editbrd()`）。回车＝这一栏不改。
async fn edit_board_prompt<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let b = &text.brd;
    let mut head = vec![b.edit_title.clone(), String::new()];
    ask_screen(conn, &head, &b.edit_prompt).await?;
    let Some(name) = read_answer(conn).await? else {
        return Ok(());
    };
    if name.is_empty() {
        return Ok(());
    }
    let Some(header) = site
        .boards()
        .unwrap_or_default()
        .into_iter()
        .find(|board| board.name() == name.as_bytes())
    else {
        conn.draw(std::slice::from_ref(&b.edit_missing)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    let name_now = String::from_utf8_lossy(header.name()).into_owned();
    let title_now = ryst_board::decode_gbk(header.title_bytes());
    let display_now =
        ryst_board::display::read(site.root(), &name_now).unwrap_or_else(|| b.none_display.clone());
    let anon_now = if header.flag & crate::board_admin::flags::ANONY != 0 {
        b.yes.clone()
    } else {
        b.no.clone()
    };
    let limit_now = header
        .post_limit()
        .map_or_else(|| "0".to_owned(), |v| v.to_string());
    head = vec![
        b.edit_title.clone(),
        String::new(),
        text.fill(
            &b.edit_now,
            &[
                ("name", &name),
                ("title", &title_now),
                ("display", &display_now),
                ("kind", &header.kind().to_string()),
                ("limit", &limit_now),
                ("anon", &anon_now),
            ],
        ),
        String::new(),
    ];

    let Some(new_name) = ask_option(conn, &head, &b.edit_new_name).await? else {
        return Ok(());
    };
    let Some(new_title) = ask_option(conn, &head, &b.edit_new_title).await? else {
        return Ok(());
    };
    let Some(new_display) = ask_option(conn, &head, &b.edit_new_display).await? else {
        return Ok(());
    };
    let Some(new_kind) = ask_option(conn, &head, &b.edit_new_kind).await? else {
        return Ok(());
    };
    let Some(new_limit) = ask_option(conn, &head, &b.edit_new_limit).await? else {
        return Ok(());
    };
    let Some(new_anon) = ask_option(conn, &head, &b.edit_new_anon).await? else {
        return Ok(());
    };
    ask_screen(conn, &head, &b.edit_confirm).await?;
    let Some(answer) = read_answer(conn).await? else {
        return Ok(());
    };
    if !answer.starts_with(['y', 'Y']) {
        conn.draw(std::slice::from_ref(&b.cancelled)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let title_bytes = (!new_title.is_empty()).then(|| crate::board_admin::gbk_fit(&new_title, 23));
    let edit = crate::board_admin::EditBoard {
        name: (!new_name.is_empty()).then_some(new_name.as_str()),
        title: title_bytes.as_deref(),
        kind: new_kind.chars().next().filter(char::is_ascii_graphic),
        limit: new_limit
            .parse::<u32>()
            .ok()
            .map(|value| u8::try_from(value / 100).unwrap_or(u8::MAX)),
        anonymous: match new_anon.chars().next() {
            Some('y' | 'Y') => Some(true),
            Some('n' | 'N') => Some(false),
            _ => None,
        },
        // 回车＝不改；`-`＝清掉旁挂、回落到中文名；其余＝设成这串。
        display: {
            let trimmed = new_display.trim();
            if trimmed.is_empty() {
                crate::board_admin::DisplayName::Keep
            } else if trimmed == "-" {
                crate::board_admin::DisplayName::Clear
            } else {
                crate::board_admin::DisplayName::Set(new_display.as_str())
            }
        },
    };
    let message = match crate::board_admin::edit(site.root(), &name, &edit) {
        Ok(()) => b.edit_done.clone(),
        Err(crate::board_admin::BoardAdminError::BadName) => b.new_bad_name.clone(),
        Err(crate::board_admin::BoardAdminError::Exists) => b.new_exists.clone(),
        Err(crate::board_admin::BoardAdminError::NotFound) => b.edit_missing.clone(),
        Err(error) => text.fill(&text.site_error, &[("error", &error.to_string())]),
    };
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    let _ = user;
    Ok(())
}

/// 删版（`delete.c:28 d_board()`）。文章随目录一起消失，所以要一句确认。
async fn delete_board_prompt<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let b = &text.brd;
    let head = vec![b.del_title.clone(), String::new()];
    ask_screen(conn, &head, &b.del_prompt).await?;
    let Some(name) = read_answer(conn).await? else {
        return Ok(());
    };
    if name.is_empty() {
        return Ok(());
    }
    let exists = site
        .boards()
        .unwrap_or_default()
        .iter()
        .any(|board| board.name() == name.as_bytes());
    if !exists {
        conn.draw(std::slice::from_ref(&b.del_missing)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let confirm = text.fill(&b.del_confirm, &[("board", &name)]);
    conn.draw(&[b.del_title.clone(), String::new(), confirm])
        .await?;
    let Some(answer) = read_answer(conn).await? else {
        return Ok(());
    };
    if !answer.starts_with(['y', 'Y']) {
        conn.draw(std::slice::from_ref(&b.cancelled)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let message = match crate::board_admin::delete(site.root(), &name, &user.userid) {
        Ok(()) => b.del_done.clone(),
        Err(crate::board_admin::BoardAdminError::NotFound) => b.del_missing.clone(),
        Err(error) => text.fill(&text.site_error, &[("error", &error.to_string())]),
    };
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 删账号（`delete.c:219 d_user()`）。
///
/// 原版的这一段是死代码：它调用一个全仓都没有定义的 `kickoutuserec()`，
/// `mcuZero()` 又只是清游戏币。Ryst 按 `.PASSWDS` 的槽位语义真删——
/// 整条记录清零、长度不变、家目录保留，详见 [`crate::passwd_admin`]。
async fn delete_user_prompt<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut screen = vec![
        text.deluser_title.clone(),
        String::new(),
        text.deluser_prompt.clone(),
    ];
    conn.draw(&screen).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    let userid = String::from_utf8_lossy(&trim(&line)).into_owned();
    if userid.is_empty() {
        return Ok(());
    }
    let confirm = text.fill(&text.deluser_confirm, &[("user", &userid)]);
    screen.clear();
    screen.push(text.deluser_title.clone());
    screen.push(String::new());
    screen.push(confirm);
    conn.draw(&screen).await?;
    let Some(answer) = conn.read_line(true).await? else {
        return Ok(());
    };
    let answer = trim(&answer);
    if !matches!(answer.first(), Some(b'y' | b'Y')) {
        conn.draw(std::slice::from_ref(&text.deluser_cancelled))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let message = match crate::passwd_admin::delete_user(site.root(), &userid) {
        Ok(_) => {
            // 人还在站上也得下线：原版想 `kickoutuserec()` 就是干这个（虽然它没定义）。
            talks.lock().await.kick(&userid);
            text.fill(&text.deluser_done, &[("user", &userid)])
        }
        Err(crate::passwd_admin::DeleteError::NotFound) => text.deluser_missing.clone(),
        Err(crate::passwd_admin::DeleteError::Protected) => text.deluser_protected.clone(),
        Err(crate::passwd_admin::DeleteError::Io(error)) => {
            text.fill(&text.site_error, &[("error", &error)])
        }
    };
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    let _ = user;
    Ok(())
}

/// 设置站务密码（`maintain.c:92 setsystempasswd()`）。
///
/// 门槛照原版的意思：只有站长能改（原版写死 `strcmp(userid, "SYSOP")`，这里换成 `PERM_SYSOP`）。
/// 已有密码要先验旧的；`etc/.syspasswd` 是老 DES 串时明确报错，不静默覆盖。
async fn set_systempasswd_prompt<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // 原版是硬编码 `strcmp(currentuser->userid, "SYSOP")`——可 Ryst 建站时站务叫什么都行，
    // 死磕这个字面量会让「改站务密码」永远没人能做。这里按权限位判（`PERM_SYSOP`）。
    if !ryst_admin::Perms::new(user.userlevel).sysop() {
        conn.draw(std::slice::from_ref(&text.syspw_sysop_only))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let mut screen = vec![text.syspw_title.clone(), String::new()];
    // 有密码就先验；没有（或空文件）原版直接放行，这里同一口径。
    match crate::syspasswd::check(site.root(), b"") {
        crate::syspasswd::SysCheck::Missing => {}
        crate::syspasswd::SysCheck::LegacyDes => {
            conn.draw(std::slice::from_ref(&text.syspw_legacy)).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
        _ => {
            screen.push(text.syspw_current.clone());
            conn.draw(&screen).await?;
            let Some(current) = conn.read_line(false).await? else {
                return Ok(());
            };
            match crate::syspasswd::check(site.root(), &current) {
                crate::syspasswd::SysCheck::Ok | crate::syspasswd::SysCheck::Missing => {}
                crate::syspasswd::SysCheck::Wrong => {
                    conn.draw(std::slice::from_ref(&text.syspw_wrong)).await?;
                    let _ = conn.read_byte().await?;
                    return Ok(());
                }
                crate::syspasswd::SysCheck::LegacyDes => {
                    conn.draw(std::slice::from_ref(&text.syspw_legacy)).await?;
                    let _ = conn.read_byte().await?;
                    return Ok(());
                }
            }
        }
    }
    screen.clear();
    screen.push(text.syspw_title.clone());
    screen.push(String::new());
    screen.push(text.syspw_new.clone());
    conn.draw(&screen).await?;
    let Some(first) = conn.read_line(false).await? else {
        return Ok(());
    };
    screen.clear();
    screen.push(text.syspw_title.clone());
    screen.push(String::new());
    screen.push(text.syspw_again.clone());
    conn.draw(&screen).await?;
    let Some(second) = conn.read_line(false).await? else {
        return Ok(());
    };
    if first != second || first.is_empty() {
        conn.draw(std::slice::from_ref(&text.syspw_mismatch))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let message = match crate::syspasswd::set(site.root(), &first) {
        Ok(()) => text.syspw_done.clone(),
        Err(error) => text.fill(&text.site_error, &[("error", &error.to_string())]),
    };
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 审核注册（`maintain.c` 的 `scanreg`）。
///
/// 原版是一条条弹注册单，`Y` 接受（给 `PERM_LOGINOK`）、`D` 拒绝（清掉权限位）。
/// Ryst 的新号注册时只有 `PERM_BASIC`，所以这里是**唯一**能把人放成正式站友的地方
/// （另一条路是 `x_denylevel` 的 (2)/(B)，那是手改单个账号）。
async fn scan_registrations<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let path = site.root().join(".PASSWDS");
    let Ok(mut file) = PasswdFile::open(&path) else {
        conn.draw(std::slice::from_ref(&text.admin_level_failed))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    // 待审核 = 没有 `PERM_LOGINOK`，且不是空记录。
    let pending: Vec<usize> = (0..file.len())
        .filter(|index| {
            file.get(*index).is_ok_and(|rec| {
                !rec.userid.is_empty() && rec.userlevel & ryst_admin::PERM_LOGINOK == 0
            })
        })
        .collect();
    if pending.is_empty() {
        conn.draw(std::slice::from_ref(&text.admin_check_none))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let mut accepted = 0usize;
    let mut changed = false;
    for index in pending {
        let Ok(rec) = file.get(index) else { continue };
        let userid = String::from_utf8_lossy(rec.userid.as_bytes()).into_owned();
        let nick = ryst_board::decode_gbk(rec.username.as_bytes());
        let registered = time::OffsetDateTime::from_unix_timestamp(rec.firstlogin)
            .map(|ts| {
                format!(
                    "{}-{:02}-{:02} {:02}:{:02}",
                    ts.year(),
                    u8::from(ts.month()),
                    ts.day(),
                    ts.hour(),
                    ts.minute()
                )
            })
            .unwrap_or_else(|_| "?".to_owned());
        let mut screen = vec![text.admin_check_title.clone(), String::new()];
        screen.push(text.fill(
            &text.admin_check_line,
            &[("user", &userid), ("nick", &nick), ("date", &registered)],
        ));
        screen.push(String::new());
        screen.push(text.admin_check_ask.clone());
        conn.draw(&screen).await?;
        let Some(line) = conn.read_line(true).await? else {
            return Ok(());
        };
        conn.write_str("\r\n").await?;
        let answer = String::from_utf8_lossy(&trim(&line)).to_ascii_lowercase();
        let mut rec = rec;
        match answer.as_str() {
            // 空回车也当"接受"（原版默认 S＝跳过，Ryst 默认接受，少按一次键）。
            // 原版 `maintain.c` 接受分支：`urec.userlevel |= PERM_DEFAULT`（`// by ylsdd`），
            // 也就是一次给齐 `BASIC|CHAT|PAGE|POST|LOGINOK`。只加 `PERM_LOGINOK` 的话
            // 新号依然 `can_post() == false`，转了正还是发不了帖。
            "y" | "" => {
                rec.userlevel |= crate::register::PERM_DEFAULT;
                accepted += 1;
                changed = true;
            }
            // 拒绝分支：`urec.userlevel &= ~PERM_DEFAULT`（连 `PERM_BASIC` 一起清，
            // 人就彻底进不来了）。
            "d" => {
                rec.userlevel &= !crate::register::PERM_DEFAULT;
                changed = true;
            }
            _ => {}
        }
        let _ = file.set(index, &rec);
    }
    if changed && file.save().is_err() {
        conn.draw(std::slice::from_ref(&text.admin_level_failed))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    let message = text.fill(&text.admin_check_done, &[("count", &accepted.to_string())]);
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 改某个使用者的权限（`xyz.c` 的 `x_denylevel()`）。
///
/// 原版要先过 `check_systempasswd()`；Ryst 的站务密码没做（见 ROADMAP），
/// 门槛落在这个菜单本身要 `PERM_ADMINMENU`。
async fn change_level<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.admin_user_prompt))
        .await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    conn.write_str("\r\n").await?;
    let target = String::from_utf8_lossy(&trim(&line)).into_owned();
    if target.is_empty() {
        return Ok(());
    }
    let path = site.root().join(".PASSWDS");
    let Ok(file) = PasswdFile::open(&path) else {
        conn.draw(std::slice::from_ref(&text.admin_level_failed))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    let Some(index) = find_user(&file, target.as_bytes()) else {
        let message = text.fill(&text.admin_user_missing, &[("user", &target)]);
        conn.draw(&[message]).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    let Ok(record) = file.get(index) else {
        return Ok(());
    };
    let title = text.fill(&text.admin_level_title, &[("user", &target)]);
    let mut screen = vec![title, String::new()];
    screen.extend(split_lines(&text.admin_level_body));
    screen.push(String::new());
    screen.push(text.admin_level_hint.clone());
    conn.draw(&screen).await?;
    let Some(pick) = conn.read_line(true).await? else {
        return Ok(());
    };
    conn.write_str("\r\n").await?;
    let pick = String::from_utf8_lossy(&trim(&pick)).into_owned();
    let picked = match pick.as_str() {
        "1" => (ryst_admin::PERM_POST, false),
        "a" | "A" => (ryst_admin::PERM_POST, true),
        "2" => (ryst_admin::PERM_BASIC, false),
        "b" | "B" => (ryst_admin::PERM_BASIC, true),
        "3" => (ryst_admin::PERM_CHAT, false),
        "c" | "C" => (ryst_admin::PERM_CHAT, true),
        "4" => (ryst_admin::PERM_PAGE, false),
        "d" | "D" => (ryst_admin::PERM_PAGE, true),
        // (5) 整理个人精华区：原版用 `PERM_SPECIAL8`（bit 29），不是 `PERM_XEMPT`
        // （那是"豁免强制阅读"）。这两个位别混。
        "5" => (ryst_admin::PERM_SPECIAL8, true),
        "e" | "E" => (ryst_admin::PERM_SPECIAL8, false),
        // (7) 是 **DENY** 位：置位＝禁止，清位＝恢复。
        "7" => (ryst_admin::PERM_DENYSIG, true),
        "g" | "G" => (ryst_admin::PERM_DENYSIG, false),
        // (6) 禁止发送信件在原版是 `PERM_DENYMAIL`＝2^33，塞不进 32 位
        // `userlevel`，原版写了也会被截断。这里明确不做，见 `docs/admin.md`。
        // (6) 原版是 `PERM_DENYMAIL`＝2^33，`userlevel` 只有 32 位，`|=` 会被
        // 截断成 0（上游这一项从来没生效）。Ryst 的 `perms.rs` 把它映射到
        // bit 30，所以这里能真的生效，但**老程序读到的这一位是它自己的位**，
        // 这一点写进 `docs/records/perms.md` 的偏差表。
        "6" => (ryst_admin::PERM_DENYMAIL, true),
        "f" | "F" => (ryst_admin::PERM_DENYMAIL, false),
        _ => return Ok(()),
    };
    let (mask, set) = picked;
    let mut record = record;
    record.userlevel = if set {
        record.userlevel | mask
    } else {
        record.userlevel & !mask
    };
    let mut file = file;
    if file.set(index, &record).is_err() || file.save().is_err() {
        conn.draw(std::slice::from_ref(&text.admin_level_failed))
            .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }
    // 只改磁盘：正在线的会话拿的是登录那一刻的 `userlevel` 副本，要重新登录
    // 才生效——原版 `x_denylevel` 也是这样（`currentuser` 是 shm 里的副本）。
    let message = text.fill(&text.admin_level_done, &[("user", &target)]);
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    let _ = user;
    Ok(())
}

/// `KickUser`：按代号踢人（使用者列表里是按行选，这里是按名字）。
async fn kick_by_name<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    user: &SessionUser,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.admin_kick_prompt))
        .await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    conn.write_str("\r\n").await?;
    let target = String::from_utf8_lossy(&trim(&line)).into_owned();
    if target.is_empty() || target == user.userid {
        return Ok(());
    }
    let done = talks.lock().await.kick(&target);
    let message = text.fill(
        if done {
            &text.admin_kick_done
        } else {
            &text.admin_kick_missing
        },
        &[("user", &target)],
    );
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// `Announceall` / `wall`：给所有在线会话推一行。
async fn wall<S>(
    conn: &mut Conn<S>,
    text: &SessionText,
    talks: &std::sync::Arc<tokio::sync::Mutex<ryst_chat::talk::Talks>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    conn.draw(std::slice::from_ref(&text.admin_wall_prompt))
        .await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(());
    };
    conn.write_str("\r\n").await?;
    // 广播不落盘，终端发来的就是 UTF-8，别再过 GBK 解码（过一遍就成乱码）。
    let body = String::from_utf8_lossy(&trim(&line)).into_owned();
    if !body.is_empty() {
        talks.lock().await.wall(&body);
    }
    let message = text.fill(&text.admin_wall_done, &[("text", &body)]);
    conn.draw(&[message]).await?;
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 逐行读，空行或单独一个 `.` 结束（`vedit` 的简化版，建箱时的描述正文用）。
async fn edit_lines<S>(conn: &mut Conn<S>, hint: &str) -> io::Result<String>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // 每一步清屏只留当前提示：不清的话表单会一层层堆下去，24 行一会就滚没了。
    conn.draw(&[hint.to_owned()]).await?;
    let mut out = String::new();
    loop {
        let Some(line) = conn.read_line(true).await? else {
            break;
        };
        conn.write_str("\r\n").await?;
        let entry = String::from_utf8_lossy(&trim(&line)).into_owned();
        if entry.is_empty() || entry == "." {
            break;
        }
        out.push_str(&entry);
        out.push('\n');
    }
    Ok(out)
}

/// 问一行（建箱表单里那些"输入天数/标题"的问答）。
async fn ask_line<S>(
    conn: &mut Conn<S>,
    prompt: &str,
    extra: Option<&str>,
) -> io::Result<Option<String>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // `extra` 用来在问题上面多挂一行说明（选项录入的"一项一行"提示会用到）：
    // 提示必须在同一次 `draw` 里，否则下一次 `draw` 清屏就把它抹了。
    let mut lines = Vec::with_capacity(2);
    if let Some(extra) = extra {
        lines.push(extra.to_owned());
    }
    lines.push(prompt.to_owned());
    conn.draw(&lines).await?;
    let Some(line) = conn.read_line(true).await? else {
        return Ok(None);
    };
    conn.write_str("\r\n").await?;
    Ok(Some(String::from_utf8_lossy(&trim(&line)).into_owned()))
}

/// 建投票箱（`vote.c` 的 `vote_maintain()`）：`a` 键，版主或站长可用。
///
/// 顺序与上游一致：类型 → 是否公开 → 是否限穿梭 IP →（站长）是否限白名单 →
/// 描述正文（`desc.<opendate>`）→ 持续天数 → 标题 → 选项/票数。
/// 选项最多 16 项（原版 32 项分两列画，80×24 一屏放 16 项更好输）。
async fn vote_maintain_flow<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &SessionUser,
    board: &str,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    use ryst_records::StrField;
    use ryst_records::vote::{
        VOTE_FLAG_LIMITED, VOTE_FLAG_LIMITIP, VOTE_FLAG_OPENED, VoteBal, VoteKind,
    };

    if !can_maintain_vote(site, user, board) {
        conn.draw(std::slice::from_ref(&text.vote_not_bm)).await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    }

    // 1) 类型：1..5 建箱，6 取消。
    let Some(entry) = ask_line(conn, &text.vote_main_kind, None).await? else {
        return Ok(());
    };
    let kind = match entry.chars().next() {
        Some('1') => VoteKind::YesNo,
        Some('2') => VoteKind::Single,
        Some('3') => VoteKind::Multi,
        Some('4') => VoteKind::Value,
        Some('5') => VoteKind::Asking,
        _ => {
            conn.draw(std::slice::from_ref(&text.vote_main_cancel))
                .await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    };

    // 2) 三个开关（原版 `askyn`，回车算"是"）。
    let mut flag = 0i16;
    if confirm(conn, text, &text.vote_main_open).await? {
        flag |= VOTE_FLAG_OPENED;
    }
    if confirm(conn, text, &text.vote_main_limitip).await? {
        flag |= VOTE_FLAG_LIMITIP;
    }
    if ryst_admin::Perms::new(user.userlevel).sysop()
        && confirm(conn, text, &text.vote_main_limited).await?
    {
        flag |= VOTE_FLAG_LIMITED;
    }

    // 3) 描述正文（原版先定 `opendate` 再 `vedit(desc.<opendate>)`）。
    let opendate = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
    let desc = edit_lines(conn, &text.vote_main_desc).await?;

    // 4) 持续天数（空＝1 天；999 只是挨骂，不拦）。
    let days = match ask_line(conn, &text.vote_main_days, None).await? {
        Some(entry) => entry.parse::<i32>().unwrap_or(1).max(1),
        None => return Ok(()),
    };
    if days == 999 {
        conn.draw_wrapped(std::slice::from_ref(&text.vote_main_days_bad))
            .await?;
    }

    // 5) 标题（不许空）。
    let title = loop {
        let Some(entry) = ask_line(conn, &text.vote_main_subject, None).await? else {
            return Ok(());
        };
        if !entry.is_empty() {
            break entry;
        }
    };

    // 6) 选项（是非类固定三项；问答类没有选项）。
    let mut items: Vec<String> = Vec::new();
    let maxtkt = match kind {
        VoteKind::YesNo => {
            items = vec![
                text.vote_main_yn0.clone(),
                text.vote_main_yn1.clone(),
                text.vote_main_yn2.clone(),
            ];
            1
        }
        VoteKind::Asking => 0,
        VoteKind::Value => {
            let entry = ask_line(conn, &text.vote_main_maxval, None).await?;
            entry
                .and_then(|line| line.parse::<i32>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(100)
        }
        VoteKind::Single | VoteKind::Multi => {
            loop {
                if items.len() >= 16 {
                    break;
                }
                let letter = char::from(b'A' + u8::try_from(items.len()).unwrap_or(0)).to_string();
                let prompt = text.fill(&text.vote_main_item, &[("letter", &letter)]);
                let extra = items
                    .is_empty()
                    .then_some(text.vote_main_items.as_str())
                    .filter(|line| !line.is_empty());
                let Some(entry) = ask_line(conn, &prompt, extra).await? else {
                    return Ok(());
                };
                if entry.is_empty() {
                    if items.len() >= 2 {
                        break;
                    }
                    conn.draw_wrapped(std::slice::from_ref(&text.vote_main_need_two))
                        .await?;
                    items.clear();
                    continue;
                }
                items.push(entry);
            }
            if kind == VoteKind::Single {
                1
            } else {
                loop {
                    let Some(entry) = ask_line(conn, &text.vote_main_maxtkt, None).await? else {
                        return Ok(());
                    };
                    let parsed = entry.parse::<i32>().unwrap_or(2);
                    let value = if parsed <= 1 { 2 } else { parsed };
                    if value <= i32::try_from(items.len()).unwrap_or(0) {
                        break value;
                    }
                }
            }
        }
    };

    // 7) 落盘：`vote/<board>/control` 追加一条 + 写 `desc.<opendate>`。
    let mut bal = VoteBal {
        userid: StrField::new(user.userid.as_bytes()),
        title: StrField::new(&gbk_fixed(&title, 79)),
        kind: kind.to_byte(),
        items: [[0u8; 38]; 32],
        maxdays: days,
        maxtkt,
        totalitems: i16::try_from(items.len()).unwrap_or(0),
        flag,
        opendate,
    };
    for (index, item) in items.iter().enumerate().take(32) {
        let bytes = gbk_lossy(item);
        let take = bytes.len().min(37);
        bal.items[index][..take].copy_from_slice(&bytes[..take]);
    }
    let dir_path = site.root().join("vote").join(board);
    let Some(dir) = std::fs::create_dir_all(&dir_path)
        .ok()
        .and_then(|()| ryst_records::vote::VoteDir::open(site.root(), board))
    else {
        conn.draw_wrapped(&[text.fill(
            &text.vote_op_failed,
            &[("error", &dir_path.display().to_string())],
        )])
        .await?;
        let _ = conn.read_byte().await?;
        return Ok(());
    };
    let outcome = dir
        .append_box(&bal)
        .and_then(|()| dir.write_desc(opendate, &gbk_lossy(&desc)));
    match outcome {
        Ok(()) => {
            conn.draw_wrapped(std::slice::from_ref(&text.vote_main_ok))
                .await?;
        }
        Err(error) => {
            conn.draw_wrapped(&[text.fill(&text.vote_op_failed, &[("error", &error.to_string())])])
                .await?;
        }
    }
    let _ = conn.read_byte().await?;
    Ok(())
}

/// 开票后给版面发公告帖（`mk_result()` 里的 `postfile()`）。
///
/// 原版发三篇：`vote` 版和自己版各一篇结果 + 公开箱再加两篇参与情况
/// （按投票人 / 按 IP）。作者记成**开箱人**（原版是"当时正在进站的那个人"，
/// 后台自动开票时那个值没有意义）。
fn auto_post_results(
    site: &Site,
    info: &SiteInfo,
    board_name: &str,
    bal: &ryst_records::vote::VoteBal,
) {
    let Some(dir) = ryst_records::vote::VoteDir::open(site.root(), board_name) else {
        return;
    };
    let Some(results) = dir.results().map(|bytes| ryst_board::decode_gbk(&bytes)) else {
        return;
    };
    let author = String::from_utf8_lossy(&trim(bal.userid.as_bytes())).into_owned();
    if author.is_empty() {
        return;
    }
    let nick = passwd_nick(site, &author);
    let title = ryst_board::decode_gbk(bal.title.as_bytes());
    let log = dir
        .log()
        .map(|bytes| ryst_board::decode_gbk(&bytes))
        .unwrap_or_default();
    let slog = dir
        .slog()
        .map(|bytes| ryst_board::decode_gbk(&bytes))
        .unwrap_or_default();

    for target in ["vote", board_name] {
        if site.board(target).is_err() {
            continue;
        }
        let subject = if target == "vote" {
            format!("[公告] {board_name} 版的投票结果")
        } else {
            format!("[投票结果] {title}")
        };
        let _ = post_note(site, info, target, &subject, &results, &author, &nick);
        if bal.is_open() && !log.is_empty() {
            let subject = format!("[公告] {board_name} 版的投票参与情况");
            let _ = post_note(site, info, target, &subject, &log, &author, &nick);
            if !slog.is_empty() {
                let subject = format!("[公告] {board_name} 版的投票参与情况(by IP)");
                let _ = post_note(site, info, target, &subject, &slog, &author, &nick);
            }
        }
    }
}

fn post_note(
    site: &Site,
    info: &SiteInfo,
    board: &str,
    title: &str,
    body: &str,
    author: &str,
    nick: &str,
) -> Result<(), ryst_records::RecordError> {
    let board = site.board(board)?;
    board.post(&ryst_board::post::Post {
        author,
        nick,
        title,
        body,
        site_name: &info.name,
        domain: &info.domain,
        parent: None,
    })?;
    Ok(())
}

/// 从 `.PASSWDS` 取昵称（发信头括号里那个），取不到就用 userid。
fn passwd_nick(site: &Site, userid: &str) -> String {
    PasswdFile::open(site.root().join(".PASSWDS"))
        .ok()
        .and_then(|file| {
            let index = file.find(userid.as_bytes())?;
            let record = file.get(index).ok()?;
            // 定长字段后面全是 NUL，`trim` 不会去掉它们，必须先按 NUL 截断。
            let raw = record.username.as_bytes();
            let end = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
            // `.PASSWDS` 里是站点编码（GBK），不是终端来的 UTF-8。
            let nick = ryst_board::decode_gbk(&raw[..end]);
            (!nick.trim().is_empty()).then(|| nick.trim().to_owned())
        })
        .unwrap_or_else(|| userid.to_owned())
}
