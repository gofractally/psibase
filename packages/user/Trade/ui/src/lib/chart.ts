// A chart on a canvas, drawn AT MOST ONCE AN ANIMATION FRAME and only
// while it is on screen.
//
// THE MAIN THREAD'S WORK FOR AN EVENT: none here. The store notes what
// changed; in its one frame it calls `changed()`, which draws the chart
// once if it is on screen and otherwise only leaves it marked. A pointer
// move or a resize marks it and asks for one frame (`mark`); however many
// of them come before the frame, the frame draws once. A chart that is
// off screen or on a hidden tab is not drawn at all; it is drawn when it
// comes into view.

/** For the measurements: frames asked for and drawings made since the page started. */
export const frames = { asked: 0, drawn: 0 };

/** The charts' colours, as trade.css gives them for the user's appearance (light or dark). */
export type Palette = { green: string; red: string; pool: string; rule: string; axis: string; mark: string; ink: string; text: string; card: string };
const NAMES: [keyof Palette, string][] = [
    ["green", "--c-green"],
    ["red", "--c-red"],
    ["pool", "--c-pool"],
    ["rule", "--c-rule"],
    ["axis", "--c-axis"],
    ["mark", "--c-mark"],
    ["ink", "--c-ink"],
    ["text", "--c-text"],
    ["card", "--c-card"],
];

/** `#rrggbb` with an alpha, as a canvas colour. */
export const alpha = (hex: string, a: number): string => {
    const h = hex.replace("#", "");
    if (h.length !== 6) return hex;
    return `rgba(${parseInt(h.slice(0, 2), 16)},${parseInt(h.slice(2, 4), 16)},${parseInt(h.slice(4, 6), 16)},${a})`;
};

export abstract class Chart {
    width = 0;
    height = 0;
    visible = false;
    dirty = true;
    /** Where the pointer is over the chart, in its own pixels; null: not over it. */
    pointer: { x: number; y: number } | null = null;
    private pending = false;
    private ratio = 0;
    private colours: Palette | null = null;
    private ctx: CanvasRenderingContext2D | null;
    private undo: (() => void)[] = [];

    constructor(readonly canvas: HTMLCanvasElement) {
        this.ctx = canvas.getContext("2d");
        const sized = new ResizeObserver((entries) => {
            const box = entries[entries.length - 1].contentRect;
            this.width = Math.floor(box.width);
            this.height = Math.floor(box.height);
            this.mark();
        });
        sized.observe(canvas);
        const seen = new IntersectionObserver((entries) => {
            this.visible = entries[entries.length - 1].isIntersecting;
            if (this.visible && this.dirty) this.mark();
        });
        seen.observe(canvas);
        // The user chose another appearance: the colours are read again.
        const themed = new MutationObserver(() => {
            this.colours = null;
            this.mark();
        });
        themed.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "style", "data-scheme"] });
        const move = (e: PointerEvent) => {
            const box = canvas.getBoundingClientRect();
            this.pointer = { x: e.clientX - box.left, y: e.clientY - box.top };
            this.mark();
        };
        const leave = () => {
            this.pointer = null;
            this.mark();
        };
        canvas.addEventListener("pointermove", move, { passive: true });
        canvas.addEventListener("pointerdown", move, { passive: true });
        canvas.addEventListener("pointerleave", leave, { passive: true });
        this.undo.push(
            () => sized.disconnect(),
            () => seen.disconnect(),
            () => themed.disconnect(),
            () => canvas.removeEventListener("pointermove", move),
            () => canvas.removeEventListener("pointerdown", move),
            () => canvas.removeEventListener("pointerleave", leave),
        );
    }

    /** Something it shows changed, outside a frame: one frame is asked for, however often this is called. */
    mark() {
        this.dirty = true;
        if (this.pending || !this.visible) return;
        this.pending = true;
        frames.asked += 1;
        requestAnimationFrame(() => {
            this.pending = false;
            this.paint();
        });
    }

    /** Something it shows changed, and this IS the frame (the store's): drawn now, once, if on screen. */
    changed() {
        this.dirty = true;
        this.paint();
    }

    /** The drawing, if there is anything to draw and anybody to see it. */
    paint() {
        const ctx = this.ctx;
        if (!this.dirty || !this.visible || !ctx || this.width < 40 || this.height < 40) return;
        this.dirty = false;
        const ratio = Math.min(3, window.devicePixelRatio || 1);
        const [w, h] = [Math.round(this.width * ratio), Math.round(this.height * ratio)];
        if (this.canvas.width !== w || this.canvas.height !== h || this.ratio !== ratio) {
            this.canvas.width = w;
            this.canvas.height = h;
            this.ratio = ratio;
        }
        ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
        ctx.clearRect(0, 0, this.width, this.height);
        this.draw(ctx, this.width, this.height, this.palette());
        frames.drawn += 1;
    }

    palette(): Palette {
        if (!this.colours) {
            const style = getComputedStyle(this.canvas);
            const c = {} as Palette;
            for (const [name, property] of NAMES) c[name] = style.getPropertyValue(property).trim() || "#888888";
            this.colours = c;
        }
        return this.colours;
    }

    protected abstract draw(ctx: CanvasRenderingContext2D, width: number, height: number, c: Palette): void;

    destroy() {
        for (const off of this.undo) off();
        this.visible = false;
    }
}

/** An axis figure: short, with as many places as the size of the range needs. */
export const axisWords = (value: number, span: number): string => {
    if (!Number.isFinite(value)) return "";
    if (value !== 0 && Math.abs(value) < 1e-6) return value.toExponential(2);
    const places = span > 0 ? Math.max(0, Math.min(10, 2 - Math.floor(Math.log10(span)))) : 2;
    return value.toLocaleString("en-US", { maximumFractionDigits: places });
};

/** A large amount, short: 1.2K, 3.4M. */
export const shortWords = (value: number): string => {
    const a = Math.abs(value);
    if (a >= 1e9) return `${(value / 1e9).toLocaleString("en-US", { maximumFractionDigits: 2 })}B`;
    if (a >= 1e6) return `${(value / 1e6).toLocaleString("en-US", { maximumFractionDigits: 2 })}M`;
    if (a >= 1e4) return `${(value / 1e3).toLocaleString("en-US", { maximumFractionDigits: 1 })}K`;
    return value.toLocaleString("en-US", { maximumFractionDigits: a >= 100 ? 0 : a >= 1 ? 2 : 6 });
};

/**
 * The price axis' range for candles from `lo` to `hi`: a little air above and below, and never so narrow that the
 * figures beside the rules need more than a few places (one candle, or a flat price: at least 0.2% each way).
 */
export const priceRange = (lo: number, hi: number): { low: number; high: number } => {
    const pad = Math.max((hi - lo) * 0.12, hi * 0.002);
    return { low: lo - pad, high: hi + pad };
};

/**
 * WHERE LABELS GO SO THAT NONE IS PRINTED OVER ANOTHER. `wanted`: each label's centre and width, in the order of
 * their claim (the first is kept; a later one is kept only if it is clear of every one kept, by `gap`). A label is
 * moved inside `left`..`right` before it is tried. Returns, for each kept, its index and the x its text starts at.
 */
export const placeLabels = (wanted: { x: number; width: number }[], left: number, right: number, gap = 8): { index: number; x: number }[] => {
    const kept: { index: number; x: number; end: number }[] = [];
    for (let index = 0; index < wanted.length; index++) {
        const w = wanted[index];
        const x = Math.max(left, Math.min(right - w.width, w.x - w.width / 2));
        const end = x + w.width;
        if (kept.every((k) => x >= k.end + gap || end <= k.x - gap)) kept.push({ index, x, end });
    }
    return kept.map(({ index, x }) => ({ index, x }));
};
