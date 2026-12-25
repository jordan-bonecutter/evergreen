#include "dyld.h"

static int next = 1;

static void generated(const char *name, int count, unsigned *ids) {
	for (int i = 0; i < count; i++)
		ids[i] = next++;
	say("%s %d\n", name, (word)count);
}

static void glGenBuffers(int count, unsigned *ids) { generated("glGenBuffers", count, ids); }
static void glGenTextures(int count, unsigned *ids) { generated("glGenTextures", count, ids); }
static void glGenFramebuffers(int count, unsigned *ids) { generated("glGenFramebuffers", count, ids); }
static void glGenRenderbuffers(int count, unsigned *ids) { generated("glGenRenderbuffers", count, ids); }
static unsigned glCreateShader(unsigned kind) { say("glCreateShader %x\n", (word)kind); return next++; }
static unsigned glCreateProgram(void) { say("glCreateProgram\n"); return next++; }
static int glGetUniformLocation(unsigned program, const char *name) { say("glGetUniformLocation %s\n", name); return next++; }
static void glGetShaderiv(unsigned shader, unsigned parameter, int *value) { *value = 1; }
static void glGetProgramiv(unsigned program, unsigned parameter, int *value) { *value = 1; }
static void glGetIntegerv(unsigned parameter, int *value) { *value = 4096; }
static void glGetRenderbufferParameteriv(unsigned target, unsigned parameter, int *value) { *value = parameter == 0x8D42 ? 1170 : 2532; }
static void glViewport(int x, int y, int width, int height) { say("glViewport %d %d %d %d\n", (word)x, (word)y, (word)width, (word)height); }
static void glDrawElements(unsigned mode, int count, unsigned kind, const void *at) { say("glDrawElements %d\n", (word)count); }
static void glBindFramebuffer(unsigned target, unsigned id) { say("glBindFramebuffer %d\n", (word)id); }
static void glBindRenderbuffer(unsigned target, unsigned id) { say("glBindRenderbuffer %d\n", (word)id); }
static void glFramebufferRenderbuffer(unsigned target, unsigned attachment, unsigned kind, unsigned id) { say("glFramebufferRenderbuffer %d\n", (word)id); }
static void quiet(void) {}

const struct import gles_imports[] = {
	{"glGenBuffers", glGenBuffers},
	{"glGenTextures", glGenTextures},
	{"glGenFramebuffers", glGenFramebuffers},
	{"glGenRenderbuffers", glGenRenderbuffers},
	{"glCreateShader", glCreateShader},
	{"glCreateProgram", glCreateProgram},
	{"glGetUniformLocation", glGetUniformLocation},
	{"glGetShaderiv", glGetShaderiv},
	{"glGetProgramiv", glGetProgramiv},
	{"glGetIntegerv", glGetIntegerv},
	{"glGetRenderbufferParameteriv", glGetRenderbufferParameteriv},
	{"glViewport", glViewport},
	{"glDrawElements", glDrawElements},
	{"glBindFramebuffer", glBindFramebuffer},
	{"glBindRenderbuffer", glBindRenderbuffer},
	{"glFramebufferRenderbuffer", glFramebufferRenderbuffer},
	{"glAttachShader", quiet},
	{"glBindAttribLocation", quiet},
	{"glBindBuffer", quiet},
	{"glBindTexture", quiet},
	{"glBlendFunc", quiet},
	{"glBufferData", quiet},
	{"glClearColor", quiet},
	{"glClear", quiet},
	{"glCompileShader", quiet},
	{"glDeleteTextures", quiet},
	{"glDisable", quiet},
	{"glEnable", quiet},
	{"glEnableVertexAttribArray", quiet},
	{"glLinkProgram", quiet},
	{"glPixelStorei", quiet},
	{"glScissor", quiet},
	{"glShaderSource", quiet},
	{"glTexImage2D", quiet},
	{"glTexParameteri", quiet},
	{"glTexSubImage2D", quiet},
	{"glUniform1f", quiet},
	{"glUniform1i", quiet},
	{"glUniform2f", quiet},
	{"glUseProgram", quiet},
	{"glVertexAttribPointer", quiet},
	{"glDeleteFramebuffers", quiet},
	{"glFramebufferTexture2D", quiet},
	{"glCheckFramebufferStatus", quiet},
	{"glActiveTexture", quiet},
	{"glReadPixels", quiet},
	{0, 0},
};
