//! 配置、banner 热重载与 `serve` 骨架的端到端测试。
//!
//! 测试全部用临时目录，不碰真实的 `/etc/ryst`；契约路径只作为默认值出现。

use std::io::Write;
use std::time::Duration;

use ryst_server::{Banner, Config, ServerError, serve_on};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn tempdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ryst-server-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// 造一个最小 bbshome：只要能过 `.PASSWDS` 存在性检查。
fn fake_bbshome(dir: &std::path::Path) -> std::path::PathBuf {
    let bbshome = dir.join("bbshome");
    std::fs::create_dir_all(&bbshome).expect("建 bbshome");
    std::fs::write(bbshome.join(".PASSWDS"), vec![0u8; 168]).expect("写 .PASSWDS");
    bbshome
}

#[test]
fn defaults_follow_the_documented_paths() {
    let config = Config::default();
    assert_eq!(config.bbshome, std::path::Path::new("/etc/ryst/bbshome"));
    assert_eq!(config.banner, std::path::Path::new("/etc/ryst/banner"));
    assert_eq!(config.listen, "0.0.0.0:23");
}

#[test]
fn missing_config_file_is_not_an_error() {
    let (config, warnings) = Config::load("/nonexistent/ryst/config").expect("缺配置应使用默认值");
    assert_eq!(config, Config::default());
    assert_eq!(warnings.len(), 1, "缺配置要给一条 warn");
    assert!(warnings[0].contains("/nonexistent/ryst/config"));
}

#[test]
fn partial_config_keeps_other_defaults() {
    let config = Config::from_toml("/etc/ryst/config", "listen = \"127.0.0.1:2323\"")
        .expect("单字段配置应可解析");
    assert_eq!(config.listen, "127.0.0.1:2323");
    assert_eq!(config.bbshome, std::path::Path::new("/etc/ryst/bbshome"));
}

#[test]
fn cli_overrides_beat_config_file() {
    let config = Config::from_toml(
        "/etc/ryst/config",
        "bbshome = \"/srv/bbs\"\nlisten = \"0.0.0.0:23\"\nlang = \"zh-CN\"",
    )
    .expect("解析");
    let config = config.with_overrides(Some("127.0.0.1:9".to_owned()), Some("en-US".to_owned()));
    assert_eq!(config.listen, "127.0.0.1:9");
    assert_eq!(config.lang, "en-US");
    assert_eq!(config.bbshome, std::path::Path::new("/srv/bbs"));
}

#[test]
fn bad_toml_is_rejected_with_path() {
    let error = Config::from_toml("/etc/ryst/config", "listen = [").unwrap_err();
    assert!(matches!(error, ServerError::ConfigParse { .. }));
    assert!(error.to_string().contains("/etc/ryst/config"));
}

#[test]
fn bbshome_without_passwds_refuses_to_start() {
    let dir = tempdir("bad-bbshome");
    let config = Config {
        bbshome: dir.clone(),
        ..Config::default()
    };
    let error = config.check_bbshome().unwrap_err();
    assert!(matches!(error, ServerError::BadBbshome { .. }));
}

#[test]
fn banner_falls_back_when_file_is_missing() {
    let dir = tempdir("no-banner");
    let mut banner = Banner::new(dir.join("banner"));
    assert!(banner.text().is_none());
    assert!(banner.lines(80).is_none());
}

#[test]
fn banner_hot_reloads_on_mtime_change() {
    let dir = tempdir("hot-banner");
    let path = dir.join("banner");
    std::fs::write(&path, "第一版\n").expect("写 banner");

    let mut banner = Banner::new(&path);
    assert_eq!(banner.text(), Some("第一版\n"));

    // 改内容并把 mtime 推到未来，确保缓存失效（同一秒内写入 mtime 可能相同）。
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .expect("打开 banner");
    file.write_all("第二版\n".as_bytes()).expect("写 banner");
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
        .expect("改 mtime");

    assert_eq!(banner.text(), Some("第二版\n"), "改完文件不需要重启");
}

#[test]
fn banner_wraps_by_cell_width_not_bytes() {
    let dir = tempdir("wrap-banner");
    let path = dir.join("banner");
    // 12 个全角字 = 24 列；按 12 列折行应得到 2 行，每行 6 个汉字。
    std::fs::write(&path, "一二三四五六七八九十甲乙\n").expect("写 banner");
    let mut banner = Banner::new(&path);
    let lines = banner.lines(12).expect("banner 存在");
    assert_eq!(
        lines,
        vec!["一二三四五六".to_owned(), "七八九十甲乙".to_owned()]
    );
}

#[test]
fn banner_keeps_blank_lines_between_paragraphs() {
    let dir = tempdir("blank-banner");
    let path = dir.join("banner");
    std::fs::write(&path, "顶部\n\n底部\n").expect("写 banner");
    let mut banner = Banner::new(&path);
    let lines = banner.lines(80).expect("banner 存在");
    assert_eq!(lines[0], "顶部");
    assert_eq!(lines[1], "");
    assert_eq!(lines[2], "底部");
}

#[tokio::test]
async fn serve_draws_banner_and_closes_on_keypress() {
    let dir = tempdir("serve");
    let bbshome = fake_bbshome(&dir);
    let banner_path = dir.join("banner");
    std::fs::write(&banner_path, "Ryst 研究站\n第二行\n").expect("写 banner");

    let config = Config {
        bbshome,
        listen: "127.0.0.1:0".to_owned(),
        lang: "zh-CN".to_owned(),
        banner: banner_path,
        locales_dir: ryst_i18n::dev_locales_dir(),
        site_name: "Ryst".to_owned(),
        domain: "ryst.local".to_owned(),
        login_status: true,
        max_active: 1024,
        database_url: String::new(),
        login_timeout: 60,
        idle_timeout: 60 * 50,
    };

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定临时端口");
    let addr = listener.local_addr().expect("取端口");

    // 服务端会一直 accept，所以用 select! 把「客户端脚本」和它并跑，
    // 而不是 spawn（I18n 内部非 Send，spawn 会要求 future 是 Send）。
    let client = async move {
        // 给 accept 循环一点时间起来。
        tokio::time::sleep(Duration::from_millis(50)).await;
        let mut client = tokio::net::TcpStream::connect(addr).await.expect("连接");
        let mut buf = [0u8; 64];
        let n = client.read(&mut buf).await.expect("读协商字节");
        assert!(
            buf[..n].windows(3).any(|w| w == [255, 251, 1]),
            "应主动发 WILL ECHO，实际：{:?}",
            &buf[..n]
        );

        // 报一个 100×30 的窗口，验证 NAWS 生效。
        let mut naws = vec![255, 250, 31];
        naws.extend_from_slice(&100u16.to_be_bytes());
        naws.extend_from_slice(&30u16.to_be_bytes());
        naws.extend_from_slice(&[255, 240]);
        client.write_all(&naws).await.expect("发 NAWS");

        let mut screen = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            let n = client.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            screen.extend_from_slice(&buf[..n]);
            if screen.windows(2).any(|w| w == b"\r\n") && screen.len() > 20 {
                break;
            }
        }
        let text = String::from_utf8_lossy(&screen);
        assert!(text.contains("Ryst 研究站"), "banner 没画出来：{text:?}");
        assert!(text.contains("第二行"), "banner 第二行丢了：{text:?}");
        assert!(text.contains("\r\n"), "telnet 行尾必须是 CRLF");
        client.write_all(b"q").await.expect("按键");
    };

    tokio::select! {
        result = serve_on(listener, config) => panic!("服务端不应提前退出：{result:?}"),
        () = client => {}
    }
}

/// 老站搬过来的 banner 是 GBK：必须解成中文，不能 `from_utf8_lossy` 打成 `��`。
#[test]
fn banner_decodes_gbk_from_old_sites() {
    let dir = tempdir("gbk-banner");
    let path = dir.join("banner");
    // GBK「欢迎光临」+ ASCII。
    let gbk = encoding_rs::GBK.encode("欢迎光临\n").0.into_owned();
    std::fs::write(&path, &gbk).expect("写 banner");

    let mut banner = Banner::new(&path);
    assert_eq!(banner.text(), Some("欢迎光临\n"));
}

/// 新写的 banner 是 UTF-8，同样要原样出来（中英混排、emoji 都不能坏）。
#[test]
fn banner_keeps_utf8_as_is() {
    let dir = tempdir("utf8-banner");
    let path = dir.join("banner");
    std::fs::write(&path, "Ryst 站 · 欢迎\n").expect("写 banner");

    let mut banner = Banner::new(&path);
    assert_eq!(banner.text(), Some("Ryst 站 · 欢迎\n"));
}
