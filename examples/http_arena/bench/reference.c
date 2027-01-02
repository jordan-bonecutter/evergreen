/* A reference for the cost of one request: the least a C server on epoll does to answer
   /baseline11 properly (request line, headers, Content-Length and chunked bodies, Date).
   One thread. Built and run only to compare instruction counts with the Evergreen server:
       cc -O2 -o reference reference.c && ./reference 18081 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

enum { ROOM = 16384, MOST = 65536 };
struct peer { int held; char bytes[ROOM]; };
static struct peer *peers[MOST];
static char date[64];
static time_t stamped;

static long number(const char *at, const char *end) {
	long value = 0;
	while (at < end && *at >= '0' && *at <= '9') value = value * 10 + (*at++ - '0');
	return value;
}

static long parameter(const char *query, const char *end, char name) {
	for (const char *at = query; at + 1 < end; at++)
		if (at[0] == name && at[1] == '=' && (at == query || at[-1] == '&')) return number(at + 2, end);
	return 0;
}

/* Answers the request at the front of `bytes`; returns the bytes it took, 0 for not all here, -1 for bad. */
static int answer(int fd, char *bytes, int held) {
	char *head = memmem(bytes, held, "\r\n\r\n", 4);
	if (!head) return 0;
	char *line = memchr(bytes, '\r', head - bytes + 1);
	char *target = memchr(bytes, ' ', line - bytes);
	if (!target) return -1;
	char *version = memchr(target + 1, ' ', line - target - 1);
	if (!version || memcmp(version + 1, "HTTP/1.1", 8)) return -1;
	long length = 0;
	int chunked = 0;
	for (char *at = line + 2; at < head + 2;) {
		char *end = memchr(at, '\r', head + 2 - at);
		char *colon = memchr(at, ':', end - at);
		if (!colon) return -1;
		if (colon - at == 14 && !strncasecmp(at, "Content-Length", 14)) {
			char *value = colon + 1;
			while (*value == ' ') value++;
			length = number(value, end);
		} else if (colon - at == 17 && !strncasecmp(at, "Transfer-Encoding", 17)) chunked = 1;
		at = end + 2;
	}
	char *body = head + 4;
	long sum = 0;
	int used;
	if (chunked) {
		char *at = body;
		for (;;) {
			char *end = memmem(at, bytes + held - at, "\r\n", 2);
			if (!end) return 0;
			long size = strtol(at, NULL, 16);
			at = end + 2;
			if (at + size + 2 > bytes + held) return 0;
			if (size == 0) { at += 2; break; }
			sum = sum * 1 + number(at, at + size);
			at += size + 2;
		}
		used = at - bytes;
	} else {
		if (body + length > bytes + held) return 0;
		sum = number(body, body + length);
		used = body + length - bytes;
	}
	char *query = memchr(target, '?', version - target);
	if (query) sum += parameter(query + 1, version, 'a') + parameter(query + 1, version, 'b');
	char digits[24], out[256];
	int count = snprintf(digits, sizeof digits, "%ld", sum);
	int size = snprintf(out, sizeof out,
		"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nDate: %s\r\nContent-Length: %d\r\n\r\n%s",
		date, count, digits);
	if (send(fd, out, size, MSG_NOSIGNAL) != size) return -1;
	return used;
}

int main(int argc, char **argv) {
	int listener = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0), on = 1;
	struct sockaddr_in address = { .sin_family = AF_INET, .sin_port = htons(atoi(argv[1])), .sin_addr.s_addr = htonl(INADDR_LOOPBACK) };
	setsockopt(listener, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on);
	if (bind(listener, (struct sockaddr *)&address, sizeof address) || listen(listener, 4096)) return 1;
	int loop = epoll_create1(0);
	struct epoll_event event = { .events = EPOLLIN, .data.fd = listener }, events[256];
	epoll_ctl(loop, EPOLL_CTL_ADD, listener, &event);
	printf("listening on 127.0.0.1:%s\n", argv[1]);
	fflush(stdout);
	for (;;) {
		int ready = epoll_wait(loop, events, 256, -1);
		time_t now = time(NULL);
		if (now != stamped) {
			struct tm parts;
			stamped = now;
			strftime(date, sizeof date, "%a, %d %b %Y %H:%M:%S GMT", gmtime_r(&now, &parts));
		}
		for (int index = 0; index < ready; index++) {
			int fd = events[index].data.fd;
			if (fd == listener) {
				for (int peer; (peer = accept4(listener, NULL, NULL, SOCK_NONBLOCK)) >= 0;) {
					if (peer >= MOST) { close(peer); continue; }
					setsockopt(peer, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on);
					peers[peer] = calloc(1, sizeof(struct peer));
					event.events = EPOLLIN | EPOLLET;
					event.data.fd = peer;
					epoll_ctl(loop, EPOLL_CTL_ADD, peer, &event);
				}
				continue;
			}
			struct peer *peer = peers[fd];
			int over = 0;
			for (;;) {
				int got = recv(fd, peer->bytes + peer->held, ROOM - peer->held, 0);
				if (got < 0 && errno == EAGAIN) break;
				if (got <= 0) { over = 1; break; }
				peer->held += got;
				int at = 0, used;
				while (at < peer->held && (used = answer(fd, peer->bytes + at, peer->held - at)) > 0) at += used;
				if (at < peer->held && used < 0) { over = 1; break; }
				memmove(peer->bytes, peer->bytes + at, peer->held - at);
				peer->held -= at;
				if (got < ROOM) break;
			}
			if (over) { close(fd); free(peer); peers[fd] = NULL; }
		}
	}
}
