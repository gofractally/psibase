// The identicon of an account: the one the apps draw
// (packages/user/Forum/ui/src/lib/format.ts `identicon`) and the one the
// invite's picture has (packages/user/Invite/query-service/src/card.rs):
// FNV-1a of the name, a hue, and a 5 by 5 pattern mirrored left to right,
// drawn in a field of 7 by 7.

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

const SVG = "http://www.w3.org/2000/svg";

/** The identicon as a picture of `size` CSS pixels. Built as elements: no markup is made of the name. */
export const identiconElement = (account: string, size: number): SVGSVGElement => {
    const { hue, cells } = identicon(account);
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 7 7");
    svg.setAttribute("width", String(size));
    svg.setAttribute("height", String(size));
    svg.setAttribute("aria-hidden", "true");
    svg.classList.add("identicon");
    const back = document.createElementNS(SVG, "rect");
    back.setAttribute("width", "7");
    back.setAttribute("height", "7");
    back.setAttribute("rx", "1.5");
    back.setAttribute("fill", "#27272a");
    svg.append(back);
    for (const [x, y] of cells) {
        const cell = document.createElementNS(SVG, "rect");
        cell.setAttribute("x", String(x));
        cell.setAttribute("y", String(y));
        cell.setAttribute("width", "1.02");
        cell.setAttribute("height", "1.02");
        cell.setAttribute("fill", `hsl(${hue} 65% 62%)`);
        svg.append(cell);
    }
    return svg;
};
