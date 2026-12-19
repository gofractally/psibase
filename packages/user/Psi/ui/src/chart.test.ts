// What the charts draw: the ring's angles, a line's stretches and points, and what a place along a line says.
import { afterEach, describe, expect, it } from "vitest";

import { captionLines, lineChart, ringChart, runs, sweeps } from "./chart";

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

describe("a line among others", () => {
    const tidy = (text: string | null) => (text ?? "").replace(/\s+/g, " ").trim();
    const tip = (box: HTMLElement) => {
        const node = box.querySelector(".tip") as HTMLElement;
        return node.hidden ? null : [...node.children].map((row) => tidy([...row.children].map((part) => part.textContent).join(" ") || row.textContent));
    };
    const key = (box: HTMLElement, name: string) => box.dispatchEvent(new KeyboardEvent("keydown", { key: name }));
    const drawn = () => {
        const box = document.createElement("div");
        document.body.append(box);
        const stop = lineChart(box, {
            label: "prices",
            names: { main: "1 moon", context: "the other terms" },
            yFormat: String,
            positions: [
                { tick: "a", heading: "first", rows: [{ name: "psi a bond", value: "0.2000" }] },
                { tick: "", heading: "", rows: [] },
                { tick: "c", heading: "third", rows: [{ name: "nobody paid in", value: "–" }] },
                { tick: "d", heading: "fourth", rows: [{ name: "psi a bond", value: "0.5000" }, { name: "a year", value: "5.40%" }], others: [{ name: "3 moons", value: "0.3000" }] },
                { tick: "e", heading: "fifth", rows: [{ name: "psi a bond", value: "0.6000" }] },
            ],
            main: { values: [0.2, null, null, 0.5, 0.6] },
            context: [{ values: [null, null, 0.9, null, null] }, { values: [0.1, 0.2, null, 0.3, 0.4] }, { values: [null, null, null, null, null] }],
        });
        return { box, stop };
    };

    // THE FAULT THIS CATCHES: a line drawn across a place where it has no value, as if something had been sold there.
    it("is broken where it has no value", () => {
        expect(runs([1, null, 2, 3, null, null, 4])).toEqual([[0], [2, 3], [6]]);
        expect(runs([null, null])).toEqual([]);
        expect(runs([])).toEqual([]);
    });

    // THE FAULTS THIS CATCHES: a value of the main line with no point; a point where there is no value; the lines
    // behind drawn as the main one; a lone value of a line behind left out; a line drawn through a gap.
    it("has a point at each value of the line it is about, and the others thin behind it", () => {
        const { box, stop } = drawn();
        // The main line: one stretch of two (the fourth and fifth), and a point at each of its three values.
        expect([...box.querySelectorAll("path.line.main")].map((path) => (path.getAttribute("d")!.match(/[ML]/g) ?? []).join(""))).toEqual(["ML"]);
        expect(box.querySelectorAll("circle.dot.main").length).toBe(3);
        // Behind it: one line of two stretches, one lone value as a small point, and nothing of the line with no value.
        expect([...box.querySelectorAll("path.line.context")].map((path) => (path.getAttribute("d")!.match(/[ML]/g) ?? []).join(""))).toEqual(["ML", "ML"]);
        expect(box.querySelectorAll("circle.dot.context").length).toBe(1);
        expect([...box.querySelectorAll("text.tick")].map((node) => node.textContent)).toEqual(expect.arrayContaining(["a", "c", "d", "e"]));
        expect(box.querySelector("svg")!.getAttribute("aria-label")).toBe("prices");
        expect([...box.querySelectorAll(".legend > span")].map((node) => [node.textContent, node.firstElementChild!.className])).toEqual([
            ["1 moon", "key line-key"],
            ["the other terms", "key context-key"],
        ]);
        stop();
        box.remove();
    });

    // THE FAULT THIS CATCHES: lines named under the chart that are not in it.
    it("names the lines behind only where one of them has a value", () => {
        const box = document.createElement("div");
        const stop = lineChart(box, { label: "prices", names: { main: "1 moon", context: "the other terms" }, yFormat: String, positions: [{ tick: "a", heading: "first", rows: [] }], main: { values: [0.2] }, context: [{ values: [null] }, { values: [null] }] });
        expect([...box.querySelectorAll(".legend > span")].map((node) => node.textContent)).toEqual(["1 moon"]);
        stop();
    });

    // THE FAULTS THIS CATCHES: a place with nothing to say stopped at; the oldest said first; a place said under
    // another's heading; the line's key beside a place where the line has no value; the keys running off an end;
    // a line behind not named where it has a value, or keyed as the main one.
    it("says the newest place first, steps by the arrow keys past a place with nothing to say, and stops at the ends", () => {
        const { box, stop } = drawn();
        expect(tip(box)).toBeNull();
        box.dispatchEvent(new FocusEvent("focus"));
        expect(tip(box)).toEqual(["fifth", "0.6000 psi a bond"]);
        expect(box.querySelector(".cross")!.getAttribute("visibility")).toBe("visible");
        // (The fifth point is in the plot's upper half: what is said of it stands at the plot's foot, clear of it.)
        const top = () => (box.querySelector(".tip") as HTMLElement).style.top;
        expect(top()).toBe("190px");
        key(box, "ArrowRight");
        expect(tip(box)).toEqual(["fifth", "0.6000 psi a bond"]);
        key(box, "ArrowLeft");
        // (After the main line's own figures, each line behind that has a value there, with the gray key.)
        expect(tip(box)).toEqual(["fourth", "0.5000 psi a bond", "5.40% a year", "0.3000 3 moons"]);
        expect([...box.querySelectorAll(".tip .key")].map((node) => node.className)).toEqual(["key line-key", "key none", "key context-key"]);
        // The point said is the larger one, and only it.
        expect([...box.querySelectorAll("circle.dot.main")].map((dot) => dot.getAttribute("r"))).toEqual(["4", "5.5", "4"]);
        key(box, "ArrowLeft");
        // (The main line has no value at the third place: no key of the line stands beside what is said there.)
        expect(tip(box)).toEqual(["third", "– nobody paid in"]);
        expect([...box.querySelectorAll(".tip .key")].map((node) => node.className)).toEqual(["key none"]);
        expect([...box.querySelectorAll("circle.dot.main")].map((dot) => dot.getAttribute("r"))).toEqual(["4", "4", "4"]);
        key(box, "ArrowLeft");
        expect(tip(box)).toEqual(["first", "0.2000 psi a bond"]);
        // (The first point is in the lower half: what is said of it stands at the plot's head.)
        expect(top()).toBe("12px");
        key(box, "ArrowLeft");
        expect(tip(box)).toEqual(["first", "0.2000 psi a bond"]);
        key(box, "Escape");
        expect(tip(box)).toBeNull();
        expect(box.querySelector(".cross")!.getAttribute("visibility")).toBe("hidden");
        // From nowhere, the right arrow goes to the oldest.
        key(box, "ArrowRight");
        expect(tip(box)).toEqual(["first", "0.2000 psi a bond"]);
        box.dispatchEvent(new FocusEvent("blur"));
        expect(tip(box)).toBeNull();
        stop();
        box.remove();
    });
});
