// A list that draws only the rows on screen. The rows are a fixed
// height; the list keeps as many row elements as fit (plus two) and
// gives each the content of the index it stands for. A change to a row
// that is not on screen costs nothing; one that is costs the cells that
// actually differ (`put`).

/** DOM writes made by lists since the page started: for the measurements. */
export const writes = { text: 0, rows: 0 };

/** Sets an element's text only where it differs. */
export const put = (el: HTMLElement, text: string) => {
    const cell = el as HTMLElement & { _t?: string };
    if (cell._t !== text) {
        cell._t = text;
        el.textContent = text;
        writes.text += 1;
    }
};

type RowEl = HTMLElement & { _index: number; _tick: number };

export class VList {
    private spacer: HTMLElement;
    private pool: RowEl[] = [];
    private count = 0;
    private first = -1;
    private tick = 0;

    constructor(
        private host: HTMLElement,
        private rowHeight: number,
        private make: () => HTMLElement,
        private fill: (row: HTMLElement, index: number) => void,
    ) {
        host.style.overflowY = "auto";
        host.style.position = "relative";
        this.spacer = document.createElement("div");
        this.spacer.style.position = "relative";
        host.appendChild(this.spacer);
        host.addEventListener("scroll", () => this.draw(false), { passive: true });
    }

    /** The index a click inside the list was on; -1: none. */
    indexOf(target: EventTarget | null): number {
        let el = target as HTMLElement | null;
        while (el && el.parentElement !== this.spacer) el = el.parentElement;
        return el ? (el as RowEl)._index : -1;
    }

    setCount(count: number) {
        if (count !== this.count) {
            this.count = count;
            this.spacer.style.height = `${count * this.rowHeight}px`;
        }
        this.draw(true);
    }

    /** A new frame begins: a row is drawn at most once in it, however many of its changes are named. */
    begin() {
        this.tick += 1;
    }

    /** Draws index `index` again if it is on screen and was not drawn in this frame. */
    patch(index: number) {
        const at = index - this.first;
        if (this.first >= 0 && at >= 0 && at < this.pool.length) {
            const row = this.pool[at];
            if (row._index === index && row._tick !== this.tick) {
                row._tick = this.tick;
                this.fill(row, index);
                writes.rows += 1;
            }
        }
    }

    /** Every row on screen again. `all`: also those whose index did not change. */
    draw(all: boolean) {
        const height = this.host.clientHeight || this.rowHeight * 12;
        const first = Math.max(0, Math.min(Math.floor(this.host.scrollTop / this.rowHeight), Math.max(0, this.count - 1)));
        const shown = Math.min(this.count - first, Math.ceil(height / this.rowHeight) + 2);
        while (this.pool.length < shown) {
            const row = this.make() as RowEl;
            row.style.position = "absolute";
            row.style.left = "0";
            row.style.right = "0";
            row.style.height = `${this.rowHeight}px`;
            row._index = -1;
            row._tick = -1;
            this.spacer.appendChild(row);
            this.pool.push(row);
        }
        for (let i = 0; i < this.pool.length; i++) {
            const row = this.pool[i];
            if (i >= shown) {
                if (row._index !== -1) {
                    row.style.display = "none";
                    row._index = -1;
                }
                continue;
            }
            const index = first + i;
            if (row._index !== index) {
                if (row._index === -1) row.style.display = "";
                row.style.transform = `translateY(${index * this.rowHeight}px)`;
                row._index = index;
                this.fill(row, index);
                writes.rows += 1;
            } else if (all) {
                this.fill(row, index);
                writes.rows += 1;
            }
        }
        this.first = first;
    }
}
