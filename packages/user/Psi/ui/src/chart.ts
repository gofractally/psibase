// Three small charts drawn as SVG, with nothing loaded from elsewhere: columns
// of one series from a zero baseline, one line among others like it, and a
// ring of a few parts of a whole. Each column, each place along a line and
// each part is its own hover and keyboard target.
//
// Colours and strokes are in psi.css (classes), so light and dark are chosen
// there. Text is set as text only. Every value a tooltip shows is also in a
// table on the page.
import { h, svg } from "./dom";

/** Round axis values covering min..max, about `count` steps. */
export const niceTicks = (min: number, max: number, count = 4): number[] => {
    if (!(max > min)) max = min + 1;
    const raw = (max - min) / count;
    const mag = Math.pow(10, Math.floor(Math.log10(raw)));
    const norm = raw / mag;
    const step = (norm < 1.5 ? 1 : norm < 3 ? 2 : norm < 7 ? 5 : 10) * mag;
    const ticks = [];
    for (let v = Math.floor(min / step) * step; v < max + step * 0.999; v += step) ticks.push(Number(v.toFixed(10)));
    return ticks;
};

/**
 * Draws again whenever the container's width changes. Returns what takes the
 * watching down. A chart is made before its box is in the page (it has no
 * width yet, and is drawn 280 wide): once the box is there, later in the same
 * turn, the chart is drawn to the box's width before anything is painted. (A
 * browser tells of the box's size only a frame later; WebKit some 100 ms.)
 */
const responsive = (container: HTMLElement, draw: (width: number) => void): (() => void) => {
    let width = 0;
    const again = () => {
        const w = Math.max(280, Math.floor(container.clientWidth));
        if (w === width) return;
        width = w;
        draw(w);
    };
    again();
    if (!container.isConnected) queueMicrotask(() => container.isConnected && again());
    if (typeof ResizeObserver === "undefined") return () => undefined;
    const observer = new ResizeObserver(() => requestAnimationFrame(again));
    observer.observe(container);
    return () => observer.disconnect();
};

export type Column = {
    /** The column's height, in the unit the axis is said in. */
    value: number;
    /** The text under it on the axis; "": none. */
    tick: string;
    /** The tooltip's heading. "": there is nothing to say there, and the pointer and the keys pass it by. */
    heading: string;
    /** The tooltip's lines: the first is the column's own figure. */
    rows: { name: string; value: string }[];
};

/**
 * columnChart(container, { label, columns, yFormat, height }): `label` says
 * what the chart is, for a screen reader. A column is never drawn thinner
 * than 2 pixels: where there are more columns than that leaves room for,
 * neighbours touch. The pointer says the column nearest to it that has
 * something to say. Returns what takes the chart down.
 */
export const columnChart = (container: HTMLElement, opts: { label: string; columns: Column[]; yFormat: (v: number) => string; height?: number }): (() => void) =>
    responsive(container, (width) => {
        const height = opts.height ?? 220;
        const n = opts.columns.length;
        const top = Math.max(...opts.columns.map((c) => c.value), 0);
        const ticks = niceTicks(0, top > 0 ? top : 1, 4);
        const margin = { left: 64, right: 16, top: 12, bottom: 30 };
        container.replaceChildren();
        container.classList.add("chart");
        const root = svg("svg", { width, height, viewBox: `0 0 ${width} ${height}`, role: "img", "aria-label": opts.label });
        const plot = { left: margin.left, right: width - margin.right, top: margin.top, bottom: height - margin.bottom };
        const y = (v: number) => plot.bottom - ((v - ticks[0]) / (ticks[ticks.length - 1] - ticks[0])) * (plot.bottom - plot.top);
        for (const t of ticks) {
            root.append(svg("line", { class: t === ticks[0] ? "axis" : "grid", x1: plot.left, x2: plot.right, y1: y(t), y2: y(t) }));
            root.append(svg("text", { class: "tick", x: plot.left - 8, y: y(t) + 4, "text-anchor": "end" }, opts.yFormat(t)));
        }
        const tip = h("div", { class: "tip", hidden: true });
        container.append(root, tip);

        const band = (plot.right - plot.left) / Math.max(1, n);
        const thick = Math.max(2, Math.min(24, band - 2));
        const cx = (i: number) => plot.left + band * (i + 0.5);
        const stops = opts.columns.map((c, i) => (c.heading ? i : -1)).filter((i) => i >= 0);

        let lastEnd = -Infinity;
        opts.columns.forEach((c, i) => {
            if (!c.tick) return;
            const w = c.tick.length * 6.2;
            const mid = Math.min(Math.max(cx(i), plot.left + w / 2), plot.right - w / 2);
            if (mid - w / 2 < lastEnd + 8) return;
            lastEnd = mid + w / 2;
            root.append(svg("text", { class: "tick", x: mid, y: plot.bottom + 18, "text-anchor": "middle" }, c.tick));
        });

        const bars = opts.columns.map((c, i) => {
            const x0 = cx(i) - thick / 2;
            const yTop = y(c.value);
            const tall = plot.bottom - yTop;
            const r = Math.min(4, thick / 2, tall);
            // Rounded at the data end, square at the baseline.
            const d = tall <= 0 ? "" : `M${x0},${plot.bottom}V${yTop + r}Q${x0},${yTop} ${x0 + r},${yTop}H${x0 + thick - r}Q${x0 + thick},${yTop} ${x0 + thick},${yTop + r}V${plot.bottom}Z`;
            const bar = svg("path", { class: "bar", d });
            root.append(bar);
            return bar;
        });

        let at = -1;
        const hide = () => {
            if (at >= 0) bars[at].classList.remove("lit");
            at = -1;
            tip.hidden = true;
        };
        const show = (i: number) => {
            const c = opts.columns[i];
            if (!c?.heading) return hide();
            if (at >= 0) bars[at].classList.remove("lit");
            at = i;
            bars[at].classList.add("lit");
            tip.replaceChildren(
                h("div", { class: "tip-head" }, c.heading),
                ...c.rows.map((row, k) => h("div", { class: `tip-row${k === 0 ? " main" : ""}` }, h("span", { class: `key ${k === 0 ? "bar-key" : "none"}` }), h("strong", {}, row.value), h("span", { class: "tip-name" }, row.name))),
            );
            tip.hidden = false;
            const w = tip.offsetWidth;
            const x = cx(at);
            tip.style.left = `${Math.max(0, x + 12 + w > width ? x - 12 - w : x + 12)}px`;
            tip.style.top = `${plot.top}px`;
        };
        /** To the column before or after that has something to say; from nowhere, to the first. */
        const step = (by: number) => {
            if (!stops.length) return;
            const k = stops.indexOf(at);
            show(stops[k < 0 ? 0 : Math.max(0, Math.min(stops.length - 1, k + by))]);
        };
        // A column's target is wider than its painted pixels: its whole band, and where its neighbours have nothing to say, 12 pixels either side.
        root.addEventListener("pointermove", (e) => {
            const x = (e as PointerEvent).clientX - root.getBoundingClientRect().left;
            if (x < plot.left || x >= plot.right) return hide();
            let near = -1;
            for (const i of stops) if (near < 0 || Math.abs(cx(i) - x) < Math.abs(cx(near) - x)) near = i;
            if (near < 0 || Math.abs(cx(near) - x) > Math.max(band / 2, 12)) hide();
            else show(near);
        });
        root.addEventListener("pointerleave", hide);
        container.tabIndex = 0;
        container.onkeydown = (e) => {
            if (e.key === "ArrowLeft") step(-1);
            else if (e.key === "ArrowRight") step(1);
            else if (e.key === "Escape") hide();
            else return;
            e.preventDefault();
        };
        container.onfocus = () => (at < 0 ? step(1) : show(at));
        container.onblur = hide;
    });

export type Line = {
    /** Its value at each position, in the unit the axis is said in; null: there is none there. */
    values: (number | null)[];
};

export type Position = {
    /** The text under it on the axis; "": none. */
    tick: string;
    /** The tooltip's heading. "": there is nothing to say there, and the pointer and the keys pass it by. */
    heading: string;
    /** The tooltip's lines: the first is the main line's own figure. */
    rows: { name: string; value: string }[];
    /** After those, a line for each of the lines behind that has a value there: its figure and its name. */
    others?: { name: string; value: string }[];
};

/** The stretches of a line: the positions next to each other that have a value. A stretch of one is a point by itself. */
export const runs = (values: (number | null)[]): number[][] => {
    const out: number[][] = [];
    values.forEach((v, i) => {
        if (v === null) return;
        const last = out[out.length - 1];
        if (last && last[last.length - 1] === i - 1) last.push(i);
        else out.push([i]);
    });
    return out;
};

/**
 * lineChart(container, { label, names, positions, main, context, yFormat,
 * height }): `main` is the line the chart is about, with a point at each
 * value; `context` are the lines it is seen against, thin and gray. All
 * from a zero baseline, on one axis. What is said at a place names every
 * line that has a value there, the main one first. A line is broken where
 * it has no value. Under the plot, in words, which line is which (`names`):
 * the lines behind are named only where one of them has a value. Returns
 * what takes the chart down.
 */
export const lineChart = (
    container: HTMLElement,
    opts: { label: string; names: { main: string; context: string }; positions: Position[]; main: Line; context: Line[]; yFormat: (v: number) => string; height?: number },
): (() => void) =>
    responsive(container, (width) => {
        const height = opts.height ?? 220;
        const n = opts.positions.length;
        const top = Math.max(0, ...[opts.main, ...opts.context].flatMap((line) => line.values).filter((v): v is number => v !== null));
        const ticks = niceTicks(0, top > 0 ? top : 1, 4);
        const margin = { left: 64, right: 16, top: 12, bottom: 30 };
        container.replaceChildren();
        container.classList.add("chart");
        const root = svg("svg", { width, height, viewBox: `0 0 ${width} ${height}`, role: "img", "aria-label": opts.label });
        const plot = { left: margin.left, right: width - margin.right, top: margin.top, bottom: height - margin.bottom };
        const y = (v: number) => plot.bottom - ((v - ticks[0]) / (ticks[ticks.length - 1] - ticks[0])) * (plot.bottom - plot.top);
        for (const t of ticks) {
            root.append(svg("line", { class: t === ticks[0] ? "axis" : "grid", x1: plot.left, x2: plot.right, y1: y(t), y2: y(t) }));
            root.append(svg("text", { class: "tick", x: plot.left - 8, y: y(t) + 4, "text-anchor": "end" }, opts.yFormat(t)));
        }
        const tip = h("div", { class: "tip", hidden: true });
        const named = (cls: string, name: string) => h("span", {}, h("span", { class: `key ${cls}` }), name);
        const behind = opts.context.some((line) => line.values.some((v) => v !== null));
        container.append(root, h("p", { class: "legend" }, named("line-key", opts.names.main), behind && named("context-key", opts.names.context)), tip);

        const band = (plot.right - plot.left) / Math.max(1, n);
        const cx = (i: number) => plot.left + band * (i + 0.5);

        let lastEnd = -Infinity;
        opts.positions.forEach((p, i) => {
            if (!p.tick) return;
            const w = p.tick.length * 6.2;
            const mid = Math.min(Math.max(cx(i), plot.left + w / 2), plot.right - w / 2);
            if (mid - w / 2 < lastEnd + 8) return;
            lastEnd = mid + w / 2;
            root.append(svg("text", { class: "tick", x: mid, y: plot.bottom + 18, "text-anchor": "middle" }, p.tick));
        });

        const cross = svg("line", { class: "cross", x1: 0, x2: 0, y1: plot.top, y2: plot.bottom, visibility: "hidden" });
        root.append(cross);
        const stroke = (line: Line, cls: string) => {
            for (const run of runs(line.values)) {
                if (run.length > 1) root.append(svg("path", { class: `line ${cls}`, d: run.map((i, k) => `${k ? "L" : "M"}${cx(i).toFixed(2)},${y(line.values[i]!).toFixed(2)}`).join("") }));
                // (A point with nothing either side of it is still said.)
                else if (cls === "context") root.append(svg("circle", { class: "dot context", cx: cx(run[0]), cy: y(line.values[run[0]]!), r: 2.5 }));
            }
        };
        opts.context.forEach((line) => stroke(line, "context"));
        stroke(opts.main, "main");
        const dots = opts.main.values.map((v, i) => {
            if (v === null) return undefined;
            const dot = svg("circle", { class: "dot main", cx: cx(i), cy: y(v), r: 4 });
            root.append(dot);
            return dot;
        });

        const stops = opts.positions.map((p, i) => (p.heading ? i : -1)).filter((i) => i >= 0);
        let at = -1;
        const unlight = () => {
            if (at >= 0) dots[at]?.setAttribute("r", "4");
        };
        const hide = () => {
            unlight();
            at = -1;
            cross.setAttribute("visibility", "hidden");
            tip.hidden = true;
        };
        const show = (i: number) => {
            const p = opts.positions[i];
            if (!p?.heading) return hide();
            unlight();
            at = i;
            dots[at]?.setAttribute("r", "5.5");
            const x = cx(at);
            cross.setAttribute("x1", x.toFixed(2));
            cross.setAttribute("x2", x.toFixed(2));
            cross.setAttribute("visibility", "visible");
            tip.replaceChildren(
                h("div", { class: "tip-head" }, p.heading),
                ...p.rows.map((row, k) => h("div", { class: `tip-row${k === 0 ? " main" : ""}` }, h("span", { class: `key ${k === 0 && dots[at] ? "line-key" : "none"}` }), h("strong", {}, row.value), h("span", { class: "tip-name" }, row.name))),
                ...(p.others ?? []).map((row) => h("div", { class: "tip-row" }, h("span", { class: "key context-key" }), h("strong", {}, row.value), h("span", { class: "tip-name" }, row.name))),
            );
            tip.hidden = false;
            const w = tip.offsetWidth;
            tip.style.left = `${Math.max(0, x + 12 + w > width ? x - 12 - w : x + 12)}px`;
            // What is said stands clear of the point it is said of: at the foot of the plot where the point is in its upper half.
            const v = opts.main.values[at];
            const high = v !== null && y(v) < (plot.top + plot.bottom) / 2;
            tip.style.top = `${high ? Math.max(plot.top, plot.bottom - tip.offsetHeight) : plot.top}px`;
        };
        /** To the place before or after that has something to say; from nowhere, to the first or the last. */
        const step = (by: number) => {
            if (!stops.length) return;
            const k = stops.indexOf(at);
            show(stops[k < 0 ? (by > 0 ? 0 : stops.length - 1) : Math.max(0, Math.min(stops.length - 1, k + by))]);
        };
        // The whole band is a place's target, not only its point.
        root.addEventListener("pointermove", (e) => {
            const box = root.getBoundingClientRect();
            const i = Math.floor(((e as PointerEvent).clientX - box.left - plot.left) / band);
            if (i < 0 || i >= n) hide();
            else show(i);
        });
        root.addEventListener("pointerleave", hide);
        container.tabIndex = 0;
        container.onkeydown = (e) => {
            if (e.key === "ArrowLeft") step(-1);
            else if (e.key === "ArrowRight") step(1);
            else if (e.key === "Escape") hide();
            else return;
            e.preventDefault();
        };
        // (The newest is said first: it is the last along the line.)
        container.onfocus = () => (at < 0 ? step(-1) : show(at));
        container.onblur = hide;
    });

export type RingPart = {
    /** The part's name, beside the ring and in the tooltip. */
    name: string;
    /** Its class in psi.css: what its slice and its key are filled with. */
    cls: string;
    /** How large it is, in any one unit. */
    value: number;
    /** Its share of the whole, as it is said beside its name. */
    share: string;
    /** The tooltip's lines: the first is the part's own figure. */
    rows: { name: string; value: string }[];
};

const TURN = 2 * Math.PI;
/** The least a part is drawn: 2 degrees. */
const LEAST = TURN / 180;

/**
 * How much of the turn each of `values` is drawn as, in radians: its share
 * of their sum. A part too small to see is drawn 2 degrees wide, taken from
 * the largest part. Every value is more than nothing.
 */
export const sweeps = (values: number[]): number[] => {
    const total = values.reduce((sum, v) => sum + v, 0);
    const out = values.map((v) => (v / total) * TURN);
    if (out.length < 2) return out;
    let lent = 0;
    out.forEach((sweep, i) => {
        if (sweep < LEAST) {
            lent += LEAST - sweep;
            out[i] = LEAST;
        }
    });
    out[out.indexOf(Math.max(...out))] -= lent;
    return out;
};

/**
 * The caption in the ring's hole: on one line where `room` (in pixels) takes
 * it, else on two, broken at the space nearest its middle.
 */
export const captionLines = (caption: string, room: number): string[] => {
    const words = caption.split(" ");
    // (About 5.8 pixels a letter at the caption's size.)
    if (caption.length * 5.8 <= room || words.length < 2) return [caption];
    let best = 1;
    for (let k = 1; k < words.length; k++) {
        const first = (n: number) => words.slice(0, n).join(" ").length;
        if (Math.abs(2 * first(k) - caption.length) < Math.abs(2 * first(best) - caption.length)) best = k;
    }
    return [words.slice(0, best).join(" "), words.slice(best).join(" ")];
};

/**
 * ringChart(container, { label, parts, centre }): the parts clockwise from
 * the top, in the order given; `centre` says what the whole is. A part of
 * nothing is not drawn; what a part too small to see really is stands beside
 * it and in the page's table. Returns what takes it down.
 */
export const ringChart = (container: HTMLElement, opts: { label: string; parts: RingPart[]; centre: { figure: string; caption: string } }): (() => void) =>
    responsive(container, (width) => {
        container.replaceChildren();
        container.classList.add("chart", "ring");
        const ROOM = 86; // for the names, either side of the ring
        const R = Math.max(56, Math.min(104, (width - 2 * ROOM) / 2));
        // (A small ring is a thinner one: its hole still takes the figure.)
        const inner = Math.max(R * 0.6, Math.min(R - 12, 44));
        const height = Math.round(2 * R + 64);
        const cx = width / 2;
        const cy = height / 2;
        const root = svg("svg", { width, height, viewBox: `0 0 ${width} ${height}`, role: "img", "aria-label": opts.label });
        const tip = h("div", { class: "tip", hidden: true });
        container.append(root, tip);

        const shown = opts.parts.filter((p) => p.value > 0);
        const turns = sweeps(shown.map((p) => p.value));
        const drawn = shown.map((p, i) => ({ ...p, sweep: turns[i], mid: 0, y: 0, node: undefined as unknown as SVGElement }));
        const at = (angle: number, radius: number): [number, number] => [cx + radius * Math.sin(angle), cy - radius * Math.cos(angle)];
        const xy = (angle: number, radius: number) =>
            at(angle, radius)
                .map((v) => v.toFixed(2))
                .join(",");
        let from = 0;
        for (const p of drawn) {
            const to = from + Math.min(p.sweep, TURN - 0.0001);
            const large = to - from > Math.PI ? 1 : 0;
            p.mid = (from + to) / 2;
            // The surface shows between two parts: the slice's own stroke, in the surface's colour.
            p.node = svg("path", { class: `slice ${p.cls}`, d: `M${xy(from, R)}A${R},${R} 0 ${large} 1 ${xy(to, R)}L${xy(to, inner)}A${inner},${inner} 0 ${large} 0 ${xy(from, inner)}Z` });
            root.append(p.node);
            from += p.sweep;
        }
        const caption = captionLines(opts.centre.caption, 2 * inner - 16);
        const top = cy + 1 - (caption.length - 1) * 7;
        root.append(svg("text", { class: "ring-figure", x: cx, y: top, "text-anchor": "middle" }, opts.centre.figure));
        caption.forEach((line, k) => root.append(svg("text", { class: "ring-caption", x: cx, y: top + 16 + 14 * k, "text-anchor": "middle" }, line)));

        // Each part's name beside the ring, on the side its slice is on; names that would touch move apart.
        const STEP = 32;
        for (const right of [true, false]) {
            const side = drawn.filter((p) => Math.sin(p.mid) >= 0 === right).sort((a, b) => at(a.mid, R)[1] - at(b.mid, R)[1]);
            side.forEach((p, k) => (p.y = Math.max(at(p.mid, R + 12)[1], k ? side[k - 1].y + STEP : 14)));
            for (let k = side.length - 1; k >= 0; k--) side[k].y = Math.min(side[k].y, k === side.length - 1 ? height - 20 : side[k + 1].y - STEP);
            for (const p of side) {
                const x = right ? cx + R + 20 : cx - R - 20;
                root.append(svg("polyline", { class: "leader", points: `${xy(p.mid, R + 3)} ${xy(p.mid, R + 10)} ${(right ? x - 4 : x + 4).toFixed(2)},${(p.y - 4).toFixed(2)}` }));
                root.append(svg("text", { class: "ring-name", x, y: p.y, "text-anchor": right ? "start" : "end" }, p.name));
                root.append(svg("text", { class: "ring-share", x, y: p.y + 14, "text-anchor": right ? "start" : "end" }, p.share));
            }
        }

        let lit = -1;
        const hide = () => {
            if (lit >= 0) drawn[lit].node.classList.remove("lit");
            lit = -1;
            root.classList.remove("has-lit");
            tip.hidden = true;
        };
        const show = (k: number) => {
            if (!drawn.length) return;
            if (lit >= 0) drawn[lit].node.classList.remove("lit");
            lit = ((k % drawn.length) + drawn.length) % drawn.length;
            const p = drawn[lit];
            p.node.classList.add("lit");
            root.classList.add("has-lit");
            tip.replaceChildren(
                h("div", { class: "tip-head" }, p.name),
                ...p.rows.map((row, n) => h("div", { class: `tip-row${n === 0 ? " main" : ""}` }, h("span", { class: n === 0 ? `key fill ${p.cls}` : "key none" }), h("strong", {}, row.value), h("span", { class: "tip-name" }, row.name))),
            );
            tip.hidden = false;
            const [x, y] = at(p.mid, (R + inner) / 2);
            const w = tip.offsetWidth;
            tip.style.left = `${Math.max(0, Math.min(width - w, x + 12 + w > width ? x - 12 - w : x + 12))}px`;
            tip.style.top = `${Math.max(0, y - 10)}px`;
        };
        drawn.forEach((p, k) => p.node.addEventListener("pointerenter", () => show(k)));
        root.addEventListener("pointerleave", hide);
        container.tabIndex = 0;
        container.onkeydown = (e) => {
            if (e.key === "ArrowLeft" || e.key === "ArrowUp") show(lit < 0 ? drawn.length - 1 : lit - 1);
            else if (e.key === "ArrowRight" || e.key === "ArrowDown") show(lit < 0 ? 0 : lit + 1);
            else if (e.key === "Escape") hide();
            else return;
            e.preventDefault();
        };
        container.onfocus = () => show(lit < 0 ? 0 : lit);
        container.onblur = hide;
    });
