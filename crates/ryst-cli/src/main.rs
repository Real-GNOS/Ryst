//! `ryst` — command line entry point.
//!
//! M0/M1/M0.5 scope: the i18n demo, the record layer self-check (`--check`) and
//! the server entry point (`ryst serve`). 这个二进制是用户唯一看到的可执行文件，
//! `ryst-server` 只是它链接的库（`AGENTS.md` §2.1）。

mod elevate;
mod wizard;

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ryst_i18n::{FluentArgs, I18n, SHIPPED_LOCALES, dev_locales_dir};
use ryst_records::article::BoardDir;
use ryst_records::board::BoardTable;
use ryst_records::passwd::PasswdFile;
use ryst_server::Config as ServerConfig;

#[derive(Parser, Debug)]
#[command(
    name = "ryst",
    version,
    about = "Ryst — a Rust rewrite of the YTHT BBS",
    long_about = None
)]
struct Cli {
    /// Locale to display in (`zh-CN`, `zh-TW`, `en-US`, or a bare language).
    #[arg(long, value_name = "TAG")]
    lang: Option<String>,

    /// Who to greet; stands in for the logged-in user id.
    #[arg(long, default_value = "yin")]
    user: String,

    /// Directory holding `<tag>/ryst.ftl`. Defaults to the repository copy.
    #[arg(long, value_name = "DIR")]
    locales_dir: Option<String>,

    /// List the shipped locales and exit.
    #[arg(long)]
    locales: bool,

    /// 不要在非 root 下自动 `sudo` 提权（CI、systemd 已是 root、跑高位端口时用）。
    #[arg(long, global = true)]
    no_elevate: bool,

    /// Read a real `bbshome` with the record layer and print what was found.
    ///
    /// Read-only: nothing is written back. Exits non-zero if a file cannot be
    /// parsed under the documented layout.
    #[arg(long, value_name = "DIR")]
    check: Option<String>,

    /// Print the canonical listing of a `bbshome` (same bytes as `tools/read_back.c`).
    ///
    /// Read-only. 互操作验收用：`tools/read_back.c` 用 YTHT 自己的结构定义输出同样格式，
    /// 两份输出逐字节相同才算“读得一样”。
    #[arg(long, value_name = "DIR")]
    dump: Option<String>,

    #[command(subcommand)]
    command: Option<Command>,
}

/// 子命令。`serve` 是服务端入口，其余留给 M2+。
#[derive(Subcommand, Debug)]
enum Command {
    /// Run the server (telnet listener).
    Serve {
        /// Config file to read instead of `/etc/ryst/config`.
        #[arg(long, value_name = "PATH")]
        config: Option<String>,

        /// Override the listen address from the config file.
        #[arg(long, value_name = "ADDR")]
        listen: Option<String>,
    },

    /// 建一个能直接跑的最小站点（默认落到 `/etc/ryst/bbshome`）。
    ///
    /// 装完 `ryst` 之后的第一条命令。`bbshome` 非空就拒绝，除非 `--force`。
    Init {
        /// 站点数据目录；默认 `/etc/ryst/bbshome`。
        #[arg(long, value_name = "DIR")]
        bbshome: Option<String>,

        /// 站点名（进/离站画面里的 `$bbsname`）。
        #[arg(long, value_name = "NAME", default_value = "Ryst")]
        site_name: String,

        /// 域名。
        #[arg(long, value_name = "DOMAIN", default_value = "ryst.local")]
        domain: String,

        /// 站务代号。
        #[arg(long, value_name = "ID", default_value = "SYSOP")]
        sysop: String,

        /// 站务口令；不给就随机生成一个并打出来。
        #[arg(long, value_name = "PW")]
        password: Option<String>,

        /// 标语文件；默认 `/etc/ryst/banner`，已存在就不覆盖。
        #[arg(long, value_name = "PATH")]
        banner: Option<String>,

        /// 塞两篇演示帖（跟 `mksite` 一样，评估版式用）。
        #[arg(long)]
        demo: bool,

        /// `bbshome` 非空也清掉重建。
        #[arg(long)]
        force: bool,

        /// 交互向导：全屏一步一问，回车收默认值，`q` 取消。
        #[arg(short = 'i', long = "interactive")]
        interactive: bool,
    },

    /// Run the standalone chat server (原版 `bin/bbschatd`).
    ///
    /// 从 `--listen` 的端口起连开四个：`port`、`port+1`、`port+2`、`port+3`，
    /// 依次是国际会议厅、咖啡红茶馆、版主会议室、管理者会议室。协议见 `docs/chatd.md`。
    Servchat {
        /// Base address; the four room ports start here.
        #[arg(long, value_name = "ADDR", default_value = "0.0.0.0:7201")]
        listen: String,

        /// Config file (只用到 `lang` 与 `locales_dir`，不读 `bbshome`).
        #[arg(long, value_name = "PATH")]
        config: Option<String>,
    },
}

/// `ryst servchat`：起独立聊天服务器（原版 `bin/bbschatd`）。
///
/// 只用到配置里的 `lang` 与 `locales_dir`：聊天服务器不碰 `bbshome`，也不校验它
/// （`check_bbshome()` 是 `serve` 的事）。
fn run_servchat(
    i18n: &I18n,
    config_path: Option<String>,
    listen: String,
    lang: Option<String>,
) -> ExitCode {
    let path = config_path.unwrap_or_else(|| ryst_server::CONFIG_PATH.to_owned());
    let (config, warnings) = match ServerConfig::load(&path) {
        Ok(pair) => pair,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    for warning in warnings {
        eprintln!("ryst: {warning}");
    }

    let base: std::net::SocketAddr = match listen.parse() {
        Ok(addr) => addr,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", format!("{listen}: {error}"));
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    let locales_dir = if config.locales_dir.as_os_str().is_empty() {
        ryst_i18n::dev_locales_dir()
    } else {
        config.locales_dir.clone()
    };
    let lang = lang.unwrap_or(config.lang);

    let mut args = FluentArgs::new();
    args.set("listen", base.to_string());
    args.set("port", i64::from(base.port()));
    args.set("last", i64::from(base.port()) + 3);
    println!("{}", i18n.text("chatd-start", Some(&args)));

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(ryst_server::chatd::serve_chat(base, &locales_dir, &lang)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            ExitCode::FAILURE
        }
    }
}

/// `ryst init` 的参数（命令行直接给一份，`-i` 时当成向导的默认值）。
pub struct InitArgs {
    /// 站点数据目录。
    pub bbshome: Option<String>,
    /// 站点名。
    pub site_name: String,
    /// 域名。
    pub domain: String,
    /// 站务代号。
    pub sysop: String,
    /// 站务口令。
    pub password: Option<String>,
    /// 标语文件。
    pub banner: Option<String>,
    /// 塞演示帖。
    pub demo: bool,
    /// 非空也重建。
    pub force: bool,
    /// 交互向导。
    pub interactive: bool,
}

/// `ryst init`：建站，然后把「拿什么登、下一步干什么」一次说清。
fn run_init(i18n: &I18n, mut args_in: InitArgs) -> ExitCode {
    if args_in.interactive {
        match wizard::run(i18n, &args_in) {
            wizard::Outcome::Done(answers) => {
                args_in.bbshome = Some(answers.bbshome);
                args_in.site_name = answers.site_name;
                args_in.domain = answers.domain;
                args_in.sysop = answers.sysop;
                args_in.password = Some(answers.password);
                args_in.banner = Some(answers.banner);
                args_in.demo = answers.demo;
                args_in.force = answers.force;
            }
            wizard::Outcome::Cancelled => {
                println!("{}", i18n.text("init-cancelled", None));
                return ExitCode::SUCCESS;
            }
            wizard::Outcome::NoTty => {
                eprintln!("{}", i18n.text("init-needs-tty", None));
                return ExitCode::FAILURE;
            }
        }
    }
    let bbshome = args_in
        .bbshome
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(ryst_server::BBSHOME_PATH));
    let banner = args_in
        .banner
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(ryst_server::BANNER_PATH));
    let password = args_in
        .password
        .unwrap_or_else(ryst_server::init::random_password);
    let options = ryst_server::init::Options {
        bbshome,
        site_name: args_in.site_name,
        domain: args_in.domain,
        sysop_id: args_in.sysop,
        sysop_password: password,
        demo_posts: args_in.demo,
        force: args_in.force,
        banner: Some(banner),
    };
    let created = match ryst_server::init::create_site(&options) {
        Ok(created) => created,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("init-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    let mut args = FluentArgs::new();
    args.set("path", created.bbshome.display().to_string());
    println!("{}", i18n.text("init-done", Some(&args)));
    args.set("id", created.sysop_id.clone());
    args.set("password", created.sysop_password.clone());
    println!("{}", i18n.text("init-sysop", Some(&args)));
    args.set("id", created.guest_id.clone());
    println!("{}", i18n.text("init-guest", Some(&args)));
    args.set("list", created.boards.join(" "));
    println!("{}", i18n.text("init-boards", Some(&args)));
    if let Some(banner) = &created.banner {
        args.set("path", banner.display().to_string());
        println!("{}", i18n.text("init-banner", Some(&args)));
    }
    println!();
    println!("{}", i18n.text("init-next", None));
    args.set("bbshome", created.bbshome.display().to_string());
    args.set("config", ryst_server::CONFIG_PATH);
    println!("{}", i18n.text("init-where", Some(&args)));
    println!("{}", i18n.text("init-secret-once", None));
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let dir = cli
        .locales_dir
        .unwrap_or_else(|| dev_locales_dir().to_string_lossy().into_owned());

    if cli.locales {
        println!("{}", SHIPPED_LOCALES.join(", "));
        return ExitCode::SUCCESS;
    }

    let lang_flag = cli.lang.clone();
    let requested = cli.lang.clone().unwrap_or_default();
    let i18n = match I18n::load(&dir, &requested) {
        Ok(i18n) => i18n,
        Err(error) => {
            eprintln!("ryst: {error}");
            return ExitCode::FAILURE;
        }
    };

    // 机器可读的子命令先处理：不能让演示文案把 stdout 弄脏（`--dump` 要能直接 diff）。
    if let Some(bbshome) = cli.dump.clone() {
        return dump_bbshome(&bbshome);
    }

    // 起服务要绑低段端口、读写 `/etc/ryst`：非 root 就先把自己 sudo 起来。
    let needs_root = matches!(
        cli.command,
        Some(Command::Serve { .. } | Command::Servchat { .. } | Command::Init { .. })
    );
    if needs_root && !cli.no_elevate {
        if elevate::will_elevate() {
            println!("{}", i18n.text("elevate-ask", None));
        }
        match elevate::elevate() {
            elevate::Elevation::NotNeeded => {}
            elevate::Elevation::Done(code) => return code,
            elevate::Elevation::Failed(error) => {
                let mut args = FluentArgs::new();
                args.set("error", error);
                eprintln!("{}", i18n.text("elevate-failed", Some(&args)));
                return ExitCode::FAILURE;
            }
        }
    }

    // `ryst serve` 的 stdout 留给日志：不要把 i18n 演示文案喷进服务端输出。
    if cli.command.is_some() {
        return match cli.command {
            Some(Command::Serve { config, listen }) => run_serve(&i18n, config, listen, lang_flag),
            Some(Command::Servchat { listen, config }) => {
                run_servchat(&i18n, config, listen, lang_flag)
            }
            Some(Command::Init {
                bbshome,
                site_name,
                domain,
                sysop,
                password,
                banner,
                demo,
                force,
                interactive,
            }) => run_init(
                &i18n,
                InitArgs {
                    bbshome,
                    site_name,
                    domain,
                    sysop,
                    password,
                    banner,
                    demo,
                    force,
                    interactive,
                },
            ),
            None => ExitCode::SUCCESS,
        };
    }

    let mut args = FluentArgs::new();
    args.set("user", cli.user.as_str());

    println!("{}", i18n.text("ryst-title", None));
    println!("{}", i18n.text("ryst-about", None));
    println!("{}", i18n.text("ryst-greeting", Some(&args)));

    args.set("locale", i18n.locale().to_string());
    println!("{}", i18n.text("locale-current", Some(&args)));

    args.set("list", SHIPPED_LOCALES.join(", "));
    println!("{}", i18n.text("locale-available", Some(&args)));

    // The same message at 0 and 3: zh-CN/zh-TW switch branch on `[0]`, en-US on
    // `[one]`, which is precisely why these strings are not `format!`.
    for count in [0_i64, 3] {
        args.set("count", count);
        println!("{}", i18n.text("board-unread", Some(&args)));
        println!("{}", i18n.text("mail-unread", Some(&args)));
    }

    println!("{}", i18n.text("pager-hint", None));
    println!("{}", i18n.text("session-goodbye", Some(&args)));

    if let Some(bbshome) = cli.check {
        return check_bbshome(&i18n, &bbshome);
    }

    // 走到这儿 `command` 一定是 `None`（上面 `is_some()` 已经 return 了）。
    println!();
    println!("{}", i18n.text("cli-usage", None));
    ExitCode::SUCCESS
}

/// `ryst serve`：读配置、装配 tokio、把服务跑起来。
fn run_serve(
    i18n: &I18n,
    config_path: Option<String>,
    listen: Option<String>,
    lang: Option<String>,
) -> ExitCode {
    let path = config_path.unwrap_or_else(|| ryst_server::CONFIG_PATH.to_owned());
    let (config, warnings) = match ServerConfig::load(&path) {
        Ok(pair) => pair,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    for warning in warnings {
        eprintln!("ryst: {warning}");
    }

    let mut args = FluentArgs::new();
    args.set("path", config.bbshome.display().to_string());
    args.set("listen", config.listen.clone());
    println!("{}", i18n.text("serve-start", Some(&args)));

    let config = config.with_overrides(listen, lang);
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(ryst_server::serve(config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let mut args = FluentArgs::new();
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("serve-failed", Some(&args)));
            ExitCode::FAILURE
        }
    }
}

/// `ryst --check <bbshome>`：只读取证实录层能不能吃下真实站点数据。
fn check_bbshome(i18n: &I18n, bbshome: &str) -> ExitCode {
    let root = std::path::Path::new(bbshome);
    let mut args = FluentArgs::new();
    args.set("path", bbshome);

    let passwd_path = root.join(".PASSWDS");
    let passwd = match PasswdFile::open(&passwd_path) {
        Ok(file) => file,
        Err(error) => {
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("check-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };

    args.set(
        "abi",
        match passwd.abi() {
            ryst_records::Abi::Lp64 => "LP64/168",
            ryst_records::Abi::Ilp32 => "ILP32/128",
        },
    );
    args.set("users", passwd.len() as i64);
    println!("{}", i18n.text("check-passwd", Some(&args)));

    let boards_path = root.join("boards").join(".BOARDS");
    if !boards_path.exists() {
        args.set("error", boards_path.display().to_string());
        eprintln!("{}", i18n.text("check-failed", Some(&args)));
        return ExitCode::FAILURE;
    }
    let boards = match BoardTable::open(&boards_path) {
        Ok(table) => table,
        Err(error) => {
            args.set("error", error.to_string());
            eprintln!("{}", i18n.text("check-failed", Some(&args)));
            return ExitCode::FAILURE;
        }
    };
    args.set("boards", boards.len() as i64);
    println!("{}", i18n.text("check-boards", Some(&args)));

    let mut failures = 0usize;
    for board in boards.iter() {
        let name = String::from_utf8_lossy(board.name()).into_owned();
        let dir_path = root
            .join("boards")
            .join(std::str::from_utf8(board.name()).unwrap_or(""))
            .join(".DIR");
        let dir = match BoardDir::open(&dir_path) {
            Ok(dir) => dir,
            Err(error) if error.is_not_found() => {
                // 空版面可能连 .DIR 都没有；不算失败。
                print_board(i18n, &name, 0, 0);
                continue;
            }
            Err(error) => {
                // 文件在但长度/布局不对：必须报错，不能当成空版面糊过去。
                args.set("error", error.to_string());
                eprintln!("{}", i18n.text("check-failed", Some(&args)));
                failures += 1;
                continue;
            }
        };
        print_board(i18n, &name, dir.len(), dir.hole_count());
    }

    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// 打印单个版面的统计。
/// `ryst --dump <bbshome>`：输出可与 `tools/read_back.c` 直接 diff 的清单。
///
/// 格式（GBK 原样字节，**不转码**）：
///
/// ```text
/// B|<版名>|<标题>
/// A|<版名>|<filetime>|<owner>|<标题>
/// ```
///
/// 顺序 = `.BOARDS` 顺序，每版先 B 再按 `.DIR` 槽位顺序若干 A（洞跳过）。
fn dump_bbshome(bbshome: &str) -> ExitCode {
    use std::io::Write;

    let root = std::path::Path::new(bbshome);
    let table = match BoardTable::open(root.join(".BOARDS")) {
        Ok(table) => table,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for header in table.iter() {
        let name = header.name();
        if name.is_empty() {
            continue;
        }
        // 版面标题在 `.BOARDS` 里是定长字段，尾随 NUL 要截掉。
        let title = header.title_bytes();
        let _ = out.write_all(b"B|");
        let _ = out.write_all(name);
        let _ = out.write_all(b"|");
        let _ = out.write_all(title);
        let _ = out.write_all(b"\n");

        let dir_path = root
            .join("boards")
            .join(String::from_utf8_lossy(name).into_owned())
            .join(".DIR");
        let dir = match BoardDir::open(&dir_path) {
            Ok(dir) => dir,
            Err(_) => continue,
        };
        for index in 0..dir.len() {
            let article = match dir.get(index) {
                Ok(article) => article,
                Err(_) => continue,
            };
            if article.filetime == 0 && article.owner[0] == 0 && article.title[0] == 0 {
                continue; // 洞
            }
            let _ = out.write_all(b"A|");
            let _ = out.write_all(name);
            let _ = out.write_all(b"|");
            let _ = write!(out, "{}", article.filetime);
            let _ = out.write_all(b"|");
            let _ = out.write_all(article.real_author());
            let _ = out.write_all(b"|");
            let title_end = article
                .title
                .iter()
                .position(|b| *b == 0)
                .unwrap_or(article.title.len());
            let _ = out.write_all(&article.title[..title_end]);
            let _ = out.write_all(b"\n");
        }
    }
    let _ = out.flush();
    ExitCode::SUCCESS
}

fn print_board(i18n: &I18n, name: &str, articles: usize, holes: usize) {
    let mut args = FluentArgs::new();
    args.set("board", name);
    args.set("articles", articles as i64);
    args.set("holes", holes as i64);
    println!("{}", i18n.text("check-board", Some(&args)));
}
