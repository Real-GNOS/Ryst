//! 造一个能立刻 `ryst serve` 起来实测的演示站点。
//!
//! ```text
//! cargo run -p ryst-server --example mksite -- /tmp/ryst-demo
//! ```
//!
//! 内容全部来自 [`ryst_server::init::create_site`]，跟 `ryst init` 是同一份代码——
//! 区别只有两个：这里会清空目标目录（测试反复跑），并且多塞两篇演示帖。
//!
//! - `.PASSWDS`：`test`/`secret`（站务，昵称 GBK「应」）、`guest`（口令 `guest`）
//! - `.BOARDS`：`Test`/测试版（两篇演示帖）、`SYSOP`/站务版、`vote`/投票版
//! - `etc/{Welcome,Welcome2,register,logout,badname,badname0}` + 根 `Welcome2`
//!
//! 额外产出一个 `config`（监听 `127.0.0.1:2324`），方便直接
//! `./target/debug/ryst --no-elevate serve --config /tmp/ryst-demo/config`。

use std::path::PathBuf;

fn main() {
    let target: PathBuf = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/ryst-demo".to_owned())
        .into();
    let options = ryst_server::init::Options {
        bbshome: target.join("bbshome"),
        site_name: "Ryst 演示站".to_owned(),
        domain: "demo".to_owned(),
        sysop_id: "test".to_owned(),
        sysop_password: "secret".to_owned(),
        demo_posts: true,
        // mksite 每次都要干净的站，否则上一轮的帖子会混进来。
        force: true,
        banner: None,
    };
    let created = match ryst_server::init::create_site(&options) {
        Ok(created) => created,
        Err(error) => {
            eprintln!("mksite 失败：{error}");
            std::process::exit(1);
        }
    };

    let config = format!(
        "bbshome = \"{}\"\nlisten = \"127.0.0.1:2324\"\nlang = \"zh-CN\"\nsite_name = \"{}\"\ndomain = \"{}\"\n",
        created.bbshome.display(),
        options.site_name,
        options.domain
    );
    if let Err(error) = std::fs::write(target.join("config"), config) {
        eprintln!("写 config 失败：{error}");
        std::process::exit(1);
    }

    println!("站点已建好：{}", target.display());
    println!("  账号 test / secret（站务）");
    println!("  账号 guest / guest（游客）");
    println!("  版面：{}", created.boards.join(" "));
    println!(
        "启动：./target/debug/ryst --no-elevate serve --config {}/config",
        target.display()
    );
}
