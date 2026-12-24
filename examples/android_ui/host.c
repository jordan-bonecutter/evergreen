#include "../../tests/shared/loader.h"

struct callbacks {
	void *started, *resumed, *save_state, *paused, *stopped;
	void (*destroyed)(void *);
	void *focus_changed;
	void (*window_created)(void *, void *);
	void (*window_resized)(void *, void *);
	void (*window_redraw_needed)(void *, void *);
	void (*window_destroyed)(void *, void *);
	void (*input_queue_created)(void *, void *);
	void (*input_queue_destroyed)(void *, void *);
	void (*content_rectangle_changed)(void *, const int *);
	void *configuration_changed, *low_memory;
};

struct activity {
	struct callbacks *callbacks;
	void *machine, *environment, *object;
	const char *internal_path, *external_path;
	int sdk;
	void *instance, *assets;
	const char *expansion_path;
};

struct motion {
	int action;
	float x, y;
};

static void (*posted)(long, void *);
static void *posted_data;
static int (*listener)(int, int, void *);
static void *listener_data;
static struct motion motions[4];
static int motion_count, motion_next;
static char window, display, config, surface, context, choreographer, looper, queue;
static int window_width = 800, window_height = 480, surface_width = 800, surface_height = 480;

static unsigned sum(const void *bytes, long count) {
	unsigned value = 2166136261u;
	for (long i = 0; i < count; i++)
		value = (value ^ ((const unsigned char *)bytes)[i]) * 16777619u;
	return value;
}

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
	surface_width = window_width;
	surface_height = window_height;
	return 1;
}

static unsigned destroy_surface(void *of, void *which) {
	say("destroy surface %d %d\n", of == &display, which == &surface);
	return 1;
}

static unsigned destroy_context(void *of, void *which) {
	say("destroy context %d %d\n", of == &display, which == &context);
	return 1;
}

static int get_error(void) {
	return 0x3000;
}

static unsigned query_surface(void *of, void *which, int attribute, int *value) {
	*value = attribute == 0x3057 ? surface_width : surface_height;
	return of == &display && which == &surface;
}

static int window_get_width(void *of) {
	return of == &window ? window_width : 0;
}

static int window_get_height(void *of) {
	return of == &window ? window_height : 0;
}

static int log_write(int priority, const char *tag, const char *text) {
	say("log %d %s: %s\n", priority, tag, text);
	return 1;
}

static void *looper_for_thread(void) {
	return &looper;
}

static void attach_looper(void *to, void *on, int ident, int (*callback)(int, int, void *), void *data) {
	say("attach looper %d %d %d\n", to == &queue, on == &looper, ident);
	listener = callback;
	listener_data = data;
}

static void detach_looper(void *from) {
	say("detach looper %d\n", from == &queue);
	listener = 0;
}

static int get_event(void *from, struct motion **event) {
	if (from != &queue || motion_next == motion_count)
		return -1;
	*event = &motions[motion_next++];
	return 0;
}

static int pre_dispatch(void *from, struct motion *event) {
	return 0;
}

static void finish_event(void *from, struct motion *event, int handled) {
	say("finish event %d %d\n", event->action, handled);
}

static int event_type(struct motion *event) {
	return 2;
}

static int motion_action(struct motion *event) {
	return event->action;
}

static float motion_x(struct motion *event, unsigned long pointer) {
	return pointer == 0 ? event->x : -1;
}

static float motion_y(struct motion *event, unsigned long pointer) {
	return pointer == 0 ? event->y : -1;
}

static void clear_color(float red, float green, float blue, float alpha) {
	say("glClearColor %.1f %.1f %.1f %.1f\n", red, green, blue, alpha);
}

static void clear(unsigned buffers) {
	say("glClear %d\n", (int)buffers);
}

static void enable(unsigned capability) {
	say("glEnable %d\n", (int)capability);
}

static void disable(unsigned capability) {
	say("glDisable %d\n", (int)capability);
}

static void blend_func(unsigned source, unsigned target) {
	say("glBlendFunc %d %d\n", (int)source, (int)target);
}

static void viewport(int x, int y, int width, int height) {
	say("glViewport %d %d %d %d\n", x, y, width, height);
}

static void scissor(int x, int y, int width, int height) {
	say("glScissor %d %d %d %d\n", x, y, width, height);
}

static unsigned shaders;

static unsigned create_shader(unsigned kind) {
	say("glCreateShader %d\n", (int)kind);
	return ++shaders;
}

static void shader_source(unsigned shader, int count, const char *const *texts, const int *lengths) {
	say("glShaderSource %d %d %d %d\n", (int)shader, count, lengths[0], (int)sum(texts[0], lengths[0]));
}

static void compile_shader(unsigned shader) {
	say("glCompileShader %d\n", (int)shader);
}

static void get_shader(unsigned shader, unsigned parameter, int *value) {
	say("glGetShaderiv %d %d\n", (int)shader, (int)parameter);
	*value = 1;
}

static unsigned create_program(void) {
	say("glCreateProgram\n");
	return 10;
}

static void attach_shader(unsigned program, unsigned shader) {
	say("glAttachShader %d %d\n", (int)program, (int)shader);
}

static void bind_attribute(unsigned program, unsigned index, const char *name) {
	say("glBindAttribLocation %d %d %s\n", (int)program, (int)index, name);
}

static void link_program(unsigned program) {
	say("glLinkProgram %d\n", (int)program);
}

static void get_program(unsigned program, unsigned parameter, int *value) {
	say("glGetProgramiv %d %d\n", (int)program, (int)parameter);
	*value = 1;
}

static void use_program(unsigned program) {
	say("glUseProgram %d\n", (int)program);
}

static int uniforms;

static int uniform_location(unsigned program, const char *name) {
	say("glGetUniformLocation %d %s\n", (int)program, name);
	return uniforms++;
}

static void uniform_1i(int location, int value) {
	say("glUniform1i %d %d\n", location, value);
}

static void uniform_1f(int location, float value) {
	say("glUniform1f %d %.1f\n", location, value);
}

static void uniform_2f(int location, float x, float y) {
	say("glUniform2f %d %.1f %.1f\n", location, x, y);
}

static unsigned names = 20;

static void generate(const char *what, int count, unsigned *into) {
	for (int i = 0; i < count; i++)
		into[i] = names++;
	say("%s %d %d\n", what, count, (int)into[0]);
}

static void generate_buffers(int count, unsigned *into) {
	generate("glGenBuffers", count, into);
}

static void generate_textures(int count, unsigned *into) {
	generate("glGenTextures", count, into);
}

static void bind_buffer(unsigned target, unsigned buffer) {
	say("glBindBuffer %d %d\n", (int)target, (int)buffer);
}

static void buffer_data(unsigned target, long size, const void *data, unsigned usage) {
	say("glBufferData %d %d %d %d\n", (int)target, (int)size, (int)sum(data, size), (int)usage);
}

static void enable_attribute(unsigned index) {
	say("glEnableVertexAttribArray %d\n", (int)index);
}

static void attribute(unsigned index, int size, unsigned kind, unsigned char normalised, int stride, long offset) {
	say("glVertexAttribPointer %d %d %d %d %d %d\n", (int)index, size, (int)kind, normalised, stride, (int)offset);
}

static void draw_elements(unsigned mode, int count, unsigned kind, long offset) {
	say("glDrawElements %d %d %d %d\n", (int)mode, count, (int)kind, (int)offset);
}

static void bind_texture(unsigned target, unsigned texture) {
	say("glBindTexture %d %d\n", (int)target, (int)texture);
}

static void texture_parameter(unsigned target, unsigned parameter, int value) {
	say("glTexParameteri %d %d %d\n", (int)target, (int)parameter, value);
}

static void pixel_store(unsigned parameter, int value) {
	say("glPixelStorei %d %d\n", (int)parameter, value);
}

static void texture_image(unsigned target, int level, int inner, int width, int height, int border, unsigned format, unsigned kind, const void *pixels) {
	say("glTexImage2D %d %d %d %d %d %d %d %d %d\n", (int)target, level, inner, width, height, border, (int)format, (int)kind, (int)sum(pixels, (long)width * height));
}

static void texture_rows(unsigned target, int level, int x, int y, int width, int height, unsigned format, unsigned kind, const void *pixels) {
	say("glTexSubImage2D %d %d %d %d %d %d %d %d %d\n", (int)target, level, x, y, width, height, (int)format, (int)kind, (int)sum(pixels, (long)width * height));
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
	{"eglDestroyContext", destroy_context},
	{"eglGetError", get_error},
	{"eglQuerySurface", query_surface},
	{"ANativeWindow_getWidth", window_get_width},
	{"ANativeWindow_getHeight", window_get_height},
	{"ALooper_forThread", looper_for_thread},
	{"AInputQueue_attachLooper", attach_looper},
	{"AInputQueue_detachLooper", detach_looper},
	{"AInputQueue_getEvent", get_event},
	{"AInputQueue_preDispatchEvent", pre_dispatch},
	{"AInputQueue_finishEvent", finish_event},
	{"AInputEvent_getType", event_type},
	{"AMotionEvent_getAction", motion_action},
	{"AMotionEvent_getX", motion_x},
	{"AMotionEvent_getY", motion_y},
	{"glEnable", enable},
	{"glDisable", disable},
	{"glBlendFunc", blend_func},
	{"glViewport", viewport},
	{"glScissor", scissor},
	{"glCreateShader", create_shader},
	{"glShaderSource", shader_source},
	{"glCompileShader", compile_shader},
	{"glGetShaderiv", get_shader},
	{"glCreateProgram", create_program},
	{"glAttachShader", attach_shader},
	{"glBindAttribLocation", bind_attribute},
	{"glLinkProgram", link_program},
	{"glGetProgramiv", get_program},
	{"glUseProgram", use_program},
	{"glGetUniformLocation", uniform_location},
	{"glUniform1i", uniform_1i},
	{"glUniform1f", uniform_1f},
	{"glUniform2f", uniform_2f},
	{"glGenBuffers", generate_buffers},
	{"glBindBuffer", bind_buffer},
	{"glBufferData", buffer_data},
	{"glEnableVertexAttribArray", enable_attribute},
	{"glVertexAttribPointer", attribute},
	{"glDrawElements", draw_elements},
	{"glGenTextures", generate_textures},
	{"glBindTexture", bind_texture},
	{"glTexParameteri", texture_parameter},
	{"glPixelStorei", pixel_store},
	{"glTexImage2D", texture_image},
	{"glTexSubImage2D", texture_rows},
	{0, 0},
};

static void frame(long time) {
	void (*callback)(long, void *) = posted;
	say("-- vsync\n");
	posted = 0;
	if (callback)
		callback(time, posted_data);
	else
		say("no frame posted\n");
}

static void tap(int action, float x, float y) {
	motions[motion_count++] = (struct motion){action, x, y};
}

int main(int argc, char **argv) {
	if (argc < 2)
		return 1;
	void (*create)(struct activity *, void *, unsigned long) = load(argv[1], "ANativeActivity_onCreate");
	struct callbacks callbacks = {0};
	struct activity activity = {&callbacks};
	create(&activity, 0, 0);
	say("instance %d content %d destroyed %d window %d %d %d %d queue %d %d\n", activity.instance != 0, callbacks.content_rectangle_changed != 0, callbacks.destroyed != 0, callbacks.window_created != 0, callbacks.window_resized != 0, callbacks.window_redraw_needed != 0, callbacks.window_destroyed != 0, callbacks.input_queue_created != 0, callbacks.input_queue_destroyed != 0);
	say("-- input queue\n");
	callbacks.input_queue_created(&activity, &queue);
	say("-- window\n");
	const int whole[4] = {0, 0, 800, 480};
	callbacks.content_rectangle_changed(&activity, whole);
	callbacks.window_created(&activity, &window);
	frame(1);
	frame(2);
	say("-- tap the warmer button\n");
	tap(0, 175, 379);
	tap(1, 177, 380);
	listener(0, 1, listener_data);
	frame(3);
	frame(4);
	say("-- drag away from the cooler button\n");
	tap(0, 47, 379);
	tap(1, 147, 379);
	listener(0, 1, listener_data);
	frame(5);
	say("-- rotate\n");
	window_width = 480;
	window_height = 800;
	callbacks.window_resized(&activity, &window);
	const int below_a_bar[4] = {0, 40, 480, 800};
	callbacks.content_rectangle_changed(&activity, below_a_bar);
	frame(6);
	frame(7);
	say("-- window gone and back\n");
	callbacks.window_destroyed(&activity, &window);
	frame(8);
	callbacks.window_created(&activity, &window);
	frame(9);
	say("-- destroyed\n");
	callbacks.input_queue_destroyed(&activity, &queue);
	callbacks.window_destroyed(&activity, &window);
	callbacks.destroyed(&activity);
	say("instance %d\n", activity.instance != 0);
	frame(10);
	return 0;
}
