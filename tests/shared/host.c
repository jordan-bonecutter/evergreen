#include "host.h"

struct table {
	long version;
	long (*add)(long, long);
	double (*scale)(double, int);
	long (*many)(long, long, long, long, long, long, long, long, long, long);
	double (*mixed)(long, double, long, double, double, double, double, double, double, double, double, double);
	long (*sort)(int *, long);
	int (*format)(char *, long);
	long (*length)(const char *);
	long (*through)(struct table *);
	double (*fake)(void);
	long (*sum)(long, long, long, long, long, long);
	float (*half)(long, long, long);
	void (*keep)(long, long, long, double);
	double (*blend)(long, long, long, long, long, long, long, long, long, double, double, double, double, double, double, double, double, double);
	double kept;
	long (*grow)(long);
	long (*plain)(long);
	long (*steps)(long);
	long (*deep)(int *, long);
	long (*crossing)(long (*)(long), long);
};

struct notice {
	long version;
	const char *text;
	long (*add)(long, long);
};

static struct table *shared;
static char *stack_top;

static long on_thread_stack(long depth) {
	char *here = __builtin_frame_address(0);
	long inside = here < stack_top && here > stack_top - (1 << 20);
	return depth == 0 ? inside : inside + shared->crossing(on_thread_stack, depth - 1);
}

static long sum(long a, long b, long c, long d, long e, long f) {
	return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f;
}

static float half(long a, long b, long c) {
	return (a + b + c) / 2.0f;
}

static void keep(long a, long b, long c, double value) {
	shared->kept = value * (a + b + c);
}

static double blend(long a, long b, long c, long d, long e, long f, long g, long h, long i, double r, double s, double t, double u, double v, double w, double x, double y, double z) {
	return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i + r + 2 * s + 3 * t + 4 * u + 5 * v + 6 * w + 7 * x + 8 * y + 9 * z;
}

static void *foreign(void *unused) {
	int items[5] = {4, -2, 9, 1, 0};
	stack_top = __builtin_frame_address(0);
	say("thread grow %d plain %d steps %d", (int)shared->grow(100), (int)shared->plain(7), (int)shared->steps(27));
	say(" deep %d", (int)shared->deep(items, 5));
	say(" crossing %d\n", (int)shared->crossing(on_thread_stack, 3));
	return unused;
}

int main(int argc, char **argv) {
	long (*evergreen)(struct table *) = entry(argc, argv, "evergreen");
	struct table table = {7};
	int items[9] = {5, -3, 9, 0, -8, 2, 7, -1, 4};
	char text[128];
	stack_top = __builtin_frame_address(0);
	say("open %d\n", (int)evergreen(&table));
	say("refused %d\n", (int)evergreen(0));
	say("add %d\n", (int)table.add(40, 2));
	say("scale %.1f\n", table.scale(1.5, 4));
	say("many %d\n", (int)table.many(1, 2, 3, 4, 5, 6, 7, 8, 9, 10));
	say("mixed %.1f\n", table.mixed(3, 1.5, 2, 0.5, 1, 2, 3, 4, 5, 6, 0.5, 0.25));
	say("sort %d:", (int)table.sort(items, 9));
	for (int i = 0; i < 9; i++)
		say(" %d", items[i]);
	say("\n");
	say("format %d: ", table.format(text, sizeof text));
	say("%s\n", text);
	say("length %d\n", (int)table.length("evergreen"));
	shared = &table;
	table.sum = sum;
	table.half = half;
	table.keep = keep;
	table.blend = blend;
	say("through %d", (int)table.through(&table));
	say(" %.1f\n", table.kept);
	say("fake %.1f\n", table.fake());
	say("grow %d steps %d\n", (int)table.grow(10), (int)table.steps(97));
	say("crossing %d\n", (int)table.crossing(on_thread_stack, 3));
	on_thread(foreign);
	struct notice *notice = entry(argc, argv, "evergreen_notice");
	unsigned *count = entry(argc, argv, "evergreen_count");
	say("notice %d %s add %d count %d\n", (int)notice->version, notice->text, (int)notice->add(20, 22), (int)*count);
	return 0;
}
