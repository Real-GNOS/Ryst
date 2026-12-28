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

login-userid = User name (empty = guest):
login-password = Password:
login-failed = No such user, or wrong password.
login-full = The site is full right now. Please try again later.
login-des = This account still uses the old DES password. Ryst does not support it yet; ask the admin to reset it.
login-welcome = Welcome, { $user } ({ $level }).
guest-name = guest

board-list-title = Boards ({ $count })
board-list-empty = This site has no boards yet.
article-list-title = { $board }: { $count } posts
article-list-empty = This board has no posts.
article-missing = The post body cannot be read.

list-hint = Enter next num go p post m mail x chat t talk M msg N read W screen w who q back
read-hint = Space = next page, r = reply, d = delete, E = edit, q = back

# Delete / edit (author only; moderator delete lands with the M3 permission layer)
article-guest = Guests cannot delete or edit posts.
article-delete-ask = Delete post [{ $title }]? (y to confirm, any other key cancels)
article-deleted = Deleted.
article-delete-failed = Delete failed: { $error }
article-delete-denied = You can only delete your own posts.
article-edit-title = New title (Enter = keep current):
article-edit-body = Edit the body (Ctrl-Q without changes keeps the old body)
article-edited = Edited.
article-edit-failed = Edit failed: { $error }
article-edit-denied = You can only edit your own posts.
site-error = Cannot read the site data: { $error }
enter-hint = Press any key to continue
post-title = Subject:
post-body = Body editor: Ctrl-W saves and returns, Ctrl-Q aborts, Ctrl-K kills to end of line
post-ok = Posted, filetime={ $filetime }. Press any key
post-failed = Post failed: { $error }. Press any key
post-guest = Guests cannot post. Press any key
reply-prefix = Re:

mail-list-title = Mailbox: { $count } message(s)
mail-list-empty = Your mailbox is empty.
mail-list-hint = number = read, s = send, c = recall, J = pick junk, q = back
mail-read-hint = Space = next page, r = reply, f = forward, d = delete, q = back
mail-send-to = To (several recipients separated by space or comma):
mail-no-user = No such user: { $user }
mail-sent = Sent to { $user }, filetime={ $filetime }.
mail-send-failed = Send failed: { $error }
mail-guest = Guests have no mailbox. Press any key

mail-list-title-unread = Mailbox: { $count } message(s), { $unread } unread
mail-ask-delete = Delete mail [{ $title }]? (y = yes, any other key cancels)
mail-delete-failed = Delete failed: { $error }
mail-unread-line = { $count } unread mail(s)
mail-sent-many = Sent to { $count } recipients.
mail-send-skip = Skipped unknown recipients: { $users }
mail-forward-to = Forward to:
mail-forwarded = Forwarded to { $user }.
mail-forward-failed = Forward failed: { $error }
mail-recall-to = Recall mail sent to:
mail-recall-none = No mail that can be recalled.
mail-recall-ask = Recall mail <{ $title }>? (y to confirm)
mail-recalled = Recalled { $count } messages.
mail-recall-failed = Recall failed: { $error }
mail-junk-none = Nothing to pick from the junk pile.
mail-junk-picked = Picked { $count } messages back from junk.
chat-id-prompt = Chat handle (* to leave):
chat-id-exists = That handle is already taken.
chat-id-invalid = That handle is not valid.
chat-hint = Enter to talk, /h help, /b leave
chat-enter = * { $chatid } has entered the room
chat-leave = * { $chatid } has left the room
chat-topic = * Topic: { $topic }
chat-rename = * { $old } is now known as { $new }
chat-say = { $chatid }: { $text }
chat-help-b = /b            leave the room
chat-help-c = /c            clear the screen
chat-help-n = /n <handle>   change your handle
chat-help-r = /r <room>     switch room (1 lobby, 2 cafe, 3 moderators, 4 admins)
chat-help-t = /t <topic>    set this room's topic
chat-help-d = /d            show the site time
chat-time = { $time }
edit-status = 【 】【   】 Ctrl-W save Ctrl-Q abort state [Ins][{ $row },{ $col }] time【{ $time }】
edit-abort-ask = The body changed. Really abort? (y aborts, any other key keeps editing)
msg-to = Send a message to (Enter to cancel):
msg-body = Message text (Enter to cancel, up to 79 CJK characters):
msg-sent = Message sent to { $user }
msg-failed = Message not sent: { $error }
msg-user-missing = No such account: { $user }
msg-none = No unread messages.
msg-header = Message from { $user } ({ $time }):
msg-unread = { $count } unread message(s) (N to read)

talk-ask = Talk to: 
talk-calling = Calling { $user }… (Ctrl-D to cancel)
talk-accepted = { $user } accepted
talk-refused = { $user } says: { $reason }
talk-busy = That user is already talking
talk-offline = That user is not online
talk-myself = You cannot talk to yourself
talk-mid = { $a } and { $b } are talking
talk-hangup = The other side has left
talk-page = ** { $user } is paging you
talk-accept-ask = Talk with { $user }? (y accept, n refuse)
talk-hint = Type and press Enter, Ctrl-D to end
talk-guest = Guests cannot talk
talk-refuse-reason = Busy right now
talk-ended = Conversation ended
msg-rejected = That user refuses your messages
msg-backlog = That user still has unread messages
talk-rejected = That user refuses your page
talk-pager-off = That user turned the pager off
chatd-start = Chat server on { $listen }; four rooms on { $port }-{ $last }
elevate-ask = Not root; re-running under sudo...
elevate-failed = Elevation failed: { $error }

# 等级（libythtbbs/user.c 的 cuserexp/cperf 文案）
level-exp-none = no level
level-exp-newbie = newcomer
level-exp-ordinary = regular
level-exp-intermediate = intermediate
level-exp-senior = senior
level-exp-veteran = veteran
level-exp-elder = elder
level-exp-founder = site founder
level-exp-legend = founding legend
level-perf-none = no level
level-perf-hurry-up = step it up
level-perf-trying = getting there
level-perf-decent = not bad
level-perf-good = good
level-perf-honours = honours
level-perf-excellent = outstanding
level-perf-pillar = pillar of the site
level-perf-deity = divine
level-perf-robot = a robot!

banner-anykey = Type your ID to log in, Enter = guest, new = register
welcome-more = -- press any key --
welcome-missing = This site has no welcome screen yet. Press any key.
welcome-title = Login screens
welcome-choose = (1) Special login announcement  (2) Site login screen ? : 
reg-title = Register a new account (3-12 letters/digits, starting with a letter)
reg-userid = User ID: 
reg-password = Password (at least 4 characters): 
reg-password2 = Password again: 
reg-nick = Nickname: 
reg-bad-userid = Invalid ID: a letter first, then letters or digits, 2-13 bytes; put Chinese in the nickname instead. Press any key to retry.
reg-mismatch = The two passwords differ. Press any key to retry.
reg-ok = Registered, welcome { $user }. A new account cannot post until a sysop approves it. Press any key to enter.
reg-failed = Registration failed: { $error }. Press any key to retry.
post-denied = You are not allowed to post on this site. Press any key.
post-board-full = This board already has { $count } articles, the limit. Press any key.

# ---- 使用者列表与动态（list.c / modetype.c）----
mode-idle = idle
mode-talk = talking
mode-new = registering
mode-readnew = reading new posts
mode-posting = writing
mode-mail = mail
mode-lausers = visiting users
mode-lusers = user list
mode-smail = sending a message
mode-rmail = reading mail
mode-mmenu = main menu
mode-tmenu = talk menu
mode-xmenu = system info
mode-reading = reading an article
mode-page = paging
mode-admin = admin menu
mode-readbrd = browsing boards
mode-select = choosing a board
mode-login = logging in
mode-monitor = monitoring
mode-chat1 = in the chat room
mode-chat2 = in the chat room
mode-chat3 = moderator room
mode-chat4 = admin room
mode-query = querying a user
mode-voting = voting
mode-ircchat = IRC
mode-bbsnet = BBSNET
mode-digest = digest
mode-friend = finding friends
mode-dict = dictionary
mode-lockscreen = screen locked
mode-msg = messaging
mode-edit = editing an article
mode-editann = editing digest
mode-userdef = preferences
mode-unknown = somewhere else!?
userlist-title = Who is online
userlist-col-index = No.
userlist-col-userid = User ID
userlist-col-nick = Nickname
userlist-col-from = From
userlist-col-mode = Doing
userlist-col-idle = Idle
userlist-empty = Nobody else is online right now.
userlist-hint = Page { $page }/{ $pages }  c friends  a sort  num pick  k kick  o add  d del  / find  q back
kicked-out = A sysop has removed you from this site. Press any key.
userlist-friend-empty = None of your friends is online.
userlist-search-none = Nobody matched.
userlist-no-select = Pick a number first.
userlist-kick-self = You cannot kick yourself.
userlist-kick-denied = Only a sysop can kick someone else.
userlist-kick-ask = Kick { $user } off the site?
userlist-kick-done = { $user } has been kicked off.
userlist-kick-failed = { $user } is already gone.
userlist-friend-add-ask = Add { $user } to your friends?
userlist-friend-add-done = { $user } added to friends.
userlist-friend-add-already = { $user } is already a friend.
userlist-friend-del-ask = Remove { $user } from your friends?
userlist-friend-del-done = { $user } removed from friends.
userlist-friend-del-none = { $user } was not a friend.
userlist-guest-denied = Guests cannot edit the friend list.
userlist-search-way = Search by: (A) ID (B) nickname (C) IP [A]:
userlist-search-id = ID to find: 
userlist-search-nick = Nickname to find: 
userlist-search-ip = Source IP to find: 
ask-yn =  (Enter = yes / n = no)

admin-denied = You are not a sysop; the admin menu is closed to you. Press any key.
admin-menu-title = Admin menu
admin-menu-body = (1) Change a user's permissions (deny / restore)
    (2) Kick someone off the site
    (3) Broadcast to everyone
    (4) Approve pending registrations
    (5) Delete a user account
    (6) Set the system password (etc/.syspasswd)
    (7) Create a new board
    (8) Edit a board
    (9) Delete a board
admin-menu-hint = 1/2/3/4/5/6/7/8/9 to choose, q to go back
brdnew-title = Create a new board
brdnew-name = Board name (letters/digits/underscore): 
brdnew-bad-name = Illegal name: letters, digits and underscore only (<= 23 bytes).
brdnew-exists = Error: that board already exists.
brdnew-cn = Board title: 
brdnew-display = Display name (any characters, up to 40, Enter uses the title): 
brdnew-kind = Board kind (<= 4 chars, Enter for b): 
brdnew-limit = 3-day article cap (0 uses the site default 3000): 
brdnew-anon = Anonymous board (Y/N) [N]: 
brdnew-done = Board "{ $board }" created.
brdedit-title = Edit a board
brdedit-prompt = Board name: 
brdedit-missing = No such board.
brdedit-now = Now: name { $name } / title { $title } / display { $display } / kind { $kind } / cap { $limit } / anonymous { $anon }
brdedit-new-name = New board name (Enter keeps it): 
brdedit-new-title = New board title (Enter keeps it): 
brdedit-new-display = New display name (any characters / Enter keeps / - clears): 
brdedit-new-kind = New kind (Enter keeps it): 
brdedit-new-limit = New cap (Enter keeps it): 
brdedit-new-anon = Anonymous (Y/N/Enter keeps): 
brdedit-confirm = Apply these changes? (Y/N) [N]: 
brdedit-done = Board updated.
brddel-title = Delete a board
brddel-prompt = Board to delete: 
brddel-missing = No such board.
brddel-confirm = Really delete board "{ $board }"? Its articles go with it. (Yes, or No) [N]
brddel-done = The board has been deleted.
brd-cancelled = Cancelled.
brd-yes = yes
brd-no = no
brd-none-display = (not set, using the title)
deluser-title = Delete a user account
deluser-prompt = User id to delete: 
deluser-confirm = Really delete user "{ $user }"? (Yes, or No) [N]
deluser-missing = That user id does not exist.
deluser-protected = Refused: the SYSOP account cannot be deleted.
deluser-done = Deleted "{ $user }": the slot is now empty, the home directory is kept.
deluser-cancelled = Delete cancelled.
syspw-title = Set the system password (etc/.syspasswd)
syspw-sysop-only = Only a site admin (PERM_SYSOP) can change the system password.
syspw-current = Current system password: 
syspw-wrong = Wrong system password.
syspw-legacy = etc/.syspasswd is the old DES format, which Ryst does not support; reset it with ryst init.
syspw-new = New system password (1-19 bytes): 
syspw-again = Repeat the new system password: 
syspw-mismatch = The two entries do not match; nothing changed.
syspw-done = System password updated (etc/.syspasswd, mode 0600).
admin-user-prompt = User id to change: 
admin-user-missing = There is no user named { $user }. Press any key.
admin-level-title = Basic permissions of "{ $user }"
admin-level-body = (1) deny posting            (A) restore posting
    (2) deny basic login           (B) restore basic login
    (3) deny chat room             (C) restore chat room
    (4) deny paging others         (D) restore paging
    (5) deny digest maintenance    (E) restore digest maintenance
    (6) deny sending mail          (F) restore mail (upstream overflows; Ryst maps it to bit 30)
    (7) deny signature             (G) restore signature
admin-level-hint = Your choice: 
admin-level-done = Permissions of { $user } updated. Press any key.
admin-level-nowhere = Upstream never could store this one: PERM_DENYMAIL is 2^33 and userlevel is 32 bits. Ryst does not implement it. Press any key.
admin-level-failed = Could not read or write .PASSWDS. Press any key.
admin-kick-prompt = User id to kick off the site: 
admin-kick-done = { $user } has been kicked off. Press any key.
admin-kick-missing = { $user } is not online. Press any key.
admin-wall-prompt = Message to broadcast: 
admin-check-title = Approve registrations
admin-check-line = { $user } ({ $nick }) registered { $date }
admin-check-ask = Accept this account? (Y) accept (n) skip (d) reject and clear perms [Y]: 
admin-check-none = No registrations are waiting. Press any key.
admin-check-done = Done: accepted { $count } account(s). Press any key.
admin-wall-done = Broadcast: { $text }. Press any key.

vote-none = Sorry, there are no ballots running right now. Press any key.
vote-title = [Ballots]
vote-hint = [a]open [o]tally [d]close [R]results [e,q]leave  bold rows = not voted yet
vote-list-empty = (this board has no ballot yet)
login-welcome-guest = Welcome, { $user }.

vote-need-login = Sorry, your account has not been approved yet. Press any key.
vote-too-young = Sorry, you had not been registered for 7 days when this vote opened. Press any key.
vote-public-hint = Note: when this vote closes, voter IDs, IPs and times will be published. Press any key.
vote-kind-yn = Yes/No
vote-kind-single = Single
vote-kind-multi = Multi
vote-kind-value = Value
vote-kind-asking = Asking
vote-tickets = Tickets: { $count }
vote-modify-mark =  (editing previous vote)
vote-ends-at = Vote closes: { $date }  { $tickets }{ $modify }
vote-topic = Topic: { $title }Type: { $kind } 
vote-has-voted = You have cast { $count } vote(s).
vote-modify-hint = To change your vote, first select the same option to cancel it, then pick the new one.
vote-set-hint = Press the code to toggle a choice, press Enter to finish.
vote-choose = Select (ENTER to finish): 
vote-value-max = The value may not exceed { $max }
vote-value-prompt = Enter a value? [0]: 
vote-over-limit = Over the limit, please try again. Press any key.
vote-asking-prompt = Type your answer (three lines):
vote-sug-prompt = Type your comment (three lines):
vote-line-prefix = : 
vote-done = Your vote has been put into the box... Press any key.
vote-saved = Kept your previous vote for 【{ $title }】. Press any key.
vote-failed = Voting failed! Please tell a sysop to add you to that ballot. Press any key.

vote-help = Ballot list: type a number to vote; R shows the last result; o closes and tallies a ballot (board master); d force-closes one (board master); q leaves. Press any key to return.
vote-not-bm = Only the board master or a sysop can tally or close a ballot. Press any key to return.
vote-results-none = There is no vote result yet. Press any key to return.
vote-pick-box = Which ballot? Type its number and press Enter, or press Enter alone to cancel:
vote-tally-confirm = Close and tally this ballot now? The ballot is deleted afterwards and the result is written under vote/. [{ $title }] (y/n)
vote-tally-done = Tallied. { $count } ballot(s) left on this board. Press any key to return.
vote-close-confirm = Force-close this ballot without producing a result? The votes are deleted too. [{ $title }] (y/n)
vote-close-done = Closed. { $count } ballot(s) left on this board. Press any key to return.
vote-op-failed = Failed: { $error }. Press any key to return.

vote-from-shuttle = Sorry, you connected through a shuttle site, so you cannot vote. Press any key.
vote-no-electorate = Sorry, you are not on the electorate list. Press any key.

vote-main-kind = [Open a ballot] (1) yes-no, (2) single, (3) multi, (4) value, (5) asking, (6) cancel ? :
vote-main-cancel = Ballot cancelled. Press any key.
vote-main-open = Publish the result afterwards?
vote-main-limitip = Reject voters from shuttle sites?
vote-main-limited = Limit voters to a whitelist? (the list must be generated by a sysop first)
vote-main-desc = Press any key to edit the ballot description (one line at a time, empty line ends):
vote-main-days = How many days should it run (default 1):
vote-main-days-bad = That is perverse...
vote-main-subject = Ballot title:
vote-main-items = Enter the choices one per line (at least two, empty line ends):
vote-main-item = { $letter }) 
vote-main-need-two = At least two choices are required.
vote-main-maxtkt = How many choices may one voter pick? [2]:
vote-main-maxval = Maximum value a voter may enter [100]:
vote-main-ok = Ballot opened. Press any key.
vote-main-yn0 = Agree (yes)
vote-main-yn1 = Disagree (no)
vote-main-yn2 = No opinion

init-done = Site created: { $path }
init-sysop =   sysop: { $id } / { $password }
init-guest =   guest: { $id } (no password; type { $id } at the password prompt)
init-boards =   boards: { $list }
init-banner =   banner: { $path } (no restart needed after edits)
init-next = Next: ryst serve
init-where =   Site data in { $bbshome }; config goes to { $config } (built-in defaults if missing).
init-secret-once =   The password is shown once: log in, then change it.
init-failed = ryst init failed: { $error }

# ---- `ryst init -i` wizard ----
init-wizard-title = Site setup
init-step = step { $now } of { $total }
init-welcome-title = What this creates
init-welcome-body = It writes a complete site under { $path }:
    Data: .PASSWDS (sysop + guest), .BOARDS (Test/SYSOP/vote)
    Boards: an empty .DIR per board
    Screens: login, logout, registration notice
    Also: the sysop's home directory and a banner file
   Press Enter to continue.
init-continue = Enter to continue, q to cancel
init-default = current / default: { $value }
init-hint-value = Enter keeps it, type a new value, q to cancel
init-hint-id = letters and digits only, 1-13 bytes
init-hint-password = Enter keeps the password above (shown only once), q to cancel
init-yes-no = y = yes, n = no, Enter keeps current, q to cancel
init-ask-bbshome = Site data directory
init-ask-sitename = Site name (shown on the login screen)
init-ask-domain = Domain
init-ask-sysop = Sysop id
init-ask-password = Sysop password
init-ask-banner = Banner file
init-ask-demo = Add two demo articles?
init-ask-force = Wipe the directory if it is not empty?
init-summary-title = Confirm
init-summary-line = { $key }: { $value }
init-confirm = Enter to create, q to cancel
init-cancelled = Cancelled; nothing was written.
init-needs-tty = `-i` needs a terminal; in scripts use the flags (--bbshome / --sysop / --password).
init-bad-id = "{ $value }" is not a valid id: letters and digits only, 1-13 bytes.

# ---- login screen status block (the lines from `login_query()`) ----
login-stat-online = Welcome to { $site } — online [{ $now }/{ $max }] users [{ $users }]
login-stat-uptime = up [{ $days }d { $hours }h { $minutes }m] peak [{ $max }] today's peak [{ $today }]
