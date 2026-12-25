typedef unsigned long word;

struct import {
	const char *name;
	void *function;
};

extern const struct import system_imports[];
extern const struct import objc_imports[];
extern const struct import uikit_imports[];
extern const struct import gles_imports[];
extern const struct import *const tables[];

long system(long number, long a, long b, long c, long d, long e, long f);
int say(const char *pattern, ...);
int same(const char *a, const char *b);
void stop(const char *why, const char *what);
long (*load(const char *path, int quiet))(long, char **, char **, char **);
void objc_start(void);
