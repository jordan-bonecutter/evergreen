struct method {
	const char *name, *types;
	void *function;
};

struct class {
	struct class *isa, *super;
	const char *name;
	struct method methods[12];
	int count, registered, meta;
};

struct object {
	struct class *isa;
	long count;
	void *slots[6];
};

typedef struct {
	double x, y, width, height;
} rect;

typedef struct {
	double x, y;
} point;

struct class *stand_in_class(const char *name, const char *super);
void stand_in_method(struct class *class, const char *selector, void *function, const char *types);
const char *stand_in_selector(const char *name);
struct object *stand_in_object(struct class *class);
struct object *make(struct object *class, const char *selector);
void send(void);
struct class *stand_in_named(const char *name);
void uikit_start(void);
int stand_in_answers(struct class *class, const char *selector);
void *stand_in_retain(void *object);
