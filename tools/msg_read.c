/*
 * msg_read.c -- 用 YTHT 自己的 `struct msghead` 读 Ryst 写出来的讯息索引。
 *
 * 这是 `docs/records/msg.md` 的验收工具：Ryst 的 `ryst-msg` 写出来的
 * `msgindex` / `msgindex2` / `msgcontent` 必须能被原版结构体 sizeof/offset 原样解析。
 *
 * 用法（在 YTHT 源码树根目录）：
 *
 *   cc -Ilibythtbbs -o /tmp/msg_read /path/to/Ryst/tools/msg_read.c
 *   /tmp/msg_read <home/Y/yin>
 *
 * 输出每行的字段与 `msghead` 一一对应，便于和 `ryst --msg-dump` 对比。
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define STRLEN 80
#define IDLEN 12

#include "msg.h"

static void dump(const char *dir, const char *name)
{
	char path[1024];
	FILE *fp;
	int seen, count, i;
	struct msghead head;
	char text[MAX_MSG_SIZE];

	snprintf(path, sizeof path, "%s/%s", dir, name);
	fp = fopen(path, "rb");
	if (!fp) {
		printf("%s: (missing)\n", name);
		return;
	}
	if (fread(&seen, 4, 1, fp) != 1) {
		printf("%s: (too short)\n", name);
		fclose(fp);
		return;
	}
	fseek(fp, 0, SEEK_END);
	count = ((long)ftell(fp) - 4) / (int)sizeof(struct msghead);
	printf("%s: pos=%d count=%d head=%d bytes\n", name, seen, count,
	       (int)sizeof(struct msghead));
	fseek(fp, 4, SEEK_SET);
	for (i = 0; i < count; i++) {
		if (fread(&head, sizeof head, 1, fp) != 1)
			break;
		printf("  [%d] sent=%d mode=%d id=%s time=%ld len=%d pos=%d frompid=%d topid=%d\n",
		       i, head.sent, head.mode, head.id, (long)head.time, head.len,
		       head.pos, head.frompid, head.topid);
	}
	fclose(fp);

	snprintf(path, sizeof path, "%s/msgcontent", dir);
	fp = fopen(path, "rb");
	if (!fp)
		return;
	memset(text, 0, sizeof text);
	if (fread(text, 1, sizeof text - 1, fp) > 0)
		printf("  content: %s\n", text);
	fclose(fp);
}

int main(int argc, char **argv)
{
	if (argc < 2) {
		fprintf(stderr, "usage: %s <home/X/userid>\n", argv[0]);
		return 2;
	}
	dump(argv[1], "msgindex");
	dump(argv[1], "msgindex2");
	return 0;
}
