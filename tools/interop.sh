#!/bin/sh
# interop.sh -- M1 互操作验收：Ryst 与 YTHT 对同一个 bbshome 读出的清单必须逐字节相同。
#
#   tools/interop.sh <bbshome> [<ytht-src>]
#
# `<ytht-src>` 是 YTHT 源码树（默认 $YTHT_SRC 或 ../ytht）。脚本用它自己的
# `libythtbbs/article.h`、`board.h` 编 `tools/read_back.c`，再和 `ryst --dump` 比。
#
# 退出码：0 = 一致；1 = 不一致（会打印两份差异）；2 = 环境不全。

set -e

home=${1:?usage: $0 <bbshome> [<ytht-src>]}
ytht=${2:-${YTHT_SRC:-../ytht}}
here=$(cd "$(dirname "$0")/.." && pwd)

if [ ! -f "$ytht/libythtbbs/article.h" ]; then
	echo "找不到 YTHT 源码树：$ytht（用第二个参数或 YTHT_SRC 指定）" >&2
	exit 2
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cc -I"$ytht/libythtbbs" -o "$tmp/read_back" "$here/tools/read_back.c"
"$tmp/read_back" "$home" > "$tmp/c.txt"

PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
export PATH
cargo build -q --manifest-path "$here/Cargo.toml" -p ryst-cli
"$here/target/debug/ryst" --dump "$home" > "$tmp/rust.txt"

if cmp -s "$tmp/c.txt" "$tmp/rust.txt"; then
	printf '互操作一致：%s 个版面行\n' "$(grep -c '^B|' "$tmp/c.txt")"
	exit 0
fi

echo "互操作不一致：" >&2
diff -u "$tmp/c.txt" "$tmp/rust.txt" >&2 || true
exit 1
