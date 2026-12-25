#include <stdarg.h>
#include "dyld.h"

enum { MAGIC = 0xfeedfacf, ARM64 = 0x100000c, EXECUTE = 2, PIE = 0x200000, PAGE = 0x4000 };
enum { SEGMENT = 0x19, SYMTAB = 2, DYSYMTAB = 0xb, DYLIB = 0xc, DYLINKER = 0xe, UUID = 0x1b };
enum { BUILD = 0x32, INFO = 0x80000022, MAIN = 0x80000028 };

struct header {
	unsigned magic, cpu, subtype, type, count, size, flags, reserved;
};

struct command {
	unsigned kind, size;
};

struct segment {
	unsigned kind, size;
	char name[16];
	word address, memory, offset, file_size;
	unsigned most, access, sections, flags;
};

struct section {
	char name[16], owner[16];
	word address, size;
	unsigned offset, alignment, relocations_at, relocations, flags, reserved[3];
};

struct symbol {
	unsigned name;
	unsigned char type, section;
	unsigned short description;
	word value;
};

long system(long number, long a, long b, long c, long d, long e, long f) {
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

int same(const char *a, const char *b) {
	while (*a && *a == *b)
		a++, b++;
	return *a == *b;
}

static char *digits(char *out, char *end, word value, int base) {
	char buffer[24];
	int count = 0;
	do
		buffer[count++] = "0123456789abcdef"[value % base];
	while (value /= base);
	while (count && out < end)
		*out++ = buffer[--count];
	return out;
}

int say(const char *pattern, ...) {
	char text[512], *out = text, *end = text + sizeof text - 1;
	va_list arguments;
	va_start(arguments, pattern);
	for (; *pattern; pattern++) {
		if (*pattern != '%') {
			if (out < end)
				*out++ = *pattern;
			continue;
		}
		pattern++;
		if (*pattern == 's')
			for (const char *from = va_arg(arguments, const char *); *from; from++)
				if (out < end)
					*out++ = *from;
		if (*pattern == 'd')
			out = digits(out, end, va_arg(arguments, word), 10);
		if (*pattern == 'x')
			out = digits(out, end, va_arg(arguments, word), 16);
	}
	va_end(arguments);
	system(64, 1, (long)text, out - text, 0, 0, 0);
	return out - text;
}

void stop(const char *why, const char *what) {
	say("%s %s\n", why, what);
	system(94, 1, 0, 0, 0, 0, 0);
}

static void need(int holds, const char *why) {
	if (!holds)
		stop("not a valid iOS executable:", why);
}

static word uleb(const unsigned char **at) {
	word value = 0;
	int shift = 0;
	for (;;) {
		unsigned char byte = *(*at)++;
		value |= (word)(byte & 0x7f) << shift;
		shift += 7;
		if (!(byte & 0x80))
			return value;
	}
}

static word offered(const char *name) {
	if (*name != '_')
		stop("an import without a leading underscore:", name);
	for (const struct import *const *table = tables; *table; table++)
		for (const struct import *import = *table; import->name; import++)
			if (same(import->name, name + 1))
				return (word)import->function;
	stop("the stand-in has no", name);
	return 0;
}

static const char *access_name(unsigned access) {
	static const char *names[] = {"---", "r--", "-w-", "rw-", "--x", "r-x", "-wx", "rwx"};
	return names[access & 7];
}

typedef long (*entry_point)(long, char **, char **, char **);

entry_point load(const char *path, int quiet) {
	static char file[1 << 22];
	long descriptor = system(56, -100, (long)path, 0, 0, 0, 0);
	if (descriptor < 0)
		stop("cannot open", path);
	long size = 0, got;
	while ((got = system(63, descriptor, (long)file + size, sizeof file - size, 0, 0, 0)) > 0)
		size += got;
	struct header *header = (struct header *)file;
	need(header->magic == MAGIC, "magic");
	need(header->cpu == ARM64 && header->subtype == 0, "cpu");
	need(header->type == EXECUTE, "file type");
	need(header->flags & PIE, "position independence");
	struct segment *segments[8];
	int segment_count = 0;
	struct section *text = 0, *slot = 0;
	struct symbol *symbols = 0;
	const char *strings = 0;
	unsigned symbol_count = 0, undefined = 0, binds_at = 0, binds_size = 0, libraries = 0, dylinker = 0;
	unsigned platform = 0;
	word entry = 0;
	const char *library_names[16];
	char *at = file + sizeof *header;
	for (unsigned i = 0; i < header->count; i++) {
		struct command *command = (struct command *)at;
		need(command->size % 8 == 0 && at + command->size <= file + sizeof *header + header->size, "command size");
		if (command->kind == SEGMENT) {
			struct segment *segment = (struct segment *)at;
			need(segment_count < 8, "segment count");
			need(segment->size == sizeof *segment + segment->sections * sizeof(struct section), "segment size");
			need(!((segment->access & 2) && (segment->access & 4)), "writable and executable");
			struct section *sections = (struct section *)(segment + 1);
			for (unsigned s = 0; s < segment->sections; s++) {
				need(same(sections[s].owner, segment->name), "section owner");
				need(sections[s].address >= segment->address && sections[s].address + sections[s].size <= segment->address + segment->memory, "section inside segment");
				if (same(sections[s].name, "__text"))
					text = &sections[s];
				if (same(sections[s].name, "__const"))
					slot = &sections[s];
			}
			segments[segment_count++] = segment;
		} else if (command->kind == SYMTAB) {
			unsigned *fields = (unsigned *)at;
			symbols = (struct symbol *)(file + fields[2]);
			symbol_count = fields[3];
			strings = file + fields[4];
			need(fields[4] + fields[5] <= (word)size, "string table inside the file");
		} else if (command->kind == DYSYMTAB) {
			unsigned *fields = (unsigned *)at;
			undefined = fields[7];
		} else if (command->kind == INFO) {
			unsigned *fields = (unsigned *)at;
			need(fields[3] == 0 && fields[7] == 0 && fields[9] == 0 && fields[11] == 0, "only non-lazy binds");
			binds_at = fields[4];
			binds_size = fields[5];
		} else if (command->kind == DYLIB) {
			need(libraries < 16, "library count");
			library_names[libraries++] = at + ((unsigned *)at)[2];
		} else if (command->kind == DYLINKER) {
			need(same(at + ((unsigned *)at)[2], "/usr/lib/dyld"), "dynamic linker");
			dylinker = 1;
		} else if (command->kind == BUILD) {
			platform = ((unsigned *)at)[2];
		} else if (command->kind == MAIN) {
			entry = *(word *)(at + 8);
		} else if (command->kind != UUID) {
			stop("not a valid iOS executable:", "unknown load command");
		}
		at += command->size;
	}
	need(at == file + sizeof *header + header->size, "commands add up");
	need(dylinker && platform == 2 && entry && text && slot, "dyld, iOS, an entry, code and a slot");
	need(segment_count == 4, "four segments");
	need(same(segments[0]->name, "__PAGEZERO") && segments[0]->address == 0 && segments[0]->file_size == 0, "page zero");
	need(same(segments[1]->name, "__TEXT") && segments[1]->offset == 0, "__TEXT holds the header");
	need(same(segments[2]->name, "__DATA") && same(segments[3]->name, "__LINKEDIT"), "segment order");
	word base = segments[1]->address;
	for (int i = 1; i < segment_count; i++) {
		need(segments[i]->address % PAGE == 0 && segments[i]->offset % PAGE == 0, "page alignment");
		need(segments[i]->address == segments[i - 1]->address + segments[i - 1]->memory, "segments are contiguous");
		need(segments[i]->address - base == segments[i]->offset, "file mirrors memory");
		need(segments[i]->file_size <= segments[i]->memory, "file size within memory size");
	}
	need(segments[3]->offset + segments[3]->file_size == (word)size, "__LINKEDIT ends the file");
	need(entry == text->offset && text->address - base == text->offset, "the entry starts the code");
	need(slot->address + 8 == text->address && *(word *)(file + slot->offset) + slot->address == segments[2]->address, "the slot finds __DATA");
	need(undefined == symbol_count, "every symbol is imported");
	need(binds_at >= segments[3]->offset && binds_at + binds_size <= (word)size, "binds inside __LINKEDIT");
	if (!quiet) {
		say("mach-o arm64 executable for iOS, %d load commands\n", (word)header->count);
		for (int i = 0; i < segment_count; i++)
			say("segment %s at +%x size %x file %x %s\n", segments[i]->name, segments[i]->address - (i ? base : 0), segments[i]->memory, segments[i]->file_size, access_name(segments[i]->access));
		for (unsigned i = 0; i < libraries; i++)
			say("library %d %s\n", (word)i + 1, library_names[i]);
	}
	word span = segments[3]->address + segments[3]->memory - base;
	char *image = (char *)system(222, 0, span, 3, 0x22, -1, 0);
	for (int i = 1; i < segment_count; i++)
		memcpy(image + (segments[i]->address - base), file + segments[i]->offset, segments[i]->file_size);
	const unsigned char *code = (const unsigned char *)file + binds_at, *end = code + binds_size;
	word ordinal = 0, address = 0, bound = 0;
	const char *name = 0;
	while (code < end) {
		unsigned char byte = *code++, immediate = byte & 0xf;
		switch (byte & 0xf0) {
		case 0x00:
			code = end;
			break;
		case 0x10:
			ordinal = immediate;
			break;
		case 0x40:
			name = (const char *)code;
			while (*code++)
				;
			break;
		case 0x50:
			need(immediate == 1, "pointer binds");
			break;
		case 0x70:
			need(immediate == 2, "binds into __DATA");
			address = segments[2]->address - base + uleb(&code);
			break;
		case 0x90:
			need(ordinal >= 1 && ordinal <= libraries && name, "bind names a library and a symbol");
			need(address + 8 <= segments[2]->address - base + segments[2]->memory, "bind inside __DATA");
			need(bound < symbol_count && same(strings + symbols[bound].name, name) && symbols[bound].description >> 8 == ordinal, "symbol table matches the binds");
			if (!quiet)
				say("bind %s from library %d at __DATA+%x\n", name, ordinal, address - (segments[2]->address - base));
			*(word *)(image + address) = offered(name);
			address += 8;
			bound++;
			break;
		default:
			stop("not a valid iOS executable:", "unknown bind opcode");
		}
	}
	need(bound == symbol_count, "every symbol is bound");
	system(226, (long)image, segments[1]->memory, 5, 0, 0, 0);
	return (entry_point)(image + entry);
}

int main(int argc, char **argv, char **envp);

void begin(long *stack) {
	long argc = stack[0];
	system(94, main(argc, (char **)(stack + 1), (char **)(stack + 2 + argc)), 0, 0, 0, 0, 0);
}

__asm__(".globl _start\n_start:\n\tmov x29, #0\n\tmov x0, sp\n\tbl begin\n");
