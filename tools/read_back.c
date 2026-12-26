/*
 * read_back.c -- 用 YTHT 自己的结构定义读一个 bbshome，输出可比对的规范化清单。
 *
 * 这是 M1 的互操作验收工具：`ryst --dump` 与它输出逐字节相同，才说明
 * “Ryst 写出来的东西 YTHT 读得懂，Ryst 读出来的东西与 YTHT 一致”。
 *
 * 编译（在 YTHT 源码树根目录）：
 *
 *   cc -Ilibythtbbs -o /tmp/read_back /path/to/Ryst/tools/read_back.c
 *   /tmp/read_back /path/to/bbshome [board]
 *
 * 输出（GBK 原样字节，直接 diff）：
 *
 *   B|<版名>|<标题>
 *   A|<版名>|<filetime>|<owner>|<标题>
 *
 * 顺序 = `.BOARDS` 顺序；每个版先一行 B，再按 `.DIR` 槽位顺序若干行 A（洞跳过）。
 * 只打印原始字节，不做编码转换：任何一侧擅自转码都会让 diff 立刻报错。
 */

#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <ctype.h>

#define STRLEN 80
#define NAMELEN 40
#define IDLEN 12
#define OLDPASSLEN 14
#define PASSLEN 32
#define MD5LEN 16

#include "article.h"
#include "user.h"   /* board.h 里的 struct boardmem 内嵌 struct userec */
#include "board.h"

#define MAXBOARDS 4096

static struct boardheader boards[MAXBOARDS];

static void print_field(const char *s, int width)
{
	int i;
	for (i = 0; i < width && s[i]; i++)
		putchar((unsigned char) s[i]);
}

static void dump_articles(const char *home, const char *board)
{
	char path[1024];
	FILE *fp;
	struct fileheader fh;

	snprintf(path, sizeof(path), "%s/boards/%s/.DIR", home, board);
	fp = fopen(path, "rb");
	if (!fp)
		return;
	while (fread(&fh, sizeof(fh), 1, fp) == 1) {
		if (!fh.filetime && !fh.owner[0] && !fh.title[0])
			continue; /* 洞 */
		printf("A|");
		print_field(board, STRLEN);
		printf("|%d|", fh.filetime);
		print_field(fh.owner, sizeof(fh.owner));
		printf("|");
		print_field(fh.title, sizeof(fh.title));
		printf("\n");
	}
	fclose(fp);
}

/* 信箱：`@userid` 走这条分支，只打印 M| 行（`mail.c` 的信箱 .DIR 同样是 128 B 记录）。 */
static void dump_mail(const char *home, const char *userid)
{
	char path[1024];
	FILE *fp;
	struct fileheader fh;

	snprintf(path, sizeof(path), "%s/mail/%c/%s/.DIR", home,
		 toupper((unsigned char) userid[0]), userid);
	fp = fopen(path, "rb");
	if (!fp) {
		fprintf(stderr, "open %s failed\n", path);
		return;
	}
	while (fread(&fh, sizeof(fh), 1, fp) == 1) {
		if (!fh.filetime && !fh.owner[0] && !fh.title[0])
			continue;
		printf("M|%s|%d|", userid, fh.filetime);
		print_field(fh.owner, sizeof(fh.owner));
		printf("|");
		print_field(fh.title, sizeof(fh.title));
		printf("\n");
	}
	fclose(fp);
}

int main(int argc, char **argv)
{
	char path[1024];
	FILE *fp;
	int count = 0, i;
	const char *only = (argc > 2) ? argv[2] : NULL;

	if (argc < 2) {
		fprintf(stderr, "usage: %s <bbshome> [board|@userid]\n", argv[0]);
		return 2;
	}
	if (argc > 2 && argv[2][0] == '@') {
		dump_mail(argv[1], argv[2] + 1);
		return 0;
	}

	snprintf(path, sizeof(path), "%s/.BOARDS", argv[1]);
	fp = fopen(path, "rb");
	if (!fp) {
		fprintf(stderr, "open %s failed\n", path);
		return 1;
	}
	while (count < MAXBOARDS && fread(&boards[count], sizeof(boards[count]), 1, fp) == 1) {
		if (boards[count].filename[0])
			count++;
	}
	fclose(fp);

	for (i = 0; i < count; i++) {
		if (only && strcasecmp(boards[i].filename, only))
			continue;
		printf("B|");
		print_field(boards[i].filename, sizeof(boards[i].filename));
		printf("|");
		print_field(boards[i].title, sizeof(boards[i].title));
		printf("\n");
		dump_articles(argv[1], boards[i].filename);
	}
	return 0;
}
