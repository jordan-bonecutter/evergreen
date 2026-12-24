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
};

int main(int argc, char **argv) {
	long (*evergreen)(struct table *) = entry(argc, argv, "evergreen");
	struct table table = {7};
	int items[9] = {5, -3, 9, 0, -8, 2, 7, -1, 4};
	char text[128];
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
	return 0;
}
