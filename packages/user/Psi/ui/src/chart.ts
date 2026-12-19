// One small chart drawn as SVG, with nothing loaded from elsewhere: columns
// of one series from a zero baseline, each column its own hover and keyboard
// target.
//
// Colours and strokes are in psi.css (classes), so light and dark are chosen
// there. Text is set as text only. Every value a tooltip shows is also in a
// table on the page (History).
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

/** Draws again whenever the container's width changes. Returns what takes the watching down. */
const responsive = (container: HTMLElement, draw: (width: number) => void): (() => void) => {
    let width = 0;
    const again = () => {
        const w = Math.max(280, Math.floor(container.clientWidth));
        if (w === width) return;
        width = w;
        draw(w);
    };
    again();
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
    /** The tooltip's heading. */
    heading: string;
    /** The tooltip's lines: the first is the column's own figure. */
    rows: { name: string; value: string }[];
};

/**
 * columnChart(container, { label, columns, yFormat, height }): `label` says
 * what the chart is, for a screen reader. Returns what takes it down.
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
        const thick = Math.max(1, Math.min(24, band - 2));
        const cx = (i: number) => plot.left + band * (i + 0.5);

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
            if (n === 0) return;
            if (at >= 0) bars[at].classList.remove("lit");
            at = Math.max(0, Math.min(n - 1, i));
            bars[at].classList.add("lit");
            const c = opts.columns[at];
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
        // The whole band is the column's target, not only its painted pixels.
        root.addEventListener("pointermove", (e) => {
            const box = root.getBoundingClientRect();
            const i = Math.floor(((e as PointerEvent).clientX - box.left - plot.left) / band);
            if (i < 0 || i >= n) hide();
            else show(i);
        });
        root.addEventListener("pointerleave", hide);
        container.tabIndex = 0;
        container.onkeydown = (e) => {
            if (e.key === "ArrowLeft") show(at < 0 ? 0 : at - 1);
            else if (e.key === "ArrowRight") show(at < 0 ? 0 : at + 1);
            else if (e.key === "Escape") hide();
            else return;
            e.preventDefault();
        };
        container.onfocus = () => show(at < 0 ? 0 : at);
        container.onblur = hide;
    });
