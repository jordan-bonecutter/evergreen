# UI

`std::ui` draws a web page from an Evergreen program compiled to wasm32.

```evg
type Html = Node<isize>;

type Counter = struct {
    count: isize;
};

impl App<isize> for Counter {
    mut method& update(step: isize, event: &Event) {
        self.count += step;
    }

    method& view() -> Html {
        Html::div()
            .with(Html::button("-").on_click(-1))
            .with(Html::span("{self.count}"))
            .with(Html::button("+").on_click(1))
    }
}

fn main() {
    run(Counter { count: 0 });
}
```

## The design

The program is a model, a message type, and two functions:

```evg
trait App<M: Copy> {
    mut method& update(message: M, event: &Event);
    method& view() -> Node<M>;
}
```

`view` is a function of the model and nothing else. It returns the whole
page as a value. `run` compares that value with the one before and sends the
browser only the differences. A handler is a message, a plain value stored in
the tree: `on_click(Message::toggle(todo.id))`. When the browser reports the
click, `run` finds the message, gives it to `update`, and asks for the view
again.

Why this and not the others, with the language as it is today:

| | What it needs | Verdict |
|---|---|---|
| **Model, message, view** (Elm) | a tree of plain values | Chosen. The view is a pure function, a handler is data, and the page can be tested by comparing patches |
| **Signals** (Solid, Svelte) | each binding is a closure that outlives the function that made it, stored next to closures of other types | A closure cannot own what it captures, has no type a struct could name, and there is no function pointer to store many kinds in one list |
| **Immediate mode** (`if ui.button("+") { count += 1; }`) | nothing the language lacks | The shortest code, but the view writes the model while it draws, so it is not a function, every event draws twice, and a list needs `open`/`close` calls kept in step by hand |

**Handlers are messages, not closures**, for the same reason signals are out:
a `Node<M>` holds handlers of many nodes in one tree, so they must share one
type, and a closure's type is its own. A message is also `Copy`, comparable
and printable, which a closure is not.

What the language makes awkward is in Gaps below.

## Using it

A program is built for the browser with `--machine wasm32 --platform
wasm32-web` and loaded by `platforms/wasm32-web/evergreen.mjs`:

```html
<main></main>
<script type="module">
    import { run } from '../../../platforms/wasm32-web/evergreen.mjs';
    const program = await fetch('../../../build/ui/counter.wasm');
    run(await program.arrayBuffer(), document.querySelector('main'));
</script>
```

`bash examples/ui/check.sh $PWD/build/stage2` builds the examples into `build/ui/`.
Then `python3 -m http.server` in the repository and
`http://localhost:8000/examples/ui/counter/`.

`examples/ui/docs/` is a documentation viewer: it fetches the `std/` sources
as one file (each starts with a form feed and its path), reads their
declarations in Evergreen and shows them; `doc.evg` is the same reader as a
command, `doc std::vec`.

| `Node<M>` | |
|---|---|
| `new(tag)`, `div()`, `span(text)`, `button(label)`, `input(value)`, `checkbox(checked)` | an element |
| `.text(text)` | its text, shown before its children |
| `.attribute(name, value)`, `.flag(name, on)` | an attribute; a property such as `value`, `checked` or `disabled` is set as one |
| `.with(child)` | adds a child |
| `.key(key)` | names it among its siblings, so a list that is reordered or filtered moves its elements and keeps their state |
| `.on(event, message)`, `.on_click`, `.on_input`, `.on_change`, `.on_keydown` | the message for an event of the browser |
| `.every(period, message)` | the message again and again while the node is on the page |
| `.reveal()` | scrolls the element into view when it is made, not when it is kept |

`std::ui::fetch::fetch(path)` waits for a file of the page's own site, as
`wait` waits for an event, and gives its bytes as an `Option<String>`, empty
unless the answer was 2xx. `run` takes the `program` as an `ArrayBuffer` or a
`Response`; a `Response` is compiled with `instantiateStreaming`, falling
back to `instantiate`.

`Event` is what the browser said: `value`, the text of the element the event
came from, and `key`, the key of a keyboard event.

`type Html = Node<Message>;` saves writing the message type at every element.

## How it runs

`main` never returns. `run` is a loop: draw, wait for an event, update.
Waiting is an import that suspends the wasm stack until the browser has an
event (JavaScript Promise Integration: on in Chrome since 137, Firefox since
153 and Safari since 27, and in the node `verify.sh` uses; the counter and
todo examples were run in Firefox 161, Safari was not tried; a browser
without it cannot run these programs, and none is supported). So the model
is a local of `main`, there is no global state,
and nothing is re-entered. Without JSPI the same loop would need the browser
to call into the program for each event, with the model kept in static memory
behind a `trustme`.

The glue is 115 lines and knows nothing about the framework. A node is a
number the program picks; 0 is the element the page is mounted on.

| Import | Does |
|---|---|
| `create(node, tag)` | makes an element |
| `set_text(node, text)` | sets its leading text |
| `set_attribute(node, name, value)`, `remove_attribute(node, name)` | a property if the element has one of that name, else an attribute |
| `insert(parent, child, before)` | places or moves a child; `before` 0 is the end |
| `remove(node)` | takes it off the page and forgets it and what is inside it |
| `listen(node, event)` | queues that event when it reaches the node |
| `reveal(node)` | scrolls it into view once the program next waits |
| `request(path) -> status`, `body_len() -> len`, `body_read(into, len)` | fetches a file, suspending like `wait`; 0 when nothing answered |
| `timer(node, milliseconds)` | queues a `tick` on the node at that period; 0 stops it |
| `wait() -> node` | suspends until an event is queued |
| `event_field(name) -> len`, `event_read(into, len)` | a field of that event, or of its target, as text |

`write`, `exit`, `clock` and `random` make `print`, `panic`, `std::time` and
`std::random` work; output goes to the console.

## The diff

`patch(old, new)` walks both trees once. A node keeps its element when the
tag and key match; text, attributes and listeners are compared and only the
differences sent. Children are matched from the front, then from the back.
What is left in the middle is matched by key through a `HashMap`, placed
from the back with one `insert` each, and the old ones nobody took are
removed. Children without a key match by position.

What a frame costs: the new tree (a `Vec` per element that has children,
attributes or handlers, and its strings), and nothing else unless a child
list changed in its middle on both sides, which takes one map and one `bool`
per old child. An event costs three short strings and one walk to find the
node. The old tree is freed when the new one has replaced it.

Known limits: moves are not minimal (rotating the first child to the end
moves the others, not the one); a listener is never removed, its events are
just ignored; no `preventDefault`; text is one run before the children, so
mixed text wants a `span`.

## Testing

`platforms/wasm32-web/run.mjs program.wasm script` runs a program under node
against a small fake DOM, plays a script of events (`click 4`, `input 2
milk`, `keydown 2 Enter`, `change 14`, `pass 0 300` for time), and prints
every DOM operation and the final page. The numbers are the ones the fake
DOM gives elements as they are made. `examples/ui/check.sh` compares the
output of each example with its `expected`, and `verify.sh` runs it.

## Gaps

1. **The examples predate patterns.** A message is a `kind` and whatever any
   kind might carry: `Message { kind: TOGGLE, todo: id }`, where `ADD` leaves
   `todo` unused, and `update` is an `if` chain on `kind`. The language has
   sum types now, `pattern` (`doc/PATTERNS.md`), so a message can be
   `pattern { Add, Toggle(usize) }` and `update` a `match`.
2. **A handler cannot make a message from the event.** That needs a function
   stored in the tree (`on_input(Message::typed)`), so there is no function
   pointer for it, and `update` takes the `Event` beside the message.
3. **Type arguments are not told from the expected type.** `Node<Message>::div()`
   at every element, hence the `Html` alias.
4. **A generic method needs its type arguments**, so a `list.each(items, fn)`
   that maps a closure over an iterator cannot be chained; lists are built
   with a `for`.
5. Three places where the checker is stricter than it needs to be are noted
   in the code's shape: a call that writes an `Option` field of a `&mut`
   argument is taken to free the argument (so `run` builds the page in
   place rather than in a helper that returns it); a platform import handed
   a pointer out of a `Vec` forgets the `Vec`'s length (so each import has a
   two-line wrapper taking a `str`); `Option::some(x)` promised nothing
   about `value` when `place` was written, so it builds the `Option` as a
   literal (`some` now ensures `result.value as T == x`).
