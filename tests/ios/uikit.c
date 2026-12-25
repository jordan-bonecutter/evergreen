#include "dyld.h"
#include "objc.h"

enum { TEXT = 0, ROOT = 0, VIEW = 0, LAYER = 2, TARGET = 0, ACTION = 1, ITEM = 0 };

static struct object *window, *link;
static rect frame;
static point at;

#define SEND(result, ...) ((result(*)(__VA_ARGS__))send)

static struct object *string(struct object *class, const char *selector, const char *text) {
	struct object *made = make(class, selector);
	made->slots[TEXT] = (void *)text;
	return made;
}

static struct object *same_object(struct object *self, const char *selector) {
	return self;
}

static struct object *main_screen(struct object *class, const char *selector) {
	static struct object *screen;
	if (!screen)
		screen = make(class, selector);
	return screen;
}

static rect screen_bounds(struct object *self, const char *selector) {
	return (rect){0, 0, 390, 844};
}

static double native_scale(struct object *self, const char *selector) {
	return 3;
}

static struct object *framed(struct object *self, const char *selector, rect given) {
	frame = given;
	say("%s framed %dx%d\n", self->isa->name, (word)given.width, (word)given.height);
	struct object *class = (struct object *)self->isa;
	if (stand_in_answers(self->isa->isa, "layerClass")) {
		struct object *layered = SEND(struct object *, struct object *, const char *)(class, stand_in_selector("layerClass"));
		self->slots[LAYER] = make(layered, selector);
		say("%s draws on a %s\n", self->isa->name, ((struct class *)layered)->name);
	}
	return self;
}

static struct object *layer(struct object *self, const char *selector) {
	return self->slots[LAYER];
}

static void opaque(struct object *self, const char *selector, int yes) {
	say("%s opaque %d\n", self->isa->name, (word)yes);
}

static struct object *with_api(struct object *self, const char *selector, word api) {
	say("EAGLContext for OpenGL ES %d\n", api);
	return self;
}

static int set_current(struct object *class, const char *selector, struct object *context) {
	say("the context is current\n");
	return 1;
}

static int storage(struct object *self, const char *selector, word target, struct object *drawable) {
	say("renderbuffer storage %x from a %s\n", target, drawable->isa->name);
	return 1;
}

static int present(struct object *self, const char *selector, word target) {
	say("present %x\n", target);
	return 1;
}

static rect bounds(struct object *self, const char *selector) {
	return frame;
}

static void scaled(struct object *self, const char *selector, double scale) {
	say("%s scale %d\n", self->isa->name, (word)scale);
}

static void touching(struct object *self, const char *selector, int many) {
	say("%s takes many touches %d\n", self->isa->name, (word)many);
}

static void set_view(struct object *self, const char *selector, struct object *view) {
	self->slots[VIEW] = stand_in_retain(view);
}

static void set_root(struct object *self, const char *selector, struct object *controller) {
	self->slots[ROOT] = stand_in_retain(controller);
}

static void shown(struct object *self, const char *selector) {
	window = self;
	say("the window is shown\n");
}

static struct object *linking(struct object *class, const char *selector, struct object *target, const char *action) {
	link = make(class, selector);
	link->slots[TARGET] = stand_in_retain(target);
	link->slots[ACTION] = (void *)action;
	return link;
}

static void added(struct object *self, const char *selector, struct object *loop, struct object *mode) {
	say("frames come on the main run loop in %s\n", (const char *)mode->slots[TEXT]);
}

static struct object *main_loop(struct object *class, const char *selector) {
	return make(class, selector);
}

static struct object *all_objects(struct object *self, const char *selector) {
	return self;
}

static word count(struct object *self, const char *selector) {
	return 1;
}

static struct object *item(struct object *self, const char *selector, word index) {
	return self->slots[ITEM];
}

static point located(struct object *self, const char *selector, struct object *view) {
	return at;
}

void uikit_start(void) {
	struct class *text = stand_in_class("NSString", "NSObject");
	stand_in_method(text->isa, "stringWithUTF8String:", string, "@24@0:8r*16");
	stand_in_class("UIResponder", "NSObject");
	struct class *screen = stand_in_class("UIScreen", "NSObject");
	stand_in_method(screen->isa, "mainScreen", main_screen, "@16@0:8");
	stand_in_method(screen, "bounds", screen_bounds, "{CGRect={CGPoint=dd}{CGSize=dd}}16@0:8");
	stand_in_method(screen, "nativeScale", native_scale, "d16@0:8");
	struct class *view = stand_in_class("UIView", "UIResponder");
	stand_in_method(view, "initWithFrame:", framed, "@48@0:8{CGRect={CGPoint=dd}{CGSize=dd}}16");
	stand_in_method(view, "bounds", bounds, "{CGRect={CGPoint=dd}{CGSize=dd}}16@0:8");
	stand_in_method(view, "setContentScaleFactor:", scaled, "v24@0:8d16");
	stand_in_method(view, "setMultipleTouchEnabled:", touching, "v20@0:8B16");
	stand_in_method(view, "layer", layer, "@16@0:8");
	struct class *eagl = stand_in_class("CAEAGLLayer", "NSObject");
	stand_in_method(eagl, "setOpaque:", opaque, "v20@0:8B16");
	struct class *context = stand_in_class("EAGLContext", "NSObject");
	stand_in_method(context, "initWithAPI:", with_api, "@24@0:8Q16");
	stand_in_method(context->isa, "setCurrentContext:", set_current, "B24@0:8@16");
	stand_in_method(context, "renderbufferStorage:fromDrawable:", storage, "B32@0:8Q16@24");
	stand_in_method(context, "presentRenderbuffer:", present, "B24@0:8Q16");
	struct class *shown_window = stand_in_class("UIWindow", "UIView");
	stand_in_method(shown_window, "setRootViewController:", set_root, "v24@0:8@16");
	stand_in_method(shown_window, "makeKeyAndVisible", shown, "v16@0:8");
	struct class *controller = stand_in_class("UIViewController", "UIResponder");
	stand_in_method(controller, "setView:", set_view, "v24@0:8@16");
	struct class *display = stand_in_class("CADisplayLink", "NSObject");
	stand_in_method(display->isa, "displayLinkWithTarget:selector:", linking, "@32@0:8@16:24");
	stand_in_method(display, "addToRunLoop:forMode:", added, "v32@0:8@16@24");
	struct class *loop = stand_in_class("NSRunLoop", "NSObject");
	stand_in_method(loop->isa, "mainRunLoop", main_loop, "@16@0:8");
	struct class *set = stand_in_class("NSSet", "NSObject");
	stand_in_method(set, "allObjects", all_objects, "@16@0:8");
	stand_in_method(set, "count", count, "Q16@0:8");
	stand_in_method(set, "objectAtIndex:", item, "@24@0:8Q16");
	struct class *touch = stand_in_class("UITouch", "NSObject");
	stand_in_method(touch, "locationInView:", located, "{CGPoint=dd}24@0:8@16");
}

static void frames(int count) {
	for (int i = 0; i < count; i++)
		SEND(void, struct object *, const char *, struct object *)(link->slots[TARGET], link->slots[ACTION], link);
}

static void touched(struct object *view, const char *selector, struct object *touches, double x, double y) {
	at = (point){x, y};
	SEND(void, struct object *, const char *, struct object *, struct object *)(view, stand_in_selector(selector), touches, 0);
}

static int UIApplicationMain(int argc, char **argv, struct object *principal, struct object *name) {
	struct object *delegate_class = (struct object *)stand_in_named((const char *)name->slots[TEXT]);
	struct object *delegate = make(delegate_class, 0);
	int launched = SEND(int, struct object *, const char *, struct object *, struct object *)(delegate, stand_in_selector("application:didFinishLaunchingWithOptions:"), 0, 0);
	say("launched %d\n", (word)launched);
	if (!launched || !window || !link)
		stop("the app did not launch:", "no window or no frames");
	struct object *controller = window->slots[ROOT], *view = controller->slots[VIEW];
	SEND(void, struct object *, const char *)(view, stand_in_selector("layoutSubviews"));
	frames(2);
	struct object *touch = stand_in_object(stand_in_named("UITouch"));
	struct object *touches = stand_in_object(stand_in_named("NSSet"));
	touches->slots[ITEM] = touch;
	touched(view, "touchesBegan:withEvent:", touches, 20, 75);
	frames(1);
	touched(view, "touchesEnded:withEvent:", touches, 20, 75);
	frames(2);
	SEND(void, struct object *, const char *, struct object *)(delegate, stand_in_selector("applicationDidEnterBackground:"), 0);
	frames(1);
	say("the app ran\n");
	system(94, 0, 0, 0, 0, 0, 0);
	return 0;
}

const struct import uikit_imports[] = {
	{"UIApplicationMain", UIApplicationMain},
	{0, 0},
};
