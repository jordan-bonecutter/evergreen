#ifdef FREESTANDING
#include "loader.h"
void *entry(int argc, char **argv, const char *name);
const struct import imports[] = {{0, 0}};
#else
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#define say printf
static void *entry(int argc, char **argv, const char *name) {
	void *object = argc > 1 ? dlopen(argv[1], RTLD_NOW) : 0;
	void *found = object ? dlsym(object, name) : 0;
	if (!found) {
		fprintf(stderr, "%s\n", argc > 1 ? dlerror() : "usage: host OBJECT");
		exit(1);
	}
	return found;
}
#endif
