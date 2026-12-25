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
    constructor(ownerDocument, tag, name, index) {
        Object.assign(this, { ownerDocument, tag, name, index });
    }
    scale = 1;
    offsetWidth = 100;
    offsetHeight = 50;
    get drawn() {
        return this.scale * (this.parentNode?.drawn ?? 1);
    }
    getBoundingClientRect() {
        return { left: this.index, top: this.index / 2, width: 100 * this.drawn, height: 50 * this.drawn };
    }
    contains(other) {
        for (let node = other; node; node = node.parentNode) if (node === this) return true;
        return false;
    }
    hasPointerCapture(pointer) {
        return captures.get(pointer) === this;
    }
    setPointerCapture(pointer) {
        captures.set(pointer, this);
        say(`capture ${pointer} on ${this.name}`);
    }
    get takesPointer() {
        const said = /pointer-events:(\w+)/.exec(this.attributes.get('style') ?? '')?.[1];
        return said ? said !== 'none' : this.parentNode?.takesPointer ?? true;
    }
    get beneath() {
        const parent = this.parentNode;
        if (!parent) return [];
        const siblings = parent.childNodes.filter((node) => node.nodeType === 1);
        const grid = /display:grid/.test(parent.attributes.get('style') ?? '');
        return [...(grid ? siblings.slice(0, siblings.indexOf(this)).reverse() : []), parent, ...parent.beneath];
    }
    get shift() {
        const [, dx = 0, dy = 0] = /translate\((-?[\d.]+)px,(-?[\d.]+)px\)/.exec(this.attributes.get('style') ?? '') ?? [];
        const above = this.parentNode?.shift ?? [0, 0];
        return [above[0] + Number(dx), above[1] + Number(dy)];
    }
    covers(x, y) {
        const box = this.getBoundingClientRect();
        const [left, top] = [box.left + this.shift[0], box.top + this.shift[1]];
        return x >= left && x < left + box.width && y >= top && y < top + box.height;
    }
    at(x, y) {
        if (/overflow:hidden/.test(this.attributes.get('style') ?? '') && !this.covers(x, y)) return null;
        for (const child of [...this.childNodes].reverse()) {
            const found = child.nodeType === 1 && child.at(x, y);
            if (found) return found;
        }
        return this.covers(x, y) ? this : null;
    }
    get hit() {
        const found = [this, ...this.beneath].find((node) => node.takesPointer) ?? this;
        if (found !== this) say(`press on ${this.name} falls to ${found.name}`);
        return found;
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

class Canvas extends Element {
    #size = { width: 300, height: 150 };
    get width() {
        return this.#size.width;
    }
    set width(width) {
        this.#size.width = Number(width);
        say(`set ${this.name} width=${this.#size.width}`);
    }
    get height() {
        return this.#size.height;
    }
    set height(height) {
        this.#size.height = Number(height);
        say(`set ${this.name} height=${this.#size.height}`);
    }
    getContext(kind) {
        const pixels = ({ data, width, height }) => [...data].map((byte) => byte.toString(16).padStart(2, '0')).join('').replace(/(.{8})/g, '$1 ').trim();
        return kind === '2d' && { putImageData: (image, x, y) => say(`paint ${this.name} ${image.width}x${image.height} at ${x},${y}: ${pixels(image)}`) };
    }
}

const elements = [];
const captures = new Map();
const document = {
    createElement(tag) {
        const element = new (tag === 'canvas' ? Canvas : Element)(document, tag, `${tag}#${elements.length}`, elements.length);
        elements.push(element);
        say(`create ${element.name}`);
        return element;
    },
    createTextNode: (data) => new Text(data),
};
const root = new Element(document, 'main', 'main#0', 0);
const outside = new Element(document, 'body', 'body#outside', -1);
elements.push(root);

const intervals = new Map();
const frames = [];
const host = {
    fetch: (path) => readFile(new URL(path, pathToFileURL(program))).then(
        (bytes) => new Response(bytes),
        () => new Response(null, { status: 404 }),
    ),
    Event: class {
        constructor(type) {
            this.type = type;
        }
    },
    ImageData: class {
        constructor(data, width, height) {
            Object.assign(this, { data, width, height });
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
const pointed = (element, type, id, fields) => {
    const pointerId = Number(id || 1);
    const target = captures.get(pointerId) ?? element.hit;
    if (type === 'pointerup' || type === 'pointercancel') captures.delete(pointerId);
    target.dispatchEvent({ type, pointerId, bubbles: true, ...fields });
};
const pointer = (type, button) => (element, place) => {
    const [x, y, id] = place.split(' ');
    pointed(element, type, id, { clientX: Number(x), clientY: Number(y), button });
};
const acts = {
    click: (element, detail) => element.hit.dispatchEvent({ type: 'click', bubbles: true, ...(detail && { detail: Number(detail) }) }),
    pointerdown: pointer('pointerdown', 0),
    pointermove: pointer('pointermove', -1),
    pointerup: pointer('pointerup', 0),
    pointercancel: (element, id) => pointed(element, 'pointercancel', id, {}),
    input(element, value) {
        element.state.value = value;
        element.dispatchEvent({ type: 'input', bubbles: true });
    },
    change(element) {
        element.state.checked = !element.state.checked;
        element.dispatchEvent({ type: 'change', bubbles: true });
    },
    keydown: (element, key) => element.dispatchEvent({ type: 'keydown', key, bubbles: true }),
    scale(element, scale) {
        element.scale = Number(scale);
    },
    tap(_, place) {
        const [x, y] = place.split(' ').map(Number);
        const found = root.at(x, y);
        say(`tap ${x} ${y} on ${found?.name ?? 'nothing'}`);
        found?.hit.dispatchEvent({ type: 'click', bubbles: true });
    },
    frame: (_, milliseconds) => frames.splice(0).forEach((callback) => callback(Number(milliseconds))),
    pass: (_, milliseconds) => intervals.forEach((every, tick) => {
        for (let passed = every; passed <= Number(milliseconds); passed += every) tick();
    }),
};

console.log('start');
run(await readFile(program), root, host).catch((error) => {
    console.error(error.message);
    process.exit(1);
});
while (root.childNodes.length === 0) await settled();
console.log(root.html);
for (const line of script ? (await readFile(script, 'utf8')).split('\n').filter(Boolean) : []) {
    const [act, target, ...rest] = line.split(' ');
    console.log(line);
    acts[act](elements[Number(target)] ?? outside, rest.join(' '));
    await settled();
}
console.log(root.html);
process.stdout.write('', () => process.exit(0));
