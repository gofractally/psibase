import { describe, expect, it } from "vitest";

import { cellAt, keyOf, keysOfText } from "./keys";

const press = (key: string, more: Partial<{ ctrlKey: boolean; altKey: boolean; metaKey: boolean; shiftKey: boolean; isComposing: boolean }> = {}) =>
    keyOf({ key, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, ...more });

describe("a key, as a view hears it", () => {
    it("a character is itself; the names are clpsi's", () => {
        expect(press("a")).toEqual({ code: "a", ctrl: false, alt: false });
        expect(press("A", { shiftKey: true })).toEqual({ code: "A", ctrl: false, alt: false });
        expect(press(":")?.code).toBe(":");
        expect(press(" ")?.code).toBe(" ");
        expect(press("é")?.code).toBe("é");
        const names: [string, string][] = [["Enter", "Enter"], ["Escape", "Esc"], ["Tab", "Tab"], ["Backspace", "Backspace"], ["Delete", "Delete"], ["ArrowUp", "Up"], ["ArrowDown", "Down"], ["ArrowLeft", "Left"], ["ArrowRight", "Right"], ["Home", "Home"], ["End", "End"], ["PageUp", "PageUp"], ["PageDown", "PageDown"], ["F1", "F1"], ["F12", "F12"]];
        for (const [key, code] of names) expect(press(key)?.code, key).toBe(code);
        expect(press("Tab", { shiftKey: true })?.code).toBe("BackTab");
    });
    it("with Ctrl it is the letter and the mark, as a terminal sends Ctrl-G whatever the case", () => {
        expect(press("g", { ctrlKey: true })).toEqual({ code: "g", ctrl: true, alt: false });
        expect(press("G", { ctrlKey: true, shiftKey: true })).toEqual({ code: "g", ctrl: true, alt: false });
        expect(press("x", { altKey: true })).toEqual({ code: "x", ctrl: false, alt: true });
    });
    it("is not the terminal's: the browser's own shortcut, a modifier alone, a key no terminal sends, text being composed", () => {
        expect(press("r", { metaKey: true })).toBeUndefined();
        for (const key of ["Shift", "Control", "Alt", "Meta", "CapsLock", "Dead", "Process", "F13", "AudioVolumeUp", "Unidentified"]) expect(press(key), key).toBeUndefined();
        expect(press("a", { isComposing: true })).toBeUndefined();
    });
    it("text that arrives whole is its characters, a line's end Enter, and no control character", () => {
        expect(keysOfText("ab\r\nc\td\u0007").map((k) => k.code)).toEqual(["a", "b", "Enter", "c", "Tab", "d"]);
    });
});

describe("the cell under the pointer", () => {
    const box = { left: 10, top: 20, width: 800, height: 480 };
    it("is the cell of the grid that covers the terminal's screen", () => {
        expect(cellAt(box, 80, 24, 10, 20)).toEqual({ x: 0, y: 0 });
        expect(cellAt(box, 80, 24, 19.9, 39.9)).toEqual({ x: 0, y: 0 });
        expect(cellAt(box, 80, 24, 20, 40)).toEqual({ x: 1, y: 1 });
        expect(cellAt(box, 80, 24, 809, 499)).toEqual({ x: 79, y: 23 });
    });
    it("is none outside it, or where there is no grid", () => {
        expect(cellAt(box, 80, 24, 9, 30)).toBeUndefined();
        expect(cellAt(box, 80, 24, 810, 30)).toBeUndefined();
        expect(cellAt(box, 80, 24, 30, 500)).toBeUndefined();
        expect(cellAt({ ...box, width: 0 }, 80, 24, 30, 30)).toBeUndefined();
        expect(cellAt(box, 0, 24, 30, 30)).toBeUndefined();
    });
});
