# UI

`std::ui` draws structural containers and leaves with one engine
everywhere: the tree is laid out, turned into a display list, batched into
triangles and drawn by the same GLES renderer, natively on a GLES2 device
such as a car's head unit and on the web into one WebGL2 `<canvas>`.

A page drawn by `std::ui` on the web is pixels: its text is selected only
inside `.selectable` (Selectable text) and **never reaches the browser's
clipboard**, it has **no screen reader support**, and nothing in it can be
found, translated or filled in by the browser. Documents and forms, whose text,
inputs and accessibility are the browser's, are written with `std::html`
instead; see `doc/HTML.md`. Text input (through a hidden `<input>`) and an
accessibility tree are planned, not built.

```evg
const PLAIN = TextStyle { face: Face::PLATFORM, size: 16.0, colour: Colour::BLACK, tracking: 0.0 };

type Counter = struct {
    count: isize;
};

impl App<isize> for Counter {
    mut method& update(step: isize, event: &Event, environment: &mut Environment) {
        self.count += step;
    }

    method& view() -> Node<isize> {
        Node<isize>::row(
            Line { gap: 8.0, along: Align::Start(), across: Align::Center() },
            Vec<Node<isize>>::new()
                .with(Node<isize>::text("-", PLAIN).on_click(-1))
                .with(Node<isize>::text("{self.count}", PLAIN))
                .with(Node<isize>::text("+", PLAIN).on_click(1)),
        )
            .background(Paint::Solid(Colour::WHITE))
    }
}

fn main() {
    run(fn(environment: &mut Environment, tasks: Tasks<Pending<isize>>) -> Counter {
        Counter { count: 0 }
    });
}
```

## The design

The program is a model, a message type, and two functions:

```evg
trait App<M: Clone> {
    mut method& update(message: M, event: &Event, environment: &mut Environment);
    method& view() -> Node<M>;
    method& scale(platform: f32) -> f32 { platform }
}
```

`scale` has a default and is for an app that wants its own (Density, below).
`environment` is what the app may load while it runs (Environment, below).

`view` is a function of the model and nothing else. It returns the whole
page as a value, which is laid out and drawn; nothing of the page before is
kept but the glyphs already rasterized and the pictures already uploaded. A
handler is a message, a plain value stored in the tree:
`on_click(Message::toggle(todo.id))`. When a press ends as a click on that
node, the message goes to `update` and the view is asked for again.

Why this and not the others, with the language as it is today:

| | What it needs | Verdict |
|---|---|---|
| **Model, message, view** (Elm) | a tree of plain values | Chosen. The view is a pure function, a handler is data, and a page can be tested by the GL calls it makes |
| **Signals** (Solid, Svelte) | each binding is a closure that outlives the function that made it, stored next to closures of other types | A closure cannot own what it captures and has no type a struct could name, and a function pointer (`doc/LAMBDAS.md`) carries no captures |
| **Immediate mode** (`if ui.button("+") { count += 1; }`) | nothing the language lacks | The shortest code, but the view writes the model while it draws, so it is not a function, every event draws twice, and a list needs `open`/`close` calls kept in step by hand |

**Handlers are messages, not closures**, for the same reason signals are out:
a `Node<M>` holds handlers of many nodes in one tree, so they must share one
type, and a closure's type is its own. A message is also `Clone`, comparable
and printable, which a closure is not.

**Messages are `Clone`.** A `Copy` type is `Clone` already, its `clone` a copy
of its bytes, so a plain message needs nothing. One that owns something says
`impl Clone for Message`. The runtime calls `clone` where a message stays and
is told again, and moves it where it is told for the last time: each delivery
of a drag or touch that goes on, of a frame or an `every` message, and each
handler under a press when it starts are one clone; a click, a hold, the end
of a drag or touch, `map` and a `work()` result move. Pressed, ticking and
dropped pages drop the messages they held. An expensive clone is the author's
choice; use `Rc` for big data: `examples/ui/downloaded` downloads a body into
an `Rc<String>`, and each of the page's handlers holding it costs a count, not
a copy.

What the language makes awkward is in Gaps below.

### Environment

`std::ui::environment::Environment` is what an app may load or set while it
runs, lent to `start` before the first frame and to every `update`; the stage
owns it, because layout and drawing read it too:

| `Environment` | |
|---|---|
| `lives: Lives` | the activity's live pictures and feeds on Android (Live pictures, Streamed frames): `std::ui::lives::Lives` is `std::ui::android::lives::Lives` in an activity, and elsewhere a type with nothing in it whose `live` and `frames` refuse to compile, saying that only Android has them |
| `faces: Faces` | the platform font, the fallback the platform finds itself, and the faces the app added: `faces.add(Loaded { face, font })` appends one (false when the face is the platform's, already there, or the table holds 65535), and the next frame lays the page out in it. Faces are never taken away, so every glyph already cached keeps its face |
| `read(name) -> Result<String, ReadError>` | a file the app ships with it, by a relative name: beside the program (`argument(0)`'s directory) on Linux, Windows and WASI, in the bundle on iOS, fetched beside the program on the web, from the APK's `assets/` on Android (`AAssetManager_open` on the asset manager the activity holds, no JNI). A name that is empty, absolute, holds `\`, a NUL, or an empty, `.` or `..` part is `ReadError::Refused` on every platform, before the platform is asked, so no name reaches above the program (`stays_inside(name)` is that check). Where files sit beside the program, a failure is `ReadError::Io` with the system's `IoError`; Android and the web say no why, so a missing or unreadable asset and an answer that is not 2xx are `ReadError::Unavailable`, as is every read of `Assets::here()` on Android, which has no VM to ask for an asset manager |

So the same lines load a face on every platform. A resident belongs here
only when the app loads or configures it at run time and the stage or the
platform reads it back; the rest stays where it is:

- **Model-shaped**, the app's own state: `scale(platform)` stays an `App`
  function of the model, asked every frame, not a field to set.
- **Platform-shaped**, what `start` is given beside the environment: the
  `Tasks` the app starts work on (Tasks, below) and, on Android, the
  activity's `Java` side. The app has no lifecycle methods: it is made by
  `start` and dropped when its activity is.
- **Here by type**: `lives` is Android's `Lives` (Live pictures), and a type
  with nothing in it elsewhere, whose `live` and `frames` refuse to compile
  until a second platform has live pictures.
- **Not yet**: the time zone is the process's (`TimeZone::system`) and a
  paste will be a message.

## Using it

On the web a program is built with `--machine wasm32 --platform wasm32-web`
and loaded by `platforms/wasm32-web/evergreen.mjs`. Its `main` is
`std::ui::web::run::run(start)`. Every platform's `run` takes `start`, which makes the
app once, given the `Environment`, and on the web and Android the `Tasks` the app
starts work on; on the web, Android and iOS `run` returns nothing,
since the platform calls the program back after `main` has returned and a failure is
shown there (the web's page sentence, Android's log), while the desktops'
`run(title, start)` returns a `Result` (`WaylandError`, `X11Error`) for `main` to turn
into its `String`. The type of `start`'s `Tasks<W>` names the one type of
future the app runs (`Pending<M>` for none); on the web each runs on the
page's `Browser` reactor, and its value reaches `update` (Tasks, below):

```evg
fn main() {
    run(fn(environment: &mut Environment, tasks: Tasks<Pending<Message>>) -> Dashboard {
        let file = environment.read("Inter-Bold.ttf").expect("Inter-Bold.ttf ships beside the program");
        let font = Font::parse(file).expect("Inter-Bold.ttf parses");
        environment.faces.add(Loaded { face: DISPLAY, font: font });
        Dashboard { chosen: 1, climate: Climate { degrees: 21 }, speed: 88 }
    });
}
```

The platform font, `Face::PLATFORM`, is never the app's: a browser has no
system font a page may read, so `run` reads `font.ttf` beside the program,
as iOS reads the `font.ttf` beside its binary; the deployment puts it there
(`examples/ui/check.sh` copies Liberation Sans). On the web
`environment.read(name)` is `std::download::fetch::fetch(name)`, which waits for a
file of the page's own site and gives its bytes, `None` (so
`ReadError::Unavailable`) unless the answer was 2xx. A face whose file is missing or does not parse is the app's to
report and leave out, it is drawn in the platform font. A missing `font.ttf` (or one that does not
parse) shows a sentence saying so on the page in a `<p>`, as does a browser
that gives no WebGL2 context or shaders that do not compile, whose canvas
is taken off the page so the sentence is seen; nothing is drawn.

The page gives the program an element to fill; `run` puts a `<canvas>` in
it at 100% of its width and height, so the element is given a size:

```html
<base href="../../../build/ui/">
<style>html, body, main { margin: 0; height: 100%; background: #000; }</style>
<main></main>
<script type="module">
    import { run } from '../../platforms/wasm32-web/evergreen.mjs';
    const program = await fetch('dashboard.wasm');
    run(await program.arrayBuffer(), document.querySelector('main'));
</script>
```

The `<base>` makes the page's relative paths those of the program, as under
`run.mjs` (Testing), so a font is fetched by the same path in both.
`run` takes the `program` as an `ArrayBuffer` or a `Response`; a `Response`
is compiled with `instantiateStreaming`, falling back to `instantiate`.

`bash examples/ui/check.sh $PWD/build/stage2` builds the examples into
`build/ui/`. Then `python3 -m http.server` in the repository and
`http://localhost:8000/examples/ui/dashboard/`.

| `Node<M>` | |
|---|---|
| `row(line, children)`, `column(line, children)`, `stack(place, children)` | a container; see Elements |
| `text(text, style)`, `icon(icon, size, colour)`, `picture(picture, fit)`, `live(live, fit)`, `frames(feed, fit)` | a leaf; `live` draws a picture Android keeps changing, see Live pictures; `frames` the newest frame the app showed, see Streamed frames |
| `stroke(path, width, paint)`, `.caps(cap)`, `.joins(join)`, `.dashed(dash, gap)` | a leaf drawing a line along a `Path` of lines, Bézier curves and arcs, with its ends, corners and dashes; see Paths |
| `fill(path, paint)`, `.rule(fill)` | a leaf filling inside a `Path`, by the `NonZero` or `EvenOdd` rule; see Paths |
| `empty()` | an empty stack: nothing drawn, no size of its own, for a spacer (`.width(8.0)`, `.grow()`) or a box that is only its background |
| `.margin(edges)`, `.width(units)`, `.height(units)`, `.grow()`, `.background(paint)`, `.rounded(paint, radius)`, `.clip()`, `.clip_rounded(radius)`, `.offset(x, y)`, `.opacity(o)`, `.mask(mask)`, `.fade(edges)` | a new element around this one; see Elements and Masks |
| `.masked_by(node)` | this node with its alpha multiplied by what `node` draws, each pixel; see Masked by a node |
| `.selectable(colour)` | the texts inside can be selected with the pointer, highlighted in `colour` (`Colour::SELECTION` is a translucent blue); see Selectable text |
| `.on(kind, message)`, `.on_click(message)` | the message for an event, an `On` (below) |
| `.on_drag(axis, message)` | the message for each phase of a drag along `Axis::Row()` or `Axis::Column()`; see Gestures |
| `.on_hold(after, message)` | the message once a press has stayed still for `after`, a `Milliseconds` |
| `.on_touch(message)` | the message for every down, move, up and cancel of each pointer that went down in the node, with `event.touch`; see Gestures |
| `.every(period, message)` | the message again and again while the node is on the page |
| `.on_frame(message)` | the message at every frame the page draws while the node is on it; see Frames and motion |
| `.map(with)` | the same tree with each message passed through `with`, so a part with messages of its own sits in a page of another |

A handler is an `On` and a message beside it: `handlers: Vec<(On, M)>`.

| `On` | made by | web | native |
|---|---|---|---|
| `Click` | a press that ends inside the slop | pointer events on the canvas | touches |
| `Drag(Axis)` | a press that passes the slop | pointer events on the canvas | touches |
| `Hold(Milliseconds)` | a press that stays inside the slop | pointer events and a timer | touches and the `Driven` timer |
| `Tick(Milliseconds)` | `every` | a timer | the stage's `Ticks`, woken like a hold |
| `Frame` | `on_frame` | `requestAnimationFrame` | `AChoreographer` |

`Event` is `target`, the number of the node in the tree's order (0 for a
tick or a frame), `kind`, the `On`'s name (`click`, `drag`, `hold`, `tick`,
`frame`), `drag`, an `Option<Drag>` set for a drag's message, and `now`, a
`std::time::instant::Instant`: for a frame's message the frame's time, for
any other when the message was made.

### Density

Every length an app gives, a text's size, a margin, a width, a radius, an
icon's size, is in **units**: a CSS pixel on the web and 1/160 inch (a `dp`)
on Android. The platform gives the stage a `scale`, device pixels per unit:
`devicePixelRatio` on the web, `AConfiguration_getDensity` / 160 on Android.
Layout and the display list are in units, over the screen's size divided by
the scale; the batch multiplies every rectangle, radius, clip, glyph
position and baseline by it, so the GPU and `software::render` get device
pixels. At every scale, 1 too, the edges of fills, pictures and clips are
rounded to whole device pixels, each edge on its own (`floor(x·scale +
0.5)`), as a browser snaps a background, so boxes that meet in units meet in
pixels with no seam of two half-covered rows. A box that is not empty along
an axis keeps at least one pixel along it: when its far edge rounds onto its
near one, it takes the pixel before its far edge, the last of the box before
it, which is drawn earlier, so a hairline between two boxes is never covered
by the next. A 1.5-unit line at scale 1 is 1 or 2 pixels by where its top
falls, 2 when it is less than half a unit past a whole one; a 0.5-unit line
is always 1 (`tests/ui_snap.evg`, at scale 1 and 1.5; `hairline` below draws
one between two bars). Text and icons are rasterized
at their size times the scale, not drawn small and stretched, so they are as
sharp as the screen: a glyph's atlas tile is keyed by the face, its size in
units (which chooses `opsz`) and the size it is drawn at in quarter device
pixels, and an icon's by the size it is drawn at. A pointer's position is
divided by the scale before the hit test and the gestures, so a drag's `x`
and `y` and `SLOP` are units too.

An app that wants its own scale implements `App::scale(platform) -> f32`,
given the platform's and returning the one used; the default returns it.
A platform scale that is not above 0 (NaN too) is taken as 1, and an app's
that is not above 0 as the platform's. An
app designed in device pixels, such as a head unit's whose layout is for its
one screen, returns 1.0:

```evg
method& scale(platform: f32) -> f32 {
    1.0
}
```

It is asked at every frame, so an app may also follow the platform's scale
by a factor of its own (`platform * self.zoom`), which lays the page out
again when it changes. A runtime change of the web's ratio (a zoom, a move to
another screen) is a `size` event with the new scale. On Android the density
is read once, when the activity is made. A manifest that does not list
`density` among its `configChanges` (the example's) has Android make the
activity again when it changes; one that lists it (CarUI's) keeps the scale
it started with.

`examples/ui_native/main.evg sharp` draws the counter at scale 2
(`sharp.png`, 320 by 160), and `texels` prints its glyph quads at scale 1,
1.5 and 2: each quad is as many pixels as the texels it samples, so a glyph
at scale 2 is drawn from a tile rasterized at twice the size. `seam` draws
three 3-unit bars at scale 1.5 and prints a column: black to row 13, with
no grey row where two bars meet. `clip` renders a clip with fractional
edges at scale 1 and 1.5 in software and prints the pixels it paints beside
the scissor GLES is given, which agree. `hairline` draws a 0.5-unit red line
between two blue bars at four positions at scale 1 and 1.5 and prints its
red rows, one at each. `tests/ui_frames.evg` gives a stage
platform scale 2: the default app is laid out at half the size, and an app
whose `scale` returns 1 is laid out at the whole size, takes a tap at device
150 as outside its 100-unit box, and is not laid out again on an unchanged
frame; one whose `scale` returns 0, −1 or NaN is laid out at half the size,
and at platform scale 0, −1 or NaN at the whole size.
The Android stand-in's first frame is also run at density 320
(`examples/android_ui/dense`).

### Frames and motion

`.on_frame(message)` asks for a message at every frame while the node is on
the page. All the `on_frame` messages of one frame, in the tree's order, get
the same `Event`, whose `now` is the frame's time, and then the page is drawn
once. Natively `now` is the vsync `AChoreographer` gives its callback; on the
web the `requestAnimationFrame` timestamp; both are on the clock of
`Instant::now()`.

**Idle is free.** A frame is asked for only when something changed (a
message, a resize, a restored context) or while the page drawn last has an
`on_frame`, and only while there is something to draw on: natively a window
and a surface, on the web a WebGL2 context. So an app animates by putting
`on_frame` on a node while something moves and leaving it off when it
settles; the frame after that is the last.
The first frame after a message that adds an `on_frame` draws the new page;
its `on_frame` messages start at the frame after. `tests/ui_frames.evg`
checks the stage, the Android stand-in and `examples/ui/slide` the
platforms.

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

`x.exp()` is the `f64` exponential the spring needs. A model keeps
its tween or spring and samples it in `update` with `event.now`, as
`examples/android_ui/live/live.evg` does; starting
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
`std::ui::gesture::Gestures<M>`, that both backends feed with the same hit
test, `Layout::under` (Touch, below): pointer events and times in, `(M,
Event)` out, with no platform in it (`tests/ui_gestures.evg`).

- **Down.** Nothing captures. The nodes under the press and their handlers
  are copied, each with its origin then, as `Target`s.
- **Slop.** Once the pointer has moved `SLOP`, 8 units, along either axis,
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
  Both backends feed every pointer by its id, so only touch targets (below)
  hear more than one.
- **Touch.** The topmost interactive target under the pointer takes the
  press, whatever its kind. If that target is a touch target, it owns the
  pointer from then on. Otherwise the existing press logic (click/hold/drag
  selection) runs as today. The topmost target is the last `Layout::under`
  gives, and a node with both `on_touch` and another handler is a touch
  target, so a click inside a touch surface clicks, a touch inside a click
  touches, and of two stacked siblings the later one takes the press. A
  pointer a touch target owns belongs to it until it is up: no click, hold
  or drag, and it is not counted as a finger of the press. Its down, every
  move, its up and a cancel each send that node's message with
  `event.touch`, `Touch { pointer, phase, x, y }` in the node's space as it
  was at the down, the phases a drag's. Each pointer is its own; moves are not held for the
  frame. A lost window or input queue cancels every touch where it last was
  (`Stage::lose`).
- **Selection.** A press inside a `.selectable` that no later target
  covers is the selection's, before the recogniser sees it, as a touch
  target's is (Selectable text); a press anywhere else clears it.

On the web the canvas listens for `pointerdown`, `pointermove`, `pointerup`
and `pointercancel`, and captures each pointer pressed on it
(`setPointerCapture`), so a release outside the page still ends a press. A
press counts only with the main button (`button` 0). The canvas is
`touch-action:none`, so the browser neither scrolls nor zooms it. A hold's
deadline is a timer on node 0.

**Parts.** A part of a page is a function that gives a `Node`. One that has no
messages of its own is generic over them: the dashboard's
`round<M: Copy>(label, message: M) -> Node<M>` is a round button in any page
(`Copy` is enough, being `Clone`).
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

## How it runs on the web

`main` never returns. `run` is a loop: wait for an event, act on it. Waiting
is an import that suspends the wasm stack until the browser has an event
(JavaScript Promise Integration: on in Chrome since 137, Firefox since 153
and Safari since 27, and in the node `verify.sh` uses; a browser without it
cannot run these programs). So the model is a local of `main`, there is no
global state, and nothing is re-entered.

`std::ui::web::screen::Screen` is the web's counterpart of the Android
`Session`: the platform-free `Stage` (Android, below), a `Renderer`, the
canvas's size and scale, and the timers of the page's `every`s. A `size`
event sets the size and the scale and asks for a frame; a pointer event goes
to the `Gestures` and asks for a frame when it told the app something; a
`frame` gives the latest drag move, then the `on_frame` messages, then draws
if the page or the size changed, as Android's frame does, and asks for
another while the page has an `on_frame` and a context to draw with. After a
page is laid out, the `every`s are found in the tree's order and the `n`th
has timer `n + 1`, so an `every` keeps its timer while the page around it
changes and restarts it only when its period changes or an `every` before it
comes or goes.

**Pixels.** The canvas's drawing buffer is its CSS size times
`devicePixelRatio`, read with two `ResizeObserver`s, one on its device-pixel
content box and one on its CSS content box (a zoom changes the CSS box and
the ratio but may leave the device pixels as they were), so a resize, a zoom or a move to
another screen is one `size` event, with the ratio as its `scale`. Layout is
in CSS pixels, so a 16 px text is 16 CSS pixels and 32 device pixels at a
ratio of 2 (Density). Pointer positions are given in device pixels and
divided by the scale like Android's.

**Context lost.** `webglcontextlost` is answered with `preventDefault`, so
the browser may restore it; until `webglcontextrestored` nothing is drawn.
Then a new `Renderer` links the shaders, makes its buffers and uploads the
whole atlas, and each picture is uploaded again when it is drawn, as on
Android when a surface is made again. The numbers of the lost context's
objects are forgotten.

The glue is `platforms/wasm32-web/evergreen.mjs`, shared with `std::html`:

| Import | Does |
|---|---|
| `surface(node) -> made` | puts a `<canvas>` in the root as node `node`, so `remove` takes it off, asks it for a `webgl2` context (no alpha, depth, stencil or antialiasing), listens for pointer events and context loss and observes its size; 0 when there is no context |
| `gl…` | one import for each GL call the renderer makes, named as in GLES (`glDrawElements`), its arguments as GLES's; see below |
| `frame()` | queues one `frame` at the next `requestAnimationFrame`, its timestamp in nanoseconds as its `now` field; asked again before it comes, it is still one |
| `timer(node, milliseconds)` | queues a `tick` for the node at that period; 0 stops it |
| `wait() -> node` | suspends until an event is queued; consecutive `pointermove`s of one pointer, and consecutive `size`s, are one, the latest |
| `event_field(name) -> len`, `event_read(into, len)` | a field of that event as text: `type`, `pointerId`, `button`, `x` and `y` in drawing-buffer pixels, `width`, `height` and `scale`, `now` |
| `request(path) -> status`, `body_len() -> len`, `body_read(into, len)` | fetches a file, suspending like `wait`; 0 when nothing answered |
| `create`, `set_text`, `insert` | the `<p>` that says why a page cannot draw; the other DOM imports are `std::html`'s |

`write`, `exit`, `clock` and `random` make `print`, `panic`, `std::time` and
`std::random` work; output goes to the console.

**GL.** `platforms/wasm32-web/gles.evg` has the functions, names and
signatures of `platforms/parts/gles/gles.evg`, so `std::ui::gles::renderer`
compiles unchanged for both: WebGL2 is GLES3, which takes the renderer's
GLSL ES 1.00 shaders, its `GL_ALPHA` atlas and its `GL_RGBA` pictures. Each
wrapper that hands memory to JavaScript says its bounds as the Android one
does (`rgba_image` where `width × height × 4 <= count`, `alpha_image` and
`alpha_rows` a whole number of rows, a name `NUL`-terminated and handed
without its `NUL`), and passes the byte count beside the address, so the
glue makes a view of exactly those bytes and checks nothing again. A float
crosses as its bits. The glue keeps a table from numbers to WebGL objects
(shaders, programs, uniform locations, buffers, textures); a deleted
texture's number is given to the next object made, as GL gives names, so
the renderer's forgetting of a deleted bound texture (Pictures) matters on
the web too. Framebuffers are in the table too (Render targets).

## Testing

`platforms/wasm32-web/run.mjs program.wasm script` runs a program under node
against a small fake DOM and a fake WebGL2 context that prints each call as
`examples/android_ui/host.c` does, with an FNV-1a checksum of the bytes of
each buffer, shader and texture upload. The canvas is 800 by 480 CSS pixels
at a ratio of 1. A script is lines of `frame 1000` (run the frame asked for
at 1000 ms), `tap x y`, `down x y [pointer]`, `move x y [pointer]`, `up x y
[pointer]`, `cancel [pointer]`, `pass 0 600` (time for the timers), `size w
h [ratio]` (the canvas's CSS size and `devicePixelRatio`, 1 unless given),
`lose` and `restore` (the context); `std::html`'s scripts also have `click
n`, `input n text`, `change n` and `keydown n key` on element `n`. With
`NO_WEBGL` set the canvas gives no context, with `NO_SHADERS` no shader
compiles, and with `NO_FILES` every fetch is a 404. `examples/ui/check.sh`
compares the output of each example with its `expected`, and the faces
example's with no context (`unsupported`), with shaders that do not compile
(`uncompiled`: the canvas is removed before the sentence is put in) and
without its font (`fontless`), and `verify.sh` runs it. The examples print
their model after each message, so the expected output says what each press
did.

- `examples/ui/dashboard`: the dashboard; a tap on a climate button, a drag
  away from one that is nothing, a tab chosen, a resize, a lost and
  restored context, then a ratio of 2: the page is laid out at 800 by 480
  again, drawn into 1600 by 960 with its glyphs rasterized again at twice
  the size (every scissor doubled), and a tap at the same CSS position hits
  the same button.
- `examples/ui/swipe`: a click, a press within the slop, a swipe to the
  next page with moves coalesced into a frame, a vertical drag of a ruler
  inside a horizontally swiped column, a hold, a second finger, a cancel
  and a release outside the canvas.
- `examples/ui/layers`: a stack's topmost child taking a press, a dialog
  over everything, an `every` whose timer survives the page changing around
  it.
- `examples/ui/reach`: a child drawn outside its parent takes a press there
  unless the parent clips, and a press before the first frame hits nothing.
- `examples/ui/slide`: `on_frame` and a `Tween`.
- `examples/ui/faces`: a face given as bytes and the platform font.
- `examples/ui/picture`: a picture uploaded, deleted after a frame with an
  empty batch, and a new one made under the deleted texture's number and
  bound (the renderer forgets the deleted bound texture).
- `examples/ui/masks`: a draw with no mask, a fade over a row whose picture
  is a second draw under the same mask with no uniforms sent, a draw with no
  mask again, and five nested masks drawn with the innermost four; its page
  also prints software pixels, which `uniforms.mjs` compares with the alpha
  of the recorded uniforms (Masks).
- `examples/ui/node_masks`: render targets made, bound, composited, reused,
  made again after a lost context and deleted (Render targets).

`examples/android_ui/check.sh` also builds `examples/android_ui/web/`,
the stand-in's page with its picture and faces, for the web, and compares
the GL calls of its first frame with those of the stand-in's first frame:
the same, checksums of the vertices, indices and atlas included. Pixels are
`software::render`'s, the reference both GL backends are compared with
(Native rendering).

**Cost.** A frame of the dashboard after a tap (the hit test, the update,
the view, layout, display list, batch and the GL calls into a fake context
that does nothing), in wasm under node 26: 0.64 ms, against 1.47 ms for a
click on the DOM `std::ui` this replaced (its update, view and diff and the
DOM calls into the fake DOM), by the difference between 1100 and 100 of
them.

## Native rendering

`std::ui::native` draws a `Node<M>` tree, for a GLES2 device such as a
car's head unit and, through WebGL2, for the web. Everything between the tree and the
GPU is Evergreen, so the GLES layer only uploads two kinds of texture and
draws indexed triangles with one shader pair. `examples/ui_native` renders
the counter, the dashboard of `examples/ui/dashboard` and a text sample to
PNG with the software backend and compares them byte for byte;
`check.sh` there runs in `verify.sh`, and also compares an android/aarch64 build under qemu: the same bytes.

```evg
let faces = Faces::new(font, loaded);
layout.run<M>(&page, &mut faces, width / scale, height / scale);
list.build<M>(&page, &layout, &faces);
batch.build(&list, &mut faces, &mut glyphs, width, height, scale, most);
software::render(&mut image, &batch, &glyphs.atlas, &images);
```

Each holds `Vec`s that are cleared, not freed, so once they have grown a
frame allocates nothing: glyphs are rasterized once per (face, glyph, size,
size drawn) and then found in a `HashMap`.

### Elements

Style is structural: a page is a tree of elements, and each holds only what
it needs. `Node<M>`'s `body` is one of:

| Body | Holds | Its box |
|---|---|---|
| `Row`, `Column` | `Line { gap, along, across }`, children | the children in a line, `gap` between; `along` places them when none grows, `across` across it (`Stretch` stretches a child that does not fix that side and places one that does at the start) |
| `Stack` | `Place { across, down }`, children | every child on the whole box, later ones on top, placed by `across` and `down` |
| `Text` | a `String`, `TextStyle { face, size, colour, tracking }` | one line, measured with the face; drawn at the box's top left |
| `Icon` | an `Icon`, its size and colour | size by size |
| `Path` | `Inked { path, ink, paint }`, `ink` a `Stroke(Pen { width, cap, join, dash, gap })` or a `Fill(rule)` | from its top left to the path's farthest point, plus half the width for a stroke (Paths) |
| `Margin` | `Edges { top, right, bottom, left }`, one inside | the inside and the edges around it |
| `Width`, `Height` | units, one inside | that size on its axis, at the start of the box it is given |
| `Grow` | one inside | an equal share of what a `Row` or `Column` has left over, when it is that line's child; elsewhere nothing; either way a `Width` or `Height` inside it fixes only what is inside it, not the `Grow` |
| `Background` | `Painted { paint, radius }`, one inside | the box it is given, painted with its corners rounded by `radius`: `.background(paint)` is square, `.rounded(paint, radius)` rounded |
| `Clip` | a corner radius, one inside | the box it is given; what is inside is cut at its rectangle, and a `Picture` directly inside at its rounded corners: `.clip()` is square, `.clip_rounded(radius)` rounded |
| `Offset` | `Shift { x, y }`, one inside | drawn and hit that far away; layout does not move |
| `Opacity` | 0 to 1, one inside | drawn at that alpha: natively multiplied into each of its quads, so where two overlap the lower shows through, unlike CSS, which fades the drawn group |
| `Mask` | a `Mask`, one inside | the box it is given; what is drawn in it, its background included, is multiplied by the mask's alpha at each pixel (Masks) |
| `MaskedBy` | the mask, a `Node`, and one inside | the inside's; the mask is laid out in that box too, drawn offscreen and never hit, and what the inside draws is multiplied by its alpha (Masked by a node) |
| `Selectable` | the highlight's `Colour`, one inside | the inside's; the texts inside can be selected (Selectable text). Like `MaskedBy` it joins nothing |

The shorthands are `Edges::all(x)`, `top(x)`, `bottom(x)`, `left(x)`,
`right(x)`, `vertical(x)` (top and bottom) and `horizontal(x)` (left and
right); `Line::start(gap)`, whose `along` and `across` are `Start`; and
`Place::CENTRE`, both `Center`. Any other edges, line or place is a
literal, and may be a constant.

There is no padding: space inside a background is a margin inside it,
`.margin(..).background(..)`, and outside it a margin around it. A run of
wrappers is one box: a `Width` or `Height` anywhere in it fixes that side,
plus the margins outside it, and the rest take the box the parent gives;
each wrapper gives its inside the whole box less its margin. So
`.width(40.0).background(paint)` and `.background(paint).width(40.0)` paint
the same 40 units. A `Row` or `Column` across `Stretch` stretches a child
that does not fix that side, and places one that does at the start. `Grow`
takes its share and fixes nothing.

`Grow` has two traps. A `Width` inside a `Grow` does not fix the `Grow`: the
grown box still takes its share, and only what is inside it is that wide.

```evg
Node<Message>::row(Line::start(0.0), Vec<Node<Message>>::new()
	.with(label.width(80.0).grow())
	.with(button))
```

gives the label's element all the room the button leaves, with the label
80 units wide at its start; a fixed 80 is `label.width(80.0)`, without the
`grow`. And a `Grow` directly in a `Stack` does nothing: a stack gives every
child the whole box, so there is nothing left over to share.

```evg
Node<Message>::stack(Place::CENTRE, Vec<Node<Message>>::new().with(dot.grow()))
```

draws the dot as `Node<Message>::stack(Place::CENTRE, Vec<Node<Message>>::new().with(dot))`
does. The layout notes it as it places the stack's children, and the
platform says it once, as it does a missing face: `no grow in a stack` on
the web's console and in Android's log (`Layout::untold()`). The Android
stand-in's and the web's run of `examples/android_ui/shown.evg`, whose
picture is grown in a stack, check it. It is said only of a `Grow` that is
itself the stack's child, as only a `Grow` that is itself a line's child
takes a share; one under an `Offset` or `Opacity` does nothing in either.

A wrapper is a method returning a new element around the one it is called
on, so a chain reads inside out, one per line:

```evg
Node<Message>::text(name(at), lettering(18.0, Colour::WHITE))
	.margin(Edges::all(10.0))
	.rounded(fill, 10.0)
	.grow()
	.on_click(Message::Choose(at))
```

Handlers belong to the element they are called on:
`.on_click(m).margin(..)` leaves the margin unpressable and
`.margin(..).on_click(m)` takes presses on it. `Grow` matters only directly under a
`Row` or `Column`, so it is the last wrapper before the handler, as above.

`TextStyle` has no defaults and nothing is inherited: every text says its
face, size, colour and tracking. `Face::PLATFORM` is the platform's font.

Dropping a tree recurses once per level, which is fine at 10,000 levels and
overflows the stack near 100,000, so a page is not built from nesting
someone else chose.

**One box per element.** The layout sees the tree as elements: a node and
the wrappers around it that fit one box (`std::ui::fold`). Going inwards
from a node, the next wrapper joins its element when it sits no further out
in the box than what has joined so far, content, `Margin` (padding), then
`Width`, `Height`, `Background` and `Clip` in any order, then `Mask`, then
`Offset` and `Opacity` in either order, then `Grow` (which never joins a
`Width` or `Height`), each kind once. `MaskedBy` joins nothing: like a
`Row`, it is the content of its element, and wrappers outside it join it as
they would a row. So `.offset(x, y).fade(edges)` keeps
the fade on the box while what is inside it moves, as
`.offset(x, y).clip()` keeps the clip. A node with handlers starts its own element, so
its handlers cover exactly its box. Otherwise the wrapper starts an inner
element whose one child fills it. An element is one `Placed` (its rect,
margin, paint and its radius, clip and its radius, and opacity), so a wrapper
costs layout, display list and batch nothing of its own.
`tests/ui_folding.evg` lays out every pair of wrappers in both orders
natively and prints each box with its paint and radius, clip and radius, and
opacity, then the draws' scissors where a clip cuts an icon, a text or an
offset child, where it cuts nothing, and `Grow` outside a line.

`Clip` scissors to the box's rectangle; its rounded corners cut only a
`Picture` directly inside it, not its other children, whose quads have one
rounded shape each, their own. A `Background` is drawn before the clip of
its element, so it is the same inside or outside it.
The batch gives each quad the scissor of only the clips its drawn shape
crosses (a fill's shape, not its one-pixel anti-aliased edge), so a clip
that cuts nothing costs no draw.

### Paths

```evg
let path = Path::new()                     // units, from the node's top left
	.move_to(10.0, 40.0)                   // begins a subpath
	.line_to(30.0, 10.0)
	.quad_to(45.0, 0.0, 60.0, 10.0)        // control, end
	.cubic_to(70.0, 20.0, 80.0, 0.0, 90.0, 10.0)  // two controls, end
	.arc_to(20.0, 10.0, 30.0, false, true, 120.0, 40.0)  // SVG's A: radii, rotation, large, sweep, end
	.close();                              // back to the subpath's start
Node<M>::stroke(path.clone(), 6.0, Paint::Solid(colour))
	.caps(Cap::Round())        // Cap = pattern { Butt, Round, Square }; Butt until asked
	.joins(Join::Round())      // Join = pattern { Miter, Round, Bevel }; Miter until asked
	.dashed(30.0, 22.0)        // dash, gap in units; solid until asked
Node<M>::fill(path, Paint::Solid(colour))
	.rule(Fill::EvenOdd())     // Fill = pattern { NonZero, EvenOdd }; NonZero until asked
Node<M>::stroke(Path::polyline(points), 3.0, paint)   // points: Vec<(f32, f32)>
```

A `Path` is a list of `Segment`s in units from the node's own top left, in
subpaths each begun by `move_to`; a segment with no subpath begun begins one
where the path last ended (0, 0 at first, a closed subpath's start after
`close`). A subpath that is only a `move_to` draws nothing. `close` makes a
closed subpath: a stroke runs back to its start and joins there, with no
caps. `Path::polyline(points)` is the open path through a list of points, a
line from each to the next (a single point is a line of no length, so a stroke
draws it as a dot with `Round` or `Square` caps), and `path.clone()` keeps one
path for both a fill and the stroke drawn over it. `arc_to` follows SVG: radii
too small to reach the end are scaled up, keeping their ratio, until they
just do; a radius of 0 is a line; and an arc ending where it begins is left
out.

A stroke is a line `width` units wide along its path, so a stroke in a
`Stack` at `Start` draws where its points say on the stack; a fill covers
what its path encloses, each subpath closed back to its start, by the
nonzero winding rule, or by even-odd when `.rule(Fill::EvenOdd())` asks, so a
star's middle or the overlap of two rings is left empty. Its box runs from
that top left to the farthest point of the path (flattened once per layout
at one pixel per unit, so a curve's farthest point is found within a quarter
unit) plus half
the width for a stroke on each axis (0 by 0 with no points), so a row or
column lays it out by what it reaches; what it draws left of or above its
top left, and a miter or square cap past its box, is drawn there anyway, and
hit testing sees only the box. Each of `caps`, `joins`, `dashed` and `rule`
is its own modifier, as `margin` and `rounded` are, but one that sets the
stroke or fill it is called on rather than wrapping it: `caps`, `joins` and
`dashed` do nothing on any node but a `Node::stroke`, and `rule` on any but a
`Node::fill`, so they come straight after `stroke(..)` or `fill(..)`, before
any wrapper. One called on another node marks it, and the platform says so
once, as it does a grow in a stack: `no stroke under caps, joins or dashed,
or fill under rule` on the web's console and in Android's log
(`Layout::untold()` gives the bits not yet told, `GROWN`, `STRAYED` and
`OVERLONG`).

**Flattening.** At draw time the batch flattens the path into lines in device
pixels, at the frame's scale, with `std::ui::native::flat::Flat`: a quadratic
is raised to the cubic with the same curve, and a cubic is cut into
`ceil(sqrt(0.75 × d / 0.25))` equal steps of its parameter, `d` the larger of
`|p0 - 2p1 + p2|` and `|p1 - 2p2 + p3|` in pixels, which bounds how far each
line strays from the curve to 0.25 pixels; an arc is cut into
`ceil(θ × sqrt(r / 2))` equal steps of its angle `θ`, `r` its larger radius
in pixels, so each chord's sag is within 0.25 pixels too. Every curve is cut
into 1 to 256 lines, so a curve whose controls all sit on one point is a
single line of no length, and one bending a million pixels is 256 lines, not
millions. A path holding a NaN or an infinity anywhere draws nothing, and
has a box of 0 by 0. So does a path over a budget of 16384 points, counted
from its segments before anything is flattened, each move, line and close
as 1 and each curve or arc as 257, the most points it can flatten to: 63
curves and 192 lines after a move are the most a path may hold, far past what
a screen of controls draws. Counted that way the verdict is the same at every
scale, in layout and in drawing, so zooming never makes a path blink, and a
runaway path costs no more than that each frame; the platform says so once,
as it does a stray modifier: `no path over 16384 points, a curve counting
257` (the `OVERLONG` bit). An icon is not budgeted: it is cut at its fixed
counts below, a curve into at most 48 lines rather than 256. Then the batch quantizes each point, the width, the
dash and the gap to quarter device pixels, as an icon's size is, and draws
from those, so a point that moves less than a quarter pixel draws the same
tile. An icon's SVG path data is parsed into a `Path` too and flattened by
the same `Flat`, from the same cubic and arc formulas, but cut as icons always
were, a cubic into 12 lines and an arc into 48 per turn (at least 2), not by
the tolerance, and an icon's arc ending where it starts is still the point it
always was, so every icon draws the very pixels it did before paths.

**Strokes.** The batch expands each subpath's line into its outline: one
rectangle per segment, half the width on each side; at each corner where the
line turns, a `Round` join's disc, a `Bevel` join's triangle across the outer
side, or a `Miter` join's quadrilateral out to where the two outer edges
meet; and at each end of an open subpath a `Round` cap's disc or a `Square`
cap's half-width rectangle beyond the end point (`Butt` adds nothing). The
requested join is drawn only where one command of the path meets the next;
between the lines a curve is cut into, the join is always a bevel, a single
triangle across the outer side: those lines turn by no more than the
flattening allows, so while half the width is no more than the curve's
radius the bevel's cut is within a fraction of a pixel of the curve's own
outer edge, and a curve never shows miter spikes, at three edges a vertex
rather than a disc's dozens. Where the bend is tighter than half the width,
on a small radius or near a cubic's cusp, the bevel strays by about half the
width over four times the radius and can show a flat facet that a round join
would not. A miter longer than 4 times the width, SVG's
and Skia's default `miter-limit`, so a corner sharper than about 29°, is
drawn as a bevel, so a near-reversing corner does not spike. A disc has as
many sides as keeps each within 0.05 pixels of the circle, 8 to 128; the cap
of 128 holds that up to a half width of about 166 pixels (a stroke about 332
wide), and past it a disc strays further. Dashing comes first: from each
subpath's start, `dash` units drawn and `gap` units not, along the length of
its flattened line, so dashes follow a curve's true length to within the
flattening rather than its parameter, and each dash is a stroke of its own
with both caps and the joins of the corners inside it. A closed subpath's
dashes run on round its closing line, and when a dash is still drawn as the
pattern comes back to the start, that last dash and the first are one, meeting
in the subpath's join at the start rather than in two caps, as Skia and Cairo
draw them; a closed subpath shorter than one dash is drawn solid and closed. A dash's point closer than 1/64
pixel to the one before it is dropped, so a dash that ends a rounding error
past a corner ends at the corner, rather than adding a sliver whose direction
is noise and would turn a join or a square cap.

Every piece is its own shape in `std::font::nonzero`, which fills what is
inside any of them and keeps each pixel's exact coverage of that union, so
where pieces overlap, at joins, crossings or a line through many points,
the coverage is never added up: a line through 21 collinear points is
the same tile as the line through its two ends, and a stroke that crosses
itself is no darker where it crosses. That is why it is drawn this way
rather than as a chain of rounded boxes, whose anti-aliased edges stack (50%
over 50% gives 75%) and look hard.

**Fills.** A fill's subpaths are one shape in `std::font::nonzero`, each
closed back to its start, so its winding is counted across them all, and a
subpath inside another cuts a hole under `NonZero` when it runs the other way
and under `EvenOdd` either way. `Nonzero::even_odd()` makes the next fill
count a pixel inside where its winding is odd rather than not 0; `reset`
returns it to nonzero, so glyphs, icons and strokes are counted as before.

The coverage of a stroke or a fill is a tile in the atlas, found as icons
are and drawn as a glyph is: its quad is the tile's size at whole pixels from
the node's top left rounded to a whole pixel, so a texel is a pixel, and GLES
and `software::render` take the same tile and draw it the same. A gradient
paint runs across the tile's box, the drawn bounds, so it moves with the
geometry rather than staying with the node.

Degenerate input draws nothing rather than failing: no points, a stroke's
width of 0 or less (a width under 1/8 device pixel rounds to 0), or a stroke
of a single point with `Butt` caps draw nothing; a stroke of a single point
with `Round` caps is a disc of the width, and with `Square` caps a square of
the width, upright; repeated points in a row are dropped, after quantizing,
before anything else, so they make no corner, as is a closed subpath's last
point when it is its first; and a dash or gap of 0 or less (after quantizing)
draws the stroke solid. A stroke or fill is drawn only if its tile, the
pixels its outline touches, fits the largest atlas the platform allows
(`most`, 4096 at most) beside what the frame has already packed: no wider
than `most` less the one-pixel gutter, and no taller than `most` less the
atlas's rows above the path region (the white block, the glyphs and icons
packed so far, and the gutter). When a frame overflows, the batch packs the
frame's glyphs and icons before it draws again, so a stroke is then measured
against all of them, even one drawn before the text it sits under. It is
measured after it is expanded and before it is rasterized, and one that does
not fit is not drawn, so it never sends the frame round evicting, clearing
and growing for nothing. A path whose flattened points alone span more than
4096 pixels is turned away before it is expanded. With no text a 2-wide
square-capped line from 1 to 4091 units down, a tile 4092 tall, is drawn and
one to 4092 is not; under or over a 20-unit line of text, whose glyphs and
the white block take the atlas's top 35 rows, the tallest drawn is a tile
4060 tall. One stroke that large grows the atlas to 4096 by 4096, 16 MB, as
an icon that large would; strokes are capped by the atlas rather than lower,
so a full-screen line on a 4K panel still draws.

**The atlas holds strokes and fills apart.** A stroke's or fill's tile is
found by a 64-bit hash of whether it is a stroke or a fill, the stroke's
quantized width, cap, join, dash and gap or the fill's rule, the number of
subpaths, and each subpath's point count and quantized flattened points,
with, for a stroke, whether it is closed and which points end a command (a
fill needs neither, so the same outline built from other commands shares its
tile), and the found tile is used only if
those values, kept beside it, are the same, so two that share a hash never
share a tile. One that does not change is rasterized once. One that does,
such as reverse-camera guides bent by the steering, makes new tiles every
frame, so strokes and fills are packed in shelves from the atlas's bottom
up, glyphs and icons from its top down, and the two meet wherever they do.
When a new stroke or fill tile does not fit, that path region alone is
evicted: its rows are zeroed and uploaded, its tiles forgotten, and the
frame batched again, which rasterizes only the strokes and fills that frame
draws while every glyph and icon keeps its tile. Only if the frame still
does not fit is the whole atlas cleared and grown, as before. So the atlas
never grows past what one frame draws, and the tiles held are never more
than fit in it; one that draws nothing is not held at all. Because a path is
flattened in device pixels, its tiles belong to the scale they were drawn
at, so a zoom that changes the scale every frame makes new tiles every
frame, and they churn through the path region alone.
`examples/ui_native/strokes/` bends six 16-point guides through 600
frames of steering beside a text: the atlas stays 512 wide, a few dozen
stroke tiles are held at the end, each eviction marks the path region's
rows dirty down to the last so the renderer uploads them again, and no frame
writes a glyph's rows again; a frame of three strokes too big for the path
region evicts the strokes, then clears and grows the atlas to 1024. `examples/ui_native/paths/`
zooms a dashed cubic, an even-odd star, two rings and a stroked circle
beside a line of text from scale 1 to 1.5 and back three times over 600
frames: the atlas stays 512 wide, a few dozen path tiles are held at most,
the path region is evicted alone every few frames, no glyph tile is ever
dropped, and once the first 100 frames have drawn the text at every size no
frame writes a glyph's rows again.

`examples/ui_native/strokes.png` is a zigzag with acute corners drawn with
each cap and join, the sharpest corner past the miter limit, a half-alpha
loop crossing itself, a dashed curve with round caps and the single-point
dots, by `software::render`; `strokes.out` checks the union, the miter limit,
the outer side of a left and a right turn, a dash ending just past a corner,
each degenerate case, widths under a pixel, the widest and tallest strokes
with and without text, whole-pixel
quads at scale 1.5 on a node moved by a fraction, the told-once note, the
eviction and the dashboard's first atlas upload.
`examples/ui_native/paths.png` is a cubic, a quadratic meeting a line in a
miter, an arc of a turned ellipse, an arc whose radii are scaled up to the
half circle, a large arc, a closed half-alpha box with a rounded corner, a
pentagram and two overlapping rings each filled by `NonZero` and by
`EvenOdd`, and a dashed cubic; `dashes.png` pins dashes along a circle, an
ellipse, a path of lines and a cubic meeting in round joins with square
caps, and a closed square with square caps whose last dash runs on round the
start corner into its first. `paths.out` checks the flattening of a circle at two scales and of a
cubic against 0.25 pixels, the 256-line bound, a curve whose controls all
sit on one point, a cubic with its controls on its ends drawing the line, NaN
and infinity, each degenerate arc, a straight cubic with its controls
bunched at one end dashing as the line (dashes by length, not parameter),
the closed square's start corner joined where the open one is capped, a
dashed closed square's last dash mitered into its first, the
pentagram's middle and the rings' overlap under each rule, a hole cut by a
subpath running back, the told-once note for `rule` and `caps` on the wrong
node, a polyline of 16384 points drawn and one of 16385 not, a move, 63
cubics and 192 lines drawn and one more line not, at scales 1 and 3, each
too-long path told once, and the zoom.
The dashboard's two gauges draw curves: one a stroke of a cubic, a quadratic
and an arc whose radii are scaled up, with round caps, beside a closed
stroked sail with a mitered corner and an arc; the other a dashed cubic and
quadratic with square caps and bevel joins over two stars filled by
`NonZero` and by `EvenOdd`. So `examples/android_ui/check.sh` checks that the
stand-in for Android's first `glTexSubImage2D` uploads exactly the rows, and
the checksum, that `strokes.out` prints for the atlas the software renderer
drew from, and the web's first frame is the same again.

### Masks

A mask fades what an element draws by an alpha worked out at each pixel
from the element's own box, with no texture and no offscreen pass:

```evg
type Mask = pattern { Fade(Edges), Linear(Ramp) };
type Ramp = struct { axis: Axis; stops: Vec<Stop> };
type Stop = struct { at: f32; alpha: f32 };
```

`node.mask(mask)` is a wrapper like `.clip()` and `.opacity(o)`, and
`node.fade(edges)` is `node.mask(Mask::Fade(edges))`.

- `Fade(edges)`: the alpha is 0 at each side and climbs to 1 at that side's
  width in from it; a width of 0 fades nothing on that side. A pixel's alpha
  is the least of its sides' `clamp(distance / width, 0, 1)`, so a corner
  takes the stronger fade. A list that scrolls under a fading top edge is
  `.fade(Edges::top(24.0))`.
- `Linear(ramp)`: `at` runs from 0 at the box's left (`Axis::Row()`) or top
  (`Axis::Column()`) to 1 at its other side, and the alpha is linear between
  the stops, the first stop's before it and the last's after it; two stops at
  the same `at` make a hard step.

`.mask` keeps the first 8 stops, clamps each `at` and `alpha` to 0..1 and
sorts them by `at`; no stops leave the box whole. A negative fade width is
0. Nothing panics.

The box is the masked element's own, in units, so a mask moves and scales
with the element and its density, and it covers what the element draws:
its background, its content and its children, even those drawn outside it,
which take the alpha the mask has past its edge (0 at a faded side).
Nested masks multiply, and opacity multiplies with them. A mask changes
only pixels: a press lands where a mask leaves nothing drawn, as on any
box (Touch).

**Four deep.** A draw carries at most four masks, the innermost four
around it; a fifth mask further out is not applied to what is inside the
other four, by either renderer: the GLES uniforms hold four and the
software renderer multiplies the same four, never all of them.
`examples/ui/masks` nests five, the outermost a mask that would leave
nothing, and its check (`uniforms.mjs`) works out the alpha the GL
uniforms it recorded give at 50 pixels and compares each with the software
renderer's pixel there; `examples/ui_native/masks/` checks that five
draw as their innermost four.

Natively the display list has `Command::Mask(MaskBox)` and `Unmask`
around the element, as `Clip` and `Opacity` are, and the batch scales the box
and the fade widths into device pixels and keeps a stack of the masks it
is inside. A change of that stack ends the draw, as a change of texture or
scissor does, and each `Draw` records its set (`Masks`, the innermost four
of the stack). A draw with no mask is drawn as before, by the same program
with the same calls. The first masked draw links a second program, the
same shaders with a `v_position` varying (device pixels) and the mask
term, and a masked live picture a masked copy of the live program; the
vertex is the same 40 bytes. Its uniforms: `u_mask_count`, and for each of
the four `u_mask_kind[i]` (0 a fade, 1 a ramp across, 2 down),
`u_mask_origin[i]`, `u_mask_size[i]` (pixels) and eight
`u_mask_stops[8i + k]`, each `(at, alpha)`, a ramp's stops padded to eight
with its last, or a fade's widths as `(top, right)` and `(bottom, left)`.
A mask's uniforms are sent when a draw's set puts a different mask in its
slot, and the count when it changes, so a texture change under one mask
sends none. The masked program takes 46 fragment uniform vectors and the
masked live program 48, fewer than WebGL2's 224 but more than the 16 GLES2
promises; where a masked program does not compile or link, a masked draw
is drawn unmasked. A GPU whose fragment shaders have only `mediump` works
the mask out in half floats, which hold a position past 2048 pixels only to
the nearest 2, so there a fade is quantised to steps of 2 pixels or more.

**Cost.** A fade or a ramp is a few instructions a pixel and a draw where
the set changes; there is no extra pass and no texture. A mask in the shape
of another node, `.masked_by(node)` (below), draws offscreen, so a mask
that is a fade or a ramp is written as one.

### Masked by a node

```evg
method masked_by(mask: Node<M>) -> Node<M>
```

`content.masked_by(mask)` multiplies what `content` draws by the alpha
`mask` draws, at each pixel, premultiplied, so its colour is kept and only
its coverage changes. An icon over a gradient, a text over a picture or any
subtree can be the mask; where the mask draws nothing, nothing is drawn.

- It is a wrapper of its own (`Body::MaskedBy`), not a `Mask`: its box is
  `content`'s, and `mask` is laid out in that box as a stack's child is, a
  side it does not fix filling the box (a `Stack` with `Place::CENTRE`
  centres a smaller one).
- The mask is not interactive: its handlers, `on_frame`s and `every`s are
  never collected, as a picture's insides are not. Hit testing of `content`
  is unchanged: a press lands where the mask leaves nothing drawn, as it
  does under a `Mask`.
- What is drawn outside the box, by either, is cut, as by a clip.
- It nests and multiplies with `Mask`s, opacity and other `masked_by`s: the
  analytic masks and opacity around it apply once, when the result is drawn,
  and those inside either subtree apply inside it.

**Cost.** Each `masked_by` costs two extra passes a frame, the content into
one offscreen target and the mask into another, and a composite draw. Use
`Fade` or `Linear` when they are the shape wanted. The targets are pooled,
so a page that keeps its masked boxes' sizes allocates nothing after its
first frame. The pool matches sizes exactly, so a masked box whose size
changes every frame makes two targets a frame (and frees the last frame's);
sizes may be bucketed when reading pixels back reuses the pool.

Natively the display list has `Command::Layer(rect)` (the masked box), the
content's commands, `LayerMask`, the mask's commands and `Unlayer`. The batch
snaps the box into device pixels and meets it with the clip it is under; a
layer with nothing left draws nothing. Otherwise it is `layers[n]`, and the
draws get `Texture::LayerContent(n)` and `Texture::LayerMask`, markers
with no indices, before each subtree, and the composite after: one quad over
the layer's box with `Texture::Layer(n)` (numbered so two composites in a
row, as when a mask holds a `masked_by`, are never merged into one draw), its uv running from (0, 1) at the
top left to (1, 0) at the bottom right, drawn with the opacity, masks and
scissor of where the `masked_by` is. Inside a layer the opacity is 1 and no
mask from outside applies; its box is pushed as a clip, so every scissor
inside is within it.

`software::render` keeps a stack of scratch `Image`s, two for each open
layer the size of its box, draws each subtree into its own, and draws the
composite quad by taking, at each pixel, the content's premultiplied texel
times the mask's alpha. `examples/ui_native/node_masks/` checks that a
gradient masked by an icon is the gradient times the icon's alpha within 1
at every pixel, inside a fade, at opacity 0.5, nested in the content and in
the mask, with fades inside either subtree, under a clip, that only the
content takes a press, and that a mask that animates makes the page animate
while its `on_frame` is not collected.

### Render targets

Render targets land with `masked_by`, once, so blur and shadows can be
built on them later (neither is built). `std::ui::gles::targets` has the
pool, which the renderer keeps and anything else drawing offscreen can use
(reading pixels back, for one):

```evg
type RenderTarget = struct { framebuffer: GlFramebuffer; texture: GlTexture; width: usize; height: usize };
RenderTargets::new(most) -> RenderTargets
targets.acquire(width, height) -> Option<RenderTarget>
targets.bind(target)
targets.release(target)
targets.sweep(&mut gone)
```

A target is a `GL_RGBA` texture, `GL_NEAREST` and `GL_CLAMP_TO_EDGE`, with
a framebuffer whose colour attachment it is. `acquire` gives a free target
of exactly that size, or makes one (and binds its framebuffer and texture
as it does), or `None` when a side is 0 or past `most`
(`GL_MAX_TEXTURE_SIZE`) or the framebuffer is not complete (then what it
made is deleted). `release` gives it back for the rest of the frame.
`sweep`, after each frame, deletes the framebuffers of the targets that
frame did not acquire and puts their textures in `gone`, which the
renderer deletes with the pictures' textures. A lost context takes the pool
with the renderer, as it takes the other textures, and the new renderer
makes its targets again.

The renderer's layer, in the GL calls: at `LayerContent(n)`, if no layer is
open it reads `GL_FRAMEBUFFER_BINDING` (the window's framebuffer, 0 but on
iOS), acquires two targets the size of the box, binds the first, sets the
viewport so the area's pixels land with the box's top left at the target's
(`glViewport(-x, h - (480 - y)…)` for a box at `x, y`, `h` high, in a 480
high area; `u_viewport` is unchanged), and clears it to transparent under a
scissor of the whole target. `LayerMask` does the same with the second.
`Layer(n)` binds the framebuffer and viewport it was drawing into before
(the window's, or the enclosing layer's target), binds the mask's texture
to unit 1 and the content's to unit 0 (`glActiveTexture`) and draws the quad
with the composite program, `texture2D(u_texture, v_uv) * texture2D(u_mask,
v_uv).a` in place of the texel, linked at the first composite (and a masked
composite program, with the mask term, at the first composite under a
mask), then releases both targets. A layer whose targets cannot be made is
not drawn, nor anything inside it.

The GL calls are declared once in `platforms/parts/gles/gles.evg` (which
Android and iOS name in their `parents`) and `platforms/wasm32-web/gles.evg`, each a `trustme` with its
contract:

| Function | GL | Contract |
|---|---|---|
| `generate_framebuffer(&mut framebuffer)` | `glGenFramebuffers(1, …)` | writes one name into `framebuffer.name`, which it owns |
| `delete_framebuffer(framebuffer)` | `glDeleteFramebuffers(1, …)` | reads one name from a local; a name GL does not know is ignored |
| `bind_framebuffer(framebuffer)` | `glBindFramebuffer(GL_FRAMEBUFFER, …)` | any name; 0 is the default framebuffer |
| `attach_texture(texture)` | `glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, …, 0)` | attaches to the bound framebuffer; a bad name is a GL error, not memory |
| `framebuffer_complete() -> bool` | `glCheckFramebufferStatus(GL_FRAMEBUFFER)` | true only for `GL_FRAMEBUFFER_COMPLETE` |
| `active_texture(unit)` | `glActiveTexture(GL_TEXTURE0 + unit)` | `where unit < 8`, the units GLES2 promises a fragment shader |
| `empty_rgba_image(width, height)` | `glTexImage2D(…, GL_RGBA, …, NULL)` | `where` each side is 1 to 65536; hands GL no memory to read |
| `read_pixels(width, height, &mut pixels, count)` | `glPixelStorei(GL_PACK_ALIGNMENT, 4)`, then `glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, …)` | `where` each side is 1 to 65536 and `width × height × 4 <= count`; writes `width × height × 4` bytes, rows of `width × 4` that alignment 4 never pads, into `pixels`, lent mutably; `pixel_store` takes only the two alignments, so an ES3 context's `GL_PACK_ROW_LENGTH` and `GL_PACK_SKIP_*` stay 0; the web glue hands `readPixels` a view of `count` bytes |

`bound_framebuffer()` reads `GL_FRAMEBUFFER_BINDING` through the existing
`integer` and needs no `trustme`. On the web the glue passes a null
`ArrayBufferView` for an empty image and gives `glGetIntegerv` the number of
a WebGL object it returns (0 for the default framebuffer), and a deleted
framebuffer's number goes back to the table as a texture's does.

`examples/ui/node_masks` records, in its first frame, two 40 by 20 targets
made for a masked box under a fade and opacity 0.5 (texture, framebuffer,
attachment and status for each), both passes, the composite drawn by the
masked composite program with its textures on units 1 and 0, a nested
pair that makes four 24 by 24 targets, the inner layer composited into the
outer's content, a box whose mask is itself masked, which reuses those four
and composites its inner layer into the outer's mask, and an 800 by 4 box;
then a frame that makes no target (the pool reused), a lost and restored
context whose first frame makes them again, a ratio of 6 at which the wide
box is 4800 pixels, past the recorder's `GL_MAX_TEXTURE_SIZE` of 4096, so it
makes no target and is not drawn, and a frame with no masked box that
deletes every target. `composite.mjs` takes the mask
pass's uniforms and viewport, the target's size and the composite quad and
uniforms from that record, works out what the GL composite gives at 50
pixels (the mask pass's alpha rounded to 8 bits where the quad's uv lands
in the target) and compares each with the software renderer's pixel there,
within 1. A page with no `masked_by` makes exactly the GL calls it made
before.

### Faces

`std::ui::face::Face` is `struct { family: str; weight: u16; }`, a name the
page and the app agree on, given in every `TextStyle`; `Face::PLATFORM` is
the platform's font.

**Web.** As natively: the faces are the fonts the app adds to
`environment.faces` (Using it), beside the platform font, `font.ttf`
beside the program. A
face is drawn only from the file given for it, never from the browser's
fonts or `@font-face`. `examples/ui/faces` gives Liberation Sans as `Liberation
Sans 700` and the platform font, and a click takes the heading's face off.

**Native and web.** `std::ui` reads no font files but the platform font. The app
adds its own to the environment's table (Environment), `Loaded { face:
Face, font: Font }` each, beside the platform font, which stays the
fallback: `Faces::new(platform, loaded)`, then `faces.add(loaded)`. A face's weight is whatever the app made of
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
- **Glyphs.** `GlyphKey` is the face, the size in quarter units (`FaceSize`)
  and the glyph, all three in its hash, so the same glyph of two faces is
  two tiles; the atlas keys a tile by a `TileKey`, the `GlyphKey` and the
  size drawn in quarter device pixels. A node's text is one run in one face,
  and kerning is applied only between glyphs of one run, so it never crosses
  two faces.
- **Optical size.** As a browser does, a face whose font has an `opsz` axis
  is drawn and measured at `opsz` equal to the font size in units (CSS
  pixels on the web, `dp` on Android; Density), clamped to the axis's range by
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

**Pixels.** A picture's image is a `std::image::Image` in the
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

**`std::ui::picture::Picture`** is `struct { image: Rc<Image>; }`.
`Picture::new(image)` shares it; `clone()` is the same picture; `==` is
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

**Web.** The same renderer, so the same textures: a picture is uploaded
with `glTexImage2D` from its premultiplied pixels on its first draw and
deleted the frame after it is last drawn. `examples/ui/picture` draws one,
then an empty page, whose frame deletes its texture, then another, made
under the deleted texture's number and bound, and the first again.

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
`examples/android_ui/live/live.evg` decodes `art.png` and `huge.png` from its
assets in `created`; the stand-in serves a PNG signature as each, measures
`art.png` 3×2 and `huge.png` 30000×30000, and logs each call, the pixels of
the first and the refusal of the second.

**`Node::picture(picture, fit)`** is a node that draws the picture over its
box: it has no size of its own, so the wrappers around it or its parent give
it one (`.width` and `.height`, `.grow()`, or a stretching parent). A
`.clip_rounded(radius)` directly around it rounds it, natively as the picture's own
corners; a clip further out cuts it at its rectangle.

Tests: `tests/ui_picture.evg` (fits, refusals, identity, the texture cache,
BGRA); `examples/ui_native/pictures/` (a hand-made display list with a
clip and an opacity, and a page with a picture rounded by a clip directly around it
and one cut by its parent's clip, `Clip` directly around a `Picture`: the batch's draws and quads and the
software renderer's pixels); `examples/ui/picture`; and the stand-in, whose
live app puts `art.png` in a corner of its page except on tab 4: its trace
shows the picture uploaded once as RGBA, bound with `u_alpha_only` 0 and the
atlas bound again with 1 in each frame, its texture deleted after the frame
that chose tab 4, uploaded again when a swipe leaves it, and once more in
each new context.

### Live pictures

A live picture is a texture another process draws into, as CarPlay's
helper draws a `VirtualDisplay`: Android only. `std::ui::live::Live` is
`struct { index, generation, width, height }`, a Copy handle to a slot of
a `std::ui::android::lives::Lives`. The environment holds the one `Lives`
of the activity, `environment.lives`, and the app calls these on it from
`update`:

| `Lives` | |
|---|---|
| `live(width, height) -> Option<Live>` | a `GL_TEXTURE_EXTERNAL_OES` texture, a `SurfaceTexture(texture)` with `setDefaultBufferSize(width, height)` and a `Surface` of it, kept as JNI globals; `None` with no GL context, no VM, a side of 0 or past 4096, or an exception (logged) |
| `surface(live) -> Option<Global<Any>>` | a new global reference to the `Surface`, to hand to whatever draws |
| `drop_live(live)` | releases the `Surface` and the `SurfaceTexture` and deletes the texture; a dropped or stale handle is ignored |
| `sample(live, region, width, height) -> bool` | asks for `region` (a `std::ui::native::rect::Rect` in the picture's own pixels) scaled to `width` by `height`, read after the next frame's draw; `true` when asked, replacing any request of that picture not yet read; `false`, with no GL call, for a dropped or stale handle, no GL context, a side of 0, more than `MOST_SAMPLED` (24000, 200 by 120) pixels, or a region that is empty or not wholly inside the picture (refused, not clamped) |
| `sampled(live) -> Option<Vec<u8>>` | the `width * height` RGBA bytes of the last request read, rows top to bottom, handed over once: `None` until another is read |

A slot's `generation` goes up when it is dropped, and a handle is
answered only while its generation is the slot's, so a dropped handle, also
after its slot holds a new picture, has no surface and draws nothing.

The session uses `environment.lives` only at context changes and draws: it
attaches the `Lives` when it makes a context, detaches it before it
destroys one, asks it for the frame's textures, and ends it when the
activity is destroyed. `Lives::current` is set by those alone, so `live`
answers only while a context is current. Each slot's texture is `attached: Option<GlTexture>`, and it is
`Some` only while `current`: `live` and `attach` set it in the current
context, `detach` clears it before the context goes, so no texture name
outlives its context. A failed setup releases the `SurfaceTexture` and the
`Surface` it made; a failed reattach is logged and leaves the picture
drawing nothing until it is dropped. An app that lets go of its `Lives`
without `end()` leaves each `SurfaceTexture` to the garbage collector.
`Node::live(live, fit)` places it as `Node::picture` does, by the handle's
size, and animates, so frames keep coming while one is on the page and the
frame draws even when nothing changed. Before drawing, each live picture
of the display list (`DisplayList::lives`) has `updateTexImage()` and
`getTransformMatrix`, whose 2D part goes to the second program,
`LIVE_FRAGMENT_SHADER`, as `u_s`, `u_t` and `u_offset`: a `samplerExternalOES`
with the first program's rounding and colour. It is linked at the first
live draw, and a switch between the programs ends a draw. A context going
away detaches each `SurfaceTexture` (`detachFromGLContext`); a new one
attaches it to a new texture, so the `Surface` lives on. The web and the
software renderer draw nothing for one.

`sample` reads a few pixels of a live picture, as an app picks dark or light
ink by what is behind it, off the frame path: `update` asks, and the
session reads it in the same frame as the next draw. Each slot holds one
request and one answer. After `externals`, which keeps each picture's
`External` (texture and 2D transform) as its `latest`, the session takes
from `Lives::samples()` each request whose picture has been drawn, as
`std::ui::gles::sample::Sample`s; a request made before the picture's
first frame, or for a picture never drawn on the page, waits until it is
drawn. `Drawing::show` hands each to `Renderer::sample` after `draw` and
before the swap, and the session gives them back with `Lives::answered`,
unless the context was lost at the swap, which drops them. `update` always
redraws the next frame, so the frame after a request reads it.
`Renderer::sample` draws the region with the `latest`
`External`, so no second `updateTexImage`, by the renderer's own plain
live program (linked at its first use) into a `width` by `height` target
of its own pool, cleared, through its vertex and index buffers (each frame
fills them again before drawing), reads it with `gles::read_pixels` and
swaps the rows in place, GL's being bottom to top. It keeps the
renderer's caches true as its draws do: the program switches through
`switch`, `bound` is forgotten as a layer's targets forget it, since a new
target binds its texture, and the framebuffer goes back to the one bound before. The
target is released at once and swept by the frame after next, as a
layer's is. A request GL cannot read (no program or target) is dropped,
and `sampled` stays `None`. The viewport, scissor and attribute pointers
it leaves are set by the renderer before each frame's first use.

Tests: the stand-in's trace from `-- tap Lights` on (`examples/android_ui/expected`): the external texture
and its Java objects made, the second program linked and drawn with the
stand-in's flipped matrix, touches on the picture, the picture detached and
attached across a new context, and dropped with its slot made again while
the page still shows the old handle, which draws nothing and whose second
drop leaves the new picture's surface, and two fingers on it by their ids.
Samples: one of 4 by 2 asked with the picture and read after its first
draw, the stand-in giving each byte its index, so the rows come back
swapped; the first lift takes those bytes, then `None`, and asks 4 by 2,
which the second lift's 2 by 4 replaces, read after the next draw into a
new target once the first is swept; the cancelled touch takes those bytes.
Each lift also asks 201 by 120, 0 by 8, and empty, negative and outside
regions, refused with no GL call, as is every sample with no context and
by the dead handle. A sample read in a frame whose swap loses the context
(the stand-in's `eglSwapBuffers` fails once with `EGL_CONTEXT_LOST`) is
dropped, so the next lift finds none; one asked of the new picture, never
on the page, is still unread at the end. `check.sh` checks that the frame
after the second frame that samples is the frame before it. Touches alone:
`tests/ui_gestures.evg`; the software renderer:
`examples/ui_native/pictures/`.

### Streamed frames

A feed is a run of frames the app is handed, as a camera's, that std::ui
copies and draws: Android only, as Live pictures are. `std::ui::frames::Frames`
is `struct { index, generation }`, a Copy handle to a feed of the app's
`Lives`, answered only while its generation is the slot's, as a `Live` is.
The app calls these from `update`:

| `Lives` | |
|---|---|
| `frames() -> Frames` | a new feed, or a dropped slot again with its generation one higher; nothing is shown until `show` |
| `show(feed, frame) -> bool` | copies the frame into the feed; `false`, copying nothing, for a dropped or stale handle or a frame it refuses (below) |
| `drop_frames(feed)` | frees the feed's buffers and bumps its generation; a dropped or stale handle is ignored |
| `sink(feed, tasks.redraw()) -> Option<FrameSink>` | the feed as a task holds it; `None` for a dropped or stale handle |

A `std::ui::frame::Frame` is `pattern { Uyvy(Uyvy) }`, and a
`std::ui::uyvy::Uyvy` is `struct { pixels: Slice<u8>, width, height,
stride, mirrored }`: rows of `stride` bytes, each pair of pixels the four
bytes U Y0 V Y1. `show` refuses a side of 0 or past 4096, a `stride` that is
not a multiple of 4, past 16384 or less than `width * 2`, and fewer than
`stride * height` bytes. It copies exactly `stride * height` of them, so
the borrow ends with the call and is never kept across the update into the
draw. The copy goes into the feed's back buffer, one of two `Vec<u8>` it
keeps and reuses, which then becomes the newest with a serial one past the
last; a serial of 0 is a buffer never shown. `std::ui::feeds::Feeds` is that store, with no GL
and no JNI; `Lives` keeps one and the three calls above are its `open`,
`show` and `close`.

A video belongs to the task that receives or decodes it, and that task shows
its frames itself: a `std::ui::frame_sink::FrameSink`, made from the feed and
given to the task when it is spawned, has `show(frame) -> bool`, which
refuses what `Lives::show` refuses, copies the frame into a buffer of the
sink's own and asks for a frame by the `Redraw` it was made with. The next
draw moves that buffer into the feed as its newest, so only the newest of
several shown between two draws is drawn, and the buffer it replaced goes
back to the sink to fill. No message is sent, `update` does not run and the
view is not built again: a frame of video costs its copy, its upload and the
draw. `tests/ui_frame_sink.evg` is the store and the sink with no GL.

`Node::frames(feed, fit)` places the newest frame as `Node::picture` does,
by its `width` and `height`, and animates, so the page draws every frame
while one is on it. The display list cannot ask the app, so before each
draw the session gives the stage `Feeds::sizes()`, each shown feed's size,
as `DisplayList::sizes`; a change marks the stage changed, so the view is
asked again and the page laid out anew. A feed with no frame
yet, dropped or stale has no size and draws nothing. The display list keeps
each drawn feed's handle in `DisplayList::frames`, and a draw's texture is
`Frames(n)`.

The renderer gets the `Feeds` beside the display list's handles and keeps
a `Plane` per feed: a `GL_TEXTURE_2D` of `GL_RGBA` texels, `stride / 4`
wide and `height` tall, so each texel is one U Y0 V Y1 pair, with
`GL_NEAREST` and `GL_CLAMP_TO_EDGE`. A draw uploads the newest buffer with
`glTexImage2D` only when its serial is not the one uploaded last, so two
shows before a draw upload once and a frame with none uploads nothing. A
plane a frame does not draw is deleted at that frame's sweep, and a new
context starts with none. The third program,
`FRAMES_FRAGMENT_SHADER` (and its masked copy, each linked at its first
use), is `FeedGl`'s in the CarUI launcher: `x = (mirrored ? 1 - u : u) *
shown`, where `u_shown` is `width * 2 / stride` and crops the padding past
`width`; `p = x * pairs`; the pair fetched at the centre of texel
`floor(p)`, so the texel and the parity always agree; Y0 when
`fract(p) < 0.5`, else Y1;
then BT.601 limited range, `y = 1.164 (Y - 16/255)`, `R = y + 1.596 (V -
0.5)`, `G = y - 0.392 (U - 0.5) - 0.813 (V - 0.5)`, `B = y + 2.017 (U -
0.5)`, clamped, opaque. Mirroring flips the whole frame before a fit
crops it, so a cover stays centred. The rounding, clip, colour and masks
are the first program's. `x * pairs` wants `highp`: under `mediump` a wide
frame may take the wrong luma of a pair. The software renderer does the
same per pixel, which is how it is tested: that checks the formula, the
parity, the crop, the mirror and the fit, but not the GLSL itself or GL's
choice of nearest texel. The web and iOS draw nothing.

`Frame::Rgbx(Rgbx)` is a decoded video's picture: the same fields, each
pixel four bytes, red, green, blue and one that is ignored, so it is drawn
opaque. `show` refuses it as a UYVY frame but for a row of `width * 4`. Its
`Plane` is `width` texels of `stride / 4` wide, uploaded the same way but
sampled `GL_LINEAR`, so a scaled video is smooth; the frames program takes
the texel as it is when `u_rgba` is 1 (`u_shown` is then `width * 4 /
stride`), and the software renderer samples the nearest pixel. A shot keeps
its `Packing`, `Uyvy` or `Rgbx`, beside its bytes.

Later: zero copy from an owned mapped region, so a camera's buffer is
uploaded without the copy, and an `Nv12` variant of `Frame`.

Tests: `tests/ui_feeds.evg` opens a feed, shows frames into it (a copy:
the bytes changed after a show do not reach it; the two buffers alternate
and keep their capacity), refuses short, empty, unaligned, too narrow and
too wide frames, a stride past 16384, a height past 4096 and a dropped,
stale or forged handle, and opens a slot again with a new generation. `examples/ui_native/feeds/` draws a 4 by 2
frame in a stride of 12 (black, white, red, red over green, green, blue,
blue, with bright padding past the width) through the software renderer,
filling, mirrored, contained, and covering mirrored (the middle two pixels
of each row, swapped), each pixel within 3 of its colour, and
nothing for a feed never shown or dropped. The stand-in's trace
(`examples/android_ui/expected`, from `-- tap Lights`) has the frames
between the live picture and the box under the fade: the 3 by 2 upload,
the masked frames program with `u_pairs` 3 and `u_shown` 8/12, one upload
for two shows, an upload on the new context, and nothing after the drop.

### What the GPU gets

`Batch` is `vertices: Vec<Vertex>`, `indices: Vec<u16>` (two triangles a
quad) and `draws: Vec<Draw>`. A `Draw` is a texture (`Atlas`,
`Picture(n)`, `Live(n)`, `Frames(n)`, or a layer's markers and composite, Masked by a
node), a scissor rectangle (whole pixels, as the clips are snapped;
the renderer takes the whole pixels it touches, floor of the left and top
and ceiling of the right and bottom, each edge on its own), `base` (the
first vertex, where the attribute pointers start, so a draw never needs
more than 65536 vertices), `first` index, `count` and `masks`, the masks it
is drawn under (Masks). A `Vertex` is 40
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
current draw; the backend copies the rectangle's pixels into a render
target from the pool (Render targets),
runs a horizontal then a vertical pass of a 9-tap Gaussian (radius above 4
downsamples by 2 first) and draws the result back as an image quad. The
software backend would do the same two passes over the RGBA buffer.

### Text

`std::font::Font::parse(file)` reads a TrueType font: `cmap` formats 4
and 12, `hmtx`, `loca`, `glyf` (simple and compound glyphs, with offsets
and scales) and the format 0 `kern` table, a `Result<Font, FontError>`:
a file it refuses says which table refused and why (`no cmap table`, `head
is 40 bytes, shorter than 54`, `CFF charstring type 3 is not 2`), printed
by `{error}`. A `kern`, `fvar`, `avar` or `gvar` table that does not read is
left out, not refused: the font still draws, unkerned or at its default. Every read of the file is checked or proven against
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
copied once into an `Rc<Vec<u16>>`, so `advance` reads no `Part`.
`varied`, `featured` and `clone` share the file and the advances through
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
again (strokes and fills are first evicted alone, see Paths). Glyphs and
icons share the cubic's point formula, `std::font::cubic`, but not its loop:
an icon is parsed into a `Path` and flattened by the paths' flattener with a
cubic always 12 points, fed to its fill or stroke polygon (see Paths), while
a glyph's is cut by its bend and drawn line by line into the cells.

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

### Selectable text

`node.selectable(colour)` makes every text inside the node selectable as
one passage, in the tree's order, so a paragraph is a selectable `column`
of one-line texts:

```evg
Node<Message>::column(Line::start(2.0), lines).selectable(Colour::SELECTION)
```

The selection is the stage's, not the app's: it is not in the model, needs
no message and every backend has it (`std::ui::native::selector`). It is two
carets, the press's and the pointer's, each a text's box and a character
boundary in it, found from the glyph positions layout already has: the
text whose line is nearest the pointer (vertically, then across), and the
boundary nearest it (a character's middle decides).

- **The press.** A press inside a selectable takes the pointer when nothing
  drawn later is under it: the selectable is compared with the topmost
  target `Layout::under` gives, and the later in the tree's order wins, the
  selectable on a tie. So a button inside a paragraph clicks, and a drag
  across text inside an `on_drag` row selects and never drags. While it
  selects, the pointer is the selection's alone: no click, hold or drag.
- **Clicks.** A second press within 500 ms and `SLOP` of the first selects
  the word under it (a run of letters, digits, `_` and non-ASCII, or of
  spaces, or of other marks), a third or later the whole text. Dragging
  after a double or triple press keeps that selection.
- **Clearing.** A release that selected nothing, a press anywhere else and
  `stage.unselect()` (Escape on the desktops) clear it. When the view is
  asked again the selection stays while its selectable and texts are at the
  same places in the tree, each caret held to its text's length; otherwise
  it goes.
- **Drawing.** Each selected text gets a fill of the colour behind its
  glyphs, from its first selected character's left edge to its last's
  right, a line high, drawn by the batch like any fill (scaled and snapped
  to device pixels). A move while selecting only records the point and
  `Stage::answer` says a frame is wanted; the frame turns the last point
  into a caret, so a burst of motion events costs one search. A selection
  change keeps the view, the layout and the display list's glyphs; the
  commands are rebuilt, and the batch skips each text whose ink (the tiles
  it covered when last batched in full) misses the area drawn.
  `Stage::repaint(width, height, scale)` is `frame` for a software
  backend: it gives the device-pixel area to draw again (after a layout
  at the same size and scale, the bounds of the triangles between the
  longest run alike at the start and at the end of the old and new full
  batches, or the whole screen when either holds a picture, mask or
  layer or the atlas repacked its tiles between them; after a resize the
  whole screen; else the old and new highlights of the lines whose
  highlight changed; `None` for no change) and batches only that area, so
  X11 and Wayland wipe and render that area of the kept image and send
  just it (`ShmPutImage` of the area, `damage_buffer` of what each buffer
  lacks). A drag across 2000 lines of a 1280x720 window costs about 5M
  instructions a frame instead of 290M (0.7 ms instead of 46). A click on
  the Wayland counter at 3840x2160 device pixels repaints the count's few
  hundred pixels: 0.3 ms from the click to the commit instead of 30 to 140.
- **Copying.** `stage.copied()` is the selected text, the pieces of each
  text joined by a line feed, or `None` for no or an empty selection.
  X11 and Wayland put it on the system clipboard (X11, Wayland, below). The
  others draw the selection and keep it to themselves: the web would hand
  `copied()` to `navigator.clipboard.writeText` from a `keydown` for
  Control-C or Command-C through one more import; Android to
  `ClipboardManager.setPrimaryClip` through JNI, from a long press, as
  touch selection there begins; iOS to `UIPasteboard.generalPasteboard`'s
  `string` through `objc`, from an edit menu.

`tests/ui_selection.evg` drags within a line, backwards across lines and
past a line's end, clicks, double and triple clicks, a slow second click,
a two-byte letter, a click on a handler inside, a click away, a selectable
inside an `on_drag` row, the view changing under the selection and taking
it away, and a scale of 2. `tests/ui_selection_damage.evg` drags across
lines at a scale of 1.5 and checks after every frame that the repainted
areas leave the same pixels as a full frame. `examples/wayland/paced.py`
paces frame callbacks at 60 Hz like a compositor and checks that a click
on an idle counter is committed within 5 ms, that its frames match a full
repaint, and that an `on_frame` page commits once per callback.

### Cost

Instructions on x86_64 (`perf_event_open`, user space) for one frame of
the dashboard animated by `on_frame` (its speed climbing by a `Tween`): 510
nodes, 218 placed boxes, 669 glyphs, 224 quads, 3 draws. Each step is the
difference between 1200 frames and 200, per frame; before is the same
dashboard written with the `Style` node this replaced (210 nodes and boxes).
The app builds `Node<Message>` directly; the second pair of columns is the
same frame in a harness that `map`s the whole page into its own message
type every frame, as `frame/` does.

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
a handler, and the update walks only the subtrees that animate.

| | instructions |
|---|---:|
| rasterizing 100 glyphs at 32px, read out of the cells | 3.48M |

`examples/ui_native/frame/` times an animated frame end to end: the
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
    run(fn(environment: &mut Environment, tasks: Tasks<Chore>, java: &const Java) -> Running {
        faced(environment);
        started(Dashboard { chosen: 1, climate: Climate { degrees: 21 }, speed: 88 }, tasks, java)
    });
}
```

`std::ui::android::run::run(start)` is the whole of `main`: Android enters
through C entries (`doc/ARCHITECTURE.md`, "A shared object"), so there is no
loop of ours. `platform::serve::serve` owns the entries: it installs the activity's
callbacks, keeps each native handle in a slot of its record and calls the
`Session` (a `platform::guest::Guest`) with each event.
`start` runs once, when the activity is made; `M`, `A` and the tasks' `W`
are told by its type. The web's `run` (How it runs on the web) holds the same `Stage` in a
`Screen`. Three layers:

| | |
|---|---|
| `std::ui::native::stage::Stage<M, A>` | platform-free: the app, its `Faces`, its page, `Layout`, `DisplayList`, `Batch`, `Glyphs`. `frame(width, height, platform)` takes the size in device pixels and the platform's scale, asks `App::scale` for the one used, rebuilds only when the model changed (`view()` again) or the size or scale did (layout again), and says whether it did; `press(pointer, x, y, at)` gives `Layout::under` to its `Gestures`, and `move` and `lift` go to them, each position divided by the scale; `answer` hands what they told to `App::update` |
| `std::ui::gles::renderer::Renderer` | GLES2: links the shader pair, binds attributes 0 to 4, one vertex and one index buffer streamed each frame, the atlas a `GL_ALPHA` texture uploaded whole when made and then only `take_dirty()`'s rows, a scissor and a `glDrawElements` per `Draw`, premultiplied blending. A picture's draw binds its texture, uploaded on its first draw (see Pictures) |
| `std::ui::android` | `Launch` (what is made when the activity is), `Session` (EGL surface and context, content rectangle, the events it is given), `Drawing` (what lives and dies with a GL context) |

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

**Tasks.** What an app does beside its page, a socket, a timer, a child's
pipe, a download, is a future it starts on the `std::ui::tasks::Tasks<W>`
that `start` is given and the app keeps in its model. `W` is the one type of
future the app runs, named in `start`'s signature, and `W::Out` is the app's
message; an app with none writes `Tasks<Pending<M>>` (`std::async::pending`).

| `Tasks<W>` | |
|---|---|
| `spawn(future) -> Job` | starts `future`: first polled once the update that started it is over, on the thread that draws, and then only when what it waits on is ready. Its value is the message of one more update |
| `cancel(job)` | drops the task where it waits, after the update that asked, and all it owns with it: a `Stream` closes its socket, a `Pipe` its descriptor, a `Receiver` hangs up. It gives no message; a job already done is left alone |
| `messages() -> Sender<W::Out>` | for a task to keep (`std::async::channel`): each `send` is an update, in the order sent, while the task goes on |
| `redraw() -> Redraw` | for a task to keep: `ask()` has the next frame drawn with no update, for a task that put new pixels where the page already shows them |
| `clone()` | another hold on the same tasks |

A task owns what it works on, so what is not `Clone`, a socket, a reader, a
decoder, lives in a task and never in a message. The app talks to a task
through a `std::async::channel` of its own: it keeps the `Sender`, the task
is started with the `Receiver`, which is a future of the next value, and a
`send` from `update` wakes the task with no descriptor and no system call.
Several kinds of task are one type by `std::async::work::Work`:

```evg
type Chore = Work([("tick", returnof(tick)), ("remote", returnof(remote))]);

let ticking = tasks.spawn(Chore::Tick(tick()));
tasks.spawn(Chore::Remote(remote(input, tasks.messages())));
```

On Android `start` is also given a `std::ui::android::java::Java`, the
activity's `vm`, the `env` of the thread that draws and the `activity`
object, for JNI to set up as the app is made; a task that needs JNI later
keeps the `Vm` and calls `vm.with(..)`. Java reaches the app only through a
descriptor a task reads, a `std::epoll::pipe::Pipe`, never by calling into
Evergreen. What `start` set up is undone by the app's `Drop`: when the
activity is destroyed every task still running is dropped where it waits,
each closing what it owns, and then the app is.

The tasks run in a `std::epoll::driven::Driven`: an `Executor` over an
`Epoll` with a timer descriptor kept armed for its earliest deadline, so the
whole of it is one descriptor on the main thread's looper
(`ALooper_addFd`); its entry wakes the session, which polls only what woke
and never waits. After every update and every wake the session starts and
stops what the app ordered, runs what is ready, and gives the app each
message. A frame is asked for only when an update ran or a task asked by
its `Redraw`: a wake that ends in no message, a socket's bytes that did not
finish a line, costs a poll and no frame. On the web the same `Tasks` run on
the page's `Browser` reactor.
`examples/android_ui/live/live.evg` ticks a gauge with `sleep`, a task each
tick started from `update`, and reads a tab from stdin in a task over a
`Pipe` that ends when stdin does; a swipe left chooses the next tab
and a hold cancels the tick and stops the gauge, whose speed then falls to 0 in 300 ms by `on_frame`
and a `Tween`. The stand-in's vsyncs are 100 ms apart, so the fall is four
frames, and the vsync after it finds no frame asked for. A hold after the
stop puts an `every` of 100 ms on the page that counts two ticks and leaves.

**Touch.** The input queue is attached to the main thread's looper, so events
arrive through an entry, not by polling; `preDispatch` first, every event
finished. `DOWN`, `MOVE`, `UP`, `CANCEL`, and `POINTER_DOWN` and `POINTER_UP`
go to the stage's `Gestures` (Gestures, above) by pointer id
(`AMotionEvent_getPointerId`), with the position of the action's index
(`getAction() >> 8 & 0xff`) for a down or an up, and of every pointer for
a move (`AMotionEvent_getPointerCount`). A second finger counts as one only
for the press of the first; a touch target takes each finger on it. The
platform's `input::pointers`, `input::pointer` and `input::x` and `y` check
the index against the count, so a stale index is no pointer; like
`input::action`, they are for motion events only, and the session checks
`input::kind(event) == input::MOTION` before any of them. A hold's alarm is
set for whichever finger's press is the first press, also a second finger
beside a touch. A hold's
deadline is an alarm in the `Driven` timer (`Driven::alarm`), and the session
asks the recogniser for it whenever that wakes it. So is the earliest due
`every`: natively the stage keeps a `std::ui::native::ticks::Ticks`, found
again in the tree's order whenever the page is rebuilt (an `every` keeps its
due time while its place and period stay), and `Stage::timed(now)` tells each
due one once and moves it on by whole periods from its last due time, so a
clock does not creep and a late wake tells it once. X11 and Wayland wait for
`Stage::wake()`, the earlier of a hold and a tick, and iOS's display link
asks every frame. With no `every` on the page nothing is armed. A drag's moves are kept
until the frame, which sends the latest. A lost window or input queue cancels
a drag. No scroll, fling, pressed state, keys or IME.

**Font.** Read at start from `/system/fonts/RobotoStatic-Regular.ttf`, then
`Roboto-Regular.ttf` (the variable one: its default outlines are `glyf`),
`NotoSans-Regular.ttf`, `DroidSans.ttf`; the first that `Font::parse`
accepts, owned by the `Font` in the session and freed with it. None
bundled; with none the app logs `no font: ` and the last path's refusal
(`… does not parse: no cmap table`) and draws nothing.
That is the platform font of Faces; the app's own faces it adds to the
environment, `start`'s or `update`'s, reading them with
`environment.read(name)` from the APK's assets. `run` asks `start`, makes
the session, then attaches to the Java VM once and calls `created`; with no
VM it logs `no Java VM` and `created` is not called.

`std::ui::android::asset::read(env, activity, name) -> Result<String,
Thrown>` reads a file of the APK's `assets/` through JNI, for `created`:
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

`examples/android_ui/live/live.evg` reads `Inter-Bold.ttf` (the gauges' `Inter
700`) and `Inter-Regular.ttf` from its assets in `start` and logs any that
fails with its reason: `no asset Inter-Regular.ttf: the platform gives no file of that name`. The APK
bundles neither, so on a device both are logged and the gauges are drawn in
the platform font.

**Units.** Layout is in `dp`: the scale is the configuration's density
(`AConfiguration_new`, `fromAssetManager` with the activity's asset manager,
`getDensity`, `delete`) over 160, read once when the activity is made, and
1 when there is no asset manager or the density is `DEFAULT`, `ANY` or
`NONE` (Density). The stand-in gives density 160, so its GL calls are those
of device pixels.

```sh
./examples/android_ui/check.sh build/stage2      # the stand-in for Android under qemu: GL calls of frames, taps, a drag, a rotation, a window lost and back, a hold and the fall it animates, swipes, a second finger and cancels
./examples/android_ui/apk.sh build/stage2        # build/android_ui/apk/evergreen.apk, arm64-v8a
./examples/android_ui/emulator.sh build/stage2 emulator-5582
```

`check.sh` records every GL and EGL call with a checksum of the bytes it is
handed and compares the text; the font there is Liberation Sans, served as
`/system/fonts/DroidSans.ttf` by `qemu -L`, so the first three paths are
seen to fail. `host.c` also stands in for the asset manager, serving that
same file as `Inter-Bold.ttf` and nothing for any other name and logging
each `AAssetManager_open` and `AAsset_close`, and for the Java VM: enough
JNI for `asset::read` of the pictures, logging each `open`, `readAllBytes`
and `close`. On the x86_64 emulator (Android 13, SwiftShader GLES) the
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

### Wayland

`examples/wayland` is the counter as a Linux desktop window, all Evergreen
and no libwayland, drawn on the GPU when it can (below) and otherwise as
`std::ui::wayland::run::run(title, start)` draws: that connects
to `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY`, speaks the wire protocol
(`std::wayland`, one type per interface) and loops until the window closes,
Control-Q is pressed, or Escape with nothing selected. The platform font is
`system_font()`'s, asked by `run`, or `run` ends with `NoFont`; it is
`std::ui::desktop_font::desktop_font::desktop_font()`, which X11 shares: the
families fontconfig's files prefer for sans-serif (`/etc/fonts/conf.d` by
name with the user's `fontconfig/fonts.conf` and `conf.d` at `50-user`,
then `local.conf`; only `<alias>` with `<prefer>`, comments dropped, a
malformed file read as far as it makes sense), then Liberation, DejaVu,
Noto and Adwaita Sans, are matched by file name (`NotoSans-Regular.ttf`
is Noto Sans) against the `.ttf` and `.otf` files in the XDG font folders
(`$XDG_DATA_HOME/fonts`, `~/.fonts`, `fonts` under `$XDG_DATA_DIRS`, 6
folders deep and 20000 entries at most); failing those, the plain sans
with the shortest name, then the old fixed paths. On a desktop whose
`fc-match sans-serif` is FreeSans it reads FreeSans, in about 1 ms;
`examples/wayland/fonts.evg` checks the order on a made-up tree.

| | |
|---|---|
| Window | `xdg_wm_base` → `xdg_surface` → `xdg_toplevel`, server-side decorations when offered; the size the compositor configures, 800×480 when it leaves it to us |
| Pixels | `software::render` into an RGBA `Image`, copied into one of two `wl_shm` XRGB buffers in a sealed memfd (`std::mem::shared_memory`), the memfd passed with `SCM_RIGHTS`; a buffer is reused only after `wl_buffer.release` |
| Frames | a frame is drawn after a change, and the next only when the compositor's frame callback is done, so an idle window does nothing and an `on_frame` page runs at its pace |
| Input | `wl_pointer` left button and motion, and `wl_touch`, go to `Stage::press`, `move`, `lift` in buffer pixels; a hold's or an `every`'s deadline is the wait's timeout. Escape clears a selection, or closes when there is none; Control-Q closes. The cursor is the compositor's arrow (`wp_cursor_shape_v1`) |
| Keys | the seat's keymap (`xkb_v1`, read from its descriptor, at most 1 MB) is read only for the keys whose first symbol is `c`, `q` and `Escape` (`std::wayland::keymap`), from its `xkb_keycodes` names and aliases and the first level of group 1 of its `xkb_symbols` keys; a symbol it does not find keeps the evdev key of a US keyboard (`KEY_C`, `KEY_Q`, `KEY_ESC`). Control is bit 2 of `wl_keyboard.modifiers` (depressed or latched), as xkbcommon puts the eight real modifiers first in every keymap |
| Copying | Control-C makes a `wl_data_source` offering `text/plain;charset=utf-8` and `text/plain` with `stage.copied()` and sets it as the seat's selection with the key's serial; each `send` for one of those writes the text into the descriptor it carries, without blocking (the rest when epoll says it may write, at most 8 at once) and with `SIGPIPE` ignored so a reader that leaves early is an error, not death; any other type's descriptor is closed unwritten. `cancelled` destroys the source; the offers the compositor makes are destroyed unread (no paste) |
| Scale | the largest `wl_output` scale among the outputs the surface is on is the buffer scale and the platform scale given to `App::scale` |

The compositor is another process: every message is length-checked, a size
below 8, not a multiple of 4 or above 4096 ends the connection, and a short
or lying argument makes that message `Malformed` (`examples/wayland/wire.evg`).
A data offer naming an id outside the compositor's range (below `0xFF000000`)
is ignored, never destroyed, so the compositor cannot make the client destroy
one of its own objects. `tests/wayland_keymap.evg` reads a Dvorak keymap
(an alias, a `symbols[Group1]=` key, comments), cuts it at every byte,
overwrites it and feeds noise; nothing panics, and what it cannot read keeps
the US keys. `examples/wayland/check.sh` runs the counter against a
stand-in compositor (`stand_in.py`): a drag across the paragraph is drawn
highlighted, Control with the qwerty `c` key does nothing under that
keymap and with its `c` key sets the selection, the stand-in pastes it
through a pipe (one already closed first, then `text/plain;charset=utf-8`,
the bytes printed, then `image/png`, refused), cancels it and sees the
source destroyed, and Escape clears the highlight and then closes.
At 1280×720 the counter renders in 4 ms a frame (2 ms of it clearing and
copying), the dashboard in 166 ms: the software renderer, not the protocol,
is the cost.

**On the GPU.** `std::ui::wayland::accelerated::run::run(title, start)` is
the same window drawn by the GLES renderer (`std::ui::gles`, Android's) with
no window system and no libwayland: it opens libEGL and libgbm with `dlopen`
(which links the program for glibc's loader, `doc/ARCHITECTURE.md`), the
first render node under `/dev/dri`, a GBM device, an EGL display of the GBM
platform and a GLES 2 context. Each window buffer is a GBM buffer object in
a layout both sides take: of the `zwp_linux_dmabuf_v1` (version 3)
modifiers the compositor lists for XRGB8888, those
`eglQueryDmaBufModifiersEXT` says the GPU draws into, the one GBM likes best
(`gbm_bo_create_with_modifiers2`), else linear, else the driver's unnamed
layout when the compositor lists `DRM_FORMAT_MOD_INVALID`. An `EGLImage` of
it (`EGL_NATIVE_PIXMAP_KHR`) backs a renderbuffer the frame is drawn into;
its planes' descriptors, offsets and strides and its modifier go to
`zwp_linux_buffer_params_v1`, and the `wl_buffer` the compositor makes is
attached with transform `flipped_180`, since GL draws bottom row first. Two
buffers are kept, each redrawn whole (`Painter::partial` is false, so the
stage builds full batches) and handed over after `glFlush`: the dmabuf's
implicit fence tells the compositor when it is done. With no libEGL,
libgbm, render node or context, no such protocol, no layout both take, or a
buffer the compositor refuses, it draws on the CPU into shared memory as
`run` does, from then on, and says why once on standard error, e.g.
`std::ui::wayland: drawing on the CPU into shared memory: the compositor
has no zwp_linux_dmabuf_v1 version 3`. A window's `Painter`
(`std::ui::wayland::painter`) is `Software` or `Accelerated`.

`Reel` (`std::ui::wayland::reel`) puts a video on any painter with no font
and no app: `show(frame)` copies a `Frame` in through `Feeds`,
`placed(width, height, fit)` builds a batch of one black fill and one quad
(`Batch::screened`), and `scene()` is what `Painter::spoiled` and
`presented` draw. `examples/wayland_gpu` uses it in `screen.evg`, a window
of its own showing 1080p frames on each frame callback.

The GPU and the CPU are compared where they meet: `examples/wayland_gpu`'s
`agree` draws its gallery (text at six sizes, solid, translucent and shaded
rounded boxes, a contained and a covered picture) at 640×480, a 1080p RGBX
frame whole and the frame scaled into 1280×800, each on the CPU and with
GLES into a linear dmabuf read back, and at least 99.9% of the pixels agree
within 8 per channel; pictures and video sampled linearly differ from the
CPU's nearest pixel where they are scaled, which the smooth frames keep
within that. `examples/wayland/check.sh` runs the counter against the
stand-in compositor in four modes: no dmabuf protocol, a protocol whose only
XRGB8888 layout no GPU makes, one that refuses the buffer (each falling back
and saying so) and one listing linear, where it reads every frame upright
from the dmabufs; the GPU modes are skipped where there is no libEGL, libgbm
or render node. `examples/wayland_gpu/check.sh` plays 60 frames on a
headless sway in a runtime directory of its own when sway is installed.
On this machine (Iris Xe, Mesa) a 1080p RGBX frame costs about 2 ms to
copy in and 5 to 8 ms to upload and draw scaled into 2560×1440, waiting for
the GPU each frame; the headless sway shows 600 such frames at its 60 Hz.

### X11

`std::ui::x11::run::run(title, start)` is the whole of `main` on an
x86_64 Linux desktop with an X server (Xorg, or Xwayland under a Wayland
compositor), and returns a `Result<(), X11Error>` (`std::x11::x11_error`, as
`std::x11`'s calls give it: no display, the server refusing or closing, a
malformed answer, an X error, no font) for `main` to turn into its `String`:

```evg
fn main() -> Result<(), String> {
    run("Evergreen counter", fn(environment: &mut Environment) -> Counter {
        Counter { count: 0 }
    }).map_error(fn(error: X11Error) -> String { "{error}" })
}
```

There is no libX11 or libxcb: `std::x11` speaks the core protocol over the
unix socket `DISPLAY` names (`:0` is `/tmp/.X11-unix/X0`; `/path:0` is that
socket), little-endian. The cookie is the `MIT-MAGIC-COOKIE-1` of
`$XAUTHORITY` (else `~/.Xauthority`) for this host's name and display, or a
wild one; with none it asks with no authorization. Everything the server
sends is decoded totally: the setup, every reply and event is length-checked
before it is read, and an answer claiming more than 16 MB ends the program
with an error rather than waiting for it (`tests/x11_wire.evg` cuts the
setup and an Xauthority file at every byte and lies about lengths).

The window is made on the screen's root visual when it is 24 or 32 bit
TrueColor with 32-bit pixels (another such visual gets its own colormap),
with `WM_PROTOCOLS` holding `WM_DELETE_WINDOW`, and `_NET_WM_NAME` and
`WM_NAME` the title in UTF-8. Frames are `software::render`'s, on black,
copied into the visual's byte order. With MIT-SHM they go through one
System V segment (`ShmPutImage`, the next frame drawn after its
`ShmCompletion`); without it, or when the server refuses the segment, by
`PutImage` in pieces under the maximum request length. The window is drawn
only when the page changed, on `Expose` and after a resize
(`ConfigureNotify`). X11's core protocol has no vsync, so a frame waits for
a steady 60 Hz tick (16.67 ms after the last); the Present extension is the
upgrade. Waiting is one `Epoll` on the socket with the tick, a hold's
or an `every`'s deadline as its patience: idle is free.

Button 1 is the one pointer of the stage's `Gestures` (press, motion,
release), as a finger is on Android; buttons 2 to 7, the wheel among them,
are ignored, as std::ui has no scroll. Control-Q (the keycodes that
`GetKeyboardMapping` maps to `q`) and the window manager's close end `run`
with `Ok`.

**Copying.** A release that leaves text selected (Selectable text) owns
`PRIMARY` with it, and Control-C (the keycodes mapped to `c`) owns
`CLIPBOARD` with `stage.copied()`, each by `SetSelectionOwner` at the
event's time; Escape (mapped to `Escape`) clears the selection.
`std::x11::clipboard::Clipboard` keeps the text of each selection it owns
until `SelectionClear` and answers every `SelectionRequest` with exactly
one `SelectionNotify` sent to the requestor: `TARGETS` (`TARGETS` and
`UTF8_STRING`) and `UTF8_STRING` are written into the asked property (the
target's name for an old client that names none) by `ChangeProperty`;
any other target, a selection it does not hold, a request naming another
owner, and text longer than one request takes (no `INCR`) are refused with
property `None`, and a request with no requestor is not answered. The
decode is the event's fixed 32 bytes (`tests/x11_wire.evg` checks each case
and cut requests). The scale is the screen's dots per inch, its pixels over its
millimetres, over 96, to the nearest quarter, from 1 to 4. The platform font
is `desktop_font()`, as under Wayland (below).

`examples/x11/check.sh` runs the counter against a stand-in server
(`stand_in.py`): the handshake with a cookie, the window and its
properties, two frames in `PutImage` pieces, a click counted, a drag
across the paragraph owning `PRIMARY`, Control-C owning `CLIPBOARD`, the
stand-in asking for its `UTF8_STRING` (the bytes printed), `TARGETS`,
`STRING` (refused) and again after taking it away (refused), Escape
clearing the highlight, a scroll ignored and Control-Q; a server refusing a client with no cookie, and one
lying about a reply's length, each end it with an error. With `DISPLAY`
set it also opens the real window and `examples/x11/poke.evg` clicks it
with `SendEvent` and closes it. `build/x11/main` is the counter.

Cost: `examples/x11/bench.evg` draws a page of 48 rounded cards of text
on a gradient at 1280 by 720 through MIT-SHM, Xwayland on this desktop:
7 fps. Medians: the stage 0.3 ms, `software::render` 140 ms, the copy
into the segment 3.8 ms, `ShmPutImage` to its completion 0.4 ms. The
software renderer, a per-pixel reference, is the whole cost.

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
   at every element, written in full: a `type` naming it would be a new type.
4. **A generic method needs its type arguments**, so a `list.each(items, fn)`
   that maps a closure over an iterator cannot be chained; lists are built
   with a `for`.
5. Two places where the checker is stricter than it needs to be are noted
   in the code's shape: a platform import handed
   a pointer out of a `Vec` forgets the `Vec`'s length (so each import has a
   two-line wrapper taking a `str`); `Option::Some(x)` promised nothing
   about `value` when `place` was written, so it builds the `Option` as a
   literal (`some` now ensures `(result as Some) == x`).
6. **The web has no text input and no accessibility tree.** Text input
   through a hidden `<input>` and an accessibility tree are planned.
