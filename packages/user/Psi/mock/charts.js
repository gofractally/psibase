// Three small charts drawn as SVG, with nothing loaded from elsewhere.
//
//   lineChart    one line that is the subject, the others as gray context;
//                a crosshair finds the closing, one tooltip lists every line
//   columnChart  one series of columns from a zero baseline; each column is
//                its own hover and keyboard target
//   pieChart     the parts of one whole as a ring, each part named beside it;
//                each slice is its own hover and keyboard target
//
// Colours and strokes are in psi.css (classes), so light and dark are chosen
// there. Text is set with textContent only. Every value a tooltip shows is
// also in a table on the page.

const NS = "http://www.w3.org/2000/svg";
const svg = (name, attrs = {}, text) => {
    const node = document.createElementNS(NS, name);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    if (text !== undefined) node.textContent = text;
    return node;
};
const html = (name, cls, text) => {
    const node = document.createElement(name);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
};

/** Round axis values covering min..max, about `count` steps. */
export const niceTicks = (min, max, count = 4) => {
    if (!(max > min)) max = min + 1;
    const raw = (max - min) / count;
    const mag = Math.pow(10, Math.floor(Math.log10(raw)));
    const norm = raw / mag;
    const step = (norm < 1.5 ? 1 : norm < 3 ? 2 : norm < 7 ? 5 : 10) * mag;
    const ticks = [];
    for (let v = Math.floor(min / step) * step; v < max + step * 0.999; v += step) ticks.push(Number(v.toFixed(10)));
    return ticks;
};

/** Draws again whenever the container's width changes. */
const responsive = (container, draw) => {
    let width = 0;
    const again = () => {
        const w = Math.max(280, Math.floor(container.clientWidth));
        if (w === width) return;
        width = w;
        draw(w);
    };
    const observer = new ResizeObserver(() => requestAnimationFrame(again));
    observer.observe(container);
    again();
    return () => observer.disconnect();
};

/** The frame both charts share: gridlines, the value axis, the tooltip box. */
const frame = (container, width, height, margin, ticks, yFormat, label) => {
    container.replaceChildren();
    container.classList.add("chart");
    const root = svg("svg", { width, height, viewBox: `0 0 ${width} ${height}`, role: "img", "aria-label": label });
    const plot = { left: margin.left, right: width - margin.right, top: margin.top, bottom: height - margin.bottom };
    const y = (v) => plot.bottom - ((v - ticks[0]) / (ticks[ticks.length - 1] - ticks[0])) * (plot.bottom - plot.top);
    for (const t of ticks) {
        root.append(svg("line", { class: t === ticks[0] ? "axis" : "grid", x1: plot.left, x2: plot.right, y1: y(t), y2: y(t) }));
        root.append(svg("text", { class: "tick", x: plot.left - 8, y: y(t) + 4, "text-anchor": "end" }, yFormat(t)));
    }
    const tip = html("div", "tip");
    tip.hidden = true;
    container.append(root, tip);
    const place = (x, yTop) => {
        tip.hidden = false;
        const w = tip.offsetWidth;
        const left = x + 12 + w > width ? x - 12 - w : x + 12;
        tip.style.left = `${Math.max(0, left)}px`;
        tip.style.top = `${Math.max(0, yTop)}px`;
    };
    return { root, plot, y, tip, place };
};

const tipRows = (tip, heading, rows) => {
    tip.replaceChildren(html("div", "tip-head", heading));
    for (const r of rows) {
        const row = html("div", `tip-row${r.main ? " main" : ""}`);
        const key = html("span", `key ${r.key || ""}`);
        row.append(key, html("strong", "", r.value), html("span", "tip-name", r.name));
        tip.append(row);
    }
};

/**
 * lineChart(container, {
 *   label,                      what the chart is, for a screen reader
 *   series: [{ name, main, values: [number|null, ...] }],   one value per position
 *   positions: [{ heading, tick }],   tooltip heading and (optional) axis text per position
 *   yFormat, height })
 */
export const lineChart = (container, opts) =>
    responsive(container, (width) => {
        const height = opts.height || 240;
        const n = opts.positions.length;
        const all = opts.series.flatMap((s) => s.values).filter((v) => v !== null && v !== undefined);
        const ticks = niceTicks(Math.min(...all), Math.max(...all), 4);
        const margin = { left: 52, right: 64, top: 12, bottom: 30 };
        const { root, plot, y, tip, place } = frame(container, width, height, margin, ticks, opts.yFormat, opts.label);
        const x = (i) => (n === 1 ? (plot.left + plot.right) / 2 : plot.left + (i / (n - 1)) * (plot.right - plot.left));

        // Axis text along the bottom: only where the caller gave one, and only if it fits.
        let lastEnd = -Infinity;
        opts.positions.forEach((p, i) => {
            if (!p.tick) return;
            const w = p.tick.length * 6.2;
            const cx = Math.min(Math.max(x(i), plot.left + w / 2), plot.right + margin.right - w / 2 - 2);
            if (cx - w / 2 < lastEnd + 8) return;
            lastEnd = cx + w / 2;
            root.append(svg("text", { class: "tick", x: cx, y: plot.bottom + 18, "text-anchor": "middle" }, p.tick));
        });

        const path = (values) => {
            let d = "";
            let pen = false;
            values.forEach((v, i) => {
                if (v === null || v === undefined) return void (pen = false);
                d += `${pen ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`;
                pen = true;
            });
            return d;
        };
        const ordered = [...opts.series].sort((a, b) => Number(!!a.main) - Number(!!b.main));
        for (const s of ordered) root.append(svg("path", { class: s.main ? "line main" : "line context", d: path(s.values) }));
        const main = opts.series.find((s) => s.main);
        if (main) {
            const last = main.values.length - 1;
            root.append(svg("circle", { class: "dot main", cx: x(last), cy: y(main.values[last]), r: 4 }));
            root.append(svg("text", { class: "end-label", x: x(last) + 9, y: y(main.values[last]) + 4 }, opts.yFormat(main.values[last])));
        }

        const hair = svg("line", { class: "hair", y1: plot.top, y2: plot.bottom, x1: 0, x2: 0, visibility: "hidden" });
        const mark = svg("circle", { class: "dot main", r: 4, visibility: "hidden" });
        root.append(hair, mark);
        let at = -1;
        const show = (i) => {
            at = Math.max(0, Math.min(n - 1, i));
            hair.setAttribute("x1", x(at));
            hair.setAttribute("x2", x(at));
            hair.setAttribute("visibility", "visible");
            if (main && main.values[at] !== null && main.values[at] !== undefined) {
                mark.setAttribute("cx", x(at));
                mark.setAttribute("cy", y(main.values[at]));
                mark.setAttribute("visibility", "visible");
            }
            const rows = [...opts.series]
                .sort((a, b) => Number(!!b.main) - Number(!!a.main))
                .filter((s) => s.values[at] !== null && s.values[at] !== undefined)
                .map((s) => ({ name: s.name, value: opts.yFormat(s.values[at]), main: !!s.main, key: s.main ? "line-main" : "line-context" }));
            tipRows(tip, opts.positions[at].heading, rows);
            place(x(at), plot.top);
        };
        const hide = () => {
            at = -1;
            hair.setAttribute("visibility", "hidden");
            mark.setAttribute("visibility", "hidden");
            tip.hidden = true;
        };
        const nearest = (event) => {
            const box = root.getBoundingClientRect();
            const px = event.clientX - box.left;
            return n === 1 ? 0 : Math.round(((px - plot.left) / (plot.right - plot.left)) * (n - 1));
        };
        root.addEventListener("pointermove", (e) => show(nearest(e)));
        root.addEventListener("pointerleave", hide);
        container.tabIndex = 0;
        container.onkeydown = (e) => {
            if (e.key === "ArrowLeft") show(at < 0 ? n - 1 : at - 1);
            else if (e.key === "ArrowRight") show(at < 0 ? n - 1 : at + 1);
            else if (e.key === "Escape") hide();
            else return;
            e.preventDefault();
        };
        container.onfocus = () => show(n - 1);
        container.onblur = hide;
    });

/**
 * columnChart(container, {
 *   label,
 *   columns: [{ value, heading, rows: [{ name, value }], tick }],
 *   reference: { value, name } | undefined,     a dashed line across the plot
 *   yFormat, height })
 */
export const columnChart = (container, opts) =>
    responsive(container, (width) => {
        const height = opts.height || 220;
        const n = opts.columns.length;
        const top = Math.max(...opts.columns.map((c) => c.value), opts.reference ? opts.reference.value : 0, 1);
        const ticks = niceTicks(0, top, 4);
        // Room above the plot for the name of the reference line, which may sit at its top.
        const margin = { left: 52, right: 16, top: opts.reference ? 26 : 12, bottom: 30 };
        const { root, plot, y, tip, place } = frame(container, width, height, margin, ticks, opts.yFormat, opts.label);
        const band = (plot.right - plot.left) / Math.max(1, n);
        const thick = Math.max(1, Math.min(24, band - 2));
        const cx = (i) => plot.left + band * (i + 0.5);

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
            const h = plot.bottom - yTop;
            const r = Math.min(4, thick / 2, h);
            // Rounded at the data end, square at the baseline.
            const d = h <= 0 ? "" : `M${x0},${plot.bottom}V${yTop + r}Q${x0},${yTop} ${x0 + r},${yTop}H${x0 + thick - r}Q${x0 + thick},${yTop} ${x0 + thick},${yTop + r}V${plot.bottom}Z`;
            const bar = svg("path", { class: "bar", d });
            root.append(bar);
            return bar;
        });
        if (opts.reference) {
            const ry = y(opts.reference.value);
            root.append(svg("line", { class: "reference", x1: plot.left, x2: plot.right, y1: ry, y2: ry }));
            root.append(svg("text", { class: "reference-label", x: plot.right, y: ry - 6, "text-anchor": "end" }, `${opts.reference.name} ${opts.yFormat(opts.reference.value)}`));
        }
        let at = -1;
        const show = (i) => {
            if (at >= 0) bars[at].classList.remove("lit");
            at = Math.max(0, Math.min(n - 1, i));
            bars[at].classList.add("lit");
            const c = opts.columns[at];
            tipRows(tip, c.heading, c.rows.map((r, k) => ({ ...r, main: k === 0, key: k === 0 ? "bar-key" : "none" })));
            place(cx(at), plot.top);
        };
        const hide = () => {
            if (at >= 0) bars[at].classList.remove("lit");
            at = -1;
            tip.hidden = true;
        };
        // The whole band is the column's target, not only its painted pixels.
        root.addEventListener("pointermove", (e) => {
            const box = root.getBoundingClientRect();
            const i = Math.floor((e.clientX - box.left - plot.left) / band);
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

/**
 * pieChart(container, {
 *   label,
 *   parts: [{ name, cls, value, share, rows: [{ name, value }] }],   clockwise from the top, in this order
 *   centre: { figure, caption } })                                   what the whole is
 *
 * A ring. A part too small to see is drawn 2 degrees wide, taken from the
 * largest part; what it really is stands in its label and in the page's table.
 */
export const pieChart = (container, opts) =>
    responsive(container, (width) => {
        container.replaceChildren();
        container.classList.add("chart", "pie");
        const ROOM = 86; // for the names, either side of the ring
        const R = Math.max(56, Math.min(104, (width - 2 * ROOM) / 2));
        const inner = R * 0.6;
        const height = Math.round(2 * R + 64);
        const cx = width / 2;
        const cy = height / 2;
        const root = svg("svg", { width, height, viewBox: `0 0 ${width} ${height}`, role: "img", "aria-label": opts.label });
        const tip = html("div", "tip");
        tip.hidden = true;
        container.append(root, tip);

        const parts = opts.parts.map((p, i) => ({ ...p, i, value: Math.max(0, p.value) }));
        const total = parts.reduce((sum, p) => sum + p.value, 0);
        const TURN = 2 * Math.PI;
        const LEAST = TURN / 180;
        const drawn = parts.filter((p) => p.value > 0);
        for (const p of drawn) p.sweep = (p.value / total) * TURN;
        if (drawn.length > 1) {
            let lent = 0;
            for (const p of drawn) if (p.sweep < LEAST) ((lent += LEAST - p.sweep), (p.sweep = LEAST));
            drawn.reduce((a, b) => (b.sweep > a.sweep ? b : a)).sweep -= lent;
        }
        const at = (angle, radius) => [cx + radius * Math.sin(angle), cy - radius * Math.cos(angle)];
        const xy = (angle, radius) => at(angle, radius).map((v) => v.toFixed(2)).join(",");
        let from = 0;
        for (const p of drawn) {
            const to = from + Math.min(p.sweep, TURN - 0.0001);
            const large = to - from > Math.PI ? 1 : 0;
            p.mid = (from + to) / 2;
            p.node = svg("path", { class: `slice ${p.cls}`, d: `M${xy(from, R)}A${R},${R} 0 ${large} 1 ${xy(to, R)}L${xy(to, inner)}A${inner},${inner} 0 ${large} 0 ${xy(from, inner)}Z` });
            root.append(p.node);
            from += p.sweep;
        }
        root.append(svg("text", { class: "pie-figure", x: cx, y: cy + 1, "text-anchor": "middle" }, opts.centre.figure));
        root.append(svg("text", { class: "pie-caption", x: cx, y: cy + 17, "text-anchor": "middle" }, opts.centre.caption));

        // Each part's name beside the ring, on the side its slice is on; names that would touch move apart.
        const STEP = 32;
        for (const right of [true, false]) {
            const side = drawn.filter((p) => Math.sin(p.mid) >= 0 === right).sort((a, b) => at(a.mid, R)[1] - at(b.mid, R)[1]);
            side.forEach((p, k) => (p.y = Math.max(at(p.mid, R + 12)[1], k ? side[k - 1].y + STEP : 14)));
            for (let k = side.length - 1; k >= 0; k--) side[k].y = Math.min(side[k].y, k === side.length - 1 ? height - 20 : side[k + 1].y - STEP);
            for (const p of side) {
                const x = right ? cx + R + 20 : cx - R - 20;
                root.append(svg("polyline", { class: "leader", points: `${xy(p.mid, R + 3)} ${xy(p.mid, R + 10)} ${(right ? x - 4 : x + 4).toFixed(2)},${(p.y - 4).toFixed(2)}` }));
                root.append(svg("text", { class: "pie-name", x, y: p.y, "text-anchor": right ? "start" : "end" }, p.label || p.name));
                root.append(svg("text", { class: "pie-share", x, y: p.y + 14, "text-anchor": right ? "start" : "end" }, p.share));
            }
        }

        let lit = -1;
        const hide = () => {
            if (lit >= 0) drawn[lit].node.classList.remove("lit");
            lit = -1;
            root.classList.remove("has-lit");
            tip.hidden = true;
        };
        const show = (k) => {
            if (!drawn.length) return;
            if (lit >= 0) drawn[lit].node.classList.remove("lit");
            lit = ((k % drawn.length) + drawn.length) % drawn.length;
            const p = drawn[lit];
            p.node.classList.add("lit");
            root.classList.add("has-lit");
            tipRows(tip, p.name, p.rows.map((r, n) => ({ ...r, main: n === 0, key: n === 0 ? `fill ${p.cls}` : "none" })));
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
