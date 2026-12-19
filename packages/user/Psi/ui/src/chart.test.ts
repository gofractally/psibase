// The ring's angles: what each part is drawn as.
import { afterEach, describe, expect, it } from "vitest";

import { captionLines, ringChart, sweeps } from "./chart";

const TURN = 2 * Math.PI;
const degrees = (values: number[]) => sweeps(values).map((sweep) => Number(((sweep / TURN) * 360).toFixed(3)));

describe("a chart made before its box is in the page", () => {
    const width = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    afterEach(() => width && Object.defineProperty(HTMLElement.prototype, "clientWidth", width));

    // THE FAULT THIS CATCHES: the chart painted 280 wide in a wider box until the browser tells of the box's
    // size, a frame later (seen in WebKit: a small ring for a tenth of a second).
    it("is drawn to the box's width in the same turn, once the box is there", async () => {
        // (The played document lays nothing out: a box in the page is 362 wide here, one that is not has no width.)
        Object.defineProperty(HTMLElement.prototype, "clientWidth", {
            configurable: true,
            get(this: HTMLElement) {
                return this.isConnected ? 362 : 0;
            },
        });
        const box = document.createElement("div");
        const stop = ringChart(box, { label: "parts", centre: { figure: "3", caption: "in all" }, parts: [{ name: "a", cls: "liquid", value: 1, share: "33.3%", rows: [] }, { name: "b", cls: "bonds", value: 2, share: "66.6%", rows: [] }] });
        expect(box.querySelector("svg")!.getAttribute("width")).toBe("280");
        document.body.append(box);
        await Promise.resolve();
        expect(box.querySelector("svg")!.getAttribute("width")).toBe("362");
        expect(box.querySelectorAll(".slice").length).toBe(2);
        stop();
        box.remove();
    });
});

describe("the ring's parts", () => {
    // THE FAULTS THIS CATCHES: parts that do not make the whole turn; a part drawn as another's share; a part
    // too small to see, or to point at; what a small part is lent taken from a part that has little itself.
    it("are each drawn as their share of the turn, and never under 2 degrees", () => {
        expect(degrees([1, 1, 2])).toEqual([90, 90, 180]);
        // 0.1% and 0.2% of the turn would be 0.36 and 0.72 degrees: each is 2, out of the largest part's.
        expect(degrees([1, 997, 2])).toEqual([2, 356, 2]);
        expect(sweeps([1, 997, 2]).reduce((sum, sweep) => sum + sweep, 0)).toBeCloseTo(TURN, 12);
        // A part alone is the whole turn.
        expect(degrees([5])).toEqual([360]);
        expect(sweeps([])).toEqual([]);
    });

    // THE FAULT THIS CATCHES: the words in the ring's hole drawn over the ring where the ring is small.
    it("have what the whole is said in the hole, on two lines where one does not fit", () => {
        // (The widest ring's hole has 108 pixels for words; a phone's about 90.)
        expect(captionLines("issued or promised", 108)).toEqual(["issued or promised"]);
        expect(captionLines("issued or promised", 90)).toEqual(["issued or", "promised"]);
        expect(captionLines("of all the psi there is", 72)).toEqual(["of all the", "psi there is"]);
        expect(captionLines("promised", 20)).toEqual(["promised"]);
    });
});
