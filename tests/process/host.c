#include <dlfcn.h>
#include <stdio.h>

int main(int argc, char **argv) {
	void *object = argc > 1 ? dlopen(argv[1], RTLD_NOW) : 0;
	long (*evergreen)(void) = object ? (long (*)(void))dlsym(object, "evergreen") : 0;
	if (!evergreen) {
		fprintf(stderr, "%s\n", argc > 1 ? dlerror() : "usage: host OBJECT");
		return 1;
	}
	evergreen();
	return 0;
}
