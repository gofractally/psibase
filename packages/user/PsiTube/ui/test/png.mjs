// A PICTURE A BROWSER TOOK, READ: the colours at places in it, so that a walk can say what is ON THE SCREEN and not
// what the page believes is. Reads what Playwright writes: 8 bits a channel, RGB or RGBA, not interlaced.
import zlib from "node:zlib";

export const png = (file) => {
    if (file.readUInt32BE(0) !== 0x89504e47) throw new Error("not a PNG");
    let head = null;
    const data = [];
    for (let at = 8; at < file.length; ) {
        const length = file.readUInt32BE(at);
        const type = file.toString("latin1", at + 4, at + 8);
        if (type === "IHDR") head = { width: file.readUInt32BE(at + 8), height: file.readUInt32BE(at + 12), depth: file[at + 16], colour: file[at + 17], interlace: file[at + 20] };
        if (type === "IDAT") data.push(file.subarray(at + 8, at + 8 + length));
        at += 12 + length;
    }
    if (!head || head.depth !== 8 || ![2, 6].includes(head.colour) || head.interlace !== 0) throw new Error(`a PNG this does not read: ${JSON.stringify(head)}`);
    const each = head.colour === 6 ? 4 : 3;
    const row = head.width * each;
    const raw = zlib.inflateSync(Buffer.concat(data));
    const pixels = Buffer.alloc(row * head.height);
    for (let y = 0; y < head.height; y++) {
        const filter = raw[y * (row + 1)];
        for (let x = 0; x < row; x++) {
            const left = x >= each ? pixels[y * row + x - each] : 0;
            const up = y > 0 ? pixels[(y - 1) * row + x] : 0;
            const corner = x >= each && y > 0 ? pixels[(y - 1) * row + x - each] : 0;
            const guess = left + up - corner;
            const paeth = Math.abs(guess - left) <= Math.abs(guess - up) && Math.abs(guess - left) <= Math.abs(guess - corner) ? left : Math.abs(guess - up) <= Math.abs(guess - corner) ? up : corner;
            pixels[y * row + x] = raw[y * (row + 1) + 1 + x] + [0, left, up, (left + up) >> 1, paeth][filter];
        }
    }
    /** The mean colour of the 5 by 5 pixels about (x, y), each a fraction of the picture's width and height. */
    const about = (x, y) => {
        const sum = [0, 0, 0];
        const [cx, cy] = [Math.round(x * (head.width - 1)), Math.round(y * (head.height - 1))];
        let count = 0;
        for (let py = Math.max(0, cy - 2); py <= Math.min(head.height - 1, cy + 2); py++) for (let px = Math.max(0, cx - 2); px <= Math.min(head.width - 1, cx + 2); px++, count++) for (let k = 0; k < 3; k++) sum[k] += pixels[py * row + px * each + k];
        return sum.map((v) => Math.round(v / count));
    };
    return { width: head.width, height: head.height, about };
};

/** What a colour of ffmpeg's test pattern is called (its bars), or "?" */
export const bar = ([r, g, b]) => (r < 90 && g > 180 && b > 180 ? "cyan" : r > 180 && g < 120 && b > 180 ? "magenta" : r < 90 && g < 90 && b > 180 ? "blue" : r > 180 && g > 180 && b < 90 ? "yellow" : "?");
