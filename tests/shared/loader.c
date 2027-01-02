#include <stdarg.h>
#include "loader.h"

typedef unsigned long word;

struct header {
	unsigned char identity[16];
	unsigned short type, machine;
	unsigned version;
	word entry, segments_at, sections_at;
	unsigned flags;
	unsigned short size, segment_size, segments, section_size, sections, names;
};

enum { LOAD = 1, DYNAMIC = 2, EXECUTE = 1, WRITE = 2 };
enum { HASH = 4, STRINGS = 5, SYMBOLS = 6, INIT = 12 };

#ifdef __arm__
/* ELF32, whose relocations keep their addends where they point. */
struct segment {
	unsigned type;
	word offset, address, physical, file_size, size;
	unsigned flags;
	word alignment;
};

struct symbol {
	unsigned name;
	word value, size;
	unsigned char info, other;
	unsigned short section;
};

struct relocation {
	word offset, info;
};

enum { RELOCATIONS = 17, RELOCATIONS_SIZE = 18 };
enum { ABSOLUTE = 2, GLOBAL = 21, JUMP = 22, RELATIVE = 23 };
enum { EXIT = 248, WRITE_TO = 4, OPEN_AT = 322, READ = 3, MAP = 192, PROTECT = 125 };
#define KIND(info) ((info) & 0xff)
#define SYMBOL(info) ((info) >> 8)
#define ADDEND(relocation, where) (*(where))

static long system(long number, long a, long b, long c, long d, long e, long f) {
	register long r7 __asm__("r7") = number;
	register long r0 __asm__("r0") = a;
	register long r1 __asm__("r1") = b;
	register long r2 __asm__("r2") = c;
	register long r3 __asm__("r3") = d;
	register long r4 __asm__("r4") = e;
	register long r5 __asm__("r5") = f;
	__asm__ volatile("svc #0" : "+r"(r0) : "r"(r7), "r"(r1), "r"(r2), "r"(r3), "r"(r4), "r"(r5) : "memory");
	return r0;
}
#else
struct segment {
	unsigned type, flags;
	word offset, address, physical, file_size, size, alignment;
};

struct symbol {
	unsigned name;
	unsigned char info, other;
	unsigned short section;
	word value, size;
};

struct relocation {
	word offset, info;
	long addend;
};

enum { RELOCATIONS = 7, RELOCATIONS_SIZE = 8 };
enum { ABSOLUTE = 257, GLOBAL = 1025, JUMP = 1026, RELATIVE = 1027 };
enum { EXIT = 94, WRITE_TO = 64, OPEN_AT = 56, READ = 63, MAP = 222, PROTECT = 226 };
#define KIND(info) ((unsigned)(info))
#define SYMBOL(info) ((info) >> 32)
#define ADDEND(relocation, where) ((relocation).addend)

static long system(long number, long a, long b, long c, long d, long e, long f) {
	register long x8 __asm__("x8") = number;
	register long x0 __asm__("x0") = a;
	register long x1 __asm__("x1") = b;
	register long x2 __asm__("x2") = c;
	register long x3 __asm__("x3") = d;
	register long x4 __asm__("x4") = e;
	register long x5 __asm__("x5") = f;
	__asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory");
	return x0;
}
#endif

void *memcpy(void *to, const void *from, word count) {
	for (word i = 0; i < count; i++)
		((char *)to)[i] = ((const char *)from)[i];
	return to;
}

void *memset(void *to, int value, word count) {
	for (word i = 0; i < count; i++)
		((char *)to)[i] = value;
	return to;
}

static int same(const char *a, const char *b) {
	while (*a && *a == *b)
		a++, b++;
	return *a == *b;
}

static void stop(const char *why, const char *what) {
	say("%s %s\n", why, what);
	system(EXIT, 1, 0, 0, 0, 0, 0);
}

static char *digits(char *out, char *end, unsigned long value) {
	char buffer[20];
	int count = 0;
	do
		buffer[count++] = '0' + value % 10;
	while (value /= 10);
	while (count)
		if (out < end)
			*out++ = buffer[--count];
		else
			count--;
	return out;
}

int format(char *text, word size, const char *pattern, va_list arguments) {
	char *out = text, *end = text + size - 1;
	for (; *pattern; pattern++) {
		if (*pattern != '%') {
			if (out < end)
				*out++ = *pattern;
			continue;
		}
		pattern++;
		if (*pattern == 's') {
			for (const char *from = va_arg(arguments, const char *); *from; from++)
				if (out < end)
					*out++ = *from;
		} else if (*pattern == 'd') {
			long value = va_arg(arguments, int);
			if (value < 0 && out < end)
				*out++ = '-';
			out = digits(out, end, value < 0 ? -value : value);
		} else {
			double value = va_arg(arguments, double);
			pattern += 2;
			if (value < 0 && out < end)
				*out++ = '-';
			unsigned long tenths = (value < 0 ? -value : value) * 10 + 0.5;
			out = digits(out, end, tenths / 10);
			if (out < end)
				*out++ = '.';
			out = digits(out, end, tenths % 10);
		}
	}
	*out = 0;
	return out - text;
}

int say(const char *pattern, ...) {
	char text[256];
	va_list arguments;
	va_start(arguments, pattern);
	int count = format(text, sizeof text, pattern, arguments);
	va_end(arguments);
	system(WRITE_TO, 1, (long)text, count, 0, 0, 0);
	return count;
}

static unsigned long hash(const char *name) {
	unsigned long value = 0;
	for (; *name; name++) {
		value = (value << 4) + (unsigned char)*name;
		unsigned long high = value & 0xf0000000;
		value = (value ^ (high >> 24)) & ~high;
	}
	return value;
}

static word offered(const char *name) {
	for (const struct import *import = libc; import->name; import++)
		if (same(import->name, name))
			return (word)import->function;
	for (const struct import *import = imports; import->name; import++)
		if (same(import->name, name))
			return (word)import->function;
	stop("the host has no", name);
	return 0;
}

void *load(const char *path, const char *name) {
	static char file[8 << 20];
	long descriptor = system(OPEN_AT, -100, (long)path, 0, 0, 0, 0);
	if (descriptor < 0)
		stop("cannot open", path);
	long size = 0, got;
	while ((got = system(READ, descriptor, (long)file + size, sizeof file - size, 0, 0, 0)) > 0)
		size += got;
	if (size == sizeof file)
		stop("the library is larger than the loader's buffer", path);
	struct header *header = (struct header *)file;
	struct segment *segments = (struct segment *)(file + header->segments_at);
	word span = 0;
	for (int i = 0; i < header->segments; i++)
		if (segments[i].type == LOAD && segments[i].address + segments[i].size > span)
			span = segments[i].address + segments[i].size;
	span = (span + 0xffff) & ~0xfffful;
	char *base = (char *)system(MAP, 0, span, 3, 0x22, -1, 0);
	word *dynamic = 0;
	for (int i = 0; i < header->segments; i++) {
		if (segments[i].type == DYNAMIC)
			dynamic = (word *)(base + segments[i].address);
		if (segments[i].type != LOAD)
			continue;
		if (segments[i].address % segments[i].alignment != segments[i].offset % segments[i].alignment)
			stop("a segment is not aligned in", path);
		if ((segments[i].flags & EXECUTE) && (segments[i].flags & WRITE))
			stop("a segment is writable and executable in", path);
		memcpy(base + segments[i].address, file + segments[i].offset, segments[i].file_size);
	}
	if (!dynamic)
		stop("no dynamic segment in", path);
	unsigned *buckets = 0;
	const char *strings = 0;
	struct symbol *symbols = 0;
	struct relocation *relocations = 0;
	word relocations_size = 0, init = 0;
	for (word *entry = dynamic; entry[0]; entry += 2) {
		if (entry[0] == INIT)
			init = entry[1];
		if (entry[0] == HASH)
			buckets = (unsigned *)(base + entry[1]);
		if (entry[0] == STRINGS)
			strings = base + entry[1];
		if (entry[0] == SYMBOLS)
			symbols = (struct symbol *)(base + entry[1]);
		if (entry[0] == RELOCATIONS)
			relocations = (struct relocation *)(base + entry[1]);
		if (entry[0] == RELOCATIONS_SIZE)
			relocations_size = entry[1];
	}
	if (!buckets || !strings || !symbols)
		stop("no symbols in", path);
	for (word i = 0; i < relocations_size / sizeof *relocations; i++) {
		word *where = (word *)(base + relocations[i].offset);
		unsigned kind = KIND(relocations[i].info);
		const char *wanted = strings + symbols[SYMBOL(relocations[i].info)].name;
		if (kind == RELATIVE)
			*where = (word)base + ADDEND(relocations[i], where);
		else if (kind == GLOBAL || kind == JUMP || kind == ABSOLUTE)
			*where = offered(wanted) + ADDEND(relocations[i], where);
		else
			stop("unknown relocation in", path);
	}
	for (int i = 0; i < header->segments; i++)
		if (segments[i].type == LOAD && (segments[i].flags & EXECUTE))
			system(PROTECT, (long)base + (segments[i].address & ~0xffful), ((segments[i].address & 0xfff) + segments[i].size + 0xfff) & ~0xffful, 5, 0, 0, 0);
	if (init)
		((void (*)(void))(base + init))();
	for (unsigned at = buckets[2 + hash(name) % buckets[0]]; at; at = buckets[2 + buckets[0] + at])
		if (same(strings + symbols[at].name, name) && symbols[at].section)
			return base + symbols[at].value;
	stop("the object exports no", name);
	return 0;
}

void *entry(int argc, char **argv, const char *name) {
	if (argc < 2)
		stop("usage:", "host OBJECT");
	return load(argv[1], name);
}

int main(int argc, char **argv);

void begin(long *stack) {
	system(EXIT, main(stack[0], (char **)(stack + 1)), 0, 0, 0, 0, 0);
}

#ifdef __arm__
__asm__(".globl _start\n.arm\n_start:\n\tmov fp, #0\n\tmov r0, sp\n\tbl begin\n");
#else
__asm__(".globl _start\n_start:\n\tmov x29, #0\n\tmov x0, sp\n\tbl begin\n");
#endif
