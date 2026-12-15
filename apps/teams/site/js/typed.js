// WHAT A PERSON TYPES INTO A FIELD THAT HAS A FORM, PUT INTO THAT FORM AS THEY TYPE. Nobody is asked to fix
// capitals, spaces or a character that is not allowed: the field shows the value as it will be used, at once, and
// the caret stays where the person is typing.
//
// A conversion is (text, caret) -> { text, caret }: what the field shows, and where the caret is in it. Each one
// reads left to right and what it has made so far never changes, so the caret's place is the length of what the
// text before the caret became.
//
// (No page needed for the conversions: tests/typed.test.mjs runs them under node. `attach` is the page's.)
(function (root) {
    const made = (text, caret, most, each) => {
        let out = "";
        let at = 0;
        const end = Math.max(0, Math.min(caret ?? text.length, text.length));
        for (let i = 0; i <= text.length; i++) {
            if (i === end) at = out.length;
            if (i === text.length) break;
            const next = each(text[i], out);
            if (next && out.length + next.length <= most) out += next;
        }
        return { text: out, caret: Math.min(at, out.length) };
    };
    const lower = (c) => (c >= "A" && c <= "Z" ? c.toLowerCase() : c);
    const letter = (c) => c >= "a" && c <= "z";
    const digit = (c) => c >= "0" && c <= "9";

    /** The most characters of a channel's name and of an account's (the plugin's own limits). */
    const CHANNEL = 24;
    const ACCOUNT = 18;

    /**
     * A channel's name: lower-case letters, digits and hyphens, beginning with a letter or digit. Capitals become
     * lower-case; a space or an underscore becomes a hyphen; hyphens never repeat; anything else (a leading "#"
     * too) is dropped; nothing is kept past the limit.
     */
    const channelName = (text, caret) =>
        made(text, caret, CHANNEL, (typed, out) => {
            const c = lower(typed);
            if (letter(c) || digit(c)) return c;
            if (c === " " || c === "_" || c === "-") return out === "" || out.endsWith("-") ? "" : "-";
            return "";
        });
    /**
     * An account's name: lower-case letters, digits and hyphens, beginning with a letter. Capitals become
     * lower-case; spaces, a leading "@" and anything else not allowed are dropped; nothing is kept past the limit.
     */
    const accountName = (text, caret) =>
        made(text, caret, ACCOUNT, (typed, out) => {
            const c = lower(typed);
            if (letter(c)) return c;
            if (digit(c) || c === "-") return out === "" ? "" : c;
            return "";
        });
    /** A name as it is used once the person is done typing: no hyphen left hanging at its end. */
    const done = (text) => text.replace(/-+$/, "");

    /**
     * Makes `input` show what `convert` makes of what is typed, pasted or dropped into it. While a composition is
     * open (an input method building a character) the field is left alone: it is converted when that ends.
     */
    const attach = (input, convert) => {
        let composing = false;
        const put = () => {
            const now = convert(input.value, input.selectionStart ?? input.value.length);
            if (now.text === input.value) return;
            input.value = now.text;
            input.setSelectionRange(now.caret, now.caret);
        };
        input.setAttribute("autocapitalize", "none");
        input.setAttribute("autocorrect", "off");
        input.setAttribute("spellcheck", "false");
        input.addEventListener("compositionstart", () => (composing = true));
        input.addEventListener("compositionend", () => ((composing = false), put()));
        input.addEventListener("input", (e) => composing || e.isComposing || put());
        // (Leaving the field with a composition open ends it without the event in some browsers.)
        input.addEventListener("blur", () => ((composing = false), put()));
        return input;
    };

    const typed = { channelName, accountName, done, attach, CHANNEL, ACCOUNT };
    if (typeof module === "object" && module.exports) module.exports = typed;
    else root.TeamsTyped = typed;
})(typeof globalThis === "object" ? globalThis : this);
