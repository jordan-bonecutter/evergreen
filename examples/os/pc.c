#include <fcntl.h>
#include <linux/kvm.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

enum { MEMORY = 256 << 20, RECORD = 0x9000, MAP = 0x9100, SEARCHED = 8192 };
enum { COM1 = 0x3F8, LINE_CONTROL = COM1 + 3, LINE_STATUS = COM1 + 5, DIVISOR_LATCH = 0x80, DEBUG_EXIT = 0xF4 };

struct multiboot {
	uint32_t magic, flags, checksum, header, load, load_end, bss_end, entry;
};

struct map_entry {
	uint32_t size;
	uint64_t base, length;
	uint32_t kind;
} __attribute__((packed));

static void fail(const char *what) {
	perror(what);
	exit(100);
}

static uint8_t *image(const char *path, long *size) {
	FILE *file = fopen(path, "rb");
	if (!file)
		fail(path);
	fseek(file, 0, SEEK_END);
	*size = ftell(file);
	rewind(file);
	uint8_t *bytes = malloc(*size);
	if (fread(bytes, 1, *size, file) != (size_t)*size)
		fail("read");
	fclose(file);
	return bytes;
}

static struct multiboot *find_header(uint8_t *bytes, long size, long *offset) {
	for (long at = 0; at + 32 <= size && at < SEARCHED; at += 4) {
		struct multiboot *found = (struct multiboot *)(bytes + at);
		if (found->magic == 0x1BADB002 && found->magic + found->flags + found->checksum == 0) {
			*offset = at;
			return found;
		}
	}
	fprintf(stderr, "no multiboot header\n");
	exit(100);
}

static uint32_t place(uint8_t *ram, uint8_t *bytes, long size) {
	long offset;
	struct multiboot *found = find_header(bytes, size, &offset);
	if (!(found->flags & 0x10000)) {
		fprintf(stderr, "multiboot header gives no addresses\n");
		exit(100);
	}
	long start = offset - (found->header - found->load);
	long count = found->load_end ? found->load_end - found->load : size - start;
	if (found->bss_end > MEMORY || start < 0 || start + count > size) {
		fprintf(stderr, "image does not fit\n");
		exit(100);
	}
	memcpy(ram + found->load, bytes + start, count);
	memset(ram + found->load + count, 0, found->bss_end - found->load - count);
	struct map_entry map[] = {
		{20, 0, 0x9F000, 1},
		{20, 0x9F000, 0x61000, 2},
		{20, 0x100000, MEMORY - 0x100000, 1},
	};
	memcpy(ram + MAP, map, sizeof map);
	uint32_t record[13] = {0x41, 639, (MEMORY >> 10) - 1024};
	record[11] = sizeof map;
	record[12] = MAP;
	memcpy(ram + RECORD, record, sizeof record);
	return found->entry;
}

static void segment(struct kvm_segment *s, int selector, int type) {
	memset(s, 0, sizeof *s);
	s->selector = selector;
	s->limit = 0xFFFFFFFF;
	s->type = type;
	s->present = 1;
	s->s = 1;
	s->db = 1;
	s->g = 1;
}

int main(int argc, char **argv) {
	if (argc != 2) {
		fprintf(stderr, "usage: pc image\n");
		return 100;
	}
	long size;
	uint8_t *bytes = image(argv[1], &size);
	int kvm = open("/dev/kvm", O_RDWR | O_CLOEXEC);
	if (kvm < 0)
		fail("/dev/kvm");
	int vm = ioctl(kvm, KVM_CREATE_VM, 0);
	if (vm < 0)
		fail("KVM_CREATE_VM");
	uint8_t *ram = mmap(0, MEMORY, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
	if (ram == MAP_FAILED)
		fail("mmap");
	struct kvm_userspace_memory_region region = {0, 0, 0, MEMORY, (uint64_t)ram};
	if (ioctl(vm, KVM_SET_USER_MEMORY_REGION, &region) < 0)
		fail("KVM_SET_USER_MEMORY_REGION");
	uint32_t entry = place(ram, bytes, size);
	struct kvm_pit_config pit = {0};
	if (ioctl(vm, KVM_CREATE_IRQCHIP, 0) < 0 || ioctl(vm, KVM_CREATE_PIT2, &pit) < 0)
		fail("interrupt controllers");
	int cpu = ioctl(vm, KVM_CREATE_VCPU, 0);
	if (cpu < 0)
		fail("KVM_CREATE_VCPU");
	struct kvm_cpuid2 *ids = calloc(1, sizeof *ids + 100 * sizeof(struct kvm_cpuid_entry2));
	ids->nent = 100;
	if (ioctl(kvm, KVM_GET_SUPPORTED_CPUID, ids) < 0 || ioctl(cpu, KVM_SET_CPUID2, ids) < 0)
		fail("cpuid");
	int shared = ioctl(kvm, KVM_GET_VCPU_MMAP_SIZE, 0);
	struct kvm_run *run = mmap(0, shared, PROT_READ | PROT_WRITE, MAP_SHARED, cpu, 0);
	if (run == MAP_FAILED)
		fail("mmap run");
	struct kvm_sregs sregs;
	ioctl(cpu, KVM_GET_SREGS, &sregs);
	segment(&sregs.cs, 0x08, 11);
	segment(&sregs.ds, 0x10, 3);
	sregs.es = sregs.fs = sregs.gs = sregs.ss = sregs.ds;
	sregs.cr0 = 0x11;
	sregs.cr4 = 0;
	sregs.efer = 0;
	sregs.apic_base = 0xFEE00000;
	if (ioctl(cpu, KVM_SET_SREGS, &sregs) < 0)
		fail("KVM_SET_SREGS");
	struct kvm_regs regs = {0};
	regs.rax = 0x2BADB002;
	regs.rbx = RECORD;
	regs.rip = entry;
	regs.rflags = 2;
	if (ioctl(cpu, KVM_SET_REGS, &regs) < 0)
		fail("KVM_SET_REGS");
	uint8_t line_control = 0;
	for (;;) {
		if (ioctl(cpu, KVM_RUN, 0) < 0)
			fail("KVM_RUN");
		if (run->exit_reason == KVM_EXIT_IO) {
			uint8_t *data = (uint8_t *)run + run->io.data_offset;
			if (run->io.direction == KVM_EXIT_IO_OUT && run->io.port == LINE_CONTROL) {
				line_control = data[0];
			} else if (run->io.direction == KVM_EXIT_IO_OUT && run->io.port == COM1) {
				if (!(line_control & DIVISOR_LATCH))
					fwrite(data, 1, run->io.count * run->io.size, stdout);
			} else if (run->io.direction == KVM_EXIT_IO_OUT && run->io.port == DEBUG_EXIT) {
				fflush(stdout);
				return (data[0] << 1) | 1;
			} else if (run->io.direction == KVM_EXIT_IO_IN) {
				memset(data, run->io.port == LINE_STATUS ? 0x60 : 0, run->io.size * run->io.count);
			}
			continue;
		}
		fflush(stdout);
		ioctl(cpu, KVM_GET_REGS, &regs);
		fprintf(stderr, "stopped: exit reason %u at rip %llx\n", run->exit_reason, regs.rip);
		return 101;
	}
}
