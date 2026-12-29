// The user's preferences (src/preferences.ts): what is kept, whose holds, what scheme an appearance comes to, and
// how a page's question of the DEVICE's scheme is answered with the person's choice.
import assert from "node:assert/strict";
import { test } from "node:test";

const { DEFAULT_PREFERENCES, MAX_KEPT, PREFERENCES_COOKIE, keptCookie, makeSheetWatch, mediaInScheme, parseKept, preferences, preferencesOf, readPreferences, resolveScheme, withLearned, withPreferences } = await import("../src/preferences.ts");

const cookieOf = (kept) => keptCookie(kept, "net.example", true).split(";")[0];

test("nobody has chosen: auto, which is the device's scheme", () => {
    assert.deepEqual(DEFAULT_PREFERENCES, { appearance: "auto" });
    assert.deepEqual(preferencesOf(parseKept("")), { appearance: "auto" });
    assert.equal(resolveScheme("auto", true), "dark");
    assert.equal(resolveScheme("auto", false), "light");
});

test("a chosen appearance is that scheme whatever the device prefers", () => {
    for (const device of [true, false]) {
        assert.equal(resolveScheme("dark", device), "dark");
        assert.equal(resolveScheme("light", device), "light");
    }
});

test("anything that is not a value of a key is that key's default", () => {
    assert.deepEqual(readPreferences({ appearance: "sepia" }), { appearance: "auto" });
    assert.deepEqual(readPreferences(null), { appearance: "auto" });
    assert.deepEqual(readPreferences("dark"), { appearance: "auto" });
    assert.deepEqual(readPreferences({ appearance: "light", other: 1 }), { appearance: "light" });
});

test("each account keeps its own choice, and the one in front is whose holds", () => {
    let kept = withPreferences(parseKept(""), "alice", { appearance: "dark" });
    kept = withPreferences(kept, "bob", { appearance: "light" });
    assert.equal(kept.now, "bob");
    assert.deepEqual(preferencesOf(kept), { appearance: "light" });
    assert.deepEqual(preferencesOf(kept, "alice"), { appearance: "dark" });
    // Alice comes in front again and has chosen nothing new: hers is as she left it.
    kept = withPreferences(kept, "alice");
    assert.deepEqual(preferencesOf(kept), { appearance: "dark" });
    assert.deepEqual(preferencesOf(kept, "bob"), { appearance: "light" });
    // Signed out: nobody's, which is auto; what each chose is still kept.
    kept = withPreferences(kept, null);
    assert.equal(kept.now, "");
    assert.deepEqual(preferencesOf(kept), { appearance: "auto" });
    assert.deepEqual(preferencesOf(kept, "alice"), { appearance: "dark" });
    assert.deepEqual(preferencesOf(kept, "carol"), { appearance: "auto" });
});

test("what is kept survives the cookie, among a page's other cookies", () => {
    const kept = withPreferences(withPreferences(parseKept(""), "alice", { appearance: "dark" }), "bob-2", { appearance: "light" });
    const cookie = keptCookie(kept, "net.example", true);
    assert.match(cookie, new RegExp(`^${PREFERENCES_COOKIE}=[^;]+; Path=/; Max-Age=31536000; SameSite=Lax; Domain=net\\.example; Secure$`));
    assert.deepEqual(parseKept(`other=1; ${cookieOf(kept)}; more=%7B`), kept);
    // A host that is not a name of a network: no domain; plain http: not Secure.
    assert.match(keptCookie(kept, undefined, false), /SameSite=Lax$/);
});

test("a cookie that is not well made keeps nothing, and a name that is not an account's is not kept", () => {
    assert.deepEqual(parseKept(`${PREFERENCES_COOKIE}=%7Bnot`), { now: "", of: {} });
    assert.deepEqual(parseKept(`${PREFERENCES_COOKIE}=null`), { now: "", of: {} });
    const odd = encodeURIComponent(JSON.stringify({ now: "__proto__", of: { __proto__: { appearance: "dark" }, "A B": { appearance: "dark" }, alice: [1], bob: { appearance: "dark" } } }));
    assert.deepEqual(parseKept(`${PREFERENCES_COOKIE}=${odd}`), { now: "", of: { bob: { appearance: "dark" } } });
    assert.deepEqual(withPreferences(parseKept(""), "Not A Name", { appearance: "dark" }), { now: "", of: {} });
});

test("a key a later library wrote is kept as it is by this one", () => {
    const later = encodeURIComponent(JSON.stringify({ now: "alice", of: { alice: { appearance: "dark", motion: "reduced" } } }));
    const kept = withPreferences(parseKept(`${PREFERENCES_COOKIE}=${later}`), "alice", { appearance: "light" });
    assert.deepEqual(kept.of.alice, { appearance: "light", motion: "reduced" });
});

test("a device keeps the choices of the accounts chosen for last, and the cookie stays small", () => {
    let kept = parseKept("");
    for (let i = 0; i < MAX_KEPT + 5; i++) kept = withPreferences(kept, `account-${i}`, { appearance: "dark" });
    assert.equal(Object.keys(kept.of).length, MAX_KEPT);
    assert.equal(kept.of["account-0"], undefined);
    assert.ok(kept.of[`account-${MAX_KEPT + 4}`]);
    // An account that chooses again is the last to be dropped.
    kept = withPreferences(kept, "account-5", { appearance: "light" });
    assert.equal(Object.keys(kept.of).at(-1), "account-5");
    assert.ok(keptCookie(kept, "a-long-network-name.example.org", true).length < 2048);
});

test("a rule that asks the device for the chosen scheme always holds; one that asks for the other never does", () => {
    assert.equal(mediaInScheme("(prefers-color-scheme: dark)", "dark"), "(min-width: 0px)");
    assert.equal(mediaInScheme("(prefers-color-scheme: light)", "dark"), "(max-width: 0px) and (min-width: 1px)");
    assert.equal(mediaInScheme("(prefers-color-scheme:light)", "light"), "(min-width: 0px)");
    assert.equal(mediaInScheme("(PREFERS-COLOR-SCHEME: Dark)", "light"), "(max-width: 0px) and (min-width: 1px)");
});

test("the rest of a rule's condition is kept", () => {
    assert.equal(mediaInScheme("screen and (min-width: 700px) and (prefers-color-scheme: light)", "dark"), "screen and (min-width: 700px) and (max-width: 0px) and (min-width: 1px)");
    assert.equal(mediaInScheme("(prefers-color-scheme: dark) and (max-width: 700px)", "dark"), "(min-width: 0px) and (max-width: 700px)");
});

test("a rule that does not ask the device's scheme is left alone, and asked twice gives the same", () => {
    assert.equal(mediaInScheme("(max-width: 700px)", "dark"), undefined);
    assert.equal(mediaInScheme("print", "dark"), undefined);
    assert.equal(mediaInScheme("(prefers-color-scheme: dark)", "dark"), mediaInScheme("(prefers-color-scheme: dark)", "dark"));
});

test("where there is no page (a worker, a test), the query answers the defaults and never throws", () => {
    assert.deepEqual(preferences.current, { appearance: "auto" });
    assert.equal(preferences.scheme, "light");
    const stop = preferences.subscribe(() => assert.fail("nothing changes where there is no page"));
    stop();
});

test("a device LEARNS what an account keeps only where it has nothing of that account, and puts it in front only where nobody was", () => {
    const none = parseKept("");
    assert.deepEqual(withLearned(none, "alice", { appearance: "light", favourites: ["x"] }), { now: "alice", of: { alice: { appearance: "light" } } });
    // The account keeps no file yet: nothing is learnt, and the next page asks again.
    assert.equal(withLearned(none, "alice", {}), undefined);
    const bob = withPreferences(none, "bob", { appearance: "dark" });
    assert.deepEqual(withLearned(bob, "alice", { appearance: "light" }), { now: "bob", of: { bob: { appearance: "dark" }, alice: { appearance: "light" } } });
    // What the device has of the account stands; and nothing is learnt from what is not an answer, or for no account.
    assert.equal(withLearned(bob, "bob", { appearance: "light" }), undefined);
    assert.equal(withLearned(none, "alice", undefined), undefined);
    assert.equal(withLearned(none, "Not An Account", { appearance: "light" }), undefined);
});

// ---- THE RECORD OF WHAT IS KEPT IS READ BY AN ACCOUNT'S NAME, AND ONLY AN ENTRY OF THE RECORD'S OWN IS AN ACCOUNT'S.
// An account may bear a name every object has a member of. `constructor` is the one such name that has an account's
// form; the others (`toString`, `hasOwnProperty`, `__proto__`) reach the record only where a name is not held to that
// form first, which is `preferencesOf`, and are an entry only of a Kept made by hand.
/** A Kept made by hand: `entries` are its record's own, whatever their names. */
const byHand = (now, entries = []) => ({ now, of: Object.fromEntries(entries) });
/** A Kept made by hand whose record INHERITS alice's entry and has none of its own. */
const inheriting = () => ({ now: "", of: Object.create({ alice: { appearance: "dark", motion: "reduced" } }) });

test("with nothing kept, an account named `constructor` is learnt like any other", () => {
    for (const account of ["constructor", "alice"])
        for (const [how, none] of [
            ["from a parsed cookie", parseKept("")],
            ["from a Kept made by hand", byHand("")],
        ])
            // FAULT CAUGHT: a member every object has is taken for "this device has the account's", and nothing is learnt.
            assert.deepEqual(withLearned(none, account, { appearance: "light" }), { now: account, of: { [account]: { appearance: "light" } } }, `${account}, ${how}`);
});

test("once this device keeps the choice of an account named `constructor` it stands, as any other's", () => {
    for (const account of ["constructor", "alice"]) {
        const chosen = withPreferences(parseKept(""), account, { appearance: "dark" });
        for (const [how, kept] of [
            ["as it was chosen", chosen],
            ["through the cookie", parseKept(cookieOf(chosen))],
            ["in a Kept made by hand", byHand("", [[account, { appearance: "dark" }]])],
        ])
            // FAULT CAUGHT: the entry the record has of its own is not found, and what the device has is learnt over.
            assert.equal(withLearned(kept, account, { appearance: "light" }), undefined, `${account}, ${how}`);
    }
});

test("a round through the cookie gives an account named `constructor` its chosen appearance back, and a later choice keeps what else it has", () => {
    for (const account of ["constructor", "alice"]) {
        const kept = parseKept(cookieOf(withPreferences(parseKept(""), account, { appearance: "dark" })));
        // FAULT CAUGHT: the account's own entry is not found where its preferences are read: the defaults.
        assert.deepEqual([preferencesOf(kept), preferencesOf(kept, account)], [{ appearance: "dark" }, { appearance: "dark" }], account);
        const later = parseKept(`${PREFERENCES_COOKIE}=${encodeURIComponent(JSON.stringify({ now: account, of: { [account]: { appearance: "dark", motion: "reduced" } } }))}`);
        // FAULT CAUGHT: the account's own entry is not found where a choice is added to it: what else it had is dropped.
        assert.deepEqual(withPreferences(later, account, { appearance: "light" }).of[account], { appearance: "light", motion: "reduced" }, account);
    }
});

test("whatever the name, the preferences of an account are its own entry in the record: none, the defaults; another's is not its", () => {
    for (const name of ["constructor", "toString", "hasOwnProperty", "__proto__", "alice"]) {
        // FAULT CAUGHT: an entry of the record's own under that name is not found.
        assert.deepEqual([preferencesOf(byHand("", [[name, { appearance: "dark" }]]), name), preferencesOf(byHand(name, [[name, { appearance: "light" }]]))], [{ appearance: "dark" }, { appearance: "light" }], name);
        // FAULT CAUGHT: another account's entry is handed back for a name the record has no entry of.
        assert.deepEqual(preferencesOf(byHand("", [["bob", { appearance: "dark" }]]), name), { appearance: "auto" }, name);
    }
});

// AN ENTRY THE RECORD INHERITS IS NOBODY'S. (Where an account's preferences are read, and where a choice is added to
// what it has, none of the four names changes an answer: a member that is a function, or the bare prototype, holds
// no appearance and nothing to merge. An entry the record inherits does, so these rows hold those two reads.)
test("an entry the record inherits is not read as an account's preferences", () => {
    // FAULT CAUGHT: `preferencesOf` reads the record by index.
    assert.deepEqual(preferencesOf(inheriting(), "alice"), { appearance: "auto" });
});

test("nothing of an entry the record inherits is merged into an account's choice", () => {
    // FAULT CAUGHT: `withPreferences` reads the record by index.
    assert.deepEqual(withPreferences(inheriting(), "alice", { appearance: "light" }), { now: "alice", of: { alice: { appearance: "light" } } });
});

test("an entry the record inherits is not taken for what this device has of an account: the account is learnt", () => {
    // FAULT CAUGHT: `withLearned` reads the record by index.
    assert.deepEqual(withLearned(inheriting(), "alice", { appearance: "light" }), { now: "alice", of: { alice: { appearance: "light" } } });
});

// ---- A sheet that is a file is answered in the frame it first counts in (`makeSheetWatch`).
/** A page whose frames are run by hand: `frame()` runs what was asked for before the next frame's styles. */
const framed = ({ forced = true, patience, tail } = {}) => {
    const page = { forced, asked: [], answered: [], clock: 0 };
    const watch = makeSheetWatch({
        forced: () => page.forced,
        answer: (link) => {
            if (link.unreadable) throw new Error("another origin's");
            if (!link.arrived) return undefined;
            page.answered.push(link.name);
            return link.imports ? "imports" : "whole";
        },
        frame: (run) => page.asked.push(run),
        now: () => page.clock,
        ...(patience ? { patience } : {}),
        ...(tail ? { tail } : {}),
    });
    page.frame = () => {
        const run = page.asked.splice(0);
        for (const one of run) one();
        return run.length;
    };
    return { page, watch };
};

test("a sheet on its way is looked for at every frame, and answered in the first frame after it arrived: before its load event", () => {
    const { page, watch } = framed();
    const link = { name: "style.css", arrived: false };
    watch.await(link);
    assert.equal(page.asked.length, 1, "the next frame is asked for as soon as a sheet is awaited");
    page.frame();
    page.frame();
    assert.deepEqual(page.answered, [], "nothing to answer while the file has not arrived");
    // THE FILE ARRIVES: the browser applies it now, and says `load` in a later task. The next frame comes first.
    link.arrived = true;
    page.frame();
    assert.deepEqual(page.answered, ["style.css"], "answered in that frame's own callbacks, before its styles");
    // IT WAS READ WHOLE: it is let go in that frame, whether or not it ever says `load`.
    assert.equal(watch.size, 0);
    assert.equal(page.frame(), 0, "and nothing runs per frame after it");
    watch.settled(link);
    assert.deepEqual(page.answered, ["style.css"]);
});

test("a sheet that imports others is answered on for a short while (they may arrive after it), then let go: never for the whole patience", () => {
    const { page, watch } = framed({ tail: 2000 });
    const link = { name: "style.css", arrived: true, imports: true };
    watch.await(link);
    page.frame();
    page.clock = 1000;
    page.frame();
    assert.deepEqual(page.answered, ["style.css", "style.css"], "answered again while its imports may be arriving");
    page.clock = 2001;
    page.frame();
    assert.equal(watch.size, 0, "let go after the tail, with no load event");
    assert.equal(page.frame(), 0);
    assert.deepEqual(page.answered, ["style.css", "style.css"]);
    // (Its `load`, when it has one, lets it go at once.)
    const other = { name: "b.css", arrived: true, imports: true };
    watch.await(other);
    page.frame();
    watch.settled(other);
    page.frame();
    assert.equal(page.frame(), 0);
});

test("AN IDLE PAGE ASKS FOR NO FRAME: a link that is enabled again (its sheet is there, and it will say no load) is answered once", () => {
    const { page, watch } = framed();
    const link = { name: "theme.css", arrived: true };
    // (The theme switch of an app: disabled, enabled, sixty times.)
    let frames = 0;
    for (let i = 0; i < 60; i++) {
        watch.await(link);
        frames += page.frame();
        frames += page.frame();
        page.clock += 16;
    }
    assert.equal(page.answered.length, 60, "once for each time it was enabled, not once a frame");
    assert.equal(frames, 60);
    assert.equal(watch.size, 0);
    assert.equal(page.asked.length, 0, "and between them the page asks for no frame");
});

test("one frame is asked for at a time however many sheets are awaited, and a sheet awaited twice is one", () => {
    const { page, watch } = framed();
    const a = { name: "a.css", arrived: true };
    const b = { name: "b.css", arrived: false };
    watch.await(a);
    watch.await(b);
    watch.await(a);
    watch.arm();
    assert.equal(watch.size, 2);
    assert.equal(page.asked.length, 1);
    page.frame();
    assert.deepEqual(page.answered, ["a.css"]);
    assert.equal(watch.size, 1, "the one that was answered is let go; the other is still awaited");
    assert.equal(page.asked.length, 1);
});

test("under Auto nothing is answered and no frame is asked for; when the person then chooses, the awaited sheets' frames are watched from that moment", () => {
    const { page, watch } = framed({ forced: false });
    const link = { name: "style.css", arrived: false };
    watch.await(link);
    assert.equal(page.asked.length, 0);
    // (The dock's hello says Dark while the sheet is still on its way: `hold` arms the watch.)
    page.forced = true;
    watch.arm();
    assert.equal(page.asked.length, 1);
    link.arrived = true;
    page.frame();
    assert.deepEqual(page.answered, ["style.css"]);
    // And back to Auto while awaited: the frame that was asked for does nothing and asks for no other.
    page.forced = false;
    page.frame();
    assert.deepEqual(page.answered, ["style.css"]);
    assert.equal(page.asked.length, 0);
});

test("a sheet that cannot be read does not stop the others, and a link that never says load or error is not watched for ever", () => {
    const { page, watch } = framed({ patience: 1000 });
    const other = { name: "other-origin.css", arrived: true, unreadable: true };
    const mine = { name: "mine.css", arrived: true };
    const never = { name: "never.css", arrived: false };
    watch.await(other);
    watch.await(mine);
    watch.await(never);
    page.frame();
    assert.deepEqual(page.answered, ["mine.css"]);
    watch.settled(other);
    watch.settled(mine);
    page.clock = 999;
    page.frame();
    assert.equal(watch.size, 1);
    page.clock = 1001;
    page.frame();
    assert.equal(watch.size, 0, "left to its own event after a while");
    assert.equal(page.frame(), 0);
});
