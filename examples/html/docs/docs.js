import { run } from './evergreen.js';

const status = document.getElementById('status');
const root = document.getElementById('app');
const begun = performance.now();
let started = false;
let complaint = '';

const say = (text) => {
    status.hidden = false;
    status.className = 'bad';
    status.firstElementChild.textContent = text;
};

const shout = console.error;
console.error = (...words) => {
    complaint = words.join(' ');
    shout(...words);
};

new MutationObserver((_, watcher) => {
    started = true;
    status.hidden = true;
    watcher.disconnect();
    console.log(`the program drew its first page ${Math.round(performance.now() - begun)} ms after the script began`);
}).observe(root, { childList: true });

try {
    if (typeof WebAssembly !== 'object') throw new Error('this browser has no WebAssembly');
    if (typeof WebAssembly.Suspending !== 'function' || typeof WebAssembly.promising !== 'function') {
        throw new Error('this browser lacks JavaScript Promise Integration (WebAssembly.Suspending), which Chrome and Edge 137 or later have');
    }
    const program = await fetch('./docs.wasm');
    if (!program.ok) throw new Error(`docs.wasm could not be fetched (status ${program.status})`);
    await run(program, root);
} catch (error) {
    const reason = complaint ? `${error.message}: ${complaint}` : error.message;
    say(started ? `The program stopped: ${reason}` : `WebAssembly could not start here: ${reason}`);
}
