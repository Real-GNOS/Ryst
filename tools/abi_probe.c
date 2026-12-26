/*
 * abi_probe.c -- 打印 YTHT 磁盘记录的字段偏移与结构尺寸。
 *
 * 为什么需要它：docs/records/ 里的字段表必须来自真实的 C 定义，
 * 而不是猜。把这些头文件放进 YTHT 源码树里编译一次，输出就是唯一事实。
 *
 * 用法（在 YTHT 源码树根目录执行）：
 *
 *   cc -Ilibythtbbs -o /tmp/abi_probe /path/to/Ryst/tools/abi_probe.c && /tmp/abi_probe
 *
 * 想验证 32 位布局（老机器的 .PASSWDS 是 128 字节记录）：
 *
 *   cc -m32 -Ilibythtbbs -o /tmp/abi_probe32 .../abi_probe.c && /tmp/abi_probe32
 *
 * 说明：libythtbbs/user.h 与 board.h 依赖 IDLEN / NAMELEN / STRLEN / MD5LEN
 * 这几个宏。它们分散在 libythtbbs/ythtbbs.h（STRLEN/NAMELEN/IDLEN/OLDPASSLEN/
 * PASSLEN）与 ythtlib/crypt.h（MD5LEN）里，而 ythtbbs.h 会拖进 bbsconfig.h、
 * boardrc.h 等一堆生成文件。为了保持本探针可独立编译，这里把常量抄了一份，
 * 并在 main() 里一并打印，数值漂移会直接在输出里暴露。
 */

#include <stdio.h>
#include <stddef.h>
#include <time.h>   /* time_t: article.h / user.h 未自带 */

/* copied from libythtbbs/ythtbbs.h:5-9 and ythtlib/crypt.h:4 */
#define STRLEN 80
#define NAMELEN 40
#define IDLEN 12
#define OLDPASSLEN 14
#define PASSLEN 32
#define MD5LEN 16

/* article.h 必须先于 board.h: board.h 里有 struct fileheader 的数组 */
#include "article.h"
#include "user.h"
#include "board.h"

#define SHOW(type, field)                                                      \
	printf("  %-3zu %-4zu %-12s %s\n", offsetof(struct type, field),           \
	       sizeof(((struct type *)0)->field), #type, #field)

int main(void)
{
	printf("constants: IDLEN=%d NAMELEN=%d STRLEN=%d MD5LEN=%d PASSLEN=%d BMNUM=%d\n",
	       IDLEN, NAMELEN, STRLEN, MD5LEN, PASSLEN, BMNUM);
	printf("pointer=%zu time_t=%zu long=%zu\n",
	       sizeof(void *), sizeof(time_t), sizeof(long));

	printf("\n[userec] sizeof=%zu align=%zu  (.PASSWDS 一条记录)\n",
	       sizeof(struct userec), _Alignof(struct userec));
	SHOW(userec, userid);
	SHOW(userec, flags);
	SHOW(userec, firstlogin);
	SHOW(userec, lastlogin);
	SHOW(userec, lastlogout);
	/* 位域无法 offsetof: dieday:3,inprison:1,mypic:1,hasblog:1,nouse1:2 占 1 字节 */
	printf("  %-3zu %-4d %-12s %s\n",
	       offsetof(struct userec, extralife5) - 1, 1, "userec", "(bitfield byte)");
	SHOW(userec, extralife5);
	SHOW(userec, nouse);
	SHOW(userec, lasthost);
	SHOW(userec, username);
	SHOW(userec, numdays);
	SHOW(userec, mailsize);
	SHOW(userec, numlogins);
	SHOW(userec, numposts);
	SHOW(userec, stay);
	SHOW(userec, userlevel);
	SHOW(userec, ip);
	SHOW(userec, userdefine);
	SHOW(userec, passwd);
	SHOW(userec, salt);
	SHOW(userec, kickout);

	printf("\n[boardheader] sizeof=%zu align=%zu  (.BOARDS 一条记录)\n",
	       sizeof(struct boardheader), _Alignof(struct boardheader));
	SHOW(boardheader, filename);
	SHOW(boardheader, title);
	SHOW(boardheader, clubnum);
	SHOW(boardheader, level);
	SHOW(boardheader, flag);
	SHOW(boardheader, secnumber1);
	SHOW(boardheader, secnumber2);
	SHOW(boardheader, type);
	SHOW(boardheader, bm);
	SHOW(boardheader, hiretime);
	SHOW(boardheader, board_ctime);
	SHOW(boardheader, board_mtime);
	SHOW(boardheader, sec1);
	SHOW(boardheader, sec2);
	SHOW(boardheader, limitchar);
	SHOW(boardheader, flag2);
	SHOW(boardheader, nouse);
	SHOW(boardheader, unused);

	printf("\n[fileheader] sizeof=%zu align=%zu  (.DIR 一条记录)\n",
	       sizeof(struct fileheader), _Alignof(struct fileheader));
	SHOW(fileheader, filetime);
	SHOW(fileheader, edittime);
	SHOW(fileheader, thread);
	SHOW(fileheader, accessed);
	SHOW(fileheader, title);
	SHOW(fileheader, owner);
	SHOW(fileheader, viewtime);
	SHOW(fileheader, sizebyte);
	SHOW(fileheader, staravg50);
	SHOW(fileheader, oldhasvoted);
	SHOW(fileheader, deltime);
	SHOW(fileheader, hasvoted);
	SHOW(fileheader, unused);

	return 0;
}
