#include "dyld.h"

const struct import *const tables[] = {system_imports, objc_imports, uikit_imports, gles_imports, 0};

int main(int argc, char **argv, char **envp) {
	if (argc < 3)
		stop("usage:", "host summary|run EXECUTABLE ARGUMENTS...");
	int running = same(argv[1], "run");
	long (*entry)(long, char **, char **, char **) = load(argv[2], running);
	if (!running)
		return 0;
	objc_start();
	char *apple[] = {"executable_path=/private/var/containers/Bundle/Application/App.app/App", 0};
	return entry(argc - 2, argv + 2, envp, apple);
}
