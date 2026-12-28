# HTML

`std::html` puts a tree of HTML elements on a web page from an Evergreen
program compiled to wasm32, and keeps it in step with a model.

```evg
type Counter = struct {
    count: isize;
};

impl App<isize> for Counter {
    mut method& update(step: isize, event: &Event) {
        self.count += step;
    }

    method& view() -> Element<isize> {
        Element<isize>::div()
            .with(Element<isize>::button("-").on_click(-1))
            .with(Element<isize>::span("{self.count}"))
            .with(Element<isize>::button("+").on_click(1))
    }
}

fn main() {
    run(Counter { count: 0 });
}
```

## What it is for

Documents and forms: pages whose elements are the browser's own, so text
can be selected, found and translated, inputs have the browser's caret,
autofill and keyboards, links are links, and a screen reader reads the page
as it reads any other. Its looks come from the page's CSS, through `class`
and other attributes; the program writes no style.

`std::ui` is the other library. It draws structural containers and leaves
itself with one engine, natively through GLES2 and on the web into one
WebGL2 canvas, so its pages have no selectable text and no screen reader
support. A dashboard, a gauge or a
swiped stage belongs there; a form, a list of todos or a documentation
viewer belongs here.

The two share only the platform's event queue and `std::async`; neither
imports the other, and each has its own `App` and `run`.

## Using it

A program is built with `--machine wasm32 --platform wasm32-web` and loaded
by `platforms/wasm32-web/evergreen.mjs`, with the page's stylesheet beside
it:

```html
<style>
    .done span { text-decoration: line-through; }
</style>
<main></main>
<script type="module">
    import { run } from '../../../platforms/wasm32-web/evergreen.mjs';
    const program = await fetch('../../../build/html/todo.wasm');
    run(await program.arrayBuffer(), document.querySelector('main'));
</script>
```

`bash examples/html/check.sh $PWD/build/stage2` builds the counter, todo,
stopwatch, shuffle and docs examples into `build/html/` and compares each
with its `expected`, as `examples/ui/check.sh` does (see Testing in
`doc/UI.md`). Then `python3 -m http.server` in the repository and
`http://localhost:8000/examples/html/todo/`.

`examples/html/docs/` is a documentation viewer: it fetches the `std/`
sources as one file (each starts with a form feed and its path), reads their
declarations in Evergreen and shows them; `doc/` is the same reader as a
command, `doc std::collections::vec`.

| `Element<M>` | |
|---|---|
| `new(tag)`, `div()`, `span(text)`, `button(label)`, `input(value)`, `checkbox(checked)` | an element |
| `.text(text)` | its text, shown before its children |
| `.attribute(name, value)`, `.flag(name, on)` | an attribute; a property such as `value`, `checked` or `disabled` is set as one |
| `.with(child)` | adds a child |
| `.key(key)` | names it among its siblings, so a list that is reordered or filtered moves its elements and keeps their state |
| `.on(kind, message)`, `.on_click`, `.on_input`, `.on_change`, `.on_keydown` | the message for an event, an `On`: `Click`, `Input`, `Change`, `Key` (`keydown`) or `Tick(period)`, a `Milliseconds` |
| `.every(period, message)` | `.on(On::Tick(period), message)`: the message again and again while the element is on the page |
| `.reveal()` | scrolls the element into view when it is made, not when it is kept |

`Event` is what the browser said: `value`, the text of the element the event
came from, and `key`, the key of a keyboard event.
`std::download::fetch::fetch(path)`, shared with `std::ui`, waits for a file of the
page's own site and gives its bytes as an `Option<String>`, empty unless the
answer was 2xx.

`run` draws the view, waits for an event on an element with a handler for
it, gives the message to `update` and draws again; `patch` sends the browser
only what changed, matching children by position, from both ends, then by
key. The glue, `platforms/wasm32-web/evergreen.mjs`, is shared with `std::ui`
(`doc/UI.md`, How it runs on the web), which uses only its `create`,
`set_text` and `insert` of the DOM imports, for a page that cannot draw.
`std::html` uses `create(node, tag)`, `set_text(node, text)`,
`set_attribute(node, name, value)` and `remove_attribute(node, name)` (a
property if the element has one of that name, else an attribute),
`insert(parent, child, before)` (`before` 0 is the end), `remove(node)`,
`listen(node, event)`, `reveal(node)`, `timer(node, milliseconds)`, `wait()`
and `event_field`/`event_read`; a node is a number the program picks, 0 the
element the page is mounted on. It uses no pointer events, gestures,
frames or canvas, and listens on nothing but its own elements.
