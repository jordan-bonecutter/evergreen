#include "dyld.h"
#include "objc.h"


static const char *selectors[128];
static int selector_count;
static struct class classes[64];
static int class_count;
static long pools;
static int starting;

static const char *sel_registerName(const char *name) {
	for (int i = 0; i < selector_count; i++)
		if (same(selectors[i], name))
			return selectors[i];
	if (selector_count == 128)
		stop("too many selectors:", name);
	return selectors[selector_count++] = name;
}

static struct class *objc_getClass(const char *name) {
	for (int i = 0; i < class_count; i++)
		if (classes[i].registered && !classes[i].meta && same(classes[i].name, name))
			return &classes[i];
	return 0;
}

static struct class *object_getClass(struct object *object) {
	return object->isa;
}

static struct method *class_getInstanceMethod(struct class *class, const char *selector) {
	for (; class; class = class->super)
		for (int i = 0; i < class->count; i++)
			if (class->methods[i].name == selector)
				return &class->methods[i];
	return 0;
}

static const char *method_getTypeEncoding(struct method *method) {
	return method->types;
}

static struct class *pair(struct class *super, const char *name, struct class *root) {
	if (class_count + 2 > 64)
		stop("too many classes:", name);
	struct class *meta = &classes[class_count++], *class = &classes[class_count++];
	meta->name = class->name = name;
	meta->meta = 1;
	class->isa = meta;
	class->super = super;
	meta->isa = root;
	meta->super = super ? super->isa : class;
	return class;
}

static struct class *objc_allocateClassPair(struct class *super, const char *name, long extra) {
	for (int i = 0; i < class_count; i++)
		if (same(classes[i].name, name))
			return 0;
	return pair(super, name, classes[0].isa);
}

static void objc_registerClassPair(struct class *class) {
	class->registered = class->isa->registered = 1;
	say("registered %s\n", class->name);
}

static int class_addMethod(struct class *class, const char *selector, void *function, const char *types) {
	if (class->count == 12)
		return 0;
	class->methods[class->count++] = (struct method){selector, types, function};
	if (!starting)
		say("%s answers %s with %s\n", class->name, selector, types);
	return 1;
}

static const char *objc_getProtocol(const char *name) {
	return same(name, "Listening") || same(name, "UIApplicationDelegate") ? name : 0;
}

static int class_addProtocol(struct class *class, const char *protocol) {
	say("%s conforms to %s\n", class->name, protocol);
	return 1;
}

static struct object *objc_retain(struct object *object) {
	if (object)
		object->count++;
	return object;
}

static void objc_release(struct object *object) {
	if (object && --object->count == 0)
		say("freed a %s\n", object->isa->name);
}

static long objc_autoreleasePoolPush(void) {
	return ++pools;
}

static void objc_autoreleasePoolPop(long pool) {
	if (pool != pools--)
		stop("pools out of order:", "pop");
	say("pool %d drained\n", pool);
}

void *lookup(struct object *receiver, const char *selector) {
	struct method *method = class_getInstanceMethod(object_getClass(receiver), selector);
	if (!method)
		stop("unrecognized selector", selector);
	return method->function;
}

__asm__(".globl send\nsend:\n"
	"\tstp x29, x30, [sp, #-160]!\n\tstp x0, x1, [sp, #16]\n\tstp x2, x3, [sp, #32]\n\tstp x4, x5, [sp, #48]\n"
	"\tstp x6, x7, [sp, #64]\n\tstp d0, d1, [sp, #80]\n\tstp d2, d3, [sp, #96]\n\tstp d4, d5, [sp, #112]\n"
	"\tstp d6, d7, [sp, #128]\n\tstr x8, [sp, #144]\n\tbl lookup\n\tmov x16, x0\n"
	"\tldp x0, x1, [sp, #16]\n\tldp x2, x3, [sp, #32]\n\tldp x4, x5, [sp, #48]\n\tldp x6, x7, [sp, #64]\n"
	"\tldp d0, d1, [sp, #80]\n\tldp d2, d3, [sp, #96]\n\tldp d4, d5, [sp, #112]\n\tldp d6, d7, [sp, #128]\n"
	"\tldr x8, [sp, #144]\n\tldp x29, x30, [sp], #160\n\tbr x16\n");
void send(void);

static struct object made[32];
static int made_count;

struct object *make(struct object *class, const char *selector) {
	if (made_count == 32)
		stop("too many objects:", selector);
	struct object *object = &made[made_count++];
	object->isa = (struct class *)class;
	object->count = 1;
	return object;
}

static struct object *init(struct object *self, const char *selector) {
	return self;
}

static long add(struct object *self, const char *selector, long value) {
	return self->count * 0 + value + 40;
}

static double scaled(struct object *self, const char *selector, double value) {
	return value * 2;
}

static rect bounds(struct object *self, const char *selector) {
	return (rect){0, 0, 390, 844};
}

static struct object named;

static struct object *name(struct object *self, const char *selector) {
	return &named;
}

static void call(struct object *self, const char *selector, const char *text) {
	say("called %s\n", text);
}

static void set_delegate(struct object *self, const char *selector, struct object *delegate) {
	self->slots[0] = objc_retain(delegate);
}

static void fire(struct object *self, const char *selector) {
	long (*ping)(struct object *, const char *, long, double) = (void *)send;
	say("the listener answered %d\n", ping(self->slots[0], sel_registerName("ping:scale:"), 5, 2.5));
	objc_release(self->slots[0]);
	self->slots[0] = 0;
}

void objc_start(void) {
	starting = 1;
	struct class *object = pair(0, "NSObject", 0);
	object->isa->isa = object->isa;
	object->registered = object->isa->registered = 1;
	struct class *counter = stand_in_class("Counter", "NSObject");
	class_addMethod(object->isa, sel_registerName("new"), make, "@16@0:8");
	class_addMethod(object->isa, sel_registerName("alloc"), make, "@16@0:8");
	class_addMethod(object, sel_registerName("init"), init, "@16@0:8");
	class_addMethod(counter, sel_registerName("add:"), add, "q24@0:8q16");
	class_addMethod(counter, sel_registerName("scaled:"), scaled, "d24@0:8d16");
	class_addMethod(counter, sel_registerName("bounds"), bounds, "{CGRect={CGPoint=dd}{CGSize=dd}}16@0:8");
	class_addMethod(counter, sel_registerName("name"), name, "@16@0:8");
	class_addMethod(counter, sel_registerName("call:"), call, "v24@0:8r*16");
	class_addMethod(counter, sel_registerName("setDelegate:"), set_delegate, "v24@0:8@16");
	class_addMethod(counter, sel_registerName("fire"), fire, "v16@0:8");
	named.isa = object;
	named.count = 1;
	uikit_start();
	starting = 0;
}

struct class *stand_in_class(const char *name, const char *super) {
	struct class *class = pair(objc_getClass(super), name, classes[0].isa);
	class->registered = class->isa->registered = 1;
	return class;
}

void stand_in_method(struct class *class, const char *selector, void *function, const char *types) {
	class_addMethod(class, sel_registerName(selector), function, types);
}

const char *stand_in_selector(const char *name) {
	return sel_registerName(name);
}

struct object *stand_in_object(struct class *class) {
	return make((struct object *)class, 0);
}

long named_count(void) {
	return named.count;
}

const struct import objc_imports[] = {
	{"objc_getClass", objc_getClass},
	{"objc_getProtocol", objc_getProtocol},
	{"sel_registerName", sel_registerName},
	{"object_getClass", object_getClass},
	{"class_getInstanceMethod", class_getInstanceMethod},
	{"method_getTypeEncoding", method_getTypeEncoding},
	{"objc_allocateClassPair", objc_allocateClassPair},
	{"objc_registerClassPair", objc_registerClassPair},
	{"class_addMethod", class_addMethod},
	{"class_addProtocol", class_addProtocol},
	{"objc_retain", objc_retain},
	{"objc_release", objc_release},
	{"objc_autoreleasePoolPush", objc_autoreleasePoolPush},
	{"objc_autoreleasePoolPop", objc_autoreleasePoolPop},
	{"objc_msgSend", send},
	{0, 0},
};

struct class *stand_in_named(const char *name) {
	return objc_getClass(name);
}

int stand_in_answers(struct class *class, const char *selector) {
	return class_getInstanceMethod(class, sel_registerName(selector)) != 0;
}

void *stand_in_retain(void *object) {
	return objc_retain(object);
}
