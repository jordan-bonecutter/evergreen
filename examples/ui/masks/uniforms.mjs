import { readFileSync } from 'node:fs';

const lines = readFileSync(process.argv[2], 'utf8').split('\n').map((line) => line.trim());
const names = [];
const values = new Map();
let drawn = null;
const software = [];
for (const line of lines) {
    const [call, ...rest] = line.split(' ');
    if (call === 'glGetUniformLocation') {
        names.push(rest[1]);
    } else if (call === 'glUniform1f' || call === 'glUniform2f') {
        values.set(names[Number(rest[0])], rest.slice(1).map(Number));
    } else if (call === 'glDrawElements' && !drawn && values.get('u_mask_count')?.[0] === 4) {
        drawn = new Map(values);
    } else if (call === 'software') {
        for (const sample of rest) {
            const [at, red] = sample.split('=');
            const [x, y] = at.split(',').map(Number);
            software.push({ x, y, red: Number(red) });
        }
    }
}
if (!drawn || software.length === 0) {
    console.log('FAIL masks: no draw with four masks, or no software pixels');
    process.exit(1);
}
const clamp = (value) => Math.min(Math.max(value, 0), 1);
const edge = (along, width) => (width > 0 ? clamp(along / width) : 1);
const term = (x, y) => {
    let alpha = 1;
    for (let i = 0; i < drawn.get('u_mask_count')[0]; i++) {
        const [left, top] = drawn.get(`u_mask_origin[${i}]`);
        const [width, height] = drawn.get(`u_mask_size[${i}]`);
        const kind = drawn.get(`u_mask_kind[${i}]`)[0];
        const stop = (k) => drawn.get(`u_mask_stops[${i * 8 + k}]`) ?? [0, 0];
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
for (const { x, y, red } of software) {
    const wanted = Math.round(255 * term(x + 0.5, y + 0.5));
    if (Math.abs(wanted - red) > 1) {
        console.log(`FAIL masks: software gives ${red} at ${x},${y}, the GL uniforms ${wanted}`);
        process.exit(1);
    }
}
console.log(`masks ok: ${software.length} software pixels match the ${drawn.get('u_mask_count')[0]} masks the GL uniforms hold`);
