/* 投票落盘结构实测：与 libythtbbs/vote.h 逐字段同序，只为了让 Rust 侧有
 * 一个"跟 C 编译器算出来一模一样"的尺寸/偏移依据。
 * 编译：gcc -O0 -o /tmp/vote_probe tools/vote_probe.c && /tmp/vote_probe
 */
#include <stddef.h>
#include <stdio.h>
#include <time.h>

#define STRLEN 80
#define IDLEN 12

struct ballot {
	char uid[IDLEN];
	unsigned int voted;
	char msg[3][STRLEN];
};

struct votelog {
	char uid[IDLEN + 1];
	char ip[16];
	time_t votetime;
	unsigned int voted;
};

struct votebal {
	char userid[IDLEN + 1];
	char title[STRLEN];
	char type;
	char items[32][38];
	int maxdays;
	int maxtkt;
	short int totalitems;
	short int flag;
	time_t opendate;
};

int main(void) {
	printf("ballot   size=%zu align=%zu uid=%zu voted=%zu msg=%zu\n",
	       sizeof(struct ballot), _Alignof(struct ballot),
	       offsetof(struct ballot, uid), offsetof(struct ballot, voted),
	       offsetof(struct ballot, msg));
	printf("votelog  size=%zu align=%zu uid=%zu ip=%zu votetime=%zu voted=%zu\n",
	       sizeof(struct votelog), _Alignof(struct votelog),
	       offsetof(struct votelog, uid), offsetof(struct votelog, ip),
	       offsetof(struct votelog, votetime), offsetof(struct votelog, voted));
	printf("votebal  size=%zu align=%zu userid=%zu title=%zu type=%zu items=%zu"
	       " maxdays=%zu maxtkt=%zu totalitems=%zu flag=%zu opendate=%zu\n",
	       sizeof(struct votebal), _Alignof(struct votebal),
	       offsetof(struct votebal, userid), offsetof(struct votebal, title),
	       offsetof(struct votebal, type), offsetof(struct votebal, items),
	       offsetof(struct votebal, maxdays), offsetof(struct votebal, maxtkt),
	       offsetof(struct votebal, totalitems), offsetof(struct votebal, flag),
	       offsetof(struct votebal, opendate));
	printf("time_t   size=%zu\n", sizeof(time_t));
	return 0;
}
