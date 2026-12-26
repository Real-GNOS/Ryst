//! `ryst` — command line entry point.
//!
//! M0/M1/M0.5 scope: the i18n demo, the record layer self-check (`--check`) and
//! the server entry point (`ryst serve`). 这个二进制是用户唯一看到的可执行文件，
//! `ryst-server` 只是它链接的库（`AGENTS.md` §2.1）。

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

    /// Read a real `bbshome` with the record layer and print what was found.
    ///
    /// Read-only: nothing is written back. Exits non-zero if a file cannot be
    /// parsed under the documented layout.
    #[arg(long, value_name = "DIR")]
    check: Option<String>,

    #[command(subcommand)]
    command: Option<Command>,
}

/// 子命令。`serve` 是服务端入口，其余留给 M2+。
#[derive(Subcommand, Debug)]
enum Command {
    /// Run the server (telnet listener; M0.5 只画 banner).
    Serve {
        /// Config file to read instead of `/etc/ryst/config`.
        #[arg(long, value_name = "PATH")]
        config: Option<String>,

        /// Override the listen address from the config file.
        #[arg(long, value_name = "ADDR")]
        listen: Option<String>,
    },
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

    match cli.command {
        Some(Command::Serve { config, listen }) => run_serve(&i18n, config, listen, lang_flag),
        None => {
            println!();
            println!("{}", i18n.text("cli-usage", None));
            ExitCode::SUCCESS
        }
    }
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
fn print_board(i18n: &I18n, name: &str, articles: usize, holes: usize) {
    let mut args = FluentArgs::new();
    args.set("board", name);
    args.set("articles", articles as i64);
    args.set("holes", holes as i64);
    println!("{}", i18n.text("check-board", Some(&args)));
}
