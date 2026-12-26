// A QR code of a link, made here: no library and no service is asked
// (the link carries the invite's secret, which goes nowhere).
//
// ISO/IEC 18004, the part a link needs: byte mode, error correction
// level M, versions 1 to 10 (up to 213 bytes), the mask chosen by the
// standard's penalty rules.

/** Per version (index 0 is version 1), at level M: error correction codewords per block, then the blocks as [count, data codewords]. */
const BLOCKS: [number, [number, number][]][] = [
    [10, [[1, 16]]],
    [16, [[1, 28]]],
    [26, [[1, 44]]],
    [18, [[2, 32]]],
    [24, [[2, 43]]],
    [16, [[4, 27]]],
    [18, [[4, 31]]],
    [22, [[2, 38], [2, 39]]],
    [22, [[3, 36], [2, 37]]],
    [26, [[4, 43], [1, 44]]],
];
/** The centres of the alignment patterns, per version. */
const ALIGN: number[][] = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];

// GF(256) with the polynomial x^8 + x^4 + x^3 + x^2 + 1.
const EXP = new Uint8Array(512);
const LOG = new Uint8Array(256);
for (let i = 0, x = 1; i < 255; i++) {
    EXP[i] = x;
    LOG[x] = i;
    x <<= 1;
    if (x & 0x100) x ^= 0x11d;
}
for (let i = 255; i < 512; i++) EXP[i] = EXP[i - 255];
const mul = (a: number, b: number) => (a && b ? EXP[LOG[a] + LOG[b]] : 0);

/** The Reed-Solomon remainder of `data` for `count` error correction codewords. */
export const errorCorrection = (data: number[], count: number): number[] => {
    let generator = [1];
    for (let i = 0; i < count; i++) {
        const next = new Array<number>(generator.length + 1).fill(0);
        for (let j = 0; j < generator.length; j++) {
            next[j] ^= generator[j];
            next[j + 1] ^= mul(generator[j], EXP[i]);
        }
        generator = next;
    }
    const rest = new Array<number>(count).fill(0);
    for (const byte of data) {
        const factor = byte ^ rest.shift()!;
        rest.push(0);
        for (let j = 0; j < count; j++) rest[j] ^= mul(generator[j + 1], factor);
    }
    return rest;
};

const dataCapacity = (version: number) => BLOCKS[version - 1][1].reduce((sum, [count, size]) => sum + count * size, 0);

/** The smallest version whose data fits `bytes` bytes of byte mode; undefined if none of 1 to 10 does. */
export const versionFor = (bytes: number): number | undefined => {
    for (let version = 1; version <= 10; version++) {
        const bits = 4 + (version < 10 ? 8 : 16) + bytes * 8;
        if (bits <= dataCapacity(version) * 8) return version;
    }
    return undefined;
};

/** The codewords of the symbol: the data in its blocks, interleaved, then the error correction, interleaved. */
export const codewords = (bytes: Uint8Array, version: number): number[] => {
    const capacity = dataCapacity(version);
    const bits: number[] = [];
    const put = (value: number, length: number) => {
        for (let i = length - 1; i >= 0; i--) bits.push((value >>> i) & 1);
    };
    put(0b0100, 4);
    put(bytes.length, version < 10 ? 8 : 16);
    for (const byte of bytes) put(byte, 8);
    put(0, Math.min(4, capacity * 8 - bits.length));
    while (bits.length % 8) bits.push(0);
    const data: number[] = [];
    for (let i = 0; i < bits.length; i += 8) data.push(bits.slice(i, i + 8).reduce((byte, bit) => (byte << 1) | bit, 0));
    for (let pad = 0xec; data.length < capacity; pad ^= 0xec ^ 0x11) data.push(pad);

    const [ecCount, groups] = BLOCKS[version - 1];
    const blocks: number[][] = [];
    const corrections: number[][] = [];
    let at = 0;
    for (const [count, size] of groups)
        for (let i = 0; i < count; i++) {
            const block = data.slice(at, at + size);
            at += size;
            blocks.push(block);
            corrections.push(errorCorrection(block, ecCount));
        }
    const out: number[] = [];
    const longest = Math.max(...blocks.map((block) => block.length));
    for (let i = 0; i < longest; i++) for (const block of blocks) if (i < block.length) out.push(block[i]);
    for (let i = 0; i < ecCount; i++) for (const correction of corrections) out.push(correction[i]);
    return out;
};

const MASKS: ((row: number, column: number) => boolean)[] = [
    (r, c) => (r + c) % 2 === 0,
    (r) => r % 2 === 0,
    (_, c) => c % 3 === 0,
    (r, c) => (r + c) % 3 === 0,
    (r, c) => (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0,
    (r, c) => ((r * c) % 2) + ((r * c) % 3) === 0,
    (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2 === 0,
    (r, c) => (((r + c) % 2) + ((r * c) % 3)) % 2 === 0,
];

/** The 15 bits of format information for level M and a mask. */
export const formatBits = (mask: number): number => {
    const data = (0b00 << 3) | mask;
    let rest = data << 10;
    for (let i = 14; i >= 10; i--) if ((rest >>> i) & 1) rest ^= 0x537 << (i - 10);
    return ((data << 10) | rest) ^ 0x5412;
};

/** The 18 bits of version information (versions 7 and up). */
export const versionBits = (version: number): number => {
    let rest = version << 12;
    for (let i = 17; i >= 12; i--) if ((rest >>> i) & 1) rest ^= 0x1f25 << (i - 12);
    return (version << 12) | rest;
};

/** The penalty of a finished symbol, by the standard's four rules. */
const penalty = (modules: boolean[][]): number => {
    const size = modules.length;
    let total = 0;
    const line = (at: (i: number) => boolean) => {
        // Rule 1: runs of five or more of one colour.
        let run = 1;
        for (let i = 1; i <= size; i++) {
            if (i < size && at(i) === at(i - 1)) run++;
            else {
                if (run >= 5) total += run - 2;
                run = 1;
            }
        }
        // Rule 3: the finder's 1:1:3:1:1 with four light modules on a side.
        for (let i = 0; i + 11 <= size; i++) {
            const bits = Array.from({ length: 11 }, (_, k) => (at(i + k) ? "1" : "0")).join("");
            if (bits === "10111010000" || bits === "00001011101") total += 40;
        }
    };
    for (let i = 0; i < size; i++) {
        line((k) => modules[i][k]);
        line((k) => modules[k][i]);
    }
    // Rule 2: blocks of two by two.
    for (let r = 0; r + 1 < size; r++)
        for (let c = 0; c + 1 < size; c++) if (modules[r][c] === modules[r][c + 1] && modules[r][c] === modules[r + 1][c] && modules[r][c] === modules[r + 1][c + 1]) total += 3;
    // Rule 4: how far the share of dark modules is from a half.
    const dark = modules.reduce((sum, row) => sum + row.filter(Boolean).length, 0);
    total += Math.floor(Math.abs((dark * 100) / (size * size) - 50) / 5) * 10;
    return total;
};

/**
 * The symbol for a link or a binary payload: rows of modules, true for dark, without the quiet
 * zone. Undefined if the payload is longer than a version 10 symbol holds.
 */
export const qr = (text: string | Uint8Array): boolean[][] | undefined => {
    const bytes = typeof text === "string" ? new TextEncoder().encode(text) : text;
    const version = versionFor(bytes.length);
    if (!version) return undefined;
    const size = 17 + 4 * version;
    const modules = Array.from({ length: size }, () => new Array<boolean>(size).fill(false));
    const fixed = Array.from({ length: size }, () => new Array<boolean>(size).fill(false));
    const set = (row: number, column: number, dark: boolean) => {
        if (row < 0 || column < 0 || row >= size || column >= size) return;
        modules[row][column] = dark;
        fixed[row][column] = true;
    };

    // The three finders with their separators.
    for (const [top, left] of [[0, 0], [0, size - 7], [size - 7, 0]])
        for (let r = -1; r <= 7; r++)
            for (let c = -1; c <= 7; c++) {
                const ring = Math.max(Math.abs(r - 3), Math.abs(c - 3));
                set(top + r, left + c, ring !== 2 && ring <= 3);
            }
    // The alignment patterns, but where a finder is.
    const centres = ALIGN[version - 1];
    for (const row of centres)
        for (const column of centres) {
            if (fixed[row][column]) continue;
            for (let r = -2; r <= 2; r++) for (let c = -2; c <= 2; c++) set(row + r, column + c, Math.max(Math.abs(r), Math.abs(c)) !== 1);
        }
    // The timing lines.
    for (let i = 8; i < size - 8; i++) {
        if (!fixed[6][i]) set(6, i, i % 2 === 0);
        if (!fixed[i][6]) set(i, 6, i % 2 === 0);
    }
    // The module that is always dark, and the places of the format and version information.
    set(size - 8, 8, true);
    for (let i = 0; i < 9; i++) {
        if (!fixed[8][i]) set(8, i, false);
        if (!fixed[i][8]) set(i, 8, false);
    }
    for (let i = 0; i < 8; i++) {
        set(8, size - 1 - i, false);
        if (!fixed[size - 1 - i][8]) set(size - 1 - i, 8, false);
    }
    if (version >= 7) {
        const bits = versionBits(version);
        for (let i = 0; i < 18; i++) {
            const dark = ((bits >>> i) & 1) === 1;
            set(Math.floor(i / 3), size - 11 + (i % 3), dark);
            set(size - 11 + (i % 3), Math.floor(i / 3), dark);
        }
    }

    // The codewords, in the zigzag from the bottom right; column 6 is the timing line's.
    const stream = codewords(bytes, version);
    let bit = 0;
    let upward = true;
    for (let right = size - 1; right > 0; right -= 2) {
        if (right === 6) right--;
        for (let i = 0; i < size; i++) {
            const row = upward ? size - 1 - i : i;
            for (const column of [right, right - 1]) {
                if (fixed[row][column]) continue;
                modules[row][column] = bit < stream.length * 8 && ((stream[bit >>> 3] >>> (7 - (bit & 7))) & 1) === 1;
                bit++;
            }
        }
        upward = !upward;
    }

    // Each mask is tried whole; the one with the least penalty stays.
    let best: boolean[][] | undefined;
    let least = Infinity;
    for (let mask = 0; mask < 8; mask++) {
        const tried = modules.map((row, r) => row.map((dark, c) => (fixed[r][c] ? dark : dark !== MASKS[mask](r, c))));
        const format = formatBits(mask);
        const at = (i: number) => ((format >>> i) & 1) === 1;
        // One copy around the top left finder, the other split between the two others.
        for (let i = 0; i <= 5; i++) tried[8][i] = at(14 - i);
        tried[8][7] = at(8);
        tried[8][8] = at(7);
        tried[7][8] = at(6);
        for (let i = 0; i <= 5; i++) tried[5 - i][8] = at(5 - i);
        for (let i = 0; i <= 6; i++) tried[size - 1 - i][8] = at(14 - i);
        for (let i = 0; i <= 7; i++) tried[8][size - 8 + i] = at(7 - i);
        const points = penalty(tried);
        if (points < least) {
            least = points;
            best = tried;
        }
    }
    return best;
};

const SVG = "http://www.w3.org/2000/svg";

/** The symbol as a picture: dark on white, with the quiet zone of four modules a reader needs. */
export const qrElement = (text: string | Uint8Array, label = "QR code of the invite link"): SVGSVGElement | undefined => {
    const modules = qr(text);
    if (!modules) return undefined;
    const size = modules.length + 8;
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", `0 0 ${size} ${size}`);
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", label);
    svg.setAttribute("shape-rendering", "crispEdges");
    const back = document.createElementNS(SVG, "rect");
    back.setAttribute("width", String(size));
    back.setAttribute("height", String(size));
    back.setAttribute("fill", "#fff");
    const dark = document.createElementNS(SVG, "path");
    let path = "";
    modules.forEach((row, r) => row.forEach((on, c) => (path += on ? `M${c + 4} ${r + 4}h1v1h-1z` : "")));
    dark.setAttribute("d", path);
    dark.setAttribute("fill", "#000");
    svg.append(back, dark);
    return svg;
};
