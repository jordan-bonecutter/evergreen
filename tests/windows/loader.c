#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define WIN __attribute__((ms_abi))

enum { MACHINE = 0x8664, PLUS = 0x20b, CONSOLE = 3, FIXED = 0x23, IMPORTS = 1, ADDRESSES = 12 };
enum { RWX = 0xe0000060, SECTION_ALIGNMENT = 0x1000, FILE_ALIGNMENT = 0x200 };
enum { HANDLES = 64, FIRST_HANDLE = 0x100 };

static unsigned char *file;
static size_t file_size;
static uint8_t *image;
static uint32_t last_error;
static uint16_t command_line[4096];
static uint16_t environment[65536];
extern char **environ;

static void fail(const char *why, const char *what) {
	fprintf(stderr, "windows stand-in: %s%s\n", why, what ? what : "");
	exit(3);
}

static uint32_t u16_at(size_t at) {
	if (at + 2 > file_size)
		fail("read past the end of the file", 0);
	return file[at] | file[at + 1] << 8;
}

static uint32_t u32_at(size_t at) {
	return u16_at(at) | u16_at(at + 2) << 16;
}

static uint64_t u64_at(size_t at) {
	return u32_at(at) | (uint64_t)u32_at(at + 4) << 32;
}

void misaligned(const char *name) {
	fail("the stack is not 16-byte aligned at a call to ", name);
}

struct handle {
	int fd;
	DIR *folder;
	int used;
};

static struct handle handles[HANDLES];

static int64_t new_handle(int fd) {
	for (int i = 3; i < HANDLES; i++)
		if (!handles[i].used) {
			handles[i] = (struct handle){fd, 0, 1};
			return FIRST_HANDLE + 4 * i;
		}
	fail("out of handles", 0);
	return -1;
}

static struct handle *found(int64_t value) {
	int64_t i = (value - FIRST_HANDLE) / 4;
	if (value < FIRST_HANDLE || (value - FIRST_HANDLE) % 4 || i >= HANDLES || !handles[i].used)
		return 0;
	return &handles[i];
}

static uint32_t from_errno(int error) {
	switch (error) {
	case ENOENT: return 2;
	case EACCES: case EPERM: case EISDIR: return 5;
	case EEXIST: return 183;
	case ENOTDIR: return 267;
	case ENOTEMPTY: return 145;
	default: return 31;
	}
}

static int failed(void) {
	last_error = from_errno(errno);
	return 0;
}

static void narrow(const uint16_t *wide, char *to, size_t room) {
	size_t at = 0;
	for (; *wide; wide++) {
		uint32_t c = *wide;
		if (c >= 0xd800 && c <= 0xdbff && wide[1] >= 0xdc00 && wide[1] <= 0xdfff) {
			c = 0x10000 + ((c & 0x3ff) << 10) + (wide[1] & 0x3ff);
			wide++;
		}
		if (at + 5 > room)
			fail("a path is too long", 0);
		if (c < 0x80) {
			to[at++] = c;
		} else if (c < 0x800) {
			to[at++] = 0xc0 | c >> 6;
			to[at++] = 0x80 | (c & 0x3f);
		} else if (c < 0x10000) {
			to[at++] = 0xe0 | c >> 12;
			to[at++] = 0x80 | (c >> 6 & 0x3f);
			to[at++] = 0x80 | (c & 0x3f);
		} else {
			to[at++] = 0xf0 | c >> 18;
			to[at++] = 0x80 | (c >> 12 & 0x3f);
			to[at++] = 0x80 | (c >> 6 & 0x3f);
			to[at++] = 0x80 | (c & 0x3f);
		}
	}
	to[at] = 0;
}

static size_t widen(const char *text, uint16_t *to, size_t room) {
	size_t at = 0;
	const unsigned char *s = (const unsigned char *)text;
	while (*s) {
		uint32_t c = *s++;
		if (c >= 0xf0) {
			c = (c & 7) << 18 | (s[0] & 0x3f) << 12 | (s[1] & 0x3f) << 6 | (s[2] & 0x3f);
			s += 3;
		} else if (c >= 0xe0) {
			c = (c & 15) << 12 | (s[0] & 0x3f) << 6 | (s[1] & 0x3f);
			s += 2;
		} else if (c >= 0xc0) {
			c = (c & 31) << 6 | (s[0] & 0x3f);
			s += 1;
		}
		if (at + 3 > room)
			fail("a name is too long", 0);
		if (c >= 0x10000) {
			to[at++] = 0xd800 | (c - 0x10000) >> 10;
			to[at++] = 0xdc00 | ((c - 0x10000) & 0x3ff);
		} else {
			to[at++] = c;
		}
	}
	to[at] = 0;
	return at;
}

WIN __attribute__((used)) void ExitProcess(uint32_t code) {
	fflush(stdout);
	exit(code);
}

WIN __attribute__((used)) int64_t GetStdHandle(uint32_t which) {
	if (which < 0xfffffff4 || which > 0xfffffff6)
		fail("GetStdHandle of an unknown device", 0);
	return FIRST_HANDLE + 4 * (0xfffffff6 - which);
}

WIN __attribute__((used)) uint32_t GetLastError(void) {
	return last_error;
}

WIN __attribute__((used)) int WriteFile(int64_t value, const void *bytes, uint32_t count, uint32_t *written, void *overlapped) {
	struct handle *h = found(value);
	if (!written || overlapped)
		fail("WriteFile without a count to write or with an overlapped record", 0);
	if (!h) {
		last_error = 6;
		return 0;
	}
	ssize_t done = write(h->fd, bytes, count);
	if (done < 0)
		return failed();
	*written = done;
	return 1;
}

WIN __attribute__((used)) int ReadFile(int64_t value, void *bytes, uint32_t count, uint32_t *done, void *overlapped) {
	struct handle *h = found(value);
	if (!done || overlapped)
		fail("ReadFile without a count to fill or with an overlapped record", 0);
	if (!h) {
		last_error = 6;
		return 0;
	}
	ssize_t got = read(h->fd, bytes, count);
	if (got < 0)
		return failed();
	*done = got;
	return 1;
}

WIN __attribute__((used)) int64_t CreateFileW(const uint16_t *path, uint32_t access, uint32_t share, void *security,
			       uint32_t disposition, uint32_t flags, void *template) {
	char name[4096];
	if (share != 7 || security || template)
		fail("CreateFileW with unexpected sharing, security or template", 0);
	narrow(path, name, sizeof name);
	int mode = 0;
	if (access == 0x80000000)
		mode = O_RDONLY;
	else if (access == 0x40000000)
		mode = O_WRONLY;
	else if (access == 0xc0000000)
		mode = O_RDWR;
	else if (access == 4)
		mode = O_WRONLY | O_APPEND;
	else if (access == 1)
		mode = O_RDONLY | O_DIRECTORY;
	else if (access == 0x80)
		mode = O_PATH;
	else
		fail("CreateFileW with an unknown access", 0);
	if (disposition == 2)
		mode |= O_CREAT | O_TRUNC;
	else if (disposition == 4)
		mode |= O_CREAT;
	else if (disposition != 3)
		fail("CreateFileW with an unknown disposition", 0);
	struct stat status;
	if (!(flags & 0x02000000) && stat(name, &status) == 0 && S_ISDIR(status.st_mode)) {
		last_error = 5;
		return -1;
	}
	int fd = open(name, mode, 0644);
	if (fd < 0) {
		failed();
		return -1;
	}
	return new_handle(fd);
}

WIN __attribute__((used)) int CloseHandle(int64_t value) {
	struct handle *h = found(value);
	if (!h || h->fd < 3) {
		last_error = 6;
		return 0;
	}
	if (h->folder)
		closedir(h->folder);
	else
		close(h->fd);
	h->used = 0;
	return 1;
}

WIN __attribute__((used)) int CreateDirectoryW(const uint16_t *path, void *security) {
	char name[4096];
	narrow(path, name, sizeof name);
	return mkdir(name, 0755) == 0 ? 1 : failed();
}

WIN __attribute__((used)) int DeleteFileW(const uint16_t *path) {
	char name[4096];
	narrow(path, name, sizeof name);
	return unlink(name) == 0 ? 1 : failed();
}

WIN __attribute__((used)) int MoveFileExW(const uint16_t *from, const uint16_t *to, uint32_t flags) {
	char source[4096], target[4096];
	if (flags != 1)
		fail("MoveFileExW without MOVEFILE_REPLACE_EXISTING", 0);
	narrow(from, source, sizeof source);
	narrow(to, target, sizeof target);
	return rename(source, target) == 0 ? 1 : failed();
}

WIN __attribute__((used)) int GetFileSizeEx(int64_t value, int64_t *size) {
	struct handle *h = found(value);
	struct stat status;
	if (!h || fstat(h->fd, &status) != 0)
		return failed();
	*size = status.st_size;
	return 1;
}

static int full_directory(struct handle *h, uint8_t *buffer, uint32_t count) {
	if (!h->folder) {
		h->folder = fdopendir(h->fd);
		if (!h->folder)
			return failed();
	}
	uint32_t at = 0, previous = 0;
	int any = 0;
	for (;;) {
		long place = telldir(h->folder);
		struct dirent *entry = readdir(h->folder);
		if (!entry)
			break;
		uint16_t name[1024];
		size_t units = widen(entry->d_name, name, 1024);
		uint32_t length = (68 + 2 * units + 7) & ~7u;
		if (at + length > count) {
			seekdir(h->folder, place);
			if (!any) {
				last_error = 122;
				return 0;
			}
			break;
		}
		memset(buffer + at, 0, length);
		uint32_t bytes = 2 * units;
		memcpy(buffer + at + 60, &bytes, 4);
		memcpy(buffer + at + 68, name, bytes);
		if (entry->d_type == DT_DIR)
			buffer[at + 56] = 0x10;
		if (any) {
			uint32_t next = at - previous;
			memcpy(buffer + previous, &next, 4);
		}
		previous = at;
		at += length;
		any = 1;
	}
	if (!any) {
		last_error = 18;
		return 0;
	}
	return 1;
}

WIN __attribute__((used)) int GetFileInformationByHandleEx(int64_t value, uint32_t class, void *buffer, uint32_t count) {
	struct handle *h = found(value);
	if (!h) {
		last_error = 6;
		return 0;
	}
	if (class == 0) {
		struct stat status;
		if (count < 40)
			fail("GetFileInformationByHandleEx FileBasicInfo into fewer than 40 bytes", 0);
		if (fstat(h->fd, &status) != 0)
			return failed();
		memset(buffer, 0, 40);
		((uint8_t *)buffer)[32] = S_ISDIR(status.st_mode) ? 0x10 : 0x80;
		return 1;
	}
	if (class == 14)
		return full_directory(h, buffer, count);
	fail("GetFileInformationByHandleEx of an unknown class", 0);
	return 0;
}

WIN __attribute__((used)) void *VirtualAlloc(void *address, size_t size, uint32_t kind, uint32_t protection) {
	if (address || kind != 0x3000 || protection != 4)
		fail("VirtualAlloc other than committed read-write pages anywhere", 0);
	void *pages = mmap(0, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
	if (pages == MAP_FAILED) {
		last_error = 8;
		return 0;
	}
	return pages;
}

WIN __attribute__((used)) int QueryPerformanceCounter(int64_t *count) {
	struct timespec now;
	clock_gettime(CLOCK_MONOTONIC, &now);
	*count = now.tv_sec * 10000000LL + now.tv_nsec / 100;
	return 1;
}

WIN __attribute__((used)) int QueryPerformanceFrequency(int64_t *frequency) {
	*frequency = 10000000;
	return 1;
}

WIN __attribute__((used)) void GetSystemTimeAsFileTime(uint64_t *time) {
	struct timespec now;
	clock_gettime(CLOCK_REALTIME, &now);
	*time = 116444736000000000ULL + now.tv_sec * 10000000ULL + now.tv_nsec / 100;
}

WIN __attribute__((used)) uint16_t *GetCommandLineW(void) {
	return command_line;
}

WIN __attribute__((used)) uint16_t *GetEnvironmentStringsW(void) {
	size_t at = 0;
	for (char **entry = environ; *entry; entry++) {
		if (at + strlen(*entry) * 2 + 3 > sizeof environment / 2)
			fail("the environment is too large", 0);
		at += widen(*entry, environment + at, sizeof environment / 2 - at) + 1;
	}
	environment[at] = 0;
	return environment;
}

#define TRAMPOLINE(name)                                                                       \
	extern void call_##name(void);                                                         \
	__asm__(".text\n"                                                                     \
		"call_" #name ":\n"                                                            \
		"pop %r11\n"                                                                   \
		"mov %r11, return_" #name "(%rip)\n"                                            \
		"test $15, %rsp\n"                                                             \
		"jnz 1f\n"                                                                     \
		"mov $0xcccccccccccccccc, %r11\n"                                               \
		"mov %r11, 0(%rsp)\n"                                                          \
		"mov %r11, 8(%rsp)\n"                                                          \
		"mov %r11, 16(%rsp)\n"                                                         \
		"mov %r11, 24(%rsp)\n"                                                         \
		"call " #name "\n"                                                             \
		"mov $0x5a5a5a5a5a5a5a5a, %rcx\n"                                               \
		"mov %rcx, %rdx\n"                                                             \
		"mov %rcx, %r8\n"                                                              \
		"mov %rcx, %r9\n"                                                              \
		"mov %rcx, %r10\n"                                                             \
		"mov %rcx, %r11\n"                                                             \
		"movq %rcx, %xmm1\n"                                                           \
		"movq %rcx, %xmm2\n"                                                           \
		"movq %rcx, %xmm3\n"                                                           \
		"movq %rcx, %xmm4\n"                                                           \
		"movq %rcx, %xmm5\n"                                                           \
		"push return_" #name "(%rip)\n"                                                 \
		"ret\n"                                                                        \
		"1: lea name_" #name "(%rip), %rdi\n"                                          \
		"and $-16, %rsp\n"                                                             \
		"call misaligned\n"                                                            \
		".data\n"                                                                      \
		"return_" #name ": .quad 0\n"                                                   \
		"name_" #name ": .asciz \"" #name "\"\n"                                       \
		".text\n");

TRAMPOLINE(ExitProcess)
TRAMPOLINE(GetStdHandle)
TRAMPOLINE(GetLastError)
TRAMPOLINE(WriteFile)
TRAMPOLINE(ReadFile)
TRAMPOLINE(CreateFileW)
TRAMPOLINE(CloseHandle)
TRAMPOLINE(CreateDirectoryW)
TRAMPOLINE(DeleteFileW)
TRAMPOLINE(MoveFileExW)
TRAMPOLINE(GetFileSizeEx)
TRAMPOLINE(GetFileInformationByHandleEx)
TRAMPOLINE(VirtualAlloc)
TRAMPOLINE(QueryPerformanceCounter)
TRAMPOLINE(QueryPerformanceFrequency)
TRAMPOLINE(GetSystemTimeAsFileTime)
TRAMPOLINE(GetCommandLineW)
TRAMPOLINE(GetEnvironmentStringsW)

static const struct {
	const char *name;
	void (*function)(void);
} kernel32[] = {
	{"ExitProcess", call_ExitProcess},
	{"GetStdHandle", call_GetStdHandle},
	{"GetLastError", call_GetLastError},
	{"WriteFile", call_WriteFile},
	{"ReadFile", call_ReadFile},
	{"CreateFileW", call_CreateFileW},
	{"CloseHandle", call_CloseHandle},
	{"CreateDirectoryW", call_CreateDirectoryW},
	{"DeleteFileW", call_DeleteFileW},
	{"MoveFileExW", call_MoveFileExW},
	{"GetFileSizeEx", call_GetFileSizeEx},
	{"GetFileInformationByHandleEx", call_GetFileInformationByHandleEx},
	{"VirtualAlloc", call_VirtualAlloc},
	{"QueryPerformanceCounter", call_QueryPerformanceCounter},
	{"QueryPerformanceFrequency", call_QueryPerformanceFrequency},
	{"GetSystemTimeAsFileTime", call_GetSystemTimeAsFileTime},
	{"GetCommandLineW", call_GetCommandLineW},
	{"GetEnvironmentStringsW", call_GetEnvironmentStringsW},
};

static void (*lookup(const char *name))(void) {
	for (size_t i = 0; i < sizeof kernel32 / sizeof kernel32[0]; i++)
		if (!strcmp(kernel32[i].name, name))
			return kernel32[i].function;
	fail("KERNEL32.dll has no ", name);
	return 0;
}

static const char *text_at(uint32_t at) {
	for (size_t i = at; i < file_size; i++)
		if (!file[i])
			return (const char *)file + at;
	fail("a name runs past the end of the file", 0);
	return 0;
}

struct layout {
	uint64_t base;
	uint32_t entry, image_size, headers, section_at, section_size, raw_size, raw_at, imports_at, imports_size;
	uint32_t addresses_at, addresses_size;
};

static uint32_t read_headers(struct layout *l, int print) {
	if (file_size < 0x40 || file[0] != 'M' || file[1] != 'Z')
		fail("no MZ signature", 0);
	uint32_t pe = u32_at(0x3c);
	if (u32_at(pe) != 0x4550)
		fail("no PE signature", 0);
	uint32_t coff = pe + 4, optional = coff + 20;
	if (u16_at(coff) != MACHINE || u16_at(coff + 2) != 1 || u16_at(coff + 16) != 0xf0 || u16_at(coff + 18) != FIXED)
		fail("not a fixed x86_64 executable with one section", 0);
	if (u16_at(optional) != PLUS || u16_at(optional + 68) != CONSOLE)
		fail("not a PE32+ console program", 0);
	l->entry = u32_at(optional + 16);
	l->base = u64_at(optional + 24);
	if (u32_at(optional + 32) != SECTION_ALIGNMENT || u32_at(optional + 36) != FILE_ALIGNMENT)
		fail("unexpected alignments", 0);
	l->image_size = u32_at(optional + 56);
	l->headers = u32_at(optional + 60);
	uint64_t reserve = u64_at(optional + 72), commit = u64_at(optional + 80);
	if (u32_at(optional + 108) != 16)
		fail("not 16 data directories", 0);
	l->imports_at = u32_at(optional + 112 + 8 * IMPORTS);
	l->imports_size = u32_at(optional + 116 + 8 * IMPORTS);
	l->addresses_at = u32_at(optional + 112 + 8 * ADDRESSES);
	l->addresses_size = u32_at(optional + 116 + 8 * ADDRESSES);
	for (int i = 0; i < 16; i++)
		if (i != IMPORTS && i != ADDRESSES && (u32_at(optional + 112 + 8 * i) || u32_at(optional + 116 + 8 * i)))
			fail("a data directory other than imports is used", 0);
	uint32_t section = optional + 0xf0;
	if (memcmp(file + section, ".text\0\0\0", 8) || u32_at(section + 36) != RWX)
		fail("the one section is not a read-write-execute .text", 0);
	l->section_size = u32_at(section + 8);
	l->section_at = u32_at(section + 12);
	l->raw_size = u32_at(section + 16);
	l->raw_at = u32_at(section + 20);
	if (l->raw_at != l->section_at || l->raw_at % FILE_ALIGNMENT || l->raw_size % FILE_ALIGNMENT ||
	    l->raw_size < l->section_size || l->raw_at + l->raw_size != file_size)
		fail("the section's file bytes do not match its address", 0);
	if (l->headers % FILE_ALIGNMENT || l->headers < section + 40 || l->headers > l->section_at)
		fail("the headers are not where they say", 0);
	uint32_t end = l->section_at + l->section_size;
	if (l->image_size != ((end + SECTION_ALIGNMENT - 1) & ~(SECTION_ALIGNMENT - 1)))
		fail("the image size does not cover the section", 0);
	if (l->entry < l->section_at || l->entry >= end || l->imports_at < l->section_at ||
	    l->imports_at + l->imports_size > end || l->addresses_at + l->addresses_size > end)
		fail("the entry or the import tables lie outside the section", 0);
	if (reserve != commit)
		fail("the stack is not committed whole", 0);
	if (print) {
		printf("pe32+ x86_64 console executable at %llx, entry +%x, relocations stripped\n",
		       (unsigned long long)l->base, l->entry);
		printf("section .text rwx at +%x, file +%x\n", l->section_at, l->raw_at);
		printf("stack %llx reserved and committed\n", (unsigned long long)reserve);
	}
	return 0;
}

static void bind(struct layout *l, int print) {
	int libraries = 0;
	for (uint32_t d = l->imports_at;; d += 20) {
		uint32_t lookups = u32_at(d), named = u32_at(d + 12), addresses = u32_at(d + 16);
		if (!lookups && !named && !addresses)
			break;
		const char *library = text_at(named);
		if (strcmp(library, "KERNEL32.dll"))
			fail("imports from a library other than KERNEL32.dll: ", library);
		if (addresses < l->addresses_at || addresses >= l->addresses_at + l->addresses_size)
			fail("an import address table outside the IAT directory", 0);
		if (print)
			printf("library %s\n", library);
		for (uint32_t i = 0;; i++) {
			uint64_t lookup_entry = u64_at(lookups + 8 * i);
			if (u64_at(addresses + 8 * i) != lookup_entry)
				fail("the address table is not a copy of the lookup table", 0);
			if (!lookup_entry)
				break;
			if (lookup_entry >> 63)
				fail("an import by ordinal", 0);
			const char *name = text_at(lookup_entry + 2);
			void (*function)(void) = lookup(name);
			if (print)
				printf("import %s at +%x\n", name, addresses + 8 * i);
			memcpy(image + addresses + 8 * i, &function, 8);
		}
		libraries++;
	}
	if (libraries != 1)
		fail("not exactly one imported library", 0);
}

static size_t put(size_t at, uint16_t unit) {
	if (at + 2 > sizeof command_line / 2)
		fail("the command line is too long", 0);
	command_line[at] = unit;
	return at + 1;
}

static size_t quoted(size_t at, const uint16_t *wide, size_t units) {
	at = put(at, '"');
	for (size_t i = 0; i < units; i++) {
		size_t slashes = 0;
		while (i < units && wide[i] == '\\') {
			slashes++;
			i++;
		}
		size_t doubled = i == units || wide[i] == '"' ? 2 * slashes : slashes;
		for (size_t k = 0; k < doubled; k++)
			at = put(at, '\\');
		if (i == units)
			break;
		if (wide[i] == '"')
			at = put(at, '\\');
		at = put(at, wide[i]);
	}
	return put(at, '"');
}

static void quote(char **arguments, int count) {
	size_t at = 0;
	for (int i = 0; i < count; i++) {
		uint16_t wide[1024];
		size_t units = widen(arguments[i], wide, 1024);
		if (i)
			at = put(at, ' ');
		if (i && (units == 0 || strpbrk(arguments[i], " \t\"")))
			at = quoted(at, wide, units);
		else
			for (size_t k = 0; k < units; k++)
				at = put(at, wide[k]);
	}
	command_line[at] = 0;
}

int main(int count, char **arguments) {
	if (count < 3 || (strcmp(arguments[1], "summary") && strcmp(arguments[1], "run") && strcmp(arguments[1], "line")))
		fail("usage: loader summary|run program.exe [arguments] | line program.exe 'command line'", 0);
	FILE *f = fopen(arguments[2], "rb");
	if (!f)
		fail("cannot open ", arguments[2]);
	fseek(f, 0, SEEK_END);
	file_size = ftell(f);
	fseek(f, 0, SEEK_SET);
	file = malloc(file_size);
	if (fread(file, 1, file_size, f) != file_size)
		fail("cannot read ", arguments[2]);
	fclose(f);
	int print = !strcmp(arguments[1], "summary");
	struct layout l;
	read_headers(&l, print);
	image = mmap((void *)l.base, l.image_size, PROT_READ | PROT_WRITE | PROT_EXEC,
		     MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
	if (image != (uint8_t *)l.base)
		fail("cannot map the image at its base", 0);
	memcpy(image, file, l.headers);
	memcpy(image + l.section_at, file + l.raw_at, l.section_size);
	bind(&l, print);
	if (print)
		return 0;
	handles[0] = (struct handle){0, 0, 1};
	handles[1] = (struct handle){1, 0, 1};
	handles[2] = (struct handle){2, 0, 1};
	if (!strcmp(arguments[1], "line"))
		widen(count > 3 ? arguments[3] : "", command_line, sizeof command_line / 2);
	else
		quote(arguments + 2, count - 2);
	fflush(stdout);
	((WIN void (*)(void))(image + l.entry))();
	fail("the entry point returned", 0);
	return 0;
}
