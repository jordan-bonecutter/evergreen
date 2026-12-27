#include "../../tests/shared/loader.h"

struct callbacks {
	void *started, *resumed, *save_state, *paused, *stopped, *destroyed, *focus_changed;
	void (*window_created)(void *, void *);
	void *window_resized, *window_redraw_needed;
	void (*window_destroyed)(void *, void *);
	void *input_queue_created, *input_queue_destroyed, *content_rectangle_changed, *configuration_changed, *low_memory;
};

struct activity {
	struct callbacks *callbacks;
	void *machine, *environment, *object;
	const char *internal_path, *external_path;
	int sdk;
	void *instance, *assets;
	const char *expansion_path;
};

static void (*posted)(long, void *);
static void *posted_data;
static char window, display, config, surface, context, choreographer;

static void *get_choreographer(void) {
	return &choreographer;
}

static void post_frame(void *to, void (*callback)(long, void *), void *data) {
	say("post frame%s\n", to == &choreographer ? "" : " to a stranger");
	posted = callback;
	posted_data = data;
}

static void *get_display(void *native) {
	say("display %d\n", (int)(long)native);
	return &display;
}

static unsigned initialize(void *of, int *major, int *minor) {
	say("initialize %d %d %d\n", of == &display, major == 0, minor == 0);
	return 1;
}

static unsigned choose_config(void *of, const int *attributes, void **configs, int room, int *found) {
	say("choose config %d:", room);
	for (; *attributes != 0x3038; attributes += 2)
		say(" %d=%d", attributes[0], attributes[1]);
	say("\n");
	configs[0] = &config;
	*found = 1;
	return of == &display;
}

static void *create_window_surface(void *of, void *with, void *on, const int *attributes) {
	say("window surface %d %d %d %d\n", of == &display, with == &config, on == &window, attributes == 0);
	return &surface;
}

static void *create_context(void *of, void *with, void *shared, const int *attributes) {
	say("context %d %d %d %d=%d\n", of == &display, with == &config, shared == 0, attributes[0], attributes[1]);
	return &context;
}

static unsigned make_current(void *of, void *draw, void *read, void *with) {
	say("make current %d %d %d %d\n", of == &display, draw == &surface, read == &surface, with == &context);
	return 1;
}

static unsigned swap_buffers(void *of, void *on) {
	say("swap %d %d\n", of == &display, on == &surface);
	return 1;
}

static unsigned destroy_surface(void *of, void *which) {
	say("destroy surface %d %d\n", of == &display, which == &surface);
	return 1;
}

static void clear_color(float red, float green, float blue, float alpha) {
	say("clear color %.1f %.1f %.1f %.1f\n", red * 120, green * 120, blue * 120, alpha * 120);
}

static void clear(unsigned buffers) {
	say("clear %d\n", (int)buffers);
}

static int log_write(int priority, const char *tag, const char *text) {
	say("log %d %s: %s\n", priority, tag, text);
	return 1;
}

static void uncalled(void) {
	say("an import this example never calls was called\n");
}

const struct import imports[] = {
	{"AChoreographer_getInstance", get_choreographer},
	{"AChoreographer_postFrameCallback", post_frame},
	{"eglGetDisplay", get_display},
	{"eglInitialize", initialize},
	{"eglChooseConfig", choose_config},
	{"eglCreateWindowSurface", create_window_surface},
	{"eglCreateContext", create_context},
	{"eglMakeCurrent", make_current},
	{"eglSwapBuffers", swap_buffers},
	{"eglDestroySurface", destroy_surface},
	{"glClearColor", clear_color},
	{"glClear", clear},
	{"__android_log_write", log_write},
	{"eglDestroyContext", uncalled},
	{"eglGetError", uncalled},
	{"eglQuerySurface", uncalled},
	{"ANativeWindow_getWidth", uncalled},
	{"ANativeWindow_getHeight", uncalled},
	{"ALooper_forThread", uncalled},
	{"AInputQueue_attachLooper", uncalled},
	{"ALooper_addFd", uncalled},
	{"ALooper_removeFd", uncalled},
	{"AConfiguration_new", uncalled},
	{"AConfiguration_fromAssetManager", uncalled},
	{"AConfiguration_getDensity", uncalled},
	{"AConfiguration_delete", uncalled},
	{"AAssetManager_open", uncalled},
	{"AAsset_read", uncalled},
	{"AAsset_close", uncalled},
	{"AInputQueue_detachLooper", uncalled},
	{"AInputQueue_getEvent", uncalled},
	{"AInputQueue_preDispatchEvent", uncalled},
	{"AInputQueue_finishEvent", uncalled},
	{"AInputEvent_getType", uncalled},
	{"AMotionEvent_getAction", uncalled},
	{"AMotionEvent_getX", uncalled},
	{"AMotionEvent_getY", uncalled},
	{"AMotionEvent_getPointerCount", uncalled},
	{"AMotionEvent_getPointerId", uncalled},
	{"glEnable", uncalled},
	{"glDisable", uncalled},
	{"glBlendFunc", uncalled},
	{"glViewport", uncalled},
	{"glScissor", uncalled},
	{"glCreateShader", uncalled},
	{"glShaderSource", uncalled},
	{"glCompileShader", uncalled},
	{"glGetIntegerv", uncalled},
	{"glGetShaderiv", uncalled},
	{"glCreateProgram", uncalled},
	{"glAttachShader", uncalled},
	{"glBindAttribLocation", uncalled},
	{"glLinkProgram", uncalled},
	{"glGetProgramiv", uncalled},
	{"glUseProgram", uncalled},
	{"glGetUniformLocation", uncalled},
	{"glUniform1i", uncalled},
	{"glUniform1f", uncalled},
	{"glUniform2f", uncalled},
	{"glGenBuffers", uncalled},
	{"glBindBuffer", uncalled},
	{"glBufferData", uncalled},
	{"glEnableVertexAttribArray", uncalled},
	{"glVertexAttribPointer", uncalled},
	{"glDrawElements", uncalled},
	{"glGenTextures", uncalled},
	{"glBindTexture", uncalled},
	{"glTexParameteri", uncalled},
	{"glPixelStorei", uncalled},
	{"glTexImage2D", uncalled},
	{"glTexSubImage2D", uncalled},
	{"glDeleteTextures", uncalled},
	{"glGenFramebuffers", uncalled},
	{"glDeleteFramebuffers", uncalled},
	{"glBindFramebuffer", uncalled},
	{"glFramebufferTexture2D", uncalled},
	{"glCheckFramebufferStatus", uncalled},
	{"glActiveTexture", uncalled},
	{"glReadPixels", uncalled},
	{0, 0},
};

static void frame(long time) {
	void (*callback)(long, void *) = posted;
	posted = 0;
	if (callback)
		callback(time, posted_data);
	else
		say("no frame posted\n");
}

int main(int argc, char **argv) {
	if (argc < 2)
		return 1;
	void (*create)(struct activity *, void *, unsigned long) = load(argv[1], "ANativeActivity_onCreate");
	struct callbacks callbacks = {0};
	struct activity activity = {&callbacks};
	create(&activity, 0, 0);
	say("instance %d created %d destroyed %d resumed %d\n", activity.instance != 0, callbacks.window_created != 0, callbacks.window_destroyed != 0, callbacks.resumed != 0);
	callbacks.window_created(&activity, &window);
	for (long time = 1; time <= 3; time++)
		frame(time * 16666666);
	callbacks.window_destroyed(&activity, &window);
	frame(4 * 16666666);
	frame(5 * 16666666);
	return 0;
}
