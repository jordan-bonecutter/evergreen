#include "../shared/host.h"

extern int addrinfo_freed;

int main(int argc, char **argv) {
	long (*evergreen)(void) = entry(argc, argv, "evergreen");
	evergreen();
	say("freeaddrinfo freed the list %d time\n", addrinfo_freed);
	return 0;
}
