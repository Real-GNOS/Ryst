/* 量 `struct override` 的字节布局，并能读出一份 friends/rejects 里的 userid。
 *
 * `IDLEN` 在 `libythtbbs/ythtbbs.h` 里是 12（`include/chat.h` 也是 12），
 * 所以 `id[IDLEN+1] = 13`、整条 13 + 40 = 53 字节（全是 char，对齐 1）。
 * 直接 include `user.h` 会连带要 `bbsconfig.h`，这里只给需要的两个宏。
 */
#include <stdio.h>
#include <time.h>

#define IDLEN 12
#define NAMELEN 40
#define MD5LEN 16
#define OLDPASSLEN 14
#define STRLEN 80
#include "user.h"

int main(int argc, char **argv) {
    printf("sizeof(struct override)=%zu id=%zu exp=%zu\n",
           sizeof(struct override),
           sizeof(((struct override *)0)->id),
           sizeof(((struct override *)0)->exp));
    if (argc < 2) return 0;
    FILE *fp = fopen(argv[1], "rb");
    if (!fp) { perror("fopen"); return 1; }
    struct override o;
    while (fread(&o, sizeof(o), 1, fp) == 1) printf("[%s]\n", o.id);
    fclose(fp);
    return 0;
}
