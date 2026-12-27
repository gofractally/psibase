// @vitest-environment happy-dom
// THE ONE FIELD A FIGURE IS TYPED IN (components/figure.tsx). What it shows is grouped by three as it is typed; what
// it holds, and tells the form, is the plain number. A key is given to it as a browser leaves the field after the
// key: the text it then holds and where the caret then is.
import { act, useState } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";

import { Figure } from "./components/figure";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    document.body.innerHTML = "";
});

/** Every number the field told its form, in order. */
const told: string[] = [];
function Held({ start, places }: { start: string; places: number }) {
    const [value, set] = useState(start);
    return (
        <>
            <Figure id="f" placeholder="0" value={value} set={(plain) => { told.push(plain); set(plain); }} places={places} />
            <button id="max" onClick={() => set("2500000.5")}>Max</button>
        </>
    ); // prettier-ignore
}
const mount = async (start = "", places = 8) => {
    told.length = 0;
    root = createRoot(document.body.appendChild(document.createElement("div")));
    await act(async () => root!.render(<Held start={start} places={places} />));
    const field = document.querySelector("#f") as HTMLInputElement;
    field.focus();
    return field;
};
/** A KEY: after it the field holds `raw`, the caret where "|" stands in it (none: at its end). `kind`: the key's kind as the browser names it. */
const key = async (field: HTMLInputElement, raw: string, kind?: string) => {
    const at = raw.indexOf("|"), value = raw.replace("|", ""), caret = at < 0 ? value.length : at; // prettier-ignore
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
        field.setSelectionRange(caret, caret);
        field.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: kind }));
    });
};
/** What the field shows, its caret marked. */
const shows = (field: HTMLInputElement) => field.value.slice(0, field.selectionStart ?? 0) + "|" + field.value.slice(field.selectionStart ?? 0);
const last = () => told[told.length - 1];

describe("the field a figure is typed in", () => {
    it("shows its number grouped by three, and is a decimal field with nothing offered by the browser; what another control writes is grouped as what is typed is", async () => {
        const field = await mount("1234567.5");
        expect([field.value, field.getAttribute("inputmode"), field.getAttribute("autocomplete"), field.getAttribute("placeholder"), told]).toEqual(["1,234,567.5", "decimal", "off", "0", []]);
        await act(async () => (document.querySelector("#max") as HTMLElement).click());
        expect(field.value).toBe("2,500,000.5");
    });

    it("100000 typed a digit at a time reads 100,000 with the caret after each digit; the form is told the plain number", async () => {
        const field = await mount();
        const seen: string[] = [];
        for (const digit of "100000") {
            await key(field, field.value + digit);
            seen.push(shows(field));
        }
        expect([seen, told]).toEqual([["1|", "10|", "100|", "1,000|", "10,000|", "100,000|"], ["1", "10", "100", "1000", "10000", "100000"]]);
    });

    it("a digit typed in the middle: the caret stays after it, whatever commas come or move", async () => {
        const field = await mount("12345");
        await key(field, "12,9|345");
        expect([shows(field), last()]).toEqual(["129|,345", "129345"]);
        await key(field, "7|129,345");
        expect([shows(field), last()]).toEqual(["7|,129,345", "7129345"]);
    });

    it("Backspace just after a comma takes the digit before it, Delete just before one the digit after it; a comma typed changes nothing", async () => {
        let field = await mount("1234");
        // (the caret stood after the comma of 1,234: the browser took the comma out)
        await key(field, "1|234", "deleteContentBackward");
        expect([shows(field), last()]).toEqual(["|234", "234"]);
        await act(async () => root?.unmount());
        field = await mount("12345");
        // (the caret stood before the comma of 12,345)
        await key(field, "12|345", "deleteContentForward");
        expect([shows(field), last()]).toEqual(["1,2|45", "1245"]);
        await key(field, "1,|,245", "insertText");
        expect([shows(field), last()]).toEqual(["1|,245", "1245"]);
    });

    it("takes no more places than its unit has, one point, and of what is pasted the number it says", async () => {
        const field = await mount("", 2);
        await key(field, "1234.567");
        expect([shows(field), last()]).toEqual(["1,234.56|", "1234.56"]);
        await key(field, " 1 000 000.50 USD", "insertFromPaste");
        expect([field.value, last()]).toEqual(["1,000,000.50", "1000000.50"]);
        await key(field, "1.5.2");
        expect([field.value, last()]).toEqual(["1.52", "1.52"]);
    });

    it("while a word is being composed the field is left as the input method writes it, and is read when the word is done", async () => {
        const field = await mount("12");
        await act(async () => void field.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })));
        await key(field, "12３４５", "insertCompositionText");
        // (nothing told, nothing regrouped under the method's hands)
        expect([field.value, told]).toEqual(["12３４５", []]);
        await act(async () => void field.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true })));
        expect([field.value, told]).toEqual(["12,345", ["12345"]]);
    });
});
