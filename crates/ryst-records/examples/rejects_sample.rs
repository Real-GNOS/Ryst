//! 写一份 `rejects` 样例给 `tools/override_probe.c` 读回（互通验收用）。
//!
//! ```sh
//! cargo run -q -p ryst-records --example rejects_sample -- /tmp/ryst-rejects
//! cc -Ilibythtbbs -o /tmp/op tools/override_probe.c
//! /tmp/op /tmp/ryst-rejects
//! ```

use ryst_records::overrides::OverrideFile;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/ryst-rejects".to_owned());
    let mut file = OverrideFile::open(&path)?;
    file.add(b"ahui");
    file.add(b"bob");
    file.save()?;
    println!(
        "{}: {} 条 / {} 字节",
        path,
        file.len(),
        std::fs::metadata(&path)?.len()
    );
    Ok(())
}
