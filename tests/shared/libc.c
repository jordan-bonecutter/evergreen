#include "loader.h"

int abs(int value) {
	return value < 0 ? -value : value;
}

unsigned long strlen(const char *text) {
	unsigned long length = 0;
	while (text[length])
		length++;
	return length;
}

double ldexp(double value, int exponent) {
	for (; exponent > 0; exponent--)
		value *= 2;
	for (; exponent < 0; exponent++)
		value /= 2;
	return value;
}

void qsort(void *items, unsigned long count, unsigned long size, int (*compare)(const void *, const void *)) {
	char *bytes = items;
	for (unsigned long sorted = 1; sorted < count; sorted++)
		for (unsigned long at = sorted; at > 0 && compare(bytes + (at - 1) * size, bytes + at * size) > 0; at--)
			for (unsigned long i = 0; i < size; i++) {
				char swapped = bytes[(at - 1) * size + i];
				bytes[(at - 1) * size + i] = bytes[at * size + i];
				bytes[at * size + i] = swapped;
			}
}

int snprintf(char *text, unsigned long size, const char *pattern, ...) {
	va_list arguments;
	va_start(arguments, pattern);
	int count = format(text, size, pattern, arguments);
	va_end(arguments);
	return count;
}

int __system_property_get(const char *name, char *value) {
	value[0] = 0;
	return 0;
}

static int unsupported(void) {
	return 38;
}

static char *no_environment[] = { 0 };
char **environ = no_environment;

static unsigned long arena[4096];
static unsigned long arena_used;

static void *calloc(unsigned long count, unsigned long size) {
	unsigned long words = (count * size + 7) / 8;
	if (arena_used + words > sizeof arena / sizeof arena[0])
		return 0;
	arena_used += words;
	return arena + arena_used - words;
}

static void free(void *unused) {
}

static int pthread_once(int *once, void (*routine)(void)) {
	if (!*once) {
		*once = 1;
		routine();
	}
	return 0;
}

static unsigned long stack_room[1 << 15];

static void *mmap(void *at, unsigned long bytes, int access, int flags, int descriptor, long offset) {
	return (char *)stack_room + sizeof stack_room - bytes;
}

static int mprotect(void *at, unsigned long bytes, int access) {
	return 0;
}

static int munmap(void *at, unsigned long bytes) {
	return 0;
}

static void *specific[8];
static unsigned keys;

static int pthread_key_create(unsigned *key, void (*destructor)(void *)) {
	*key = keys++;
	return 0;
}

static void *pthread_getspecific(unsigned key) {
	return specific[key];
}

static int pthread_setspecific(unsigned key, void *value) {
	specific[key] = value;
	return 0;
}

struct addrinfo {
	int flags, family, socktype, protocol;
	unsigned length;
	char *canonical;
	unsigned char *address;
	struct addrinfo *next;
};

static unsigned char six[28] = {10, 0, 0, 80, 0, 0, 0, 0, 0x20, 0x01, 0x0d, 0xb8};
static unsigned char four[16] = {2, 0, 0, 80, 192, 0, 2, 7};
static struct addrinfo second = {0, 2, 1, 6, 16, 0, four, 0};
static struct addrinfo first = {0, 10, 1, 6, 28, 0, six, &second};
int addrinfo_freed;

static int getaddrinfo(const char *host, const char *service, const void *hints, struct addrinfo **found) {
	const char *wanted = "lookup.test";
	while (*host && *host == *wanted)
		host++, wanted++;
	*found = *host == *wanted ? &first : 0;
	return *found ? 0 : 8;
}

static void freeaddrinfo(struct addrinfo *found) {
	addrinfo_freed += found == &first;
}

const struct import libc[] = {
	{"abs", abs}, {"strlen", strlen}, {"ldexp", ldexp}, {"qsort", qsort}, {"snprintf", snprintf},
	{"__system_property_get", __system_property_get}, {"posix_spawn", unsupported},
	{"posix_spawn_file_actions_init", unsupported}, {"posix_spawn_file_actions_adddup2", unsupported},
	{"posix_spawn_file_actions_destroy", unsupported}, {"posix_spawnattr_init", unsupported},
	{"posix_spawnattr_setflags", unsupported}, {"posix_spawnattr_setsigmask", unsupported},
	{"posix_spawnattr_setsigdefault", unsupported}, {"posix_spawnattr_destroy", unsupported},
	{"environ", &environ}, {"getaddrinfo", getaddrinfo}, {"freeaddrinfo", freeaddrinfo},
	{"calloc", calloc}, {"free", free}, {"pthread_once", pthread_once},
	{"pthread_key_create", pthread_key_create}, {"pthread_getspecific", pthread_getspecific},
	{"pthread_setspecific", pthread_setspecific}, {"mmap", mmap}, {"mprotect", mprotect},
	{"munmap", munmap}, {0, 0},
};
