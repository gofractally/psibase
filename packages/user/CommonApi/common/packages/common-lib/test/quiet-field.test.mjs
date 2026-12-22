// A field that takes an account's name and is nobody's sign-in (src/quiet-field.ts): what it says to a browser and
// its password manager, and leaving it as a view changes.
import assert from "node:assert/strict";
import { test } from "node:test";

const { QUIET_ATTRIBUTES, QUIET_FIELD_CSS, WORDS_A_MANAGER_READS, leaveField, quietField, quietProps, quietWords } = await import("../src/quiet-field.ts");

/** An element, as far as the helper goes. */
const element = (attributes = {}) => {
    const has = new Map(Object.entries(attributes));
    return { has, setAttribute: (name, value) => void has.set(name, String(value)), removeAttribute: (name) => void has.delete(name), getAttribute: (name) => has.get(name) ?? null };
};

test("a plain page's field: no name, every opt-out, the example as its placeholder", () => {
    const input = element({ name: "username", id: "name", autocomplete: "username", "aria-label": "Account name" });
    assert.equal(quietField(input, { example: "alice", id: "send-to" }), input);
    assert.equal(input.has.has("name"), false);
    assert.equal(input.has.has("aria-label"), false);
    assert.equal(input.getAttribute("id"), "send-to");
    assert.equal(input.getAttribute("type"), "text");
    assert.equal(input.getAttribute("placeholder"), "alice");
    for (const [name, value] of Object.entries(QUIET_ATTRIBUTES)) assert.equal(input.getAttribute(name), value, name);
    assert.equal(input.getAttribute("autocomplete"), "off");
    assert.equal(input.getAttribute("autocorrect"), "off");
    assert.equal(input.getAttribute("autocapitalize"), "none");
    assert.equal(input.getAttribute("spellcheck"), "false");
});

test("a field with no id given has none left", () => {
    const input = element({ id: "import-name" });
    quietField(input, { example: "alice", label: "Whose key this is" });
    assert.equal(input.has.has("id"), false);
    assert.equal(input.getAttribute("aria-label"), "Whose key this is");
});

test("a React page's field: the same, and nothing a manager reads", () => {
    const props = quietProps({ example: "alice or alice@network", id: "send-to" });
    assert.deepEqual(
        { ...props },
        {
            type: "text",
            name: undefined,
            id: "send-to",
            placeholder: "alice or alice@network",
            "aria-label": undefined,
            autoComplete: "off",
            autoCorrect: "off",
            autoCapitalize: "none",
            spellCheck: false,
            "data-1p-ignore": "true",
            "data-lpignore": "true",
            "data-bwignore": "true",
            "data-form-type": "other",
        },
    );
    // (Spread last, the `name` it carries takes away one given before it.)
    assert.equal({ name: "username", ...props }.name, undefined);
});

test("words a manager reads are refused as the field is made, wherever they are", () => {
    for (const word of ["account name", "Account name, or name@network", "username", "Your e-mail", "email", "log in", "new partner's account", "Sign-in"]) {
        if (!WORDS_A_MANAGER_READS.test(word)) continue;
        assert.throws(() => quietWords({ example: word }), /password manager/, word);
        assert.throws(() => quietProps({ example: "alice", label: word }), /password manager/, word);
        assert.throws(() => quietField(element(), { example: "alice", id: word }), /password manager/, word);
    }
    assert.throws(() => quietWords({ example: "account name" }));
    assert.throws(() => quietWords({ example: "alice", id: "name" }));
    assert.throws(() => quietWords({ example: "alice", label: "New owner's account" }));
    assert.doesNotThrow(() => quietWords({ example: "alice or alice@network", id: "send-to", label: "Who to invite" }));
});

test('"sign in" and "log in" are a manager\'s words however they are written: joined, with a hyphen, with a space', () => {
    // (Every one is refused: none is passed over because the words would not have matched it.)
    for (const word of ["Sign in", "sign in as bob", "Signin", "sign-in", "SIGN IN", "Sign\u00a0in", "Log in", "log in to another", "login", "log-in", "LOG IN", "Log\u00a0in"]) {
        assert.equal(WORDS_A_MANAGER_READS.test(word), true, word);
        assert.throws(() => quietWords({ example: word }), /password manager/, word);
        assert.throws(() => quietProps({ example: "alice", label: word }), /password manager/, word);
        assert.throws(() => quietField(element(), { example: "alice", id: word }), /password manager/, word);
    }
    // (The same letters with other words between them are nobody's sign-in.)
    for (const word of ["Who signs for it", "A sign, in red", "The log of it", "logs in order"]) assert.doesNotThrow(() => quietWords({ example: "alice", label: word }), word);
});

test("the buttons Safari draws inside a field are hidden in a quiet one, and only there", () => {
    assert.match(QUIET_FIELD_CSS, /input\[data-form-type="other"\]::-webkit-credentials-auto-fill-button/);
    assert.match(QUIET_FIELD_CSS, /input\[data-form-type="other"\]::-webkit-contacts-auto-fill-button/);
    assert.match(QUIET_FIELD_CSS, /display: none !important/);
    assert.equal(QUIET_ATTRIBUTES["data-form-type"], "other");
});

test("as a view changes the field the person was in is left; anything else is not touched", () => {
    let blurred = 0;
    const field = (tagName, more = {}) => ({ tagName, blur: () => void blurred++, ...more });
    assert.equal(leaveField({ activeElement: field("INPUT") }), true);
    assert.equal(leaveField({ activeElement: field("textarea") }), true);
    assert.equal(leaveField({ activeElement: field("DIV", { isContentEditable: true }) }), true);
    assert.equal(blurred, 3);
    // (A button that was pressed, the page's body, nothing at all: left as they are.)
    assert.equal(leaveField({ activeElement: field("BUTTON") }), false);
    assert.equal(leaveField({ activeElement: field("BODY") }), false);
    assert.equal(leaveField({ activeElement: null }), false);
    assert.equal(blurred, 3);
});
