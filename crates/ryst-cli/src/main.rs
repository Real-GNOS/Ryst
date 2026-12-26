//! `ryst` — command line entry point.
//!
//! M0 scope: prove the localisation layer end to end. Real subcommands
//! (`migrate`, `passwd`, `mkhash`, …) arrive with the milestones in
//! `ROADMAP.md`; this binary is where `clap` grows them.

use std::process::ExitCode;

use clap::Parser;
use ryst_i18n::{FluentArgs, I18n, SHIPPED_LOCALES, dev_locales_dir};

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

    let requested = cli.lang.unwrap_or_default();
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

    ExitCode::SUCCESS
}
