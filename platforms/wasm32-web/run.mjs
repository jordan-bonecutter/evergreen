#!/usr/bin/env -S node --no-warnings
import { readFile } from 'node:fs/promises';
import process from 'node:process';
import { pathToFileURL } from 'node:url';
import { run } from './evergreen.mjs';

const [program, script] = process.argv.slice(2);
if (!program) {
    console.error('usage: run.mjs program.wasm [script]');
    process.exit(2);
}

const say = (line) => console.log(`  ${line}`);
const quoted = (value) => JSON.stringify(String(value));
const tenth = (value) => value.toFixed(1);
const sum = (bytes) => {
    let value = 2166136261;
    for (const byte of bytes) value = Math.imul(value ^ byte, 16777619) >>> 0;
    return value | 0;
};

class Text {
    nodeType = 3;
    childNodes = [];
    #data;
    constructor(data) {
        this.#data = data;
    }
    get data() {
        return this.#data;
    }
    set data(data) {
        this.#data = data;
        say(`text ${this.parentNode.name} ${quoted(data)}`);
    }
    get html() {
        return this.#data;
    }
}

class Element {
    nodeType = 1;
    childNodes = [];
    parentNode = null;
    attributes = new Map();
    listeners = new Map();
    state = { value: '', checked: false };
    constructor(ownerDocument, tag, name) {
        Object.assign(this, { ownerDocument, tag, name });
    }
    get firstChild() {
        return this.childNodes[0] ?? null;
    }
    get value() {
        return this.state.value;
    }
    set value(value) {
        this.state.value = value;
        say(`set ${this.name} value=${quoted(value)}`);
    }
    get checked() {
        return this.state.checked;
    }
    set checked(checked) {
        this.state.checked = checked;
        say(`set ${this.name} checked=${checked}`);
    }
    setAttribute(key, value) {
        this.attributes.set(key, value);
        say(`set ${this.name} ${key}=${quoted(value)}`);
    }
    removeAttribute(key) {
        this.attributes.delete(key);
        say(`unset ${this.name} ${key}`);
    }
    detach() {
        const siblings = this.parentNode?.childNodes;
        siblings?.splice(siblings.indexOf(this), 1);
        this.parentNode = null;
    }
    scrollIntoView() {
        say(`reveal ${this.name}`);
    }
    remove() {
        say(`remove ${this.name}`);
        this.detach();
    }
    insertBefore(child, before) {
        if (child.nodeType === 3) say(`text ${this.name} ${quoted(child.data)}`);
        else say(`insert ${child.name} in ${this.name}${before ? ` before ${before.name}` : ''}`);
        child.detach?.();
        child.parentNode = this;
        this.childNodes.splice(before ? this.childNodes.indexOf(before) : this.childNodes.length, 0, child);
    }
    addEventListener(type, listener) {
        if (!this.listeners.has(type)) this.listeners.set(type, new Set());
        if (!this.listeners.get(type).has(listener)) say(`listen ${this.name} ${type}`);
        this.listeners.get(type).add(listener);
    }
    dispatchEvent(event) {
        event.target = this;
        for (let node = this; node; node = event.bubbles ? node.parentNode : null) {
            event.currentTarget = node;
            node.listeners.get(event.type)?.forEach((listener) => listener(event));
        }
    }
    get html() {
        const attributes = [...this.attributes].map(([key, value]) => ` ${key}=${quoted(value)}`).join('');
        const value = this.state.value ? ` value=${quoted(this.state.value)}` : '';
        const checked = this.state.checked ? ' checked' : '';
        const inside = this.childNodes.map((child) => child.html).join('');
        return `<${this.tag}${attributes}${value}${checked}>${inside}</${this.tag}>`;
    }
}

class Gl {
    #shaders = 0;
    #names = 20;
    #uniforms = 0;
    #made(what) {
        const name = this.#names++;
        say(`${what} 1 ${name}`);
        return { name };
    }
    getParameter(parameter) {
        say(`glGetIntegerv ${parameter}`);
        return parameter === 0x8ca6 ? null : 4096;
    }
    clearColor(red, green, blue, alpha) {
        say(`glClearColor ${tenth(red)} ${tenth(green)} ${tenth(blue)} ${tenth(alpha)}`);
    }
    clear = (buffers) => say(`glClear ${buffers}`);
    enable = (capability) => say(`glEnable ${capability}`);
    disable = (capability) => say(`glDisable ${capability}`);
    blendFunc = (source, target) => say(`glBlendFunc ${source} ${target}`);
    viewport = (x, y, width, height) => say(`glViewport ${x} ${y} ${width} ${height}`);
    scissor = (x, y, width, height) => say(`glScissor ${x} ${y} ${width} ${height}`);
    createShader(kind) {
        say(`glCreateShader ${kind}`);
        return { name: ++this.#shaders };
    }
    shaderSource(shader, text) {
        const bytes = new TextEncoder().encode(text);
        say(`glShaderSource ${shader.name} 1 ${bytes.length} ${sum(bytes)}`);
    }
    compileShader = (shader) => say(`glCompileShader ${shader.name}`);
    getShaderParameter(shader, parameter) {
        say(`glGetShaderiv ${shader.name} ${parameter}`);
        return !process.env.NO_SHADERS;
    }
    createProgram() {
        say('glCreateProgram');
        return { name: 10 };
    }
    attachShader = (program, shader) => say(`glAttachShader ${program.name} ${shader.name}`);
    bindAttribLocation = (program, index, name) => say(`glBindAttribLocation ${program.name} ${index} ${name}`);
    linkProgram = (program) => say(`glLinkProgram ${program.name}`);
    getProgramParameter(program, parameter) {
        say(`glGetProgramiv ${program.name} ${parameter}`);
        return true;
    }
    useProgram = (program) => say(`glUseProgram ${program.name}`);
    getUniformLocation(program, name) {
        say(`glGetUniformLocation ${program.name} ${name}`);
        return { name: this.#uniforms++ };
    }
    uniform1i = (location, value) => say(`glUniform1i ${location.name} ${value}`);
    uniform1f = (location, value) => say(`glUniform1f ${location.name} ${tenth(value)}`);
    uniform2f = (location, x, y) => say(`glUniform2f ${location.name} ${tenth(x)} ${tenth(y)}`);
    createBuffer = () => this.#made('glGenBuffers');
    bindBuffer = (target, buffer) => say(`glBindBuffer ${target} ${buffer.name}`);
    bufferData = (target, data, usage) => say(`glBufferData ${target} ${data.length} ${sum(data)} ${usage}`);
    enableVertexAttribArray = (index) => say(`glEnableVertexAttribArray ${index}`);
    vertexAttribPointer(index, size, kind, normalised, stride, offset) {
        say(`glVertexAttribPointer ${index} ${size} ${kind} ${normalised ? 1 : 0} ${stride} ${offset}`);
    }
    drawElements = (mode, count, kind, offset) => say(`glDrawElements ${mode} ${count} ${kind} ${offset}`);
    createTexture = () => this.#made('glGenTextures');
    deleteTexture = (texture) => say(`glDeleteTextures 1 ${texture.name}`);
    bindTexture = (target, texture) => say(`glBindTexture ${target} ${texture.name}`);
    texParameteri = (target, parameter, value) => say(`glTexParameteri ${target} ${parameter} ${value}`);
    pixelStorei = (parameter, value) => say(`glPixelStorei ${parameter} ${value}`);
    texImage2D(target, level, inner, width, height, border, format, kind, pixels) {
        const bytes = pixels?.subarray(0, width * height * (format === 0x1908 ? 4 : 1));
        say(`glTexImage2D ${target} ${level} ${inner} ${width} ${height} ${border} ${format} ${kind} ${bytes ? sum(bytes) : 'empty'}`);
    }
    texSubImage2D(target, level, x, y, width, height, format, kind, pixels) {
        const bytes = pixels.subarray(0, width * height);
        say(`glTexSubImage2D ${target} ${level} ${x} ${y} ${width} ${height} ${format} ${kind} ${sum(bytes)}`);
    }
    createFramebuffer = () => this.#made('glGenFramebuffers');
    deleteFramebuffer = (framebuffer) => say(`glDeleteFramebuffers 1 ${framebuffer.name}`);
    bindFramebuffer = (target, framebuffer) => say(`glBindFramebuffer ${target} ${framebuffer?.name ?? 0}`);
    framebufferTexture2D(target, attachment, kind, texture, level) {
        say(`glFramebufferTexture2D ${target} ${attachment} ${kind} ${texture.name} ${level}`);
    }
    checkFramebufferStatus(target) {
        say(`glCheckFramebufferStatus ${target}`);
        return 0x8cd5;
    }
    activeTexture = (unit) => say(`glActiveTexture ${unit}`);
    readPixels = (x, y, width, height, format, kind, pixels) => say(`glReadPixels ${x} ${y} ${width} ${height} ${format} ${kind} ${pixels.length}`);
}

class Canvas extends Element {
    box = { width: 800, height: 480 };
    width = 300;
    height = 150;
    getContext(kind) {
        say(`context ${kind}`);
        return kind === 'webgl2' && !process.env.NO_WEBGL ? new Gl() : null;
    }
    getBoundingClientRect() {
        return { left: 0, top: 0, ...this.box };
    }
    setPointerCapture(pointer) {
        say(`capture ${pointer}`);
    }
}

const elements = [];
const document = {
    createElement(tag) {
        const element = new (tag === 'canvas' ? Canvas : Element)(document, tag, `${tag}#${elements.length}`);
        elements.push(element);
        say(`create ${element.name}`);
        return element;
    },
    createTextNode: (data) => new Text(data),
};
const root = new Element(document, 'main', 'main#0');
elements.push(root);

const fetches = [];
const streams = [];
const streamed = (bytes) => {
    const stream = { bytes, at: 0, reads: [] };
    streams.push(stream);
    return {
        ok: true,
        status: 200,
        headers: new Headers({ 'content-length': String(bytes.length) }),
        arrayBuffer: async () => bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length),
        body: { getReader: () => ({ read: () => new Promise((resolve) => stream.reads.push(resolve)), cancel: async () => {} }) },
    };
};
const intervals = new Map();
const frames = [];
const watched = [];
const resized = () => watched.forEach(([seen, canvas]) => {
    const { width, height } = canvas.box;
    const device = { inlineSize: width * host.devicePixelRatio, blockSize: height * host.devicePixelRatio };
    seen([{ contentRect: { width, height }, devicePixelContentBoxSize: [device] }]);
});
const summer = (milliseconds) => {
    const month = new globalThis.Date(milliseconds).getUTCMonth();
    return month >= 3 && month <= 8;
};
const host = {
    devicePixelRatio: 1,
    Intl: {
        DateTimeFormat: class {
            resolvedOptions() {
                return { timeZone: process.env.FAKE_ZONE ?? 'UTC' };
            }
        },
    },
    Date: class {
        constructor(milliseconds) {
            this.milliseconds = milliseconds;
        }
        getTimezoneOffset() {
            return Number(process.env.FAKE_OFFSET ?? 0) - (summer(this.milliseconds) ? 60 : 0);
        }
    },
    fetch(path) {
        const found = readFile(new URL(process.env.NO_FILES ? 'missing' : path, pathToFileURL(program))).then(
            (bytes) => streamed(bytes),
            () => new Response(null, { status: 404 }),
        );
        fetches.push(found);
        return found;
    },
    ResizeObserver: class {
        constructor(seen) {
            this.seen = seen;
        }
        observe(canvas) {
            watched.push([this.seen, canvas]);
            setImmediate(resized);
        }
    },
    setInterval(tick, milliseconds) {
        intervals.set(tick, milliseconds);
        say(`timer every ${milliseconds}ms`);
        return tick;
    },
    requestAnimationFrame(callback) {
        frames.push(callback);
        say('frame asked');
    },
    clearInterval(tick) {
        if (intervals.delete(tick)) say('timer off');
    },
};

const settled = () => new Promise((resolve) => setImmediate(resolve));
const canvas = () => elements.find((element) => element instanceof Canvas);
const pointer = (type) => (place) => {
    const [x, y, id] = place.split(' ');
    canvas().dispatchEvent({ type, pointerId: Number(id || 1), button: type === 'pointermove' ? -1 : 0, clientX: Number(x), clientY: Number(y) });
};
const acts = {
    click: (element, detail) => element.dispatchEvent({ type: 'click', bubbles: true, ...(detail && { detail: Number(detail) }) }),
    input(element, value) {
        element.state.value = value;
        element.dispatchEvent({ type: 'input', bubbles: true });
    },
    change(element) {
        element.state.checked = !element.state.checked;
        element.dispatchEvent({ type: 'change', bubbles: true });
    },
    keydown: (element, key) => element.dispatchEvent({ type: 'keydown', key, bubbles: true }),
    down: pointer('pointerdown'),
    move: pointer('pointermove'),
    up: pointer('pointerup'),
    cancel: (id) => canvas().dispatchEvent({ type: 'pointercancel', pointerId: Number(id || 1) }),
    tap(place) {
        pointer('pointerdown')(place);
        pointer('pointerup')(place);
    },
    size(place) {
        const [width, height, scale = 1] = place.split(' ').map(Number);
        canvas().box = { width, height };
        host.devicePixelRatio = scale;
        resized();
    },
    lose: () => canvas().dispatchEvent({ type: 'webglcontextlost', preventDefault: () => say('lost, kept for restoring') }),
    restore: () => canvas().dispatchEvent({ type: 'webglcontextrestored' }),
    async deliver(count) {
        await Promise.all(fetches);
        await settled();
        streams.forEach((stream) => stream.reads.splice(0).forEach((resolve) => {
            const value = stream.bytes.subarray(stream.at, stream.at + Number(count));
            stream.at += value.length;
            resolve(value.length > 0 ? { done: false, value } : { done: true });
        }));
    },
    frame: (milliseconds) => frames.splice(0).forEach((callback) => callback(Number(milliseconds))),
    pass: (_, milliseconds) => intervals.forEach((every, tick) => {
        for (let passed = every; passed <= Number(milliseconds); passed += every) tick();
    }),
};
const targeted = new Set(['click', 'input', 'change', 'keydown', 'pass']);

console.log('start');
let ended = false;
run(await readFile(program), root, host).then(
    () => (ended = true),
    (error) => {
        console.error(error.message);
        process.exit(1);
    },
);
while (!ended && root.childNodes.length === 0) await settled();
if (root.childNodes.length === 0) process.stdout.write('', () => process.exit(0));
else {
    await settled();
    console.log(root.html);
    for (const line of script ? (await readFile(script, 'utf8')).split('\n').filter(Boolean) : []) {
        const [act, ...rest] = line.split(' ');
        console.log(line);
        if (targeted.has(act)) acts[act](elements[Number(rest[0])], rest.slice(1).join(' '));
        else await acts[act](rest.join(' '));
        await settled();
    }
    console.log(root.html);
    process.stdout.write('', () => process.exit(0));
}
