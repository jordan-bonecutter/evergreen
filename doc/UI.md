# UI

`std::ui` draws a web page from an Evergreen program compiled to wasm32.

A page of documents and forms, whose looks come from the page's CSS and
whose text, inputs and accessibility are the browser's, is written with
`std::html` instead; see `doc/HTML.md`.

```evg
type Html = Node<isize>;

const PLAIN = TextStyle { face: Face::PLATFORM, size: 16.0, colour: Colour::BLACK, tracking: 0.0 };

type Counter = struct {
    count: isize;
};

impl App<isize> for Counter {
    mut method& update(step: isize, event: &Event) {
        self.count += step;
    }

    method& view() -> Html {
        Html::row(
            Line { gap: 8.0, along: Align::Start(), across: Align::Center() },
            Vec<Html>::new()
                .with(Html::text("-", PLAIN).on_click(-1))
                .with(Html::text("{self.count}", PLAIN))
                .with(Html::text("+", PLAIN).on_click(1)),
        )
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
    const program = await fetch('../../../build/ui/dashboard.wasm');
    run(await program.arrayBuffer(), document.querySelector('main'));
</script>
```

`bash examples/ui/check.sh $PWD/build/stage2` builds the examples into `build/ui/`.
Then `python3 -m http.server` in the repository and
`http://localhost:8000/examples/ui/dashboard/`.

| `Node<M>` | |
|---|---|
| `row(line, children)`, `column(line, children)`, `stack(place, children)` | a container; see Elements |
| `text(text, style)`, `icon(icon, size, colour)` | a leaf |
| `element(Element::new(tag).attribute(name, value).flag(name, on).text(text).with(child))` | a page's own HTML element, styled by the page's CSS; a property such as `value`, `checked` or `disabled` is set as one |
| `.margin(edges)`, `.width(px)`, `.height(px)`, `.grow()`, `.background(paint)`, `.clip(radius)`, `.offset(x, y)`, `.opacity(o)` | a new element around this one; see Elements |
| `.key(key)` | names it among its siblings, so a list that is reordered or filtered moves its elements and keeps their state |
| `.on(kind, message)`, `.on_click`, `.on_input`, `.on_change`, `.on_keydown` | the message for an event, an `On` (below) |
| `.on_drag(axis, message)` | the message for each phase of a drag along `Axis::Row()` or `Axis::Column()`; see Gestures |
| `.on_hold(after, message)` | the message once a press has stayed still for `after`, a `Milliseconds` |
| `.every(period, message)` | the message again and again while the node is on the page |
| `.on_frame(message)` | the message at every frame the page draws while the node is on it; see Frames and motion |
| `.reveal()` | scrolls the element into view when it is made, not when it is kept |
| `.map(with)` | the same tree with each message passed through `with`, so a part with messages of its own sits in a page of another |

A handler is an `On` and a message beside it: `handlers: Vec<(On, M)>`.

| `On` | the browser's event | native |
|---|---|---|
| `Click` | `click` | a tap |
| `Input` | `input` | |
| `Change` | `change` | |
| `Key` | `keydown` | |
| `Tick` | `tick`, made by `every` | |
| `Drag(Axis)` | pointer events at the root | touches |
| `Hold(Milliseconds)` | pointer events at the root and a timer | touches and the `Driven` timer |
| `Frame` | `requestAnimationFrame`, made by `on_frame` | `AChoreographer` |

`std::ui::fetch::fetch(path)` waits for a file of the page's own site, as
`wait` waits for an event, and gives its bytes as an `Option<String>`, empty
unless the answer was 2xx. `run` takes the `program` as an `ArrayBuffer` or a
`Response`; a `Response` is compiled with `instantiateStreaming`, falling
back to `instantiate`.

`Event` is what the browser said: `value`, the text of the element the event
came from, and `key`, the key of a keyboard event. `drag` is
`Option<Drag>`, set for a drag's message. `now` is a
`std::time::instant::Instant`: for a frame's message the frame's time, for
any other when the event was taken.

### Frames and motion

`.on_frame(message)` asks for a message at every frame while the node is on
the page. All the `on_frame` messages of one frame, in the tree's order, get
the same `Event`, whose `now` is the frame's time, and then the page is drawn
once. Natively `now` is the vsync `AChoreographer` gives its callback; on the
web the `requestAnimationFrame` timestamp; both are on the clock of
`Instant::now()`.

**Idle is free.** A frame is asked for only while some node of the page
drawn last has `on_frame`, and natively only while there is a window and a
surface to draw on. A page without one asks for nothing, so an app animates
by putting `on_frame` on a node while something moves and leaving it off
when it settles; the frame after that is the last. On the web a frame asked
for just before the page lost its last `on_frame` still comes once and finds
nothing to tell. `tests/ui_frames.evg` checks the stage, the Android stand-in
and `examples/ui/slide` the platforms.

`std::ui::motion` is plain data and functions of time, with no platform in
it (`tests/ui_motion.evg`). A value is never stepped frame by frame: it is
worked out from `now`, so a frame rate or a dropped frame changes nothing
but which instants are drawn.

| | |
|---|---|
| `easing::Easing { x1, y1, x2, y2 }` | a CSS `cubic-bezier`; `at(progress)` is 0 at or below 0 and 1 at or above 1, and finds the curve's parameter for the progress by halving it 40 times in `f64`, so it is robust for any control points. `LINEAR`; an app names its own curves |
| `tween::Tween { from, to, start, duration, easing }` | `at(now)`: `from` before `start`, `to` once `duration` (`Nanoseconds`) has passed, eased between; `done(now)` |
| `spring::Spring { target, from, from_velocity, start, k }` | critically damped, in closed form: `at(now)` is `target + (a + (v + k·a)·t)·e^(−k·t)` with `a = from − target`, `v = from_velocity`, `t` the seconds since `start`, `k` in radians a second. `velocity(now)`, `done(now)` once within 0.001 of the target and slower than 0.001·`k` a second, `retarget(now, target)` a spring from the position and velocity at `now`, so both stay continuous. `Spring::resting(position, start, k)` |
| `mix::mix(from, to, amount)` | a `Colour` between two, interpolated premultiplied as CSS does, `amount` clamped to 0..1 |

`std::exp::exp(x)` is the `f64` exponential the spring needs. A model keeps
its tween or spring and samples it in `update` with `event.now`, as
`examples/android_ui/live.evg` does; starting
one at the first frame's `now` rather than at the tap's makes the first
frame drawn its start:

```evg
mut method& fell(now: Instant) {
	let tween = match self.fall {
		Falling(tween) => tween,
		Asked => Tween {
			from: self.board.speed.into_f32(),
			to: 0.0,
			start: now,
			duration: FALL.into_nanos(),
			easing: GLIDE,
		},
		Still => {
			return;
		}
	};
	self.board.speed = (tween.at(now) + 0.5).into_usize_trunc();
	self.fall = if tween.done(now) { Fall::Still() } else { Fall::Falling(tween) };
}
```

### Gestures

A press ends as exactly one of a click, a hold or a drag, by one recogniser,
`std::ui::gesture::Gestures<M>`, that both backends feed: pointer events and
times in, `(M, Event)` out, with no platform in it (`tests/ui_gestures.evg`).

- **Down.** Nothing captures. The nodes under the press and their handlers
  are copied, each with its origin then, as `Target`s.
- **Slop.** Once the pointer has moved `SLOP`, 8 pixels, along either axis,
  the press is no longer a click or a hold, and the deepest node under the
  press whose `on_drag` axis is the movement's larger one captures it until
  release. A vertical ruler in a stage swiped sideways: vertical movement
  drags the ruler, horizontal the stage. With no such node nothing is sent.
- **Hold.** The deepest `on_hold` under the press fires once the press has
  stayed inside the slop for its `after`; then the press is neither a click
  nor a drag.
- **Drag.** The message of the node that captured and its origin are kept, so
  every later phase goes to them even when a frame draws the tree again or
  the node is gone. `Drag { phase, x, y, from_x, from_y }`: the pointer and
  the press in the node's space as it was at the press, `phase` one of
  `Began`, `Moved`, `Ended`, `Cancelled`. Moves are sent at most once a frame,
  the latest. A cancel, a lost window or input queue, sends `Cancelled` to a
  drag that began; no drag is left open. A release past the slop with no move
  before it is nothing.
- **One pointer.** The first finger down is the press; another neither
  starts nor ends anything, and a press starts again only when all are up.

On the web the root listens for `pointerdown`, `pointermove`, `pointerup`,
`pointercancel` and `tick` (its own timer for a hold), and a drag that begins
captures its pointer on the root (`capture`), so it survives its element
being replaced and a release outside the page still ends it; the browser
releases the capture with the pointer. A page scaled by a CSS transform gets
drags in its own untransformed pixels, as on Android: each `Target` keeps
its node's `scale_x` and `scale_y` beside `left` and `top`, and a `Drag` is
divided by them, while the slop stays in screen pixels so a small wobble on
a shrunken page is still a click. Rotation and skew are not undone. Clicks are still the browser's, so keys and
disabled buttons behave as before, but a pointer's click (`detail` above
0) after a press that became a hold or a drag, or passed the slop, is
dropped. A node with `on_drag` is written with `touch-action:pan-y` (rows),
`pan-x` (columns) or `none` (both), so the browser scrolls only the other
way, and `user-select:none` with `on_drag` or `on_hold`.

`type Html = Node<Message>;` saves writing the message type at every element.

**Parts.** A part of a page is a function that gives a `Node`. One that has no
messages of its own is generic over them: the dashboard's
`round<M: Copy>(label, message: M) -> Node<M>` is a round button in any page.
One that does has its own model, message type and `update`, and its view
takes the page's conversion and builds the page's nodes directly: the
dashboard keeps a `Climate` whose `view<M, F: Call<Change, M>>(told: F) ->
Node<M>` gives each button `told.call(Change::Warmer())`, shown as
`self.climate.view(fn(change: Change) -> Message { Message::Climate(change) })`,
and its `update` hands `Climate(change)` to `self.climate.update(change)`.
The dashboard itself does the same, `page(told)`, so `examples/android_ui`
builds it straight into its own message type. `map` builds a second tree, a
`Box` again for every wrapper, so it is for the exception, a tree made
elsewhere, not for every frame.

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

The glue is 160 lines and knows nothing about the framework. A node is a
number the program picks; 0 is the element the page is mounted on.
Consecutive `pointermove`s still queued for one node and pointer are one, the
latest. A pointer pressed on an element that is removed while it is down is
captured by the root as `capture` does, so its moves and release still reach
the page.

| Import | Does |
|---|---|
| `create(node, tag)` | makes an element |
| `set_text(node, text)` | sets its leading text |
| `set_attribute(node, name, value)`, `remove_attribute(node, name)` | a property if the element has one of that name, else an attribute |
| `insert(parent, child, before)` | places or moves a child; `before` 0 is the end |
| `remove(node)` | takes it off the page and forgets it and what is inside it |
| `listen(node, event)` | queues that event when it reaches the node |
| `reveal(node)` | scrolls it into view once the program next waits |
| `capture(pointer)` | the root takes that pointer (`setPointerCapture`), unless it holds it already |
| `request(path) -> status`, `body_len() -> len`, `body_read(into, len)` | fetches a file, suspending like `wait`; 0 when nothing answered |
| `timer(node, milliseconds)` | queues a `tick` on the node at that period; 0 stops it |
| `paint(node, width, height, pixels, len)` | puts RGBA pixels into a `canvas` with `putImageData`, unless `len` is 0 or not `width × height × 4` or the canvas is not that size |
| `frame()` | queues one `frame` on the root at the next `requestAnimationFrame`, its timestamp in nanoseconds as its `now` field; asked again before it comes, it is still one |
| `wait() -> node` | suspends until an event is queued |
| `event_field(name) -> len`, `event_read(into, len)` | a field of that event, or of its target, as text; `path` is the node, left, top (`getBoundingClientRect`) and horizontal and vertical scale of the target and each element above it that is a node; the scale is the drawn size over `offsetWidth` and `offsetHeight`, or the nearest ancestor's when those are 0 or missing (inline, hidden, `svg`), else 1 |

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
against a small fake DOM, plays a script of events (`click 4`, `click 4 1`
for a pointer's click, `input 2 milk`, `keydown 2 Enter`, `change 14`,
`pointerdown 3 10 20`, `pointermove 3 40 20 2` for pointer 2,
`pointerup 3 40 20`, `pointerup outside 400 20` on an element off the page, `scale 0 0.25` for a transform on an element, `pointercancel 3`, `pass 0 300` for time, `frame 0 1000` to run the frames asked for at 1000 ms, `tap 0 160 10` to click the topmost element at a point), and prints
every DOM operation and the final page. The numbers are the ones the fake
DOM gives elements as they are made; element `n` is at left `n`, top `n / 2`, 100 by 50 times its scale and its ancestors'. `examples/ui/check.sh` compares the
output of each example with its `expected`, and `verify.sh` runs it.

## Native rendering

`std::ui::native` draws the same `Node<M>` tree without a browser, for a
GLES2 device such as a car's head unit. Everything between the tree and the
GPU is Evergreen, so the GLES layer only uploads two kinds of texture and
draws indexed triangles with one shader pair. `examples/ui_native` renders
the counter, the dashboard of `examples/ui/dashboard` and a text sample to
PNG with the software backend and compares them byte for byte;
`check.sh` there runs in `verify.sh`, and also compares an android/aarch64 build under qemu: the same bytes.

```evg
let faces = Faces::new(font, loaded);
layout.run<M>(&page, &mut faces, width, height);
list.build<M>(&page, &layout, &faces);
batch.build(&list, &mut faces, &mut glyphs, width, height, most);
software::render(&mut image, &batch, &glyphs.atlas, &images);
```

Each holds `Vec`s that are cleared, not freed, so once they have grown a
frame allocates nothing: glyphs are rasterized once per (face, glyph, size)
and then found in a `HashMap`.

### Elements

Style is structural: a page is a tree of elements, and each holds only what
it needs. `Node<M>`'s `body` is one of:

| Body | Holds | Its box | CSS |
|---|---|---|---|
| `Row`, `Column` | `Line { gap, along, across }`, children | the children in a line, `gap` between; `along` places them when none grows, `across` across it (`Stretch` stretches a child that does not fix that side and places one that does at the start) | `display:flex`, `flex-direction`, `gap`, `justify-content`, `align-items` |
| `Stack` | `Place { across, down }`, children | every child on the whole box, later ones on top, placed by `across` and `down` | `display:grid`, `justify-items`, `align-items`; each child `grid-area:1/1` |
| `Text` | a `String`, `TextStyle { face, size, colour, tracking }` | one line, measured with the face; drawn at the box's top left | `white-space:pre`, `color`, `font-size`, `letter-spacing`, `font-family`, `font-weight` |
| `Icon` | an `Icon`, its size and colour | size by size | an `svg` of `1em` |
| `Margin` | `Edges { top, right, bottom, left }` (`Edges::all(8.0)`), one inside | the inside and the edges around it | `padding` |
| `Width`, `Height` | pixels, one inside | that size on its axis, at the start of the box it is given | `width`, `height` |
| `Grow` | one inside | an equal share of what a `Row` or `Column` has left over, when it is that line's child; elsewhere nothing; either way a `Width` or `Height` inside it fixes only what is inside it, not the `Grow` | `flex:1 1 0; min-width:0; min-height:0` |
| `Background` | a `Paint`, one inside | the box it is given | `background` |
| `Clip` | a corner radius, one inside | the box it is given; what is inside is cut at it, and a `Background` directly inside has its corners | `overflow:hidden`, `border-radius` |
| `Offset` | `Shift { x, y }`, one inside | drawn and hit that far away; layout does not move | `transform:translate(x,y)` |
| `Opacity` | 0 to 1, one inside | drawn at that alpha: natively multiplied into each of its quads, so where two overlap the lower shows through, unlike CSS, which fades the drawn group | `opacity` |
| `Element` | `Element { tag, attributes, text, children }` | natively the children in a column; its text is drawn only on the web | none: the page's CSS styles it |

There is no padding: space inside a background is a margin inside it,
`.margin(..).background(..)`, and outside it a margin around it. A run of
wrappers is one box: a `Width` or `Height` anywhere in it fixes that side,
plus the margins outside it, and the rest take the box the parent gives;
each wrapper gives its inside the whole box less its margin. So
`.width(40.0).background(paint)` and `.background(paint).width(40.0)` paint
the same 40 pixels. A `Row` or `Column` across `Stretch` stretches a child
that does not fix that side, and places one that does at the start. `Grow`
takes its share and fixes nothing.

A wrapper is a method returning a new element around the one it is called
on, so a chain reads inside out, one per line:

```evg
Html::text(name(at), lettering(18.0, Colour::WHITE))
	.margin(Edges::all(10.0))
	.background(fill)
	.clip(10.0)
	.grow()
	.on_click(Message::Choose(at))
```

Handlers and keys belong to the element they are called on:
`.on_click(m).margin(..)` leaves the margin unpressable and
`.margin(..).on_click(m)` takes presses on it. In a list put `.key(k)` last,
on the element that is the list's child. `Grow` matters only directly under a
`Row` or `Column`, so it is the last wrapper before the handler, as above.

`TextStyle` has no defaults and nothing is inherited: every text says its
face, size, colour and tracking. `Face::PLATFORM` is the platform's font.

Dropping a tree recurses once per level, which is fine at 10,000 levels and
overflows the stack near 100,000, so a page is not built from nesting
someone else chose.

**One box per element.** The DOM and the native layout both see the tree
as elements: a node and the wrappers around it that fit one CSS box. Going
inwards from a node, the next wrapper joins its element when it sits no
further out in the box than what has joined so far, content, `Margin`
(padding), then `Width`, `Height`, `Background` and `Clip` in any order (but
a `Clip` not inside a `Background` of the same element, whose corners it
would round), then `Offset` and `Opacity` in either order, then `Grow`
(which never joins a `Width` or `Height`), each kind once. A node with
handlers, a key, a timer or `reveal` starts its own element, so its handlers
cover exactly its box. Otherwise the wrapper starts an inner element, a
`display:grid` whose one child fills it. Natively an element is one
`Placed` (its rect, margin, paint, corner radius, clip and fade), so a
wrapper costs layout, display list and batch nothing of its own; on the web it
is one DOM element with `box-sizing:border-box` and the CSS of what it holds,
and a fixed side is written as `width` or `height` on every element whose box
it fixes. One with an `on_click` gets `role="button"` and `tabindex="0"`. An
`Element` writes no CSS and never joins. `tests/ui_folding.evg` lays out
every pair of wrappers in both orders natively and prints each box with its paint, corner radius, clip and fade, then the draws' scissors where a clip cuts an icon, a text or an offset child, where it cuts nothing, and `Grow` outside a line.

`Clip` natively scissors to the box's rectangle and rounds the `Background`
of its own element; on the web the rounded corners cut everything inside.
The batch gives each quad the scissor of only the clips its drawn shape
crosses (a fill's shape, not its one-pixel anti-aliased edge), so a clip
that cuts nothing costs no draw.

On the web a `Stack`'s children, and every element inside a stack, are
written with `pointer-events:auto` when they take a press and
`pointer-events:none` when not, so the browser finds the node the native
search does: the topmost node under the point with a handler other than
`every`'s tick or `on_frame`, a later child above an earlier one. A child
drawn outside its parent still takes a press there, unless the parent is a
`Clip`, where only the part inside does.

### Faces

`std::ui::face::Face` is `struct { family: str; weight: u16; }`, a name the
page and the app agree on, given in every `TextStyle`; `Face::PLATFORM` is
the platform's font.

**Web.** The style attribute gets `font-family:"…";font-weight:700;`. The
family is a string from the program going into CSS, so it is always quoted,
and every ASCII byte but letters, digits, space, `-`, `_` and `.` is written
as a CSS hex escape (`"` is `\22 `, `;` is `\3b `, `<` is `\3c `), so no name
can end the string, the declaration or the attribute (`tests/ui_face.evg`).
No generic family follows it. The page provides the face with `@font-face`,
under the same family and weight:

```css
@font-face { font-family: "Inter"; font-weight: 700; src: url(Inter-Bold.woff2); }
```

CSS inherits `font-family` and `font-weight`, and nothing in the native
layout is inherited, so a text in `Face::PLATFORM` writes it explicitly,
`font-family:var(--evergreen-font,system-ui);font-weight:400;`. A page sets
its base face with `--evergreen-font` (`main { --evergreen-font: "Inter"; }`),
which is the web's platform font. `examples/ui/faces` is a heading whose
face a click takes off, beside a plain text.

The browser sets `opsz` from the font size itself (`font-optical-sizing:
auto`). The dashboard's gauges ask for `Inter 700`; its page has no
`@font-face`, so a browser without Inter draws them in its default font.

**Native.** `std::ui` reads no font files. The app parses its fonts and hands
them over as a table, `Vec<Loaded>`, `Loaded { face: Face, font: Font }`,
beside the platform font, which stays the fallback:
`Faces::new(platform, loaded)`. A face's weight is whatever the app made of
it: a static file per weight, or one variable file parsed once and varied
per weight with `font.varied(&axes)` (`wght`), each its own `Loaded`. A file
that is missing or does not parse is the app's to skip.

- **Resolved once a node.** `Layout::run` turns each text's `Face`
  into an index into the table (0 is the platform font), comparing weight
  and then family, and keeps it with the size as a `FaceSize` in the node's
  `Placed`; the display list, its `Run`s and the batch use only the index,
  so no family is compared per glyph or per frame of a kept layout.
- **Fallback.** An unknown face is drawn in the platform font and kept in
  `faces.missing`; `faces.untold()` gives each one once. On Android the
  session logs `no face Inter 700` after the frame that first met it.
- **Glyphs.** `GlyphKey` is the face, the size in quarter pixels
  (`FaceSize`) and the glyph, all three in its hash, so the same glyph of
  two faces is two tiles. A node's text is one run in one face, and kerning
  is applied only between glyphs of one run, so it never crosses two faces.
- **Optical size.** As a browser does, a face whose font has an `opsz` axis
  is drawn and measured at `opsz` equal to the font size in pixels (the
  layout's pixels, physical on Android), clamped to the axis's range by
  `varied`: `faces.sized(FaceSize)` gives the font varied to that size, made
  once per (face, quarter pixel) and kept (once there are 256, all are
  dropped and made again as needed); a font without the axis comes back
  unchanged. The platform font is treated the same.
- **Advances.** A varied font's advance reads `gvar` each time, so the
  layout keeps each advance per (face, glyph, quarter pixel) in a `HashMap`,
  cleared at the start of a layout once it holds more than 65536, and lays
  text out by itself rather than with `Pen`: the same advances, kerning and
  tracking.

Measured with the counter of Cost, below: ten lines of 48 glyphs at 16px,
half in SF Pro (variable, `opsz` 17–28, so 16px is varied to 17) and half in
Liberation Sans, laid out again and again:

| per `Layout::run`, 480 glyphs | instructions |
|---|---:|
| SF Pro and Liberation Sans, advances not kept | 5.10M |
| SF Pro and Liberation Sans, advances kept | 106k |
| Liberation Sans only, before faces | 104k |
| Liberation Sans only, advances kept | 105k |

About 21k instructions a glyph for a `gvar` advance of SF Pro, so the cache
is kept. The dashboard, all in the platform font, costs 8% more to lay out
(254k to 276k) and 7% more for a whole frame of layout, display list and
batch (695k to 743k), by the same count; its pixels are unchanged.
`examples/ui_native/faced.evg` registers Liberation Sans a second time as
`Liberation Sans 700`, so one page has two faces of the same glyphs and one
missing face, and prints the faces, positions and tiles.

### Pictures

A picture is an image the app has in memory, such as album art or an app's
icon, drawn into a box by `Node::picture` (below).

**Pixels.** A picture's image is a `std::image::image::Image` in the
`Format::RGBA` format: a byte a channel, rows top down, alpha straight (not
premultiplied), which is what Android's `Bitmap.getPixels` and the web's
`ImageData` hold. `std::ui::image` has functions over it:
`rgba(width, height, pixels)` is an `Option`, empty for a side of 0 or past
`MOST_SIDE`, 4096, or pixels that `Image::from_bytes` refuses;
`bgra(width, height, pixels)` swaps the blue and red of each pixel first,
for Java's ARGB ints as a little-endian machine stores them; `drawable(image)`
is the byte length when the image is RGBA, its sides 1 to 4096 and its bytes
`width × height × 4` (the fields are open, so whoever draws checks again);
`premultiplied(image)` is a copy with each colour times alpha, rounded; and
`colour(image, x, y)` one pixel, checked.

**`std::ui::picture::Picture`** is `struct { image: Rc(Image); }`.
`Picture::new(image)` shares it; `copy()` is the same picture; `==` is
`Rc::same`, never the pixels, so the same pixels made into a picture twice
are two pictures. `address()` is the `Rc`'s. An app keeps its pictures in
its model and copies them into each view.

**`std::ui::fit::Fit`** is `Fill`, `Contain` or `Cover`, and natively
`Fitted::of(fit, box, width, height)` (`std::ui::native::fitted`) is a
`Fitted { rect, uv }`: where the
picture is drawn and which part of it, in texture coordinates. Both centre:

| `Fit` | `rect` | `uv` | CSS `object-fit` |
|---|---|---|---|
| `Fill` | the box | all of it | `fill` |
| `Contain` | the largest rectangle of the picture's shape in the box | all of it | `contain` |
| `Cover` | the box | the largest part of the box's shape | `cover` |

A 400×100 picture contained in a 200×100 box at 10,20 is drawn at 10,45,
200×50; covering it, it shows `uv` 0.25,0 by 0.5×1 (`tests/ui_picture.evg`).

**Native.** `Command::Picture(DrawnPicture { index, rect, uv, shape, radius
})`, where `index` indexes `DisplayList::pictures`, which holds a copy of
each picture of the frame. The batch makes it one quad with the texture
`Picture(index)`, cut by the clip and faded by the opacity around it like any
other quad; `shape` is the node's box and `radius` rounds it, so a contained
picture is cut only where it reaches the box's rounded corners, as a canvas
with `border-radius` is. Every picture is a draw of its own.
`software::render` samples it nearest, premultiplying each texel.

The GLES renderer keeps a `std::ui::native::textures::Textures<GlTexture>`:
the textures drawn in the last frame, each beside a copy of its picture and
found by the picture's `address()`. The copy keeps the `Rc` alive, so no
other picture can be made at that address while its texture is kept. A
picture's first draw checks its size and then uploads
`premultiplied(image)` as a `GL_RGBA` texture, `GL_LINEAR` and `GL_CLAMP_TO_EDGE`;
later frames find it. A picture with a side past `GL_MAX_TEXTURE_SIZE`, or
whose pixels are not its size, is not drawn. After each frame the textures
that frame did not draw are deleted (`glDeleteTextures`) with their copies,
so a picture that leaves the page, or changes and so is a new picture,
frees its texture the next frame, and one that comes back is uploaded again.
A deleted texture that was bound is forgotten as bound, since GL may give
its name to the next one made. An upload that fails with
`GL_OUT_OF_MEMORY` is not noticed: the picture draws black until it leaves
the page. A lost context takes them all with it, and the new renderer
uploads each again when it is drawn. A texture is bound only when it is
not bound already, the atlas before its rows are uploaded, and
`u_alpha_only` is set only when a draw changes between the atlas and a
picture.

**Web.** `std::ui::painted::painted(parent, picture, fit, made)` makes a
`canvas` of the image's size inside `parent`, gives it the pixels once
through the `paint` import, and stretches it over the parent with `position:
absolute`, `object-fit` the fit's and `border-radius:inherit`; nothing is
written as HTML. `paint` copies the pixels into an `ImageData`, and
refuses rather than throws on a length that is not `width × height × 4` or a
canvas of another size. `run.mjs` prints each `putImageData` with the bytes;
`examples/ui/canvas` paints a 2×1 picture through `painted`. Setting a
canvas's `width` or `height`, even to what it was, clears it, so a
`Node::picture` kept by the diff must not write them again unless it
paints again.

**Android.** `std::ui::android::bitmap::read(env, bitmap) ->
Result<Image, Thrown>` reads an `android.graphics.Bitmap` from an update or
`created`: `getWidth` and `getHeight`, each refused past 4096 or below 1,
then `IntBuffer.allocate(w × h).array()` for `getPixels(ints, 0, w, 0, 0, w,
h)`, which gives straight ARGB in sRGB whatever the bitmap's config, copied
out with `GetIntArrayRegion` (`Local<Ints>::native_bytes`, the one new
trusted JNI call) and turned by `bgra`. A 4096×4096 bitmap costs a 64 MB
`int[]` on the Java heap and 64 MB here at once. Every reference it makes is
local and deleted when it is dropped. A `HARDWARE` bitmap throws from
`getPixels`, which comes back as the `Thrown`;
`bitmap.copy(Bitmap.Config.ARGB_8888, false)` first reads it.

`decoded(env, encoded)` decodes a PNG or JPEG's bytes with
`BitmapFactory.decodeByteArray`, measuring first: a
`BitmapFactory.Options` with `inJustDecodeBounds` set (through
`Class.getField` and `Field.setBoolean`) gives `outWidth` and `outHeight`,
and a side past 4096 is refused before any pixel is decoded. A `null`
bitmap is "BitmapFactory could not decode the bytes"; an exception comes
back as itself. `Local::call_named(name, signature, arguments)` looks a
method up on the object's class and calls it, which `asset::read` uses too.
`examples/android_ui/live.evg` decodes `art.png` and `huge.png` from its
assets in `created`; the stand-in serves a PNG signature as each, measures
`art.png` 3×2 and `huge.png` 30000×30000, and logs each call, the pixels of
the first and the refusal of the second.

**`Node::picture(picture, fit)`** is a node that draws the picture over its
box: it has no size of its own, so the wrappers around it or its parent give
it one (`.width` and `.height`, `.grow()`, or a stretching parent). A
`.clip(radius)` directly around it rounds it, natively as the picture's own
corners; a clip further out cuts it. On the web its element is written with
`position:relative` and holds the canvas. Two nodes are the same to the diff only with the same picture
(`Rc::same`) and fit, so a changed picture makes a new canvas.

Tests: `tests/ui_picture.evg` (fits, refusals, identity, the texture cache,
BGRA); `examples/ui_native/pictures.evg` (a hand-made display list with a
clip and an opacity, and a page with a picture rounded by a clip directly around it
and one cut by its parent's clip, `Clip` directly around a `Picture`: the batch's draws and quads and the
software renderer's pixels); `examples/ui/canvas`; and the stand-in, whose
live app puts `art.png` in a corner of its page except on tab 4: its trace
shows the picture uploaded once as RGBA, bound with `u_alpha_only` 0 and the
atlas bound again with 1 in each frame, its texture deleted after the frame
that chose tab 4, uploaded again when a swipe leaves it, and once more in
each new context.

### What the GPU gets

`Batch` is `vertices: Vec<Vertex>`, `indices: Vec<u16>` (two triangles a
quad) and `draws: Vec<Draw>`. A `Draw` is a texture (`Atlas` or
`Picture(n)`), a scissor rectangle (rounded to whole pixels), `base` (the
first vertex, where the attribute pointers start, so a draw never needs
more than 65536 vertices), `first` index and `count`. A `Vertex` is 40
bytes:

| Offset | Attribute | Type | |
|---|---|---|---|
| 0 | `a_position` | 2 × float | pixels, y down |
| 8 | `a_uv` | 2 × float | texture coordinates |
| 16 | `a_colour` | 4 × unsigned byte, normalised | premultiplied |
| 20 | `a_local` | 2 × float | position from the shape's centre |
| 28 | `a_shape` | 3 × float | half width, half height, corner radius |

`shaders::VERTEX_SHADER` and `FRAGMENT_SHADER` are GLSL ES 1.00. The
fragment shader multiplies the colour by the texel and by the coverage of a
rounded box, `clamp(0.5 - distance, 0, 1)` from its signed distance, so
corners and edges are anti-aliased with no extra geometry: a box's quad is
one pixel wider than the box. Uniforms: `u_viewport` (pixels),
`u_texture`, and `u_alpha_only`, 1 for the atlas (`GL_ALPHA`, `GL_NEAREST`)
and 0 for an image (`GL_RGBA`, premultiplied when uploaded). Blend with
`GL_ONE, GL_ONE_MINUS_SRC_ALPHA`. A solid box samples a 2×2 white block in
the atlas, so boxes, gradients and text share one draw. A gradient is its
two colours on the quad's corners; colours are interpolated premultiplied.
Glyph quads are placed on whole pixels, so atlas texels map one to one.
`Command::Picture` draws a picture (see Pictures). `glyphs.atlas.take_dirty()` gives the rows written
since the last upload, for one `glTexSubImage2D` (GLES2 cannot upload part
of a row).

`software::render` is that shader and blend in Evergreen, on triangles with
the top-left fill rule and nearest sampling. It is the reference the GLES
backend is compared with, and how this is tested without a GPU.

Blur is designed, not built: a `Command::Blur(rect, radius)` would end the
current draw; the backend copies the rectangle's pixels into a framebuffer,
runs a horizontal then a vertical pass of a 9-tap Gaussian (radius above 4
downsamples by 2 first) and draws the result back as an image quad. The
software backend would do the same two passes over the RGBA buffer.

### Text

`std::font::font::Font::parse(file)` reads a TrueType font: `cmap` formats 4
and 12, `hmtx`, `loca`, `glyf` (simple and compound glyphs, with offsets
and scales) and the format 0 `kern` table, an `Option` for anything
missing or malformed. Every read of the file is checked or proven against
its table's length; there is no `trustme`. A glyph's outline is read with a
`Cursor` that remembers it ran past the end, and the glyph is refused then;
a compound glyph may nest 8 deep and have 256 parts in all.
`examples/ui_native/damage.evg` parses the font cut short at every 4093rd
byte and with random bytes overwritten, and draws from each what it can.

**The `Font` owns its file.** `parse` takes the `String` and keeps it in an
`Rc`; each table holds a `Part` (`std/font/part.evg`): that `Rc`, a start
and a length. A `Part` is made only by `Part::of(file)` and
`part.slice(start, len)` (or `after(start)`), which refuse a range outside
the part they cut, so a table pointing past the file is refused where the
file says it. `bytes()` lends the part as a `str`, once per call of each
reader (per component of a compound glyph); it checks the range against the
file again, a second line of defence that panics with the range and the
file's size, because the fields are open and the fact cannot be stated (a
struct's fact does not read through the `Rc`). The advances of `hmtx` are
copied once into an `Rc(Vec<u16>)`, so `advance` reads no `Part`.
`varied`, `featured` and `copy` share the file and the advances through
their `Rc`s; dropping the last `Font` frees them. Nothing borrows the file
and nothing leaks it.

An OpenType font with CFF outlines (`OTTO` with a version 1 `CFF ` table)
parses too: its `Shapes` is `Compact`, holding the `CFF ` table and where
its CharStrings, global and local subroutine `INDEX`es are; advances still
come from `hmtx` and `varied` returns it unchanged. A glyph's Type 2
charstring is run for every path operator (the line, curve and flex
families), `callsubr` and `callgsubr` with the spec's bias, `return`,
`endchar`, the stem hints and `hintmask`/`cntrmask`, whose mask bytes are
skipped by the stems counted so far, and a width before the first operator.
Each point is `On`, `Quadratic` (TrueType) or `Cubic` (CFF, always in pairs
between on-curve points); the rasterizer refuses a contour with a lone
`Cubic` control or quadratic and cubic controls mixed. A charstring may run
2^16 steps, subroutines nest 10 deep, its operand stack holds 48 and a glyph
has at most 2^14 points, else the glyph is refused; so is one drawing before
a moveto, ending without `endchar`, using the deprecated `seac` form of
`endchar` (four arguments) or the arithmetic and storage operators. A
CID-keyed font (`ROS`), a charstring type other than 2 and `CFF2` do not
parse. `tests/font_compact.evg` checks a font built in the test against
outlines worked out by hand, refuses each parse-time case above, and
outlines and rasterizes it with every glyph's charstring cut at each byte
and with random bytes of its `CFF ` table overwritten.

A variable TrueType font (`fvar` and `gvar`, with `avar` if present) parses
as its default instance. `font.varied(&axes)` takes a `Vec<Axis>` of tags
and user values (`Axis { tag: "wght", value: 600.0 }`) and returns a `Font`
sharing the file and the `kern` cache, with only its normalised coordinates
new: each value is clamped to the axis's range, normalised, mapped through
`avar` and rounded to 2.14 as other engines do; unknown tags are ignored, a
static font comes back unchanged, and axes not named keep the coordinates
of the font varied, so `varied` calls add up. An outline adds each `gvar`
tuple's deltas scaled by its region (intermediate regions too), inferring
untouched points of a contour as the spec's IUP does, moving a compound
glyph's parts by their offsets and the whole glyph back by its left phantom
point's delta, and `advance` adds the phantom points' delta, rounded, as
FreeType does without `HVAR`. A static font, and a variable one whose
coordinates are all at the default, pays nothing for this and never reads
`gvar`. An outline or advance may cost 2^20 points of work in all, decoded
glyph points included, else the glyph is refused; malformed variation data
refuses the glyph (whose advance stays the default one) or, when its record
cannot be found, leaves it unvaried.
`tests/font_variations.evg` checks a small font built in
the test against fontTools' numbers and survives it cut short and damaged.
`font.featured(&tags)` takes OpenType feature tags (`"ss03"`, `"zero"`)
and returns a `Font` whose `glyph` sends each character through those
features' `GSUB` single substitutions (lookup type 1, formats 1 and 2, also
inside an extension lookup, type 7), found in the default language system
of the `DFLT` script, or of `latn` when there is no `DFLT` or it has no
default language system. The lookups of all the tags asked run once each in
lookup-list order, not in the order asked, each on the glyph the one before
chose. Within a lookup the first subtable covering a glyph decides, even
when its substitute is dropped; within a subtable a glyph covered twice takes
the last entry. The map, one glyph number per glyph `maxp` counts, is built
once in `featured` and shared by `varied`, so `featured` and `varied` give
the same font in either order, for TrueType and CFF outlines alike; the
ASCII table is rebuilt with it, so `advance`, `kerning` and `outline` see the
glyph substituted. Each call replaces the features of the font it is called
on, unlike `varied`, since lookups must run in list order; no tags give the
plain font back. A tag the font lacks is ignored, and a lookup of another
type in an asked feature (ligatures, alternates, contextual substitutions)
is skipped at no cost, so a feature made only of those changes nothing; the
required feature, other language systems and lookup flags are not read
(marks are substituted too). A substitution to a glyph at or past `maxp`'s
count is dropped. Malformed `GSUB` data reached from the script list or an
asked feature (a `DFLT` record, offset or count past its table, a format 2
substitute array past its table, an extension too short for its type, an
unknown format, a feature or lookup index past its list) leaves the font
unfeatured, as does more than 2^24 steps of work: each asked feature costs
its lookup-index count, each lookup applied the glyph count plus its
subtables, each coverage entry 1 and each coverage range the glyphs it names
below the count, so overlapping ranges cannot claim millions of glyphs.
`tests/font_features.evg` checks a font built in the test, as TrueType with
variations and as CFF, refuses each malformed case above, and survives its
`GSUB` cut short and damaged.
`Rasterizer::render(font, glyph, size)` flattens the quadratic and cubic
curves, a cubic into as many lines as its bend needs (at most 65), and
accumulates each line's signed area into a row of cells, as font-rs does,
for exact anti-aliased coverage, which `Glyphs` copies into an 8-bit alpha
atlas, packed in shelves. A full atlas is cleared and the frame batched
again. Glyphs and icons share the cubic's point formula,
`std::font::cubic`, but not its loop: an icon's cubic is always 12 points
fed to its fill or stroke polygon, so icons draw as they did, while a
glyph's is cut by its bend and drawn line by line into the cells.

Text runs left to right by advances and `kern` pairs (a 256 × 256 table
for low glyph numbers, a binary search beyond). So scripts that need
shaping are out: Arabic, Hebrew and every right-to-left script, Indic
scripts, Thai, Khmer, Myanmar, and combining marks placed by `GPOS`;
ligatures and every `GSUB` lookup but single substitution, `GPOS`
kerning, hinting, subpixel positions, CID-keyed CFF and `CFF2` outlines
and colour emoji are not read. Latin, Greek and
Cyrillic in a TrueType font are drawn as the font says.

`examples/ui_native/LiberationSans-Regular.ttf` is Liberation Sans 2.1.5, unmodified,
SIL Open Font License 1.1 (`LICENSE-LiberationSans`).

### Touch

`layout.under<M>(&page, x, y)` gives the handlers of every box under the
point, outermost first, each a `Target` with its message, its node's
number in the tree's order and its box's origin; children are looked into
even where their parent's box misses the point, unless it clips; later siblings are on top,
and only the topmost child with a handler under the point is looked into
(see Stacks).
`layout.hit<M>(&page, x, y, On::Click())` is the last of them that handles
the event, with an `Event` whose `target` is that number, ready for
`App::update`.

### Cost

Instructions on x86_64 (`perf_event_open`, user space) for one frame of
the dashboard animated by `on_frame` (its speed climbing by a `Tween`): 510
nodes, 218 placed boxes, 669 glyphs, 224 quads, 3 draws. Each step is the
difference between 1200 frames and 200, per frame; before is the same
dashboard written with the `Style` node this replaced (210 nodes and boxes).
The app builds `Node<Message>` directly; the second pair of columns is the
same frame in a harness that `map`s the whole page into its own message
type every frame, as `frame.evg` does.

| | before | now | mapped, before | mapped, now |
|---|---:|---:|---:|---:|
| the `on_frame` update | 18.8k | 2.1k | 18.8k | 2.1k |
| `view()` | 230.9k | 268.6k | 396.0k | 472.3k |
| `Layout::run` | 328.7k | 397.3k | 328.7k | 397.3k |
| `DisplayList::build` | 60.4k | 87.6k | 60.4k | 86.5k |
| `Batch::build`, every glyph found in the atlas | 391.4k | 391.4k | 391.4k | 391.4k |
| a frame | 1,030k | 1,147k | 1,195k | 1,351k |
| heap allocations a frame | 260 | 595 | 344 | 1,013 |

A wrapper is a `Box`, so a page allocates once per wrapper and per node with
a handler or key, and the update walks only the subtrees that animate.

| | instructions |
|---|---:|
| rasterizing 100 glyphs at 32px, read out of the cells | 3.48M |

`examples/ui_native/frame.evg` times an animated frame end to end: the
dashboard's speed climbs by a `Tween` driven by `on_frame`, a frame each
16.7 ms, and each frame is timed with `Instant::now()` around the stage's
steps: the `on_frame` updates, `view()`, `Layout::run`, `DisplayList::build`
and `Batch::build` (natively there is no diff; GL calls are not counted).
`frame [frames] [font.ttf]`, 600 frames and Liberation Sans beside it by
default, after 10 not counted; built for a device with `--machine aarch64
--platform android/aarch64`. On a desktop x86_64 shared with other work,
the `Style` node this replaced and this one run one after the other
(medians, microseconds):

| 600 frames, 670 glyphs | before, 210 boxes | now, 218 boxes |
|---|---:|---:|
| the `on_frame` update | 3.5 | 1.0 |
| `view()`, mapped into the harness's message | 90.7 | 105.6 |
| `Layout::run` | 54.9 | 68.2 |
| `DisplayList::build` | 11.5 | 15.2 |
| `Batch::build` | 69.3 | 68.1 |
| a frame | 231.0 | 259.5 |

### Android

`examples/android_ui` is the dashboard as an Android app, all Evergreen:

```evg
fn main() {
    run(fn() -> Dashboard { Dashboard { chosen: 1, degrees: 21, speed: 88 } });
}
```

`std::ui::android::run::run(start)` is the whole of `main`: Android enters
through doors (`doc/ARCHITECTURE.md`, "A shared object"), so there is no loop
of ours and the model lives behind the activity's `instance` in a `Session`.
`start` runs once, when the activity is made; `M` and `A` are told by its
type. The wasm32-web `run(app)` is untouched. Three layers:

| | |
|---|---|
| `std::ui::native::stage::Stage<M, A>` | platform-free: the app, its `Faces`, its page, `Layout`, `DisplayList`, `Batch`, `Glyphs`. `frame(width, height)` rebuilds only when the model changed (`view()` again) or the size did (layout again), and says whether it did; `press(pointer, x, y, at)` gives `Layout::under` to its `Gestures`, and `answer` hands what they told to `App::update` |
| `std::ui::gles::renderer::Renderer` | GLES2: links the shader pair, binds attributes 0 to 4, one vertex and one index buffer streamed each frame, the atlas a `GL_ALPHA` texture uploaded whole when made and then only `take_dirty()`'s rows, a scissor and a `glDrawElements` per `Draw`, premultiplied blending. A picture's draw binds its texture, uploaded on its first draw (see Pictures) |
| `std::ui::android` | the doors: `Session` (window, EGL surface and context, input queue, content rectangle), `Drawing` (what lives and dies with a GL context) |

**Frames.** A frame is asked of `AChoreographer` only when something changed:
a tap that hit a handler, a new window or context, a resize, a redraw Android
asks for, or while the page has `on_frame` and a surface. A frame gives the
latest drag move, then the `on_frame` messages with the vsync's time, then
draws. An idle app is asked for nothing and runs nothing. A redraw with
nothing changed issues the GL calls again and builds nothing.

**Surfaces.** A destroyed window takes its surface and context with it; a new
one makes both again and uploads the whole atlas, so a lost context and a
background-and-back are the same path. `eglSwapBuffers` failing with
`EGL_CONTEXT_LOST` opens a new one on the same window. The drawable is the
EGL surface's size, which lags the window's after a rotation; a frame drawn
at the old size asks for another. The page is laid out in the content
rectangle Android reports (inside the status bar and taskbar), the viewport
and scissors offset to it, and touches taken back into it.

**Outside.** `run` takes an app that is also `Outside<W>`, where `W` is a
`Future` whose `Out` is the app's message. Its methods all have defaults:

| `Outside<W>` | |
|---|---|
| `created(vm, env, activity)` | once, when the activity is made and before the first work and listens: JNI to set up; Java reaches the app only through a descriptor it listens to, never by calling into Evergreen |
| `work() -> Option(W)` | work an update started; asked after every update until none, each run to its message |
| `listens() -> Vec<isize>` | descriptors the model listens to, asked after every update |
| `faces(vm, env, activity) -> Vec<Loaded>` | the app's fonts, parsed, by `Face`; asked once, when the activity is made, before the session exists |
| `heard(descriptor)` | one of them is readable; an update with no message |
| `destroyed()` | once, when the activity is destroyed, after the looper stops listening to its descriptors: undo what `created` set up (unregister, unbind, close) |

Work runs in a `std::async::driven::Driven`: an `Executor` over an `Epoll`
with a timer descriptor kept armed for its earliest deadline, so the whole of
it is one descriptor. That descriptor and the ones `listens` gives are on the
main thread's looper (`ALooper_addFd`); a door wakes the session, which
polls only what woke and never waits. After every update the session takes
new work, runs what is ready to its messages, and adds and removes listened
descriptors to match. An app with no work names `std::async::pending::Pending<M>`.
`examples/android_ui/live.evg` ticks a gauge with `sleep`, reads a tab from
stdin and stops listening when stdin ends; a swipe left chooses the next tab
and a hold stops the gauge, whose speed then falls to 0 in 300 ms by `on_frame`
and a `Tween`. The stand-in's vsyncs are 100 ms apart, so the fall is four
frames, and the vsync after it finds no frame asked for.

**Touch.** The input queue is attached to the main thread's looper, so events
arrive through a door, not by polling; `preDispatch` first, every event
finished. `DOWN`, `MOVE`, `UP`, `CANCEL`, and `POINTER_DOWN` and `POINTER_UP`
with the pointer's index from the action, go to the stage's `Gestures`
(Gestures, above); the first finger is index 0 while it is down. A hold's
deadline is an alarm in the `Driven` timer (`Driven::alarm`), and the session
asks the recogniser for it whenever that wakes it. A drag's moves are kept
until the frame, which sends the latest. A lost window or input queue cancels
a drag. No scroll, fling, pressed state, keys or IME.

**Font.** Read at start from `/system/fonts/RobotoStatic-Regular.ttf`, then
`Roboto-Regular.ttf` (the variable one: its default outlines are `glyf`),
`NotoSans-Regular.ttf`, `DroidSans.ttf`; the first that `Font::parse`
accepts, owned by the `Font` in the session and freed with it. None
bundled; with none the app logs `no font` and draws nothing.
That is the platform font of Faces; the app's own faces come from
`Outside::faces(vm, env, activity)`, asked once when the activity is made:
`run` attaches to the Java VM once, asks `start`, then `faces`, makes the
session with them, and calls `created` in the same attachment. With no VM,
or no attachment, the app starts with no faces of its own and logs `no Java
VM: no faces`; a missing font never stops it.

`std::ui::android::asset::read(env, activity, name) -> Result<String,
Thrown>` reads a file of the APK's `assets/` through JNI:
`getAssets().open(name)`, then `readAllBytes()` (API 33, the level of the
head unit and Waydroid; older Android has no such method and reads fail
with `no such method`), and `close()` whenever `open` gave a stream, also
after a failed read. An exception, a missing asset among them, comes back
as the `Thrown` with its `toString`.

`Font::parse(file)` takes the `String` it read, so an app hands each file
over and keeps nothing: the `Loaded` faces own their files and free them
with the `Faces`. An activity made again in the same process (a rotation
that restarts it, a relaunch) reads every face again, the size of its files
each time (SF Pro, variable, is 21.6 MB), and the old activity's are freed
with its session.

`examples/android_ui/live.evg` reads `Inter-Bold.ttf` (the gauges' `Inter
700`) and `Inter-Regular.ttf` from its assets and logs any that fails:
`no asset Inter-Regular.ttf: java.io.FileNotFoundException: …`. The APK
bundles neither, so on a device both are logged and the gauges are drawn in
the platform font.

**Units.** Layout is in physical pixels: no density scaling.

```sh
./examples/android_ui/check.sh build/stage2      # the stand-in for Android under qemu: GL calls of frames, taps, a drag, a rotation, a window lost and back, a hold and the fall it animates, swipes, a second finger and cancels
./examples/android_ui/apk.sh build/stage2        # build/android_ui/apk/evergreen.apk, arm64-v8a
./examples/android_ui/emulator.sh build/stage2 emulator-5582
```

`check.sh` records every GL and EGL call with a checksum of the bytes it is
handed and compares the text; the font there is Liberation Sans, served as
`/system/fonts/DroidSans.ttf` by `qemu -L`, so the first three paths are
seen to fail. `host.c` also stands in for the Java VM: enough JNI for
`asset::read`, an asset manager that serves that same file as
`Inter-Bold.ttf` and throws `FileNotFoundException` for any other name, and
it logs each `open`, `readAllBytes` and `close`. On the x86_64 emulator (Android 13, SwiftShader GLES) the
screenshots match `software::render` of the same size and font: mean
difference 0.011 per channel; 33 pixels in one row, where the song list's clip
cuts a glyph, differ by up to 226, and every other pixel by at most 8.

| x86_64 `libmain.so` loaded by a C host with no-op GL, 800×480, Roboto; user-space instructions | |
|---|---:|
| first frame: view, layout, every glyph rasterized, batch, GL calls | 3.11M |
| a tap: hit and update | 2.6k |
| the frame after a tap | 0.87–0.92M |
| a redraw with nothing changed | 1.7k |
| an idle vsync | 0 (none is asked for) |

## Gaps

1. **The examples predate patterns.** A message is a `kind` and whatever any
   kind might carry: `Message { kind: TOGGLE, todo: id }`, where `ADD` leaves
   `todo` unused, and `update` is an `if` chain on `kind`. The language has
   sum types now, `pattern` (`doc/PATTERNS.md`), so a message can be
   `pattern { Add, Toggle(usize) }` and `update` a `match`.
2. **A handler cannot make a message from the event.** That needs a function
   stored in the tree (`on_input(Message::typed)`), so there is no function
   pointer for it, and `update` takes the `Event` beside the message.
3. **Type arguments are not told from the expected type.** `Node<Message>::text(..)`
   at every element, hence the `Html` alias.
4. **A generic method needs its type arguments**, so a `list.each(items, fn)`
   that maps a closure over an iterator cannot be chained; lists are built
   with a `for`.
5. Three places where the checker is stricter than it needs to be are noted
   in the code's shape: a call that writes an `Option` field of a `&mut`
   argument is taken to free the argument (so `run` builds the page in
   place rather than in a helper that returns it); a platform import handed
   a pointer out of a `Vec` forgets the `Vec`'s length (so each import has a
   two-line wrapper taking a `str`); `Option::Some(x)` promised nothing
   about `value` when `place` was written, so it builds the `Option` as a
   literal (`some` now ensures `(result as Some) == x`).
