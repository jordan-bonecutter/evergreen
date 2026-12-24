#include <stdarg.h>

struct import {
	const char *name;
	void *function;
};

extern const struct import libc[];
extern const struct import imports[];

void *load(const char *path, const char *name);
int format(char *text, unsigned long size, const char *pattern, va_list arguments);
int say(const char *pattern, ...);
