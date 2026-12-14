// The identicon of an account: the one every app draws for an account that
// has no picture (packages/user/Contacts/ui/src/identicon.ts,
// packages/user/Forum/ui/src/lib/format.ts): FNV-1a of the name, a hue, and
// a 5 by 5 pattern mirrored left to right, drawn in a field of 7 by 7.

const hash = (text: string) => {
    let h = 2166136261;
    for (const c of text) {
        h ^= c.charCodeAt(0);
        h = Math.imul(h, 16777619);
    }
    return h >>> 0;
};

export const identicon = (account: string): { hue: number; cells: [number, number][] } => {
    const h = hash(account);
    const cells: [number, number][] = [];
    for (let y = 0; y < 5; y++)
        for (let x = 0; x < 3; x++)
            if ((h >> (y * 3 + x)) & 1) {
                cells.push([x + 1, y + 1]);
                if (x < 2) cells.push([5 - x, y + 1]);
            }
    return { hue: h % 360, cells };
};

/** A hue for something that is not an account (a group, by its id). */
export const hueOf = (text: string) => hash(text) % 360;
