export async function run(program, root, host = globalThis) {
    const svg = 'http://www.w3.org/2000/svg';
    const document = root.ownerDocument;
    const nodes = new Map([[0, root]]);
    const ids = new WeakMap([[root, 0]]);
    const timers = new Map();
    const events = [];
    const decoder = new TextDecoder();
    const objects = new Map([[0, null]]);
    const bits = new DataView(new ArrayBuffer(4));
    let memory, wake, event, field, body, line = '', framing = false, canvas, gl, named = 0, size;
    const bytes = (at, len) => new Uint8Array(memory.buffer, at, len);
    const text = (at, len) => decoder.decode(bytes(at, len));
    const float = (word) => (bits.setInt32(0, word), bits.getFloat32(0));
    const store = (at, value) => new DataView(memory.buffer).setInt32(at, value, true);
    const freed = [];
    const downloads = new Map();
    let downloaded = 0;
    const numbers = new WeakMap();
    const name = (object) => {
        const number = freed.try_pop() ?? ++named;
        objects.set(number, object);
        numbers.set(object, number);
        return number;
    };
    const unname = (at) => {
        const number = new DataView(memory.buffer).getInt32(at, true);
        if (number === 0 || !objects.has(number)) return null;
        const object = objects.get(number);
        objects.delete(number);
        freed.push(number);
        return object;
    };
    const queue = (id, happened) => {
        const last = events.at(-1)?.happened;
        const { type, pointerId } = happened;
        if ((type === 'pointermove' || type === 'size') && last?.type === type && last.pointerId === pointerId) events.try_pop();
        events.push({ id, happened });
        wake?.();
    };
    const deliver = (happened) => queue(ids.get(happened.currentTarget), happened);
    const pointed = (happened) => {
        const box = canvas.getBoundingClientRect();
        const { type, pointerId, button } = happened;
        if (type === 'pointerdown') canvas.setPointerCapture(pointerId);
        queue(0, { type, pointerId, button, x: (happened.clientX - box.left) * canvas.width / box.width, y: (happened.clientY - box.top) * canvas.height / box.height });
    };
    const sized = ([seen]) => {
        const scale = host.devicePixelRatio ?? 1;
        const device = seen.devicePixelContentBoxSize?.[0];
        const width = Math.round(device ? device.inlineSize : seen.contentRect.width * scale);
        const height = Math.round(device ? device.blockSize : seen.contentRect.height * scale);
        if (size === `${width}x${height}@${scale}`) return;
        size = `${width}x${height}@${scale}`;
        canvas.width = width;
        canvas.height = height;
        queue(0, { type: 'size', width, height, scale });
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
            line = lines.try_pop();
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
            node.remove();
            forget(node);
        },
        listen: (id, name, len) => nodes.get(id).addEventListener(text(name, len), deliver),
        reveal(id) {
            const node = nodes.get(id);
            Promise.resolve().then(() => node.scrollIntoView({ block: 'start' }));
        },
        timer(id, milliseconds) {
            host.clearInterval(timers.get(id));
            timers.delete(id);
            if (milliseconds > 0) {
                timers.set(id, host.setInterval(() => queue(id, { type: 'tick', target: nodes.get(id) }), milliseconds));
            }
        },
        frame() {
            if (framing) return;
            framing = true;
            host.requestAnimationFrame((time) => {
                framing = false;
                queue(0, { type: 'frame', now: String(Math.round(time * 1e6)) });
            });
        },
        surface(id) {
            canvas = document.createElement('canvas');
            nodes.set(id, canvas);
            ids.set(canvas, id);
            canvas.setAttribute('style', 'display:block;width:100%;height:100%;touch-action:none;user-select:none;-webkit-user-select:none');
            gl = canvas.getContext('webgl2', { alpha: false, depth: false, stencil: false, antialias: false });
            if (!gl) return 0;
            root.insertBefore(canvas, null);
            ['pointerdown', 'pointermove', 'pointerup', 'pointercancel'].forEach((type) => canvas.addEventListener(type, pointed));
            canvas.addEventListener('webglcontextlost', (lost) => {
                lost.preventDefault();
                queue(0, { type: 'lost' });
            });
            canvas.addEventListener('webglcontextrestored', () => {
                objects.clear();
                objects.set(0, null);
                freed.length = 0;
                queue(0, { type: 'restored' });
            });
            [{ box: 'device-pixel-content-box' }, { box: 'content-box' }].forEach((box) => {
                try {
                    new host.ResizeObserver(sized).observe(canvas, box);
                } catch {}
            });
            return 1;
        },
        wait: new WebAssembly.Suspending(async () => {
            while (events.length === 0) await new Promise((resolve) => (wake = resolve));
            const next = events.shift();
            event = next.happened;
            return next.id;
        }),
        event_field(name, len) {
            const key = text(name, len);
            field = new TextEncoder().encode(String(event[key] ?? event.target?.[key] ?? ''));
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
        tz_name(at, len) {
            const name = new TextEncoder().encode(new host.Intl.DateTimeFormat().resolvedOptions().timeZone ?? '');
            bytes(at, Math.min(len, name.length)).set(name.subarray(0, len));
            return name.length;
        },
        local_offset: (seconds) => -new host.Date(Number(seconds) * 1000).getTimezoneOffset(),
        body_len: () => body.length,
        body_read: (at, len) => bytes(at, len).set(body.subarray(0, len)),
        download(at, len) {
            const id = ++downloaded;
            const held = { chunks: [], loaded: 0, total: -1, end: 0 };
            const woke = () => queue(0, { type: 'woke', source: id });
            const ended = (end) => ((held.end = end), woke());
            downloads.set(id, held);
            host.fetch(text(at, len)).then(async (response) => {
                if (!response.ok) return ended(response.status);
                const length = Number(response.headers.get('content-length') ?? NaN);
                held.total = Number.isSafeInteger(length) && length < 2 ** 31 ? length : -1;
                held.reader = response.body.getReader();
                for (let read = await held.reader.read(); !read.done; read = await held.reader.read()) {
                    held.chunks.push(read.value);
                    held.loaded += read.value.length;
                    woke();
                }
                ended(response.status);
            }).catch(() => ended(1));
            return id;
        },
        download_loaded: (id) => downloads.get(id)?.loaded ?? 0,
        download_total: (id) => downloads.get(id)?.total ?? -1,
        download_end: (id) => downloads.get(id)?.end ?? 1,
        download_read(id, at, len) {
            let into = at;
            for (const chunk of downloads.get(id)?.chunks ?? []) {
                const part = chunk.subarray(0, at + len - into);
                bytes(into, part.length).set(part);
                into += part.length;
            }
        },
        download_drop(id) {
            downloads.get(id)?.reader?.cancel().catch(() => {});
            downloads.delete(id);
        },
        glClearColor: (red, green, blue, alpha) => gl.clearColor(float(red), float(green), float(blue), float(alpha)),
        glClear: (buffers) => gl.clear(buffers),
        glEnable: (capability) => gl.enable(capability),
        glDisable: (capability) => gl.disable(capability),
        glBlendFunc: (source, target) => gl.blendFunc(source, target),
        glViewport: (x, y, width, height) => gl.viewport(x, y, width, height),
        glScissor: (x, y, width, height) => gl.scissor(x, y, width, height),
        glGetIntegerv(parameter, at) {
            const value = gl.getParameter(parameter);
            store(at, typeof value === 'number' ? value : (value && numbers.get(value)) ?? 0);
        },
        glCreateShader: (kind) => name(gl.createShader(kind)),
        glShaderSource: (shader, at, len) => gl.shaderSource(objects.get(shader), text(at, len)),
        glCompileShader: (shader) => gl.compileShader(objects.get(shader)),
        glGetShaderiv: (shader, parameter, at) => store(at, gl.getShaderParameter(objects.get(shader), parameter) ? 1 : 0),
        glCreateProgram: () => name(gl.createProgram()),
        glAttachShader: (program, shader) => gl.attachShader(objects.get(program), objects.get(shader)),
        glBindAttribLocation: (program, index, at, len) => gl.bindAttribLocation(objects.get(program), index, text(at, len)),
        glLinkProgram: (program) => gl.linkProgram(objects.get(program)),
        glGetProgramiv: (program, parameter, at) => store(at, gl.getProgramParameter(objects.get(program), parameter) ? 1 : 0),
        glUseProgram: (program) => gl.useProgram(objects.get(program)),
        glGetUniformLocation(program, at, len) {
            const location = gl.getUniformLocation(objects.get(program), text(at, len));
            return location === null ? -1 : name(location);
        },
        glUniform1i: (location, value) => gl.uniform1i(objects.get(location), value),
        glUniform1f: (location, value) => gl.uniform1f(objects.get(location), float(value)),
        glUniform2f: (location, x, y) => gl.uniform2f(objects.get(location), float(x), float(y)),
        glGenBuffers: (count, at) => store(at, name(gl.createBuffer())),
        glBindBuffer: (target, buffer) => gl.bindBuffer(target, objects.get(buffer)),
        glBufferData: (target, size, at, usage) => gl.bufferData(target, bytes(at, size), usage),
        glEnableVertexAttribArray: (index) => gl.enableVertexAttribArray(index),
        glVertexAttribPointer: (index, size, kind, normalised, stride, offset) => gl.vertexAttribPointer(index, size, kind, normalised, stride, offset),
        glDrawElements: (mode, count, kind, offset) => gl.drawElements(mode, count, kind, offset),
        glGenTextures: (count, at) => store(at, name(gl.createTexture())),
        glDeleteTextures: (count, at) => gl.deleteTexture(unname(at)),
        glBindTexture: (target, texture) => gl.bindTexture(target, objects.get(texture)),
        glTexParameteri: (target, parameter, value) => gl.texParameteri(target, parameter, value),
        glPixelStorei: (parameter, value) => gl.pixelStorei(parameter, value),
        glTexImage2D: (target, level, inner, width, height, border, format, kind, at, len) => gl.texImage2D(target, level, inner, width, height, border, format, kind, len === 0 ? null : bytes(at, len)),
        glTexSubImage2D: (target, level, x, y, width, height, format, kind, at, len) => gl.texSubImage2D(target, level, x, y, width, height, format, kind, bytes(at, len)),
        glGenFramebuffers: (count, at) => store(at, name(gl.createFramebuffer())),
        glDeleteFramebuffers: (count, at) => gl.deleteFramebuffer(unname(at)),
        glBindFramebuffer: (target, framebuffer) => gl.bindFramebuffer(target, objects.get(framebuffer)),
        glFramebufferTexture2D: (target, attachment, kind, texture, level) => gl.framebufferTexture2D(target, attachment, kind, objects.get(texture), level),
        glCheckFramebufferStatus: (target) => gl.checkFramebufferStatus(target),
        glActiveTexture: (unit) => gl.activeTexture(unit),
        glReadPixels: (x, y, width, height, format, kind, at, len) => gl.readPixels(x, y, width, height, format, kind, bytes(at, len)),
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
