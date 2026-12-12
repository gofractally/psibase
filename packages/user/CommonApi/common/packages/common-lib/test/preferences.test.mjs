// The user's preferences (src/preferences.ts): what is kept, whose holds, what scheme an appearance comes to, and
// how a page's question of the DEVICE's scheme is answered with the person's choice.
import assert from "node:assert/strict";
import { test } from "node:test";

const { DEFAULT_PREFERENCES, MAX_KEPT, PREFERENCES_COOKIE, keptCookie, mediaInScheme, parseKept, preferences, preferencesOf, readPreferences, resolveScheme, withLearned, withPreferences } = await import("../src/preferences.ts");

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
