#include "../../shared/loader.h"

void *entry(int argc, char **argv, const char *name);

struct library {
	unsigned tag, version;
	const char *name, *implementor;
	int (*create)(const void *, int, int, void **);
	int (*release)(void *);
	int (*describe)(const void *, void *);
};

struct calls {
	int (*process)(void *, void *, void *);
	int (*command)(void *, unsigned, unsigned, void *, unsigned *, void *);
	int (*describe)(void *, void *);
	void *reverse;
};

struct buffer {
	unsigned long frames;
	void *raw;
};

static int logged(int priority, const char *tag, const char *text) {
	say("log %d %s: %s\n", priority, tag, text);
	return 0;
}

const struct import imports[] = {{"__android_log_write", logged}, {0, 0}};

static double kept;

static double doubled(long a, double value) {
	return a * value;
}

static void single(long a, long b, long c, float value) {
	kept += (a + b + c) * value;
}

static void stacked(long a, long b, long c, double value) {
	kept += (a + b + c) * value * 100;
}

static float half(long a, long b, long c) {
	return (a + b + c) / 2.0f;
}

int main(int argc, char **argv) {
	struct library *library = entry(argc, argv, "AELI");
	say("tag %d version %d name %s by %s\n", (int)(library->tag >> 16), (int)(library->version >> 16), library->name, library->implementor);
	unsigned uuid[4] = {1, 2, 3, 4}, described = 0;
	void *handle = 0;
	say("create %d refused %d\n", library->create(uuid, 40, 2, &handle), library->create(0, 0, 0, &handle));
	const struct calls *calls = *(const struct calls **)handle;
	short heard[6] = {32767, -32768, 16384, 0, -8192, 2};
	float played[6] = {9, 9, 9, 9, 9, 9};
	struct buffer from = {6, heard}, to = {6, played}, shorter = {5, played};
	say("process %d refused %d:", calls->process(handle, &from, &to), calls->process(handle, &from, &shorter));
	for (int i = 0; i < 6; i++)
		say(" %d", (int)(played[i] * 100000));
	say("\n");
	unsigned given = 12, reply = 0, reply_size = 4;
	say("command %d", calls->command(handle, 3, 45, &given, &reply_size, &reply));
	say(" reply %d", (int)reply);
	reply_size = 8;
	say(" refused %d\n", calls->command(handle, 3, 45, &given, &reply_size, &reply));
	say("describe %d", library->describe(uuid, &described));
	say(" %d", (int)(described == library->tag));
	say(" handle %d reverse %d\n", calls->describe(handle, &described), (int)(calls->reverse == 0));
	say("release %d refused %d\n", library->release(handle), library->release(0));
	double (*blend)(int, double, int, float) = entry(argc, argv, "blend");
	float (*halve)(float) = entry(argc, argv, "halve");
	unsigned long long (*joined)(unsigned, unsigned) = entry(argc, argv, "joined");
	unsigned (*depth)(unsigned) = entry(argc, argv, "depth");
	unsigned (*tally)(unsigned) = entry(argc, argv, "tally");
	double (*through)(void *, void *, void *, void *, double, float) = entry(argc, argv, "through");
	say("blend %.1f halve %.1f\n", blend(1, 1.5, 3, 0.25f), (double)halve(9));
	long (*many)(long, long, long, long, long, long, long, long, long, long) = entry(argc, argv, "many");
	double (*mixed)(long, double, long, float, double, double, float, double, double, double, float, double) = entry(argc, argv, "mixed");
	say("many %d mixed %.1f\n", (int)many(1, 2, 3, 4, 5, 6, 7, 8, 9, 10), mixed(3, 1.5, 2, 0.5f, 1, 2, 3, 4, 5, 6, 0.5f, 0.25));
	unsigned long long wide = joined(0x12345678, 0x9abcdef0);
	say("joined %d %d\n", (int)(wide >> 32 == 0x12345678), (int)((unsigned)wide == 0x9abcdef0));
	say("depth %d tally %d\n", (int)depth(1000), (int)tally(100));
	say("through %.1f", through(doubled, single, stacked, half, 2.5, 0.5f));
	say(" kept %.1f\n", kept);
	return 0;
}
