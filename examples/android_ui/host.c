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
	int action, count, ids[2];
	float x[2], y[2];
};

static void (*posted)(long, void *);
static void *posted_data;
static int (*listener)(int, int, void *);
static void *listener_data;
struct watch {
	int descriptor;
	int (*callback)(int, int, void *);
	void *data;
};
static struct watch watches[4];
static int watch_count;
static struct motion motions[64];
static int motion_count, motion_next;
static int density = 160;
static char window, display, config, surface, context, choreographer, looper, queue, assets, configuration;
static long vsync;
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

static unsigned programs;

static void *create_context(void *of, void *with, void *shared, const int *attributes) {
	programs = 10;
	say("context %d %d %d %d=%d\n", of == &display, with == &config, shared == 0, attributes[0], attributes[1]);
	return &context;
}

static unsigned make_current(void *of, void *draw, void *read, void *with) {
	say("make current %d %d %d %d\n", of == &display, draw == &surface, read == &surface, with == &context);
	return 1;
}

static int lose, lost;

static unsigned swap_buffers(void *of, void *on) {
	say("swap %d %d\n", of == &display, on == &surface);
	surface_width = window_width;
	surface_height = window_height;
	lost = lose;
	lose = 0;
	return !lost;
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
	return lost ? 0x300E : 0x3000;
}

static unsigned query_surface(void *of, void *which, int attribute, int *value) {
	*value = attribute == 0x3057 ? surface_width : surface_height;
	return of == &display && which == &surface;
}

static void *new_configuration(void) {
	return &configuration;
}

static void configuration_from_assets(void *into, void *from) {
}

static int configuration_density(void *of) {
	return of == &configuration ? density : 0;
}

static void delete_configuration(void *of) {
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

static const char *watched(int descriptor) {
	return descriptor == 0 ? "stdin" : "tasks";
}

static int add_fd(void *on, int descriptor, int ident, int events, int (*callback)(int, int, void *), void *data) {
	say("add fd %s %d %d %d\n", watched(descriptor), on == &looper, ident, events);
	if (watch_count < 4)
		watches[watch_count++] = (struct watch){descriptor, callback, data};
	return 1;
}

static int remove_fd(void *on, int descriptor) {
	for (int i = 0; i < watch_count; i++)
		if (watches[i].descriptor == descriptor) {
			say("remove fd %s %d\n", watched(descriptor), on == &looper);
			watches[i] = watches[--watch_count];
			return 1;
		}
	return 0;
}

static struct watch *find(const char *name) {
	for (int i = 0; i < watch_count; i++)
		if (watched(watches[i].descriptor)[0] == name[0])
			return &watches[i];
	return 0;
}

static void readable(const char *name) {
	struct watch *found = find(name);
	if (found)
		say("callback %d\n", found->callback(found->descriptor, 1, found->data));
	else
		say("%s is not watched\n", name);
}

enum { DUP3 = 24, CLOSE = 57, PIPE2 = 59, WRITE = 64, PPOLL = 73 };
enum { DOWN = 0, UP = 1, MOVE = 2, CANCEL = 3, SECOND_DOWN = 5 | 1 << 8, SECOND_UP = 6 | 1 << 8 };

static long system_call(long number, long a, long b, long c, long d) {
	register long x8 __asm__("x8") = number;
	register long x0 __asm__("x0") = a;
	register long x1 __asm__("x1") = b;
	register long x2 __asm__("x2") = c;
	register long x3 __asm__("x3") = d;
	__asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3) : "memory");
	return x0;
}

enum { OPENAT = 56, READ = 63, AT_HERE = -100 };

struct object {
	const struct object *class;
	const char *text;
	const unsigned char *bytes;
	long length;
};

struct method {
	const struct object *class;
	const char *name;
};

static const struct object activity_class = {0, "android/app/NativeActivity"};
static const struct object assets_class = {0, "android/content/res/AssetManager"};
static const struct object stream_class = {0, "java/io/InputStream"};
static const struct object bytes_class = {0, "[B"};
static const struct object string_class = {0, "java/lang/String"};
static const struct object missing_class = {0, "java/io/FileNotFoundException"};
static const struct object bitmap_class = {0, "android/graphics/Bitmap"};
static const struct object factory_class = {0, "android/graphics/BitmapFactory"};
static const struct object int_buffer_class = {0, "java/nio/IntBuffer"};
static const struct object class_class = {0, "java/lang/Class"};
static const struct object options_class = {&class_class, "android/graphics/BitmapFactory$Options"};
static const struct object field_class = {0, "java/lang/reflect/Field"};
static const struct object ints_class = {0, "[I"};
static const struct object images_class = {0, "android/graphics/SurfaceTexture"};
static const struct object surface_class = {0, "android/view/Surface"};
static const struct object float_buffer_class = {0, "java/nio/FloatBuffer"};
static const struct object floats_class = {0, "[F"};
static const struct object images_object = {&images_class};
static const struct object surface_object = {&surface_class};
static const struct object float_buffer_object = {&float_buffer_class};
static const struct object floats_object = {&floats_class};
static const float flipped[16] = {1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1};
static float matrix[16];
static const struct object activity_object = {&activity_class};
static const struct object assets_object = {&assets_class};
static const struct object missing_object = {&missing_class, "java.io.FileNotFoundException: Inter-Regular.ttf"};
static const struct method methods[] = {
	{&activity_class, "getAssets"},
	{&assets_class, "open"},
	{&stream_class, "readAllBytes"},
	{&stream_class, "close"},
	{&missing_class, "toString"},
	{&bitmap_class, "getWidth"},
	{&bitmap_class, "getHeight"},
	{&bitmap_class, "getPixels"},
	{&factory_class, "decodeByteArray"},
	{&int_buffer_class, "allocate"},
	{&int_buffer_class, "array"},
	{&options_class, "<init>"},
	{&class_class, "getField"},
	{&field_class, "setBoolean"},
	{&images_class, "<init>"},
	{&images_class, "setDefaultBufferSize"},
	{&images_class, "updateTexImage"},
	{&images_class, "getTransformMatrix"},
	{&images_class, "attachToGLContext"},
	{&images_class, "detachFromGLContext"},
	{&images_class, "release"},
	{&surface_class, "<init>"},
	{&surface_class, "release"},
	{&float_buffer_class, "allocate"},
	{&float_buffer_class, "array"},
	{&float_buffer_class, "get"},
};
static const unsigned art[6] = {0xFFFF0000, 0xFF00FF00, 0xFF0000FF, 0x80FFFFFF, 0x00000000, 0xFF102030};
static const unsigned char png[8] = {0x89, 'P', 'N', 'G', 13, 10, 26, 10};
static const struct object bitmap_object = {&bitmap_class};
static unsigned ints[64];
static unsigned char new_bytes[256];
static struct object int_buffer_object = {&int_buffer_class};
static struct object ints_object = {&ints_class};
static const struct object options_object = {&options_class};
static const struct object bounds_field_object = {&field_class};
static const struct method fields[] = {
	{&options_class, "outWidth"},
	{&options_class, "outHeight"},
};
static int bounds_only, out_width, out_height;
static struct object new_bytes_object = {&bytes_class, 0, new_bytes};
static unsigned char asset[1 << 20];
static struct object stream_object = {&stream_class};
static struct object array_object = {&bytes_class};
static struct object strings[16];
static char string_text[16][64];
static int string_count;
static const struct object *pending;
static void *env_table[233], *vm_table[8];
static void *const *env = env_table, *const *vm = vm_table;

static int same(const char *a, const char *b) {
	while (*a && *a == *b)
		a++, b++;
	return *a == *b;
}

static long read_asset(const char *path) {
	long file = system_call(OPENAT, AT_HERE, (long)path, 0, 0), length = 0, count;
	if (file < 0)
		return 0;
	while ((count = system_call(READ, file, (long)(asset + length), sizeof asset - length, 0)) > 0)
		length += count;
	system_call(CLOSE, file, 0, 0, 0);
	return length;
}

static long native_at, native_length;

static void *asset_open(void *manager, const char *name, int mode) {
	if (manager != &assets || !same(name, "Inter-Bold.ttf")) {
		say("asset open %s: not found\n", name);
		return 0;
	}
	native_length = read_asset("/system/fonts/DroidSans.ttf");
	native_at = 0;
	say("asset open %s: %d bytes\n", name, (int)native_length);
	return &native_at;
}

static int asset_read(void *opened, unsigned char *into, unsigned long count) {
	long left = native_length - native_at;
	if (left > (long)count)
		left = (long)count;
	for (long at = 0; at < left; at++)
		into[at] = asset[native_at + at];
	native_at += left;
	return (int)left;
}

static void asset_close(void *opened) {
	say("asset close\n");
}

static const struct object *new_string(const char *text) {
	struct object *made = &strings[string_count++ % 16];
	char *into = string_text[(made - strings)];
	int at = 0;
	for (; text[at] && at < 63; at++)
		into[at] = text[at];
	into[at] = 0;
	*made = (struct object){&string_class, into};
	return made;
}

static void unexpected(void) {
	say("jni: an unexpected call\n");
}

static void *same_reference(void *of, void *object) {
	return object;
}

static void no_reference(void *of, void *object) {
}

static const struct object *find_class(void *of, const char *name) {
	const struct object *classes[] = {&bytes_class, &int_buffer_class, &factory_class, &options_class, &ints_class, &images_class, &surface_class, &float_buffer_class};
	for (unsigned i = 0; i < sizeof classes / sizeof classes[0]; i++)
		if (same(name, classes[i]->text))
			return classes[i];
	say("jni: no class %s\n", name);
	return 0;
}

static const struct object *object_class(void *of, const struct object *object) {
	return object->class;
}

static unsigned char is_instance(void *of, const struct object *object, const struct object *class) {
	return object->class == class;
}

static const struct method *method_id(void *of, const struct object *class, const char *name, const char *signature) {
	for (unsigned i = 0; i < sizeof methods / sizeof methods[0]; i++)
		if (methods[i].class == class && same(methods[i].name, name))
			return &methods[i];
	say("jni: no method %s %s\n", name, signature);
	return 0;
}

static const struct object *call(void *of, const struct object *object, const struct method *method, const long *arguments) {
	if (same(method->name, "getAssets"))
		return &assets_object;
	if (same(method->name, "open")) {
		const char *name = ((const struct object *)arguments[0])->text;
		if (same(name, "art.png") || same(name, "huge.png")) {
			for (unsigned at = 0; at < sizeof png; at++)
				asset[at] = png[at];
			asset[sizeof png] = 'H';
			stream_object.length = sizeof png + same(name, "huge.png");
			say("jni open %s: %d bytes\n", name, (int)stream_object.length);
			return &stream_object;
		}
		if (!same(name, "Inter-Bold.ttf")) {
			say("jni open %s: not found\n", name);
			pending = &missing_object;
			return 0;
		}
		stream_object.length = read_asset("/system/fonts/DroidSans.ttf");
		say("jni open %s: %d bytes\n", name, (int)stream_object.length);
		return &stream_object;
	}
	if (same(method->name, "readAllBytes")) {
		say("jni readAllBytes\n");
		array_object.bytes = asset;
		array_object.length = object->length;
		return &array_object;
	}
	if (same(method->name, "toString"))
		return new_string(object->text);
	if (same(method->name, "decodeByteArray")) {
		const struct object *file = (const struct object *)arguments[0];
		int length = (int)arguments[2];
		say("jni decodeByteArray %d %d bytes, bounds only %d\n", (int)arguments[1], length, bounds_only);
		for (int at = 0; at < (int)sizeof png; at++)
			if (length < (int)sizeof png || file->bytes[at] != png[at])
				return 0;
		out_width = length > (int)sizeof png ? 30000 : 3;
		out_height = length > (int)sizeof png ? 30000 : 2;
		return bounds_only ? 0 : &bitmap_object;
	}
	if (method->class == &float_buffer_class) {
		say("jni FloatBuffer.%s\n", method->name);
		return same(method->name, "allocate") ? &float_buffer_object : &floats_object;
	}
	if (method->class == &images_class || method->class == &surface_class) {
		if (same(method->name, "getTransformMatrix")) {
			say("jni getTransformMatrix into %s\n", ((const struct object *)arguments[0])->class->text);
			for (int at = 0; at < 16; at++)
				matrix[at] = flipped[at];
		} else if (same(method->name, "setDefaultBufferSize"))
			say("jni setDefaultBufferSize %d %d\n", (int)arguments[0], (int)arguments[1]);
		else if (same(method->name, "attachToGLContext"))
			say("jni attachToGLContext %d\n", (int)arguments[0]);
		else
			say("jni %s.%s\n", method->class->text, method->name);
		return 0;
	}
	if (same(method->name, "allocate")) {
		int_buffer_object.length = (int)arguments[0];
		say("jni %s.allocate %d\n", method->class->text, (int)int_buffer_object.length);
		return &int_buffer_object;
	}
	if (same(method->name, "array")) {
		ints_object.length = int_buffer_object.length;
		return &ints_object;
	}
	if (same(method->name, "getField")) {
		say("jni getField %s\n", ((const struct object *)arguments[0])->text);
		return &bounds_field_object;
	}
	if (same(method->name, "setBoolean")) {
		bounds_only = (int)(arguments[1] & 0xFF);
		say("jni setBoolean %d\n", bounds_only);
		return 0;
	}
	if (same(method->name, "getPixels")) {
		int offset = (int)arguments[1], stride = (int)arguments[2], x = (int)arguments[3], y = (int)arguments[4], width = (int)arguments[5], height = (int)arguments[6];
		const struct object *into = (const struct object *)arguments[0];
		say("jni getPixels into %d ints %d %d %d %d %d %d\n", (int)into->length, offset, stride, x, y, width, height);
		for (int at = 0; at < 6 && at < into->length && at < 64; at++)
			ints[at] = art[at];
		return 0;
	}
	say("jni close\n");
	return 0;
}

static float call_float(void *of, const struct object *object, const struct method *method, const long *arguments) {
	int at = (int)arguments[0];
	return at >= 0 && at < 16 ? matrix[at] : -1;
}

static long call_int(void *of, const struct object *object, const struct method *method, const long *arguments) {
	int value = same(method->name, "getWidth") ? 3 : same(method->name, "getHeight") ? 2 : 0;
	say("jni %s %d\n", method->name, value);
	return value;
}

static const struct object *new_object(void *of, const struct object *class, const struct method *method, const long *arguments) {
	if (class == &images_class) {
		say("jni new %s %d\n", class->text, (int)arguments[0]);
		return &images_object;
	}
	if (class == &surface_class) {
		say("jni new %s of %s\n", class->text, ((const struct object *)arguments[0])->class->text);
		return &surface_object;
	}
	say("jni new %s\n", class->text);
	return &options_object;
}

static const struct method *field_id(void *of, const struct object *class, const char *name, const char *signature) {
	for (unsigned i = 0; i < sizeof fields / sizeof fields[0]; i++)
		if (fields[i].class == class && same(fields[i].name, name))
			return &fields[i];
	say("jni: no field %s %s\n", name, signature);
	return 0;
}

static int int_field(void *of, const struct object *object, const struct method *field) {
	int value = same(field->name, "outWidth") ? out_width : out_height;
	say("jni %s %d\n", field->name, value);
	return value;
}

static void int_region(void *of, const struct object *array, int start, int length, unsigned char *into) {
	for (int at = 0; at < length && start + at < 64; at++)
		for (int byte = 0; byte < 4; byte++)
			into[4 * at + byte] = ((const unsigned char *)&ints[start + at])[byte];
}

static const struct object *new_byte_array(void *of, int length) {
	new_bytes_object.length = length;
	return &new_bytes_object;
}

static void set_byte_region(void *of, const struct object *array, int start, int length, const unsigned char *from) {
	for (int at = 0; at < length && start + at < (int)sizeof new_bytes; at++)
		new_bytes[start + at] = from[at];
}

static unsigned char exception_check(void *of) {
	return pending != 0;
}

static const struct object *exception_occurred(void *of) {
	return pending;
}

static void exception_describe(void *of) {
}

static void exception_clear(void *of) {
	pending = 0;
}

static const struct object *new_text(void *of, const unsigned short *units, int length) {
	char text[64];
	int at = 0;
	for (; at < length && at < 63; at++)
		text[at] = (char)units[at];
	text[at] = 0;
	return new_string(text);
}

static int text_length(void *of, const struct object *text) {
	int length = 0;
	while (text->text[length])
		length++;
	return length;
}

static void text_region(void *of, const struct object *text, int start, int length, unsigned short *into) {
	for (int at = 0; at < length; at++)
		into[at] = (unsigned char)text->text[start + at];
}

static int array_length(void *of, const struct object *array) {
	return (int)array->length;
}

static void byte_region(void *of, const struct object *array, int start, int length, unsigned char *into) {
	for (int at = 0; at < length; at++)
		into[at] = array->bytes[start + at];
}

static int java_vm(void *of, void **into) {
	*into = (void *)&vm;
	return 0;
}

static int get_env(void *of, void **into, int version) {
	*into = (void *)&env;
	return 0;
}

static void java(struct activity *activity) {
	for (int at = 0; at < 233; at++)
		env_table[at] = unexpected;
	for (int at = 0; at < 8; at++)
		vm_table[at] = unexpected;
	env_table[6] = find_class;
	env_table[15] = exception_occurred;
	env_table[16] = exception_describe;
	env_table[17] = exception_clear;
	env_table[21] = same_reference;
	env_table[22] = no_reference;
	env_table[23] = no_reference;
	env_table[25] = same_reference;
	env_table[31] = object_class;
	env_table[32] = is_instance;
	env_table[33] = method_id;
	env_table[30] = new_object;
	env_table[36] = call;
	env_table[94] = field_id;
	env_table[100] = int_field;
	env_table[203] = int_region;
	env_table[51] = call_int;
	env_table[57] = call_float;
	env_table[63] = call;
	env_table[113] = method_id;
	env_table[116] = call;
	env_table[176] = new_byte_array;
	env_table[208] = set_byte_region;
	env_table[163] = new_text;
	env_table[164] = text_length;
	env_table[171] = array_length;
	env_table[200] = byte_region;
	env_table[219] = java_vm;
	env_table[220] = text_region;
	env_table[228] = exception_check;
	vm_table[4] = get_env;
	vm_table[6] = get_env;
	activity->machine = (void *)&vm;
	activity->object = (void *)&activity_object;
}

static int wait_readable(const char *name, long seconds) {
	struct watch *found = find(name);
	struct { int descriptor; short events, returned; } poll = {found ? found->descriptor : -1, 1, 0};
	const long patience[2] = {seconds, 0};
	return system_call(PPOLL, (long)&poll, 1, (long)patience, 0) == 1;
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

static unsigned long pointer_count(struct motion *event) {
	return event->count;
}

static int pointer_id(struct motion *event, unsigned long index) {
	return index < (unsigned long)event->count ? event->ids[index] : -1;
}

static float motion_x(struct motion *event, unsigned long index) {
	return index < (unsigned long)event->count ? event->x[index] : -1;
}

static float motion_y(struct motion *event, unsigned long index) {
	return index < (unsigned long)event->count ? event->y[index] : -1;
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

static int bound_framebuffer;

static void get_integer(unsigned parameter, int *value) {
	say("glGetIntegerv %d\n", (int)parameter);
	*value = parameter == 0x8CA6 ? bound_framebuffer : 4096;
}

static void get_shader(unsigned shader, unsigned parameter, int *value) {
	say("glGetShaderiv %d %d\n", (int)shader, (int)parameter);
	*value = 1;
}

static unsigned create_program(void) {
	say("glCreateProgram\n");
	return programs++;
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
	long channels = format == 0x1908 ? 4 : 1;
	if (pixels)
		say("glTexImage2D %d %d %d %d %d %d %d %d %d\n", (int)target, level, inner, width, height, border, (int)format, (int)kind, (int)sum(pixels, (long)width * height * channels));
	else
		say("glTexImage2D %d %d %d %d %d %d %d %d empty\n", (int)target, level, inner, width, height, border, (int)format, (int)kind);
}

static void delete_textures(int count, const unsigned *names) {
	say("glDeleteTextures %d %d\n", count, (int)names[0]);
}

static void texture_rows(unsigned target, int level, int x, int y, int width, int height, unsigned format, unsigned kind, const void *pixels) {
	say("glTexSubImage2D %d %d %d %d %d %d %d %d %d\n", (int)target, level, x, y, width, height, (int)format, (int)kind, (int)sum(pixels, (long)width * height));
}

static void generate_framebuffers(int count, unsigned *into) {
	generate("glGenFramebuffers", count, into);
}

static void delete_framebuffers(int count, const unsigned *names) {
	say("glDeleteFramebuffers %d %d\n", count, (int)names[0]);
}

static void bind_framebuffer(unsigned target, unsigned framebuffer) {
	say("glBindFramebuffer %d %d\n", (int)target, (int)framebuffer);
	bound_framebuffer = (int)framebuffer;
}

static void framebuffer_texture(unsigned target, unsigned attachment, unsigned kind, unsigned texture, int level) {
	say("glFramebufferTexture2D %d %d %d %d %d\n", (int)target, (int)attachment, (int)kind, (int)texture, level);
}

static unsigned framebuffer_status(unsigned target) {
	say("glCheckFramebufferStatus %d\n", (int)target);
	return 0x8CD5;
}

static void active_texture(unsigned unit) {
	say("glActiveTexture %d\n", (int)unit);
}

static void read_pixels(int x, int y, int width, int height, unsigned format, unsigned kind, unsigned char *pixels) {
	say("glReadPixels %d %d %d %d %d %d\n", x, y, width, height, (int)format, (int)kind);
	for (long at = 0; at < (long)width * height * 4; at++)
		pixels[at] = (unsigned char)at;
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
	{"ALooper_addFd", add_fd},
	{"ALooper_removeFd", remove_fd},
	{"AInputQueue_detachLooper", detach_looper},
	{"AInputQueue_getEvent", get_event},
	{"AInputQueue_preDispatchEvent", pre_dispatch},
	{"AInputQueue_finishEvent", finish_event},
	{"AInputEvent_getType", event_type},
	{"AMotionEvent_getAction", motion_action},
	{"AMotionEvent_getX", motion_x},
	{"AMotionEvent_getY", motion_y},
	{"AMotionEvent_getPointerCount", pointer_count},
	{"AMotionEvent_getPointerId", pointer_id},
	{"glEnable", enable},
	{"glDisable", disable},
	{"glBlendFunc", blend_func},
	{"glViewport", viewport},
	{"glScissor", scissor},
	{"glCreateShader", create_shader},
	{"glShaderSource", shader_source},
	{"glCompileShader", compile_shader},
	{"glGetIntegerv", get_integer},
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
	{"glDeleteTextures", delete_textures},
	{"glGenFramebuffers", generate_framebuffers},
	{"glDeleteFramebuffers", delete_framebuffers},
	{"glBindFramebuffer", bind_framebuffer},
	{"glFramebufferTexture2D", framebuffer_texture},
	{"glCheckFramebufferStatus", framebuffer_status},
	{"glActiveTexture", active_texture},
	{"glReadPixels", read_pixels},
	{"AConfiguration_new", new_configuration},
	{"AConfiguration_fromAssetManager", configuration_from_assets},
	{"AConfiguration_getDensity", configuration_density},
	{"AConfiguration_delete", delete_configuration},
	{"AAssetManager_open", asset_open},
	{"AAsset_read", asset_read},
	{"AAsset_close", asset_close},
	{0, 0},
};

static void frame(void) {
	void (*callback)(long, void *) = posted;
	say("-- vsync\n");
	posted = 0;
	vsync += 100000000;
	if (callback)
		callback(vsync, posted_data);
	else
		say("no frame posted\n");
}

static void pause(long nanoseconds) {
	struct { long seconds, nanoseconds; } patience = {nanoseconds / 1000000000, nanoseconds % 1000000000};
	system_call(PPOLL, 0, 0, (long)&patience, 0);
}

static void fingers(int action, int count, int first, float first_x, float first_y, int second, float second_x, float second_y) {
	if (motion_count < 64)
		motions[motion_count++] = (struct motion){action, count, {first, second}, {first_x, second_x}, {first_y, second_y}};
}

static void finger(int action, int id, float x, float y) {
	fingers(action, 1, id, x, y, 0, 0, 0);
}

static void tap(int action, float x, float y) {
	finger(action, 0, x, y);
}

int main(int argc, char **argv) {
	if (argc < 2)
		return 1;
	if (argc > 2)
		for (density = 0; *argv[2]; argv[2]++)
			density = density * 10 + *argv[2] - '0';
	void (*create)(struct activity *, void *, unsigned long) = load(argv[1], "ANativeActivity_onCreate");
	int remote[2];
	system_call(PIPE2, (long)remote, 0, 0, 0);
	system_call(DUP3, remote[0], 0, 0, 0);
	struct callbacks callbacks = {0};
	struct activity activity = {&callbacks, .assets = &assets};
	java(&activity);
	create(&activity, 0, 0);
	say("instance %d content %d destroyed %d window %d %d %d %d queue %d %d\n", activity.instance != 0, callbacks.content_rectangle_changed != 0, callbacks.destroyed != 0, callbacks.window_created != 0, callbacks.window_resized != 0, callbacks.window_redraw_needed != 0, callbacks.window_destroyed != 0, callbacks.input_queue_created != 0, callbacks.input_queue_destroyed != 0);
	say("-- input queue\n");
	callbacks.input_queue_created(&activity, &queue);
	say("-- window\n");
	const int whole[4] = {0, 0, 800, 480};
	callbacks.content_rectangle_changed(&activity, whole);
	callbacks.window_created(&activity, &window);
	frame();
	frame();
	say("-- tap the warmer button\n");
	tap(0, 175, 379);
	tap(1, 177, 380);
	listener(0, 1, listener_data);
	frame();
	frame();
	say("-- drag away from the cooler button\n");
	tap(0, 47, 379);
	tap(1, 147, 379);
	listener(0, 1, listener_data);
	frame();
	say("-- the speed ticks after 2 s\n");
	struct watch *tasks = find("tasks");
	while (!posted && wait_readable("tasks", 20))
		tasks->callback(tasks->descriptor, 1, tasks->data);
	say("frame asked %d\n", posted != 0);
	frame();
	say("-- stdin chooses tab 4\n");
	system_call(WRITE, remote[1], (long)"4", 1, 0);
	readable("stdin");
	frame();
	say("-- stdin closed\n");
	system_call(CLOSE, remote[1], 0, 0, 0);
	readable("stdin");
	readable("stdin");
	say("-- rotate\n");
	window_width = 480;
	window_height = 800;
	callbacks.window_resized(&activity, &window);
	const int below_a_bar[4] = {0, 40, 480, 800};
	callbacks.content_rectangle_changed(&activity, below_a_bar);
	frame();
	frame();
	say("-- window gone and back\n");
	callbacks.window_destroyed(&activity, &window);
	frame();
	callbacks.window_created(&activity, &window);
	frame();
	say("-- hold the board: the speed stops and falls to 0 in 300 ms, a frame each vsync 100 ms apart, then no frame is asked; nothing moves or taps\n");
	tap(DOWN, 400, 400);
	listener(0, 1, listener_data);
	pause(400000000);
	readable("tasks");
	tap(MOVE, 300, 400);
	tap(UP, 300, 400);
	listener(0, 1, listener_data);
	frame();
	frame();
	frame();
	frame();
	frame();
	frame();
	say("-- swipe the board left: moves within a frame give one update, the latest\n");
	tap(DOWN, 400, 400);
	tap(MOVE, 395, 401);
	tap(MOVE, 380, 402);
	tap(MOVE, 340, 403);
	tap(MOVE, 300, 404);
	listener(0, 1, listener_data);
	frame();
	frame();
	tap(MOVE, 260, 404);
	tap(UP, 250, 404);
	listener(0, 1, listener_data);
	frame();
	say("-- a second finger neither starts nor ends a swipe\n");
	tap(DOWN, 400, 400);
	fingers(SECOND_DOWN, 2, 0, 400, 400, 1, 400, 400);
	fingers(SECOND_UP, 2, 0, 400, 400, 1, 400, 400);
	tap(MOVE, 400, 403);
	tap(MOVE, 420, 404);
	tap(UP, 420, 404);
	listener(0, 1, listener_data);
	frame();
	say("-- the window goes during a swipe, and a swipe is cancelled\n");
	tap(DOWN, 400, 400);
	tap(MOVE, 300, 400);
	listener(0, 1, listener_data);
	callbacks.window_destroyed(&activity, &window);
	callbacks.window_created(&activity, &window);
	frame();
	tap(DOWN, 400, 400);
	tap(MOVE, 340, 400);
	tap(CANCEL, 340, 400);
	tap(UP, 340, 400);
	listener(0, 1, listener_data);
	frame();
	say("-- tap Lights: a live picture of 64 by 32 on an external texture and a box beside it under one fade, drawn by the masked external and masked plain programs, each sent the fade once a frame\n");
	say("-- and a sample of it asked before its first frame, read after that frame's draw by the plain external program into a pooled 4 by 2 target\n");
	say("-- and between them a 4 by 2 UYVY frame in a stride of 12 on a 3 by 2 RGBA texture, drawn by the masked frames program\n");
	tap(DOWN, 430, 763);
	tap(UP, 430, 763);
	listener(0, 1, listener_data);
	frame();
	frame();
	say("-- touch the live picture: a press, a move and a lift in its own units, and a tap that clicks nothing\n");
	say("-- the first lift takes the first sample's bytes, then none, sees samples refused and asks 4 by 2, replaced by the second lift's 2 by 4\n");
	say("-- which is read after the next draw into a new target once the old one is swept; the frame after is the frame before\n");
	tap(DOWN, 110, 150);
	tap(MOVE, 130, 160);
	tap(UP, 131, 161);
	tap(DOWN, 120, 150);
	tap(UP, 120, 150);
	listener(0, 1, listener_data);
	frame();
	frame();
	say("-- a touch the window takes away is cancelled, its sample's bytes taken and a new sample refused with no context; the live picture comes back on the new context\n");
	tap(DOWN, 110, 150);
	listener(0, 1, listener_data);
	callbacks.window_destroyed(&activity, &window);
	callbacks.window_created(&activity, &window);
	frame();
	say("-- a lift asks a sample, and the context is lost at the swap of the frame that reads it: the request is dropped and a new context made\n");
	tap(DOWN, 110, 150);
	tap(UP, 110, 150);
	listener(0, 1, listener_data);
	lose = 1;
	frame();
	say("-- a lift finds no bytes from the lost frame\n");
	tap(DOWN, 110, 150);
	tap(UP, 110, 150);
	listener(0, 1, listener_data);
	say("-- tap Maps: the live picture is dropped and its slot made again; the old handle draws nothing, and the frames are dropped, refused by their dead handle and drawn no more\n");
	tap(DOWN, 50, 763);
	tap(UP, 50, 763);
	listener(0, 1, listener_data);
	frame();
	say("-- two fingers on the old picture, its handle dead but its node still touched: each pointer by its id in the node's units\n");
	finger(DOWN, 2, 105, 145);
	fingers(SECOND_DOWN, 2, 2, 105, 145, 5, 150, 165);
	fingers(MOVE, 2, 2, 108, 148, 5, 152, 166);
	fingers(SECOND_UP, 2, 2, 108, 148, 5, 153, 167);
	finger(UP, 2, 109, 149);
	listener(0, 1, listener_data);
	frame();
	say("-- a finger on the old picture, then a second one held on the board: that second finger's press is the first press, so it holds; the lift's samples by the dead handle are refused\n");
	finger(DOWN, 0, 105, 145);
	fingers(SECOND_DOWN, 2, 0, 105, 145, 1, 400, 400);
	listener(0, 1, listener_data);
	pause(400000000);
	readable("tasks");
	fingers(SECOND_UP, 2, 0, 105, 145, 1, 400, 400);
	finger(UP, 0, 105, 145);
	listener(0, 1, listener_data);
	frame();
	say("-- that hold came after the stop, so the page counts every 100 ms: two ticks, each due a period after the last; then the count leaves the page and nothing more is counted\n");
	for (int ticks = 0; ticks < 2 && wait_readable("tasks", 2); ticks++)
		tasks->callback(tasks->descriptor, 1, tasks->data);
	frame();
	if (wait_readable("tasks", 1))
		tasks->callback(tasks->descriptor, 1, tasks->data);
	say("-- destroyed\n");
	callbacks.input_queue_destroyed(&activity, &queue);
	callbacks.window_destroyed(&activity, &window);
	callbacks.destroyed(&activity);
	say("instance %d\n", activity.instance != 0);
	frame();
	return 0;
}
