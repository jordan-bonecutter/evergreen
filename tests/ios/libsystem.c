#include "dyld.h"

static long failed(long result) {
	return result < 0 && result > -4096 ? -1 : result;
}

static void quit(long code) {
	system(94, code, 0, 0, 0, 0, 0);
}

static long write(long fd, const void *bytes, word count) {
	return failed(system(64, fd, (long)bytes, count, 0, 0, 0));
}

static long read(long fd, void *bytes, word count) {
	return failed(system(63, fd, (long)bytes, count, 0, 0, 0));
}

long opened(const char *path, long flags, long mode) {
	long native = flags & 3;
	if (flags & 0x200)
		native |= 0x40;
	if (flags & 0x400)
		native |= 0x200;
	if (flags & 0x100000)
		native |= 0x4000;
	return failed(system(56, -100, (long)path, native, mode, 0, 0));
}

__asm__(".globl darwin_open\ndarwin_open:\n\tldr x2, [sp]\n\tb opened\n");
void darwin_open(void);

static long close(long fd) {
	return failed(system(57, fd, 0, 0, 0, 0, 0));
}

static long mmap(word address, word length, long protection, long flags, long fd, long offset) {
	long native = flags & 3;
	if (flags & 0x1000)
		native |= 0x20;
	return failed(system(222, address, length, protection, native, fd, offset));
}

static long pwrite(long fd, const void *bytes, word count, long offset) {
	return failed(system(68, fd, (long)bytes, count, offset, 0, 0));
}

static long mkdir(const char *path, long mode) {
	return failed(system(34, -100, (long)path, mode, 0, 0, 0));
}

static long readlink(const char *path, char *buffer, word count) {
	return failed(system(78, -100, (long)path, (long)buffer, count, 0, 0));
}

static long getentropy(void *buffer, word count) {
	if (count > 256)
		return -1;
	return system(278, (long)buffer, count, 0, 0, 0, 0) == (long)count ? 0 : -1;
}

static long clock_gettime(long clock, void *time) {
	return failed(system(113, clock == 6 ? 1 : clock, (long)time, 0, 0, 0, 0));
}

const struct import system_imports[] = {
	{"exit", quit},
	{"write", write},
	{"read", read},
	{"open", darwin_open},
	{"close", close},
	{"mmap", mmap},
	{"pwrite", pwrite},
	{"mkdir", mkdir},
	{"readlink", readlink},
	{"getentropy", getentropy},
	{"clock_gettime", clock_gettime},
	{0, 0},
};
