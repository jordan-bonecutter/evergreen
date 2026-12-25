export async function run(program, root, host = globalThis) {
    const svg = 'http://www.w3.org/2000/svg';
    const document = root.ownerDocument;
    const nodes = new Map([[0, root]]);
    const ids = new WeakMap([[root, 0]]);
    const timers = new Map();
    const pressed = new Map();
    const events = [];
    const decoder = new TextDecoder();
    let memory, wake, event, field, body, line = '', framing = false;
    const bytes = (at, len) => new Uint8Array(memory.buffer, at, len);
    const text = (at, len) => decoder.decode(bytes(at, len));
    const repeats = (last, id, pointerId) => last?.id === id && last.happened.type === 'pointermove' && last.happened.pointerId === pointerId;
    const deliver = (happened) => {
        const id = ids.get(happened.currentTarget);
        const { type, pointerId } = happened;
        if (type === 'pointerdown') pressed.set(pointerId, happened.target);
        if (type === 'pointerup' || type === 'pointercancel') pressed.delete(pointerId);
        if (type === 'pointermove' && repeats(events.at(-1), id, pointerId)) events.pop();
        events.push({ id, happened });
        wake?.();
    };
    const capture = (pointer) => {
        try {
            if (!root.hasPointerCapture(pointer)) root.setPointerCapture(pointer);
        } catch {}
    };
    const scale = (element, side) => {
        for (let at = element; at?.getBoundingClientRect; at = at.parentNode) {
            const drawn = at.getBoundingClientRect()[side.toLowerCase()];
            if (at[`offset${side}`] > 0 && drawn > 0) return drawn / at[`offset${side}`];
        }
        return 1;
    };
    const path = (element) => {
        const places = [];
        for (let at = element; at; at = at.parentNode) {
            if (!ids.has(at)) continue;
            const box = at.getBoundingClientRect();
            places.push(ids.get(at), box.left, box.top, scale(at, 'Width'), scale(at, 'Height'));
        }
        return places.join(' ');
    };
    const forget = (node) => {
        const id = ids.get(node);
        host.clearInterval(timers.get(id));
        timers.delete(id);
        nodes.delete(id);
        node.childNodes.forEach(forget);
    };
    const web = {
        write(fd, at, len) {
            const lines = (line + text(at, len)).split('\n');
            line = lines.pop();
            lines.forEach((whole) => (fd === 2 ? console.error : console.log)(whole));
            return len;
        },
        exit(code) {
            throw new Error(`the program exited with ${code}`);
        },
        clock: (which) => BigInt(Math.round((which === 0 ? Date.now() : performance.now()) * 1e6)),
        random(at, len) {
            crypto.getRandomValues(bytes(at, len));
            return len;
        },
        create(id, tag, len) {
            const name = text(tag, len);
            const node = name === 'svg' || name === 'path' ? document.createElementNS(svg, name) : document.createElement(name);
            nodes.set(id, node);
            ids.set(node, id);
        },
        set_text(id, at, len) {
            const node = nodes.get(id);
            if (node.firstChild?.nodeType === 3) node.firstChild.data = text(at, len);
            else node.insertBefore(document.createTextNode(text(at, len)), node.firstChild);
        },
        set_attribute(id, name, name_len, at, len) {
            const node = nodes.get(id);
            const key = text(name, name_len);
            if (node.namespaceURI === svg || !(key in node)) return node.setAttribute(key, text(at, len));
            const value = typeof node[key] === 'boolean' || text(at, len);
            if (node[key] !== value) node[key] = value;
        },
        remove_attribute(id, name, len) {
            const node = nodes.get(id);
            const key = text(name, len);
            if (key in node) node[key] = typeof node[key] === 'boolean' ? false : '';
            else node.removeAttribute(key);
        },
        insert: (parent, child, before) => nodes.get(parent).insertBefore(nodes.get(child), before === 0 ? null : nodes.get(before)),
        remove(id) {
            const node = nodes.get(id);
            pressed.forEach((target, pointer) => node.contains(target) && capture(pointer));
            node.remove();
            forget(node);
        },
        listen: (id, name, len) => nodes.get(id).addEventListener(text(name, len), deliver),
        capture,
        reveal(id) {
            const node = nodes.get(id);
            Promise.resolve().then(() => node.scrollIntoView({ block: 'start' }));
        },
        timer(id, milliseconds) {
            host.clearInterval(timers.get(id));
            timers.delete(id);
            if (milliseconds > 0) {
                timers.set(id, host.setInterval(() => nodes.get(id).dispatchEvent(new host.Event('tick')), milliseconds));
            }
        },
        frame() {
            if (framing) return;
            framing = true;
            host.requestAnimationFrame((time) => {
                framing = false;
                events.push({ id: 0, happened: { type: 'frame', now: String(Math.round(time * 1e6)) } });
                wake?.();
            });
        },
        paint(id, width, height, at, len) {
            const node = nodes.get(id);
            if (len === 0 || len !== width * height * 4 || node?.width !== width || node.height !== height) return;
            const pixels = new Uint8ClampedArray(bytes(at, len));
            node.getContext('2d')?.putImageData(new host.ImageData(pixels, width, height), 0, 0);
        },
        wait: new WebAssembly.Suspending(async () => {
            while (events.length === 0) await new Promise((resolve) => (wake = resolve));
            const next = events.shift();
            event = next.happened;
            return next.id;
        }),
        event_field(name, len) {
            const key = text(name, len);
            field = new TextEncoder().encode(String(key === 'path' ? path(event.target) : event[key] ?? event.target?.[key] ?? ''));
            return field.length;
        },
        event_read: (at, len) => bytes(at, len).set(field.subarray(0, len)),
        request: new WebAssembly.Suspending(async (at, len) => {
            try {
                const response = await host.fetch(text(at, len));
                body = new Uint8Array(await response.arrayBuffer());
                return response.status;
            } catch {
                body = new Uint8Array();
                return 0;
            }
        }),
        body_len: () => body.length,
        body_read: (at, len) => bytes(at, len).set(body.subarray(0, len)),
    };
    const { instance } = await instantiate(program, { web });
    memory = instance.exports.memory;
    return WebAssembly.promising(instance.exports._start)();
}

async function instantiate(program, imports) {
    if (!(program instanceof Response)) return WebAssembly.instantiate(program, imports);
    try {
        return await WebAssembly.instantiateStreaming(program.clone(), imports);
    } catch {
        return WebAssembly.instantiate(await program.arrayBuffer(), imports);
    }
}
