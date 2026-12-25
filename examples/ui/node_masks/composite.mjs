import { readFileSync } from 'node:fs';

const lines = readFileSync(process.argv[2], 'utf8').split('\n').map((line) => line.trim());
const names = [];
const values = new Map();
const made = [];
let size = null;
let bound = 0;
let viewport = null;
let inMask = null;
let outside = null;
let composite = null;
let unit = 0;
let sampled = false;
const software = [];
for (const line of lines) {
    const [call, ...rest] = line.split(' ');
    if (call === 'glGetUniformLocation') {
        names.push(rest[1]);
    } else if (call === 'glUniform1f' || call === 'glUniform2f') {
        values.set(names[Number(rest[0])], rest.slice(1).map(Number));
    } else if (call === 'glGenFramebuffers') {
        made.push(Number(rest[1]));
    } else if (call === 'glTexImage2D' && rest.at(-1) === 'empty' && !size) {
        size = [Number(rest[3]), Number(rest[4])];
    } else if (call === 'glBindFramebuffer') {
        bound = Number(rest[1]);
    } else if (call === 'glViewport' && bound === made[1] && !inMask) {
        viewport = rest.map(Number);
    } else if (call === 'glActiveTexture') {
        unit = Number(rest[0]) - 33984;
        sampled ||= unit === 1;
    } else if (call === 'glDrawElements' && bound === made[1] && !inMask) {
        inMask = new Map(values);
    } else if (call === 'glDrawElements' && bound === 0 && sampled && !outside) {
        outside = new Map(values);
    } else if (call === 'composite') {
        composite = rest.map(Number);
    } else if (call === 'software') {
        for (const sample of rest) {
            const [at, red] = sample.split('=');
            const [x, y] = at.split(',').map(Number);
            software.push({ x, y, red: Number(red) });
        }
    }
}
if (!size || !viewport || !inMask || !outside || !composite || software.length === 0) {
    console.log('FAIL node masks: no target, mask pass, composite or software pixels');
    process.exit(1);
}
const clamp = (value) => Math.min(Math.max(value, 0), 1);
const edge = (along, width) => (width > 0 ? clamp(along / width) : 1);
const term = (uniforms, x, y) => {
    let alpha = 1;
    for (let i = 0; i < (uniforms.get('u_mask_count')?.[0] ?? 0); i++) {
        const [left, top] = uniforms.get(`u_mask_origin[${i}]`);
        const [width, height] = uniforms.get(`u_mask_size[${i}]`);
        const kind = uniforms.get(`u_mask_kind[${i}]`)[0];
        const stop = (k) => uniforms.get(`u_mask_stops[${i * 8 + k}]`) ?? [0, 0];
        const [px, py] = [x - left, y - top];
        if (kind < 0.5) {
            const [above, right] = stop(0);
            const [below, before] = stop(1);
            alpha *= Math.min(edge(py, above), edge(width - px, right), edge(height - py, below), edge(px, before));
        } else {
            const t = kind < 1.5 ? px / Math.max(width, 0.001) : py / Math.max(height, 0.001);
            let last = stop(0);
            let ramped = last[1];
            for (let k = 1; k < 8; k++) {
                const next = stop(k);
                const span = next[0] - last[0];
                ramped += (next[1] - last[1]) * (span > 0 ? clamp((t - last[0]) / span) : t < next[0] ? 0 : 1);
                last = next;
            }
            alpha *= clamp(ramped);
        }
    }
    return alpha;
};
const [left, top, right, bottom, u0, v0, u1, v1, opacity] = composite;
const [vx, vy, , vh] = viewport;
const content = 200 / 255;
for (const { x, y, red } of software) {
    const u = u0 + ((x + 0.5 - left) / (right - left)) * (u1 - u0);
    const v = v0 + ((y + 0.5 - top) / (bottom - top)) * (v1 - v0);
    const [tx, ty] = [Math.floor(u * size[0]), Math.floor(v * size[1])];
    const [across, down] = [tx - vx, vy + vh - ty - 1];
    const mask = Math.round(255 * term(inMask, across + 0.5, down + 0.5)) / 255;
    const wanted = Math.round(255 * content * mask * (opacity / 255) * term(outside, x + 0.5, y + 0.5));
    if (Math.abs(wanted - red) > 1) {
        console.log(`FAIL node masks: software gives ${red} at ${x},${y}, the GL composite ${wanted}`);
        process.exit(1);
    }
}
console.log(`node masks ok: ${software.length} software pixels match the GL composite of a ${size[0]} by ${size[1]} target`);
