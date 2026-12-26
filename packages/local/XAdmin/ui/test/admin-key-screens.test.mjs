// THE SCREENS OF THE NODE ADMIN'S SECRET KEY (gofractally/psibase#3019):
// what each does with the node, in which order, and what its fields are to
// a password manager.
//
// The first part RUNS the screens' steps (src/lib/admin-key-setup.ts: the
// functions the screens call, and nothing else decides what is sent)
// against a node that records what it was asked.
//
// The second part READS the screens' source (src/admin-login/*.tsx), as
// test/quiet-fields.test.mjs reads the pages': this runner cannot draw a
// .tsx file. It holds the fields to the attributes a password manager goes
// by, and the screens to having no place to keep a key. It does not show
// that a browser draws them, nor what any password manager does with them.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { mock } from "node:test";

import { AdminKeyError, KEY_FAULTS } from "../src/lib/admin-key.ts";
import { KEEP_FIRST, finishMadeKey, keyNotGiven, makeAdminKey, setUpOwnKey, signInByKey } from "../src/lib/admin-key-setup.ts";
// (By name through the module: a step that is not there yet fails its own case and no other.)
import * as steps from "../src/lib/admin-key-setup.ts";
import { AdminLoginError, wasCancelled } from "../src/lib/admin-login.ts";

const vectors = JSON.parse(readFileSync(new URL("../../../../../libraries/psibase/common/tests/wif-vectors.json", import.meta.url), "utf8"));
const hex = (bytes) => Buffer.from(bytes).toString("hex");

const PASSWORD = "one-time password of the node";
const TEXT = "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617";
const BYTES = "0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d";

/**
 * The node's side of the key's way in (`KeyRoute`), recording what it is
 * asked: the one-time password is right or it is not, and is spent by a
 * set-up and by nothing else.
 */
const node = ({ password = PASSWORD, admin = BYTES } = {}) => {
    const n = { asked: [], given: [], spent: false, enrolled: undefined };
    const check = (said) => {
        if (n.spent) throw new AdminLoginError(409, "The one-time password was used already.");
        if (said !== password) throw new AdminLoginError(403, "Wrong password.");
    };
    n.keyPassword = async (said) => {
        n.asked.push(["keyPassword", said]);
        check(said);
    };
    n.enrollKey = async (said, key) => {
        n.asked.push(["enrollKey", said, hex(key)]);
        n.given.push(key);
        check(said);
        n.spent = true;
        n.enrolled = hex(key);
        return { answer: "made" };
    };
    n.signInKey = async (key) => {
        n.asked.push(["signInKey", hex(key)]);
        n.given.push(key);
        if (hex(key) !== admin) return { answer: "refused", words: "This is not the secret key of this node's admin." };
        return { answer: "unlocked" };
    };
    return n;
};

// ------------------------------------------------------------------ the steps, run

test("a made key: the password is checked before a key is made, and spent only when the person says they kept it", async () => {
    const n = node();
    // "Continue" with a wrong password: said at once, in the node's words, and no key is made or shown.
    const random = mock.method(crypto, "getRandomValues");
    await assert.rejects(makeAdminKey(n, "wrong"), (e) => e instanceof AdminLoginError && e.message === "Wrong password.");
    assert.equal(random.mock.callCount(), 0, "a key was made for a password the node refused");
    // With the right one: the node is asked whether the password is right, and nothing more; then the key is made.
    const text = await makeAdminKey(n, PASSWORD);
    assert.equal(random.mock.callCount(), 1);
    random.mock.restore();
    assert.match(text, /^[KL][1-9A-HJ-NP-Za-km-z]{51}$/);
    assert.deepEqual(n.asked, [["keyPassword", "wrong"], ["keyPassword", PASSWORD]]);
    assert.equal(n.spent, false, "the one-time password was spent before the key was shown");

    // "Finish set-up" before the box is ticked: refused on the page, and the node is asked nothing.
    await assert.rejects(finishMadeKey(n, PASSWORD, text, false), (e) => e.message === KEEP_FIRST && !e.message.includes(text));
    for (const not of [undefined, null, 1, "true", {}]) await assert.rejects(finishMadeKey(n, PASSWORD, text, not), (e) => e.message === KEEP_FIRST);
    assert.equal(n.asked.length, 2);
    assert.equal(n.spent, false, "the one-time password was spent before the person said they kept the key");

    // Ticked: the key that was shown is the one that is set up (its 32 bytes), once, and the bytes are wiped.
    assert.deepEqual(await finishMadeKey(n, PASSWORD, text, true), { answer: "made" });
    assert.equal(n.asked.length, 3);
    assert.equal(n.asked[2][0], "enrollKey");
    assert.equal(n.asked[2][1], PASSWORD);
    assert.equal(n.spent, true);
    assert.equal(hex(n.given[0]), "00".repeat(32), "the key's bytes were not wiped after the set-up");
    // That key signs in afterwards: what was shown to the person is what the node was given.
    const later = node({ admin: n.enrolled });
    assert.deepEqual(await signInByKey(later, text), { answer: "unlocked" });
    assert.match(KEEP_FIRST, /^[A-Z].*kept.*\.$/);
});

test("a key of one's own: a malformed one is refused on the page before anything is sent", async () => {
    // Every malformed form of the shared file, and what is no key at all: the node is asked NOTHING (not even
    // whether the password is right), and the refusal is the page's sentence for the fault.
    const n = node();
    for (const v of vectors.invalid) await assert.rejects(setUpOwnKey(n, PASSWORD, v.text), (e) => e instanceof AdminKeyError && e.fault === v.error && e.message === KEY_FAULTS[v.error], v.name);
    for (const not of [BYTES, `0x${BYTES}`, "correct horse battery staple", "", "   ", undefined]) await assert.rejects(setUpOwnKey(n, PASSWORD, not), AdminKeyError, String(not));
    assert.deepEqual(n.asked, [], "the node was asked something with a text that is no key");
    assert.equal(n.spent, false);

    // A well-formed one, in each spelling: one request, with its 32 bytes and the password; wiped after.
    for (const v of vectors.valid.slice(0, 4)) {
        const each = node();
        assert.deepEqual(await setUpOwnKey(each, PASSWORD, ` ${v.wif}\n`), { answer: "made" });
        assert.deepEqual(each.asked, [["enrollKey", PASSWORD, v.secret]], v.name);
        assert.equal(hex(each.given[0]), "00".repeat(32), v.name);
    }
    // A wrong password with a good key: the node's words, the password is not spent, and the bytes are wiped.
    const wrong = node();
    await assert.rejects(setUpOwnKey(wrong, "wrong", TEXT), (e) => e instanceof AdminLoginError && e.message === "Wrong password." && !e.message.includes(TEXT));
    assert.equal(wrong.spent, false);
    assert.equal(hex(wrong.given[0]), "00".repeat(32));
});

test("signing in with the key: only a well-formed key is sent, the node's answer is said as it is, and the bytes are wiped", async () => {
    const n = node();
    for (const v of vectors.invalid) await assert.rejects(signInByKey(n, v.text), (e) => e instanceof AdminKeyError && e.fault === v.error, v.name);
    assert.deepEqual(n.asked, []);
    assert.deepEqual(await signInByKey(n, TEXT), { answer: "unlocked" });
    assert.deepEqual(n.asked, [["signInKey", BYTES]]);
    // Another key than the admin's: the node's own answer, as it gave it.
    assert.deepEqual(await signInByKey(n, "KzemDKfhswSFieJS1XgU29YjknoABw1wW8BjeXVA3eAnkWMXJ7Di"), { answer: "refused", words: "This is not the secret key of this node's admin." });
    for (const key of n.given) assert.equal(hex(key), "00".repeat(32));
    // The node refuses the request itself: its words, unchanged, and the key wiped.
    const refusing = { signInKey: async (key) => (refusing.key = key, Promise.reject(new AdminLoginError(429, "Too many wrong tries; wait 4 seconds."))) };
    await assert.rejects(signInByKey(refusing, TEXT), (e) => e.status === 429 && e.message === "Too many wrong tries; wait 4 seconds.");
    assert.equal(hex(refusing.key), "00".repeat(32));
});

// ------------------------------------------------------------------ a typed key does not stay in its field

/** A field as the steps use one: all they need of it is what it holds. */
const fieldOf = (text) => ({ value: text });
const OTHER = "KzemDKfhswSFieJS1XgU29YjknoABw1wW8BjeXVA3eAnkWMXJ7Di";
const MISTYPED = `${TEXT.slice(0, 20)}${TEXT[20] === "x" ? "y" : "x"}${TEXT.slice(21)}`;

test("a typed key is taken out of its field as it is read: the sign-in's field is empty whatever the node says", async () => {
    // The fault: the key's text left in the document while the tab is open, after a sign-in that keeps the screen up.
    const seen = [];
    const watching = (field, n) => ({ signInKey: async (key) => (seen.push(field.value), n.signInKey(key)) });
    // The right key: signed in, and the field was empty BEFORE the node was asked.
    let field = fieldOf(TEXT);
    let n = node();
    assert.deepEqual(await steps.signInByKeyTyped(watching(field, n), field), { answer: "unlocked" });
    assert.deepEqual(seen, [""], "the field still held the key while the node was asked");
    assert.equal(field.value, "");
    assert.deepEqual(n.asked, [["signInKey", BYTES]]);
    // A well-formed key that is not the admin's: the node's answer keeps the screen up, and the field is empty.
    field = fieldOf(OTHER);
    assert.equal((await steps.signInByKeyTyped(n, field)).answer, "refused");
    assert.equal(field.value, "");
    // The vault's answers that keep the screen up after a sign-in (a key that waits, too many wrong tries).
    for (const kept of [{ answer: "waiting", words: "This secret key is waiting." }, { answer: "refused", words: "Too many wrong tries; wait 4 seconds." }]) {
        field = fieldOf(TEXT);
        assert.deepEqual(await steps.signInByKeyTyped({ signInKey: async () => kept }, field), kept);
        assert.equal(field.value, "", kept.words);
    }
    // The node refuses the request, or does not answer at all.
    for (const thrown of [new AdminLoginError(429, "Too many wrong tries; wait 4 seconds."), new TypeError("Failed to fetch")]) {
        field = fieldOf(TEXT);
        await assert.rejects(steps.signInByKeyTyped({ signInKey: async () => Promise.reject(thrown) }, field), (e) => e === thrown);
        assert.equal(field.value, "", thrown.message);
    }
    // A text that is no key (one character wrong: all but the key): refused on the page, nothing is sent, and it is not left there either.
    n = node();
    field = fieldOf(MISTYPED);
    await assert.rejects(steps.signInByKeyTyped(n, field), AdminKeyError);
    assert.equal(field.value, "");
    assert.deepEqual(n.asked, []);
    // Nothing typed: said so, and the node is asked nothing.
    for (const empty of [fieldOf(""), fieldOf("  \n"), null, undefined]) {
        await assert.rejects(steps.signInByKeyTyped(n, empty), (e) => e instanceof Error && e.message === steps.NO_KEY_TYPED);
        if (empty) assert.equal(empty.value, "");
    }
    assert.deepEqual(n.asked, []);
    assert.equal(steps.NO_KEY_TYPED, "Paste or type the secret key first.");
});

test("a typed key is taken out of its field as it is read: the field of a key of one's own, and the box at a change", async () => {
    // A key of one's own, set up: the field was empty before the node was asked, and is afterwards.
    const seen = [];
    let field = fieldOf(` ${TEXT}\n`);
    let n = node();
    assert.deepEqual(await steps.setUpOwnKeyTyped({ enrollKey: async (password, key) => (seen.push(field.value), n.enrollKey(password, key)) }, PASSWORD, field), { answer: "made" });
    assert.deepEqual(seen, [""]);
    assert.equal(field.value, "");
    assert.deepEqual(n.asked, [["enrollKey", PASSWORD, BYTES]]);
    // A wrong one-time password with a good key: the screen stays up to have the password typed again, WITHOUT the key in it.
    n = node();
    field = fieldOf(TEXT);
    await assert.rejects(steps.setUpOwnKeyTyped(n, "wrong", field), (e) => e instanceof AdminLoginError && e.message === "Wrong password.");
    assert.equal(field.value, "");
    assert.equal(n.spent, false);
    // A text that is no key, and nothing typed.
    field = fieldOf(MISTYPED);
    await assert.rejects(steps.setUpOwnKeyTyped(n, PASSWORD, field), AdminKeyError);
    assert.equal(field.value, "");
    await assert.rejects(steps.setUpOwnKeyTyped(n, PASSWORD, fieldOf("")), (e) => e.message === steps.NO_KEY_TYPED);
    assert.equal(n.asked.length, 1, "the node was asked something with a text that is no key");

    // The box "Secret key to confirm": the key's 32 bytes for whoever asked, and the field empty; a text that is no key is not left in it.
    field = fieldOf(TEXT);
    const bytes = await steps.confirmKeyTyped(field);
    assert.equal(hex(bytes), BYTES);
    assert.equal(field.value, "");
    field = fieldOf(MISTYPED);
    await assert.rejects(steps.confirmKeyTyped(field), AdminKeyError);
    assert.equal(field.value, "");
    await assert.rejects(steps.confirmKeyTyped(fieldOf(" ")), (e) => e.message === steps.NO_KEY_TYPED);
});

test("the box that asks for the key at a change: closing it is a prompt that was closed, and nothing was changed", () => {
    const closed = keyNotGiven();
    assert.ok(closed instanceof Error);
    // The pages that change the vault tell a closed passkey prompt by this, and say "nothing was changed".
    assert.equal(wasCancelled(closed), true);
    assert.match(closed.message, /^[A-Z].*secret key.*nothing was changed\.$/);
    assert.notEqual(keyNotGiven(), closed);
});

// ------------------------------------------------------------------ the screens' source, read

const read = (file) => readFileSync(new URL(`../src/admin-login/${file}`, import.meta.url), "utf8");
/** Without its comments: what is said ABOUT a field is not the field. */
const code = (file) =>
    read(file)
        .replace(/\{\/\*[\s\S]*?\*\/\}/g, "")
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .replace(/^\s*\/\/.*$/gm, "");
/** The whole `<Input … />` that has this test id, as written. */
const inputOf = (source, testId) => {
    const at = source.indexOf(`data-testid="${testId}"`);
    assert.ok(at > 0, `no field ${testId}`);
    const from = source.lastIndexOf("<Input", at);
    const to = source.indexOf("/>", at);
    assert.ok(from > 0 && to > at, testId);
    const input = source.slice(from, to);
    assert.equal(input.indexOf("<", 1), -1, `${testId}: more than one element`);
    return input;
};
/** The `<form … </form>` around a place in the source. */
const formAround = (source, at) => {
    const from = source.lastIndexOf("<form", at);
    const to = source.indexOf("</form>", at);
    assert.ok(from > 0 && to > at, "the field is not in a form");
    return source.slice(from, to);
};

/** The fields a key is typed or pasted into, by test id. */
const TYPED = ["admin-key-sign-in-key", "admin-key-own", "admin-key-confirm-key"];
const MADE = "admin-key-made";

test("every field of a key is a password to a browser, so that a password manager can keep and fill it", () => {
    const screens = code("key-screens.tsx");
    // A key that is typed or pasted: the site's password, which a manager fills.
    for (const id of TYPED) {
        const input = inputOf(screens, id);
        assert.match(input, /\btype="password"/, id);
        assert.match(input, /\bautoComplete="current-password"/, id);
        assert.match(input, /\bname="password"/, id);
        // (Not text that a browser corrects, capitalises or spells.)
        assert.match(input, /\bautoCapitalize="off"/, id);
        assert.match(input, /\bspellCheck=\{false\}/, id);
    }
    // The made key: a NEW password, which a manager offers to keep; read-only, and shown or hidden by the person.
    const made = inputOf(screens, MADE);
    assert.match(made, /\btype=\{shown \? "text" : "password"\}/);
    assert.match(made, /\bautoComplete="new-password"/);
    assert.match(made, /\bname="password"/);
    assert.match(made, /\breadOnly\b/);
    // No field of a key is hidden from the manager, and none is plain text for good.
    for (const id of [...TYPED, MADE]) {
        const input = inputOf(screens, id);
        assert.doesNotMatch(input, /autoComplete="(off|one-time-code)"|data-1p-ignore|data-lpignore|data-bwignore|type="text"|type="hidden"/, id);
        // Each is in a form, after a field that says whose password it is: without one a manager takes the nearest
        // text field for the user's name (on the set-up screen that is the one-time password).
        const form = formAround(screens, screens.indexOf(`data-testid="${id}"`));
        const who = form.indexOf("<Who />");
        assert.ok(who > 0 && who < form.indexOf(`data-testid="${id}"`), `${id}: no user-name field before it in its form`);
        assert.equal(form.split("<Who />").length - 1, 1, `${id}: more than one user-name field in its form`);
        assert.equal(form.split(/\bname="password"/).length - 1, 1, `${id}: its form has more than one password`);
    }
    // That field (`Who`) is a text field a manager reads as the user's name, and the name is the node's own for its admin.
    const who = screens.slice(screens.indexOf("const Who = () => ("), screens.indexOf("/>", screens.indexOf("const Who = () => (")));
    assert.match(who, /<input\s+type="text"\s+name="username"\s+autoComplete="username"\s+value=\{ADMIN_NAME\}\s+readOnly/);
    assert.doesNotMatch(who, /type="hidden"|display:\s*none|\shidden[\s=>]/);
    assert.match(screens, /const ADMIN_NAME = "admin";/);
});

test("the one-time password is not a password to a browser: a manager must not keep it in the key's place", () => {
    for (const [file, id] of [
        ["key-screens.tsx", "admin-key-password"],
        ["screens.tsx", "admin-login-password"],
    ]) {
        // (Of screens.tsx, the set-up screen: the screen before it there is not the one-time password's.)
        const whole = code(file);
        const source = file === "screens.tsx" ? whole.slice(whole.indexOf("export const EnrollScreen")) : whole;
        const at = source.indexOf(`id="${id}"`);
        assert.ok(at > 0, id);
        const input = source.slice(source.lastIndexOf("<Input", at), source.indexOf("/>", at));
        assert.match(input, /\btype="text"/, id);
        assert.match(input, /\bautoComplete="one-time-code"/, id);
        assert.doesNotMatch(input, /type="password"|name="password"/, id);
    }
});

test("the screens have no place to keep a key: no storage, no address, no log, no timer", () => {
    const screens = code("key-screens.tsx");
    assert.doesNotMatch(screens, /localStorage|sessionStorage|indexedDB|cookie|console\.|history\.|location\.(href|hash|search|assign|replace)|URLSearchParams|pushState|setTimeout|setInterval|requestAnimationFrame|useQuery|queryClient/);
    // What goes to the node goes through the steps that were run above, and through nothing else.
    assert.doesNotMatch(screens, /\bfetch\(|\.enrollKey\(|\.signInKey\(|\.keyPassword\(/);
    for (const step of ["makeAdminKey(", "finishMadeKey(", "setUpOwnKeyTyped(", "signInByKeyTyped(", "confirmKeyTyped("]) assert.ok(screens.includes(step), step);
    // A TYPED KEY IS READ ONLY BY THE STEPS THAT EMPTY ITS FIELD AS THEY READ IT (run above): the screens hand them the
    // field, and never read what it holds themselves. All a screen does to a field's text is empty it.
    assert.doesNotMatch(screens, /\bsetUpOwnKey\(|\bsignInByKey\(|\breadKey\(/);
    const touched = screens.match(/\.current\??\.value[^\n]*/g) ?? [];
    for (const use of touched) assert.match(use, /^\.current\.value = "";/, `a screen reads a key's field itself: ${use}`);
    for (const handed of ["setUpOwnKeyTyped(node, password, own.current)", "signInByKeyTyped(node, field.current)", "confirmKeyTyped(field.current)"]) assert.ok(screens.replace(/\s+/g, " ").includes(handed), handed);
    // The key's text is in no state that outlives its screen: the file has nothing at module level that can change.
    for (const line of screens.split("\n")) assert.doesNotMatch(line, /^(export\s+)?(let|var)\b/, line);
    // A typed key is read from its field when the form is sent, and is not React state: no state is set from a key field's typing.
    for (const id of TYPED) assert.doesNotMatch(inputOf(screens, id), /\bvalue=\{/, `${id}: its text is kept in the screen's state`);
});

test("the key's way is never the first thing offered: one link under the passkey's button, and the passkey's screens are as they were", () => {
    const screens = code("screens.tsx");
    const enrol = screens.slice(screens.indexOf("export const EnrollScreen"), screens.indexOf("export const NotArmedScreen"));
    const link = enrol.indexOf('data-testid="admin-login-other-options"');
    assert.ok(link > 0, "no link to the other options on the set-up screen");
    assert.ok(link > enrol.indexOf("Enrol a passkey"), "the link is not under the passkey's button");
    assert.match(enrol.slice(link - 400, link + 400), /Other options/);
    // The sign-in of a node whose admin is a passkey has no key field and no link to one.
    const signIn = screens.slice(screens.indexOf("export const SignInScreen"));
    assert.doesNotMatch(signIn, /admin-key|secret key|Other options/i);
    // The gate: the other options are reached from the set-up screen's link and from nowhere else, and the key's
    // sign-in is shown only for a node that says its admin is a key.
    const gate = code("gate.tsx");
    assert.match(gate, /state\.keyAdmin \? \(\s*<KeySignInScreen/);
    assert.equal(gate.split("<OtherOptionsScreen").length - 1, 1);
    assert.match(gate, /other \? \(\s*<OtherOptionsScreen/);
    assert.match(gate, /useState\(false\)/);
    // The key's requests are made by the one thing that makes them, with the page's curve; the passkey's sign-in has none of it.
    assert.match(gate, /const keys = keyRoute\(undefined, pageCurve, window\.location\.hostname\);/);
    assert.equal(gate.split("node={keys}").length - 1, 2);
});

test("the words of the layout", () => {
    // (As written in the source: one line, and either apostrophe.)
    const screens = code("key-screens.tsx").replace(/\s+/g, " ").replace(/’/g, "'");
    for (const words of [
        "without a passkey",
        "A secret key takes the passkey's place. Whoever holds it is this node's admin. The node keeps no copy of it. Keep it in your password manager.",
        "A key of your own must be a well-formed secret key",
        "Use a key that was made at random. A key made from a phrase can be guessed by someone who copies the node's disk.",
        "One-time password",
        "Make a new secret key for me",
        "Use a secret key I already have",
        "Back to the passkey",
        "Your admin secret key. It is shown once.",
        "This page does not keep it and cannot show it again.",
        "I have kept this key",
        "Finish set-up",
        "Secret key to confirm",
        "Sign in",
    ])
        assert.ok(screens.includes(words), words);
    // No key or secret a person reads or types is ever hex, and the screens do not say the format's own words.
    assert.doesNotMatch(screens, /\bhex\b|base58|\bWIF\b/);
});
