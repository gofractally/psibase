// THE LOST-UPDATE CASES OF AN APP'S SETTINGS, ON TODAY'S SURFACE (src/settings.ts as it is: one free-form document,
// written whole by whichever device saves).
//
// Each case is played with devices of one account over the one file and the one vault (settings-world.mjs), and says
// what the PERSON sees. Where today's helper already holds a case it is a plain test. Where it LOSES a change there
// are two tests side by side:
//   - the case written to the RIGHT outcome and marked `todo`: red today (the runner says so without failing the
//     run), and what the switch to one typed record with a conditional write (PR 3112) is to turn green;
//   - "…, TODAY: …": a plain test that pins exactly what the helper does instead, so that a change in that is seen.
//     When the `todo` beside it turns green this one turns red, and goes out together with the `todo` mark.
// Every wait is for the write itself: the page's own promise of `flush()` / `load()`, or the world's `written`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { world } from "./settings-world.mjs";

const SWITCH = "PR 3112 (one typed record, written with Files' conditional write)";

/** What the file says as every play of two devices starts: light, with Forum a favourite. */
const START = { appearance: "light", favourites: ["forum"] };

/**
 * THE PERSON'S TWO DEVICES, each with the app's page open and the file read. `told`: what each page was told to show
 * from here on, in order.
 */
const two = async () => {
    const w = world();
    const phone = w.device();
    const laptop = w.device();
    const onPhone = phone.open();
    onPhone.set(START);
    await onPhone.flush();
    const onLaptop = laptop.open();
    await onLaptop.load();
    await onPhone.load();
    const told = { phone: [], laptop: [] };
    onPhone.subscribe((v) => told.phone.push(v));
    onLaptop.subscribe((v) => told.laptop.push(v));
    return { w, phone, laptop, onPhone, onLaptop, told };
};

/** A change made on a page and saved: waited for by the page's own promise of the write. */
const save = async (page, patch) => {
    page.set(patch);
    await page.flush();
};

/** Each page reads the file again. */
const readAgain = async (...pages) => {
    for (const page of pages) await page.load();
};

const MINUTE = 60_000;

// ── A. Both devices have read the file. The phone changes one setting; the laptop, which has not read since, another.

const twoSettings = async () => {
    const play = await two();
    const { w, onPhone, onLaptop } = play;
    w.pass(MINUTE);
    await save(onPhone, { appearance: "dark" });
    w.pass(MINUTE);
    // (The laptop has not read the file since the phone saved.)
    await save(onLaptop, { favourites: ["forum", "tokens"] });
    await readAgain(onPhone, onLaptop);
    return play;
};

test(
    "A. TWO DEVICES, TWO SETTINGS: the phone turns dark mode on, the laptop (which has not read since) adds a favourite: both are there, on both devices, after each has read again",
    { todo: `${SWITCH}: a save that finds the file changed since it was read reads it again and re-applies its own change; today the second save writes its whole copy over the first` },
    async () => {
        const { w, onPhone, onLaptop } = await twoSettings();
        const both = { appearance: "dark", favourites: ["forum", "tokens"] };
        assert.deepEqual((await w.read()).values, both, "the file has the phone's dark mode AND the laptop's favourite");
        assert.deepEqual(onPhone.get(), both, "the phone shows both");
        assert.deepEqual(onLaptop.get(), both, "the laptop shows both");
    },
);

test("A, TODAY: the laptop's save writes its whole copy over the file: the phone's dark mode is gone, and the phone flips back to light at its next read", async () => {
    const { w, onPhone, onLaptop, told } = await twoSettings();
    const laptops = { appearance: "light", favourites: ["forum", "tokens"] };
    assert.deepEqual((await w.read()).values, laptops, "the file is the laptop's whole copy: the phone's dark mode is not in it");
    assert.deepEqual(onPhone.get(), laptops, "the phone is back on light");
    assert.deepEqual(told.phone.map((v) => v.appearance), ["dark", "light"], "the phone showed dark, and at its next read light again");
    assert.deepEqual(onLaptop.get(), laptops);
});

// ── B. The same setting changed on both.

test("B. TWO DEVICES, THE SAME SETTING: the one saved last stands, and the other device shows it after its next read: told once, nothing written, no going back", async () => {
    const { w, phone, onPhone, onLaptop, told } = await two();
    w.pass(MINUTE);
    await save(onPhone, { appearance: "dark" });
    w.pass(MINUTE);
    await save(onLaptop, { appearance: "auto" });
    const writes = w.writes;
    assert.equal((await w.read()).values.appearance, "auto", "the laptop's, saved last, stands");
    assert.equal(onPhone.get().appearance, "dark", "the phone shows its own until it reads");
    await readAgain(onPhone, onLaptop);
    assert.equal(onPhone.get().appearance, "auto", "the phone shows the standing one after its next read");
    assert.equal(onLaptop.get().appearance, "auto");
    // NO GOING BACK: reading again tells nothing more, the phone's next page starts with the standing one at once (from
    // the device's copy, before any read), and nothing of the phone's old choice is written by any of it.
    await readAgain(onPhone, onLaptop);
    assert.deepEqual(told.phone.map((v) => v.appearance), ["dark", "auto"], "the phone was told the standing one once");
    assert.deepEqual(told.laptop.map((v) => v.appearance), ["auto"]);
    const next = phone.open();
    const nextTold = [];
    next.subscribe((v) => nextTold.push(v.appearance));
    assert.equal(next.get().appearance, "auto", "the phone's next page starts with the standing one, before any read");
    await next.load();
    assert.deepEqual(nextTold, [], "and its read changes nothing");
    assert.equal(w.writes, writes, "nothing was written by all that reading");
    assert.equal((await w.read()).values.appearance, "auto");
});

test("B. THE ONE SAVED LAST STANDS, ALSO WHERE IT WAS CHOSEN FIRST: chosen on the phone, then on the laptop, and the laptop's save lands first: the phone's stands, and the laptop shows it after its next read", async () => {
    const { w, onPhone, onLaptop, told } = await two();
    w.pass(MINUTE);
    // (What the helper does, and what a save that is refused, read again and re-applied would do too. Whether the later
    // CHOICE should stand instead is not ruled here.)
    // Chosen on the phone first; its save is still waiting when the laptop chooses, a second later, and saves at once.
    onPhone.set({ appearance: "dark" });
    assert.equal(w.pass(1000), 0);
    await save(onLaptop, { appearance: "auto" });
    await onPhone.flush();
    assert.equal((await w.read()).values.appearance, "dark", "the phone's, saved last, stands, though the laptop's choice was the later one");
    assert.equal(onLaptop.get().appearance, "auto", "the laptop shows its own until it reads");
    await readAgain(onLaptop, onPhone);
    assert.equal(onLaptop.get().appearance, "dark", "the laptop shows the standing one after its next read");
    await readAgain(onLaptop, onPhone);
    assert.deepEqual(told.laptop.map((v) => v.appearance), ["auto", "dark"], "told once");
    assert.deepEqual(told.phone.map((v) => v.appearance), ["dark"]);
    assert.equal((await w.read()).values.appearance, "dark");
});

// ── C. A device whose write FAILS (the store refuses), and then the other device writes.

/** The phone turns dark mode on and the store refuses its save. A minute later the laptop adds a favourite, saved. Then the store takes the phone's writes again. */
const refusedThenTheOther = async () => {
    const play = await two();
    const { w, phone, onPhone, onLaptop } = play;
    w.pass(MINUTE);
    phone.refuses = "not enough fuel";
    const tried = phone.asked.writes;
    onPhone.set({ appearance: "dark" });
    // (The save is tried and refused. Whatever the page's promise says of that, the change is the device's alone.)
    await onPhone.flush().catch(() => undefined);
    assert.equal(phone.asked.writes, tried + 1, "the phone's save was tried");
    assert.deepEqual((await w.read()).values, START, "and refused: the file is as it was");
    assert.equal(onPhone.get().appearance, "dark", "the phone shows the change it could not save");
    assert.equal(onPhone.unwritten, true);
    w.pass(MINUTE);
    await save(onLaptop, { favourites: ["forum", "tokens"] });
    phone.refuses = null;
    return play;
};
const BOTH = { appearance: "dark", favourites: ["forum", "tokens"] };

test(
    "C. A SAVE THE STORE REFUSED, THEN THE OTHER DEVICE SAVES: when the phone's page tries again, its dark mode is written beside the laptop's favourite, not over it",
    { todo: `${SWITCH}: the second try finds the file changed, reads it again and re-applies the phone's change; today it writes the phone's whole copy over the file` },
    async () => {
        const { w, onPhone, onLaptop } = await refusedThenTheOther();
        await onPhone.flush();
        await readAgain(onLaptop, onPhone);
        assert.deepEqual((await w.read()).values, BOTH, "the file has the phone's dark mode AND the laptop's favourite");
        assert.deepEqual(onLaptop.get(), BOTH, "the laptop shows both");
        assert.deepEqual(onPhone.get(), BOTH, "the phone shows both");
    },
);

test("C, TODAY: the phone's page tries again and writes its whole copy over the file: the favourite the laptop saved is gone, from the file and from the laptop at its next read", async () => {
    const { w, onPhone, onLaptop, told } = await refusedThenTheOther();
    await onPhone.flush();
    await readAgain(onLaptop, onPhone);
    const phones = { appearance: "dark", favourites: ["forum"] };
    assert.deepEqual((await w.read()).values, phones, "the file is the phone's whole copy: the laptop's favourite is not in it");
    assert.deepEqual(onLaptop.get(), phones);
    assert.deepEqual(told.laptop.map((v) => v.favourites), [["forum", "tokens"], ["forum"]], "the laptop showed its new favourite, and at its next read no longer");
});

test(
    "C. A SAVE THE STORE REFUSED, THEN THE OTHER DEVICE SAVES: when the phone next opens the page, its dark mode is still there, and is written beside the laptop's favourite",
    { todo: `${SWITCH}: a change this device never wrote is re-applied over the file as read; today a file with a later date drops it` },
    async () => {
        const { w, phone, onLaptop } = await refusedThenTheOther();
        const next = phone.open();
        await next.load();
        await readAgain(onLaptop);
        assert.deepEqual((await w.read()).values, BOTH, "the file has the phone's dark mode AND the laptop's favourite");
        assert.deepEqual(next.get(), BOTH, "the phone shows both");
        assert.deepEqual(onLaptop.get(), BOTH, "the laptop shows both");
    },
);

test("C, TODAY: when the phone next opens the page, the file is newer than its unsaved change, and the change is dropped: dark mode is shown, and is gone after the read, with nothing written", async () => {
    const { w, phone } = await refusedThenTheOther();
    const writes = w.writes;
    const next = phone.open();
    const nextTold = [];
    next.subscribe((v) => nextTold.push(v.appearance));
    assert.equal(next.get().appearance, "dark", "the page starts with the unsaved change, from the device's copy");
    assert.equal(next.unwritten, true);
    await next.load();
    assert.equal(next.get().appearance, "light", "after its read the phone is back on light");
    assert.deepEqual(nextTold, ["light"]);
    assert.equal(next.unwritten, false, "and nothing waits to be written any more");
    assert.equal(w.writes, writes);
    assert.deepEqual((await w.read()).values, { appearance: "light", favourites: ["forum", "tokens"] }, "the file is the laptop's");
});

// ── D. A burst of changes on one device while the other writes in the middle of it.

const burstOverASave = async () => {
    const play = await two();
    const { w, phone, onPhone, onLaptop } = play;
    w.pass(MINUTE);
    play.before = { ...phone.asked };
    // The burst begins on the phone ...
    onPhone.set({ appearance: "dark" });
    assert.equal(w.pass(200), 0);
    onPhone.set({ appearance: "auto" });
    assert.equal(w.pass(200), 0);
    // ... the laptop adds a favourite, and its save lands ...
    await save(onLaptop, { favourites: ["forum", "tokens"] });
    play.midway = { ...phone.asked };
    // ... and the burst goes on, and stops.
    onPhone.set({ appearance: "dark" });
    assert.equal(w.pass(1500), 1, "the phone's write is started 1500 ms after its last change");
    await w.written(onPhone);
    play.after = { ...phone.asked };
    await readAgain(onPhone, onLaptop);
    return play;
};

test(
    "D. A BURST ON THE PHONE WHILE THE LAPTOP SAVES IN THE MIDDLE OF IT: the burst's last choice and the laptop's favourite are both there, on both devices",
    { todo: `${SWITCH}: the burst's write finds the file changed, reads it again and re-applies the phone's change; today it writes the phone's whole copy over the file` },
    async () => {
        const { w, onPhone, onLaptop } = await burstOverASave();
        assert.deepEqual((await w.read()).values, BOTH, "the file has the phone's dark mode AND the laptop's favourite");
        assert.deepEqual(onPhone.get(), BOTH, "the phone shows both");
        assert.deepEqual(onLaptop.get(), BOTH, "the laptop shows both");
    },
);

test("D, TODAY: the burst is ONE write, begun only when the changes stop, and it carries the phone's whole copy: the favourite the laptop saved in the middle is gone", async () => {
    const { w, onLaptop, told, before, midway, after } = await burstOverASave();
    // (The laptop's save was waited for, which is an answer of the vault's and the store's: by then the phone's helper
    // had done all it would do unasked, on any machine.)
    assert.deepEqual(midway, before, "by the time the laptop's save had landed, the phone had begun no write: it had asked the store and the vault nothing");
    assert.deepEqual(after, { ...before, seals: before.seals + 1, writes: before.writes + 1 }, "the whole burst is one write, with no read of the file before it");
    const phones = { appearance: "dark", favourites: ["forum"] };
    assert.deepEqual((await w.read()).values, phones, "the file is the phone's whole copy: the laptop's favourite is not in it");
    assert.deepEqual(onLaptop.get(), phones);
    assert.deepEqual(told.laptop.map((v) => v.favourites), [["forum", "tokens"], ["forum"]], "the laptop showed its new favourite, and at its next read no longer");
});

// ── E. The file is of a LATER form than this build knows.

test("E. A FILE OF A LATER FORM (a document of a later version; text that is no settings document) IS NOT WRITTEN OVER by a device that has not read it: the change stays on the device", async () => {
    for (const later of [JSON.stringify({ v: 2, at: 5000, record: { appearance: "light", language: "fr" } }), "settings, form 2: not the text this build reads"]) {
        const w = world();
        await w.put(later);
        const there = w.file;
        const phone = w.device();
        const page = phone.open();
        page.set({ appearance: "dark" });
        assert.equal(page.get().appearance, "dark", "the change is shown on this device");
        assert.equal(w.pass(1500), 1, "the write that was due is tried");
        // (It reads the file first and cannot. `flush` tries again and is the page's own promise for the try.)
        await page.flush();
        assert.equal(w.writes, 0, "nothing is written");
        assert.equal(w.file, there, "the file is the very one the later build put there");
        assert.equal(await w.text(), later);
        assert.equal(await page.load(), false, "which this build says it cannot read");
        assert.equal(page.unwritten, true, "and the change waits on the device");
        // The next page on this device still shows the change, and still writes nothing.
        const next = phone.open();
        assert.equal(next.get().appearance, "dark");
        await next.flush();
        assert.equal(w.writes, 0);
    }
});

test("E. A SETTING THIS BUILD DOES NOT KNOW, written by a later one, is still in the file after this build saves a change", async () => {
    const w = world();
    // (A later build keeps the person's language too. This build's page takes only what it knows, as Home's does: `clean`.)
    await w.put(JSON.stringify({ v: 1, at: 5000, values: { ...START, language: "fr" } }));
    const known = (v) => ({ ...(typeof v.appearance === "string" ? { appearance: v.appearance } : {}), ...(Array.isArray(v.favourites) ? { favourites: v.favourites } : {}) });
    const phone = w.device();
    const page = phone.open({ clean: known });
    await page.load();
    assert.deepEqual(page.get(), START, "this build shows what it knows of the file");
    w.pass(MINUTE);
    await save(page, { appearance: "dark" });
    assert.deepEqual((await w.read()).values, { appearance: "dark", favourites: ["forum"], language: "fr" }, "the language is still there beside the change");
    // ... and after the next page on this device saves another change,
    w.pass(MINUTE);
    await save(phone.open({ clean: known }), { favourites: [] });
    assert.deepEqual((await w.read()).values, { appearance: "dark", favourites: [], language: "fr" });
    // ... and after a device that changed something before it ever read the file saves that.
    w.pass(MINUTE);
    await save(w.device().open({ clean: known }), { appearance: "auto" });
    assert.deepEqual((await w.read()).values, { appearance: "auto", favourites: [], language: "fr" });
});

/** A later build keeps something of its own in the document, beside the settings. This build's page reads the file, and the person changes a setting. */
const LATER_MEMBER = { language: "fr" };
const memberBesideTheSettings = async () => {
    const w = world();
    await w.put(JSON.stringify({ v: 1, at: 5000, values: START, later: LATER_MEMBER }));
    const page = w.device().open();
    await page.load();
    w.pass(MINUTE);
    page.set({ appearance: "dark" });
    // (Kept beside the change, or nothing written at all and the save refused: either way it would still be there.)
    await page.flush().catch(() => undefined);
    return { w, page };
};

test(
    "E. A MEMBER OF THE DOCUMENT THIS BUILD DOES NOT KNOW (beside the settings, written by a later build) is still in the file after this build saves a change",
    { todo: `${SWITCH}: what this build does not know of the record is kept, or nothing is written; today the document is written anew with only the members this build knows` },
    async () => {
        const { w } = await memberBesideTheSettings();
        assert.deepEqual((await w.read()).later, LATER_MEMBER, "the later build's member is still in the file");
    },
);

test("E, TODAY: this build reads such a document as its own and writes it anew with only the members it knows: the later build's member is gone", async () => {
    const { w, page } = await memberBesideTheSettings();
    assert.deepEqual(await w.read(), { v: 1, at: w.time, values: { appearance: "dark", favourites: ["forum"] } }, "the file is this build's document, whole: nothing of the later build's member");
    assert.equal(page.unwritten, false);
});

/** This build's page has read (and written) the file. A later build, on another device, then writes it in its own form; and the person changes a setting on this page. */
const LATER_FORM = JSON.stringify({ v: 2, at: 90_000, record: { appearance: "light", favourites: ["forum"], language: "fr" } });
const laterFormAfterTheRead = async () => {
    const w = world();
    const page = w.device().open();
    page.set(START);
    await page.flush();
    w.pass(MINUTE);
    await w.put(LATER_FORM);
    const there = w.file;
    w.pass(MINUTE);
    page.set({ appearance: "dark" });
    // (Nothing written, and the save perhaps refused: either way the later build's file would still be there.)
    await page.flush().catch(() => undefined);
    return { w, page, there };
};

test(
    "E. A FILE THAT BECAME A LATER FORM AFTER THIS PAGE READ IT is not written over: the later build's file is still there, and the change stays on this device",
    { todo: `${SWITCH}: the write is refused because the file changed since it was read, and a file this build cannot read is left alone; today a page that has read the file once writes without looking again` },
    async () => {
        const { w, page, there } = await laterFormAfterTheRead();
        assert.equal(await w.text(), LATER_FORM, "the file still says what the later build wrote");
        assert.equal(w.file, there, "and is the very one it put there");
        assert.equal(page.get().appearance, "dark", "the change is still shown on this device");
    },
);

test("E, TODAY: a page that has read the file once writes without looking again: the later build's file is gone, and the file is this build's document", async () => {
    const { w, page } = await laterFormAfterTheRead();
    assert.deepEqual(await w.read(), { v: 1, at: w.time, values: { appearance: "dark", favourites: ["forum"] } }, "the file is this build's document: nothing of what the later build wrote");
    assert.equal(page.unwritten, false);
});
