/*
 * msg_probe.c -- 打印 YTHT `struct msghead` 的字段偏移与尺寸（MSG 磁盘格式）。
 *
 * `msgindex` / `msgindex2` 是二进制文件：**前 4 字节是 int，其后是 msghead 数组**。
 * 这个数组的步长必须是 `sizeof(struct msghead)`，所以这里用真实头文件量出来，
 * 而不是按字段表推算（`time_t` 的 8 字节对齐会插 padding）。
 *
 * 用法（在 YTHT 源码树根目录）：
 *
 *   cc -Ilibythtbbs -o /tmp/msg_probe /path/to/Ryst/tools/msg_probe.c && /tmp/msg_probe
 */

#include <stdio.h>
#include <stddef.h>
#include <time.h>

/* copied from libythtbbs/ythtbbs.h:5-7 */
#define STRLEN 80
#define IDLEN 12

#include "msg.h"

#define SHOW(field)                                                            \
	printf("  %-3zu %-4zu %s\n", offsetof(struct msghead, field),              \
	       sizeof(((struct msghead *)0)->field), #field)

int main(void)
{
	printf("constants: IDLEN=%d MAX_MSG_SIZE=%d time_t=%zu\n",
	       IDLEN, MAX_MSG_SIZE, sizeof(time_t));
	printf("\n[msghead] sizeof=%zu align=%zu\n",
	       sizeof(struct msghead), _Alignof(struct msghead));
	SHOW(pos);
	SHOW(len);
	SHOW(sent);
	SHOW(mode);
	SHOW(id);
	SHOW(time);
	SHOW(frompid);
	SHOW(topid);
	return 0;
}
