#ifdef FREESTANDING
#include "loader.h"
void *entry(int argc, char **argv, const char *name);
const struct import imports[] = {{0, 0}};
static void on_thread(void *(*run)(void *)) {
	run(0);
}
#else
#include <dlfcn.h>
#include <pthread.h>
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
static void on_thread(void *(*run)(void *)) {
	pthread_t thread;
	pthread_create(&thread, 0, run, 0);
	pthread_join(thread, 0);
}
#endif
