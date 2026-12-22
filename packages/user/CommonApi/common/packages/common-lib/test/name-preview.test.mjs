// The image of a name as it is typed (src/name-preview.ts): drawn at once and at every keystroke from the typed
// name alone, the empty place where nothing is typed, the robot when its parts have arrived, and never a write to
// the field.
import assert from "node:assert/strict";
import { test } from "node:test";

const { emptyCoin, personCoin } = await import("../src/person-coin.ts");
const { namePreview, namePreviewOf, typedName } = await import("../src/name-preview.ts");
const { ROBOT_PARTS } = await import("../src/robot-parts.ts");

/** A field and a place, as far as the piece goes: what was listened for, what was drawn, what was written. */
const page = (typed = "") => {
    const listeners = new Set();
    const drawn = [];
    const written = [];
    let value = typed;
    const field = {
        get value() {
            return value;
        },
        set value(next) {
            written.push(next);
            value = next;
        },
        addEventListener: (type, listener) => void (type === "input" && listeners.add(listener)),
        removeEventListener: (type, listener) => void (type === "input" && listeners.delete(listener)),
    };
    const place = {
        get innerHTML() {
            return drawn[drawn.length - 1] ?? "";
        },
        set innerHTML(markup) {
            drawn.push(markup);
        },
    };
    /** The person types: the field holds `text`, and the field says so. */
    const type = (text) => {
        value = text;
        for (const listener of [...listeners]) listener();
    };
    return { field, place, drawn, written, listeners, type };
};

test("a typed text as the name it would be: small letters, nothing round it", () => {
    assert.equal(typedName("  Alice7 "), "alice7");
    assert.equal(typedName("ALICE-7"), "alice-7");
    assert.equal(typedName("   "), "");
});

test("the image of a name is that account's image at 64 pixels, and the empty place where there is no name", () => {
    assert.equal(namePreviewOf("alice7"), personCoin("alice7", { size: 64 }).svg);
    assert.equal(namePreviewOf("alice7", { robots: ROBOT_PARTS }), personCoin("alice7", { size: 64, robots: ROBOT_PARTS }).svg);
    assert.equal(namePreviewOf("alice7", { size: 96, robots: ROBOT_PARTS }), personCoin("alice7", { size: 96, robots: ROBOT_PARTS }).svg);
    assert.equal(namePreviewOf(""), emptyCoin(64));
    assert.equal(namePreviewOf("", { size: 96, robots: ROBOT_PARTS }), emptyCoin(96));
    // Not the image of the account whose name is empty.
    assert.notEqual(namePreviewOf(""), personCoin("", { size: 64 }).svg);
});

test("drawn at once, and again at every keystroke, from what is typed alone", () => {
    const { field, place, drawn, type } = page();
    const preview = namePreview(field, place, { robots: ROBOT_PARTS });
    assert.deepEqual(drawn, [emptyCoin(64)], "nothing typed: the empty place, at once");
    const typed = ["a", "al", "ali", "alic", "alice", "alice7"];
    for (const text of typed) {
        type(text);
        assert.equal(place.innerHTML, personCoin(text, { size: 64, robots: ROBOT_PARTS }).svg, text);
    }
    assert.equal(drawn.length, 1 + typed.length, "one drawing a keystroke");
    // Each letter more is another account: another image.
    assert.equal(new Set(drawn).size, drawn.length);
    // All taken out again: the empty place.
    type("");
    assert.equal(place.innerHTML, emptyCoin(64));
    preview.stop();
});

test("the image is of the name as it would be made: capitals and spaces round it change nothing, and nothing is drawn twice", () => {
    const { field, place, drawn, type } = page("Alice7");
    namePreview(field, place, { robots: ROBOT_PARTS, size: 96 });
    assert.deepEqual(drawn, [personCoin("alice7", { size: 96, robots: ROBOT_PARTS }).svg]);
    type("ALICE7 ");
    type(" alice7");
    assert.equal(drawn.length, 1, "the same name: not drawn again");
    type("alice8");
    assert.deepEqual(drawn.slice(1), [personCoin("alice8", { size: 96, robots: ROBOT_PARTS }).svg]);
});

test("a page whose names follow another rule says how a typed text is read", () => {
    const { field, place, type } = page("Shop 4");
    namePreview(field, place, { nameOf: (typed) => typed.replace(/\s+/g, "-").toLowerCase() });
    assert.equal(place.innerHTML, personCoin("shop-4", { size: 64 }).svg);
    type("Shop 5");
    assert.equal(place.innerHTML, personCoin("shop-5", { size: 64 }).svg);
});

test("the rim is drawn at once and the robot when its parts have arrived", async () => {
    let arrive;
    const parts = new Promise((done) => (arrive = done));
    const { field, place, drawn, type } = page("alice7");
    namePreview(field, place, { robots: parts });
    assert.deepEqual(drawn, [personCoin("alice7", { size: 64 }).svg], "the rim, the field empty");
    type("bob2");
    assert.equal(place.innerHTML, personCoin("bob2", { size: 64 }).svg);
    arrive(ROBOT_PARTS);
    await parts;
    await Promise.resolve();
    assert.equal(place.innerHTML, personCoin("bob2", { size: 64, robots: ROBOT_PARTS }).svg, "the robot of what is typed now");
    assert.equal(drawn.length, 3);
    type("carol3");
    assert.equal(place.innerHTML, personCoin("carol3", { size: 64, robots: ROBOT_PARTS }).svg);
});

test("parts that could not be fetched leave the rim, and nothing is thrown", async () => {
    const parts = Promise.reject(new Error("not served"));
    const { field, place, type } = page("alice7");
    namePreview(field, place, { robots: parts });
    await parts.catch(() => {});
    await Promise.resolve();
    type("bob2");
    assert.equal(place.innerHTML, personCoin("bob2", { size: 64 }).svg);
});

test("the field is the page's: it is read and never written; after stop() nothing is drawn and nothing is listened for", async () => {
    let arrive;
    const parts = new Promise((done) => (arrive = done));
    const { field, place, drawn, written, listeners, type } = page("Alice7");
    const preview = namePreview(field, place, { robots: parts });
    type("Bob2");
    assert.deepEqual(written, [], "the field was not written to");
    assert.equal(listeners.size, 1);
    const before = drawn.length;
    preview.stop();
    assert.equal(listeners.size, 0);
    type("carol3");
    preview.draw();
    arrive(ROBOT_PARTS);
    await parts;
    await Promise.resolve();
    assert.equal(drawn.length, before, "nothing drawn after stop");
});

test("draw() draws what the field holds now, where the page changed the field itself", () => {
    const { field, place, drawn } = page("");
    const preview = namePreview(field, place, {});
    field.value = "dave4"; // (the page's own write: no keystroke is heard)
    assert.equal(drawn.length, 1);
    preview.draw();
    assert.equal(place.innerHTML, personCoin("dave4", { size: 64 }).svg);
});
