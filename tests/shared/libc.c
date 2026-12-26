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

char **environ;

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
	{"environ", &environ}, {"getaddrinfo", getaddrinfo}, {"freeaddrinfo", freeaddrinfo}, {0, 0},
};
