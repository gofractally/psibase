// HOW THE PAGE REACHES THE PERSON'S KEYS, AND WHAT IT SAYS WHEN IT CANNOT. Decisions only: nothing here touches
// a window, a frame or the network, so tests/ways.test.cjs runs them under node. js/data.js acts on them.
//
// THE ONE WAY. Teams is an app of Home: its page is drawn in Home's frame, and everything that uses a key (the
// person's key in this app, the transaction that stores a file) is asked of HOME'S frame, which carries it to
// the one supervisor Home holds. The page makes no frame of its own for it, ever: where Home does not carry
// (nobody is signed in to Home; the page is not in Home at all) the page says so in a sentence and asks nothing.
// A frame of the supervisor made INSIDE this page would sit two frames down from the tab, where a browser that
// keeps a framed origin's storage apart (Safari) gives the vault nothing: that was the refusal "Teams cannot
// reach your keys in this browser yet." for an account that Home's own frame would have served.
(function (root) {
    /**
     * What the page does where it is.
     *   top:    whether the page is the tab's own (not in any frame)
     *   hello:  what Home answered this page's hello (common-lib `dock.ready`); null: the page is not in Home
     * The answer is one of:
     *   { go: true }                       the tab goes to Home, with Teams open at the same place
     *   { ask: true, account }             Home carries: the client plugin is asked through Home's frame
     *   { sentence, detail? }              nothing is asked; the sentence is shown in place of the app
     */
    const where = (top, hello) => {
        if (top) return { go: true };
        if (!hello) return { sentence: "Teams opens inside Home." };
        if (!hello.account) return { sentence: "Sign in to Home to use Teams." };
        if (hello.supervisor !== true) return { sentence: KEYS, detail: "Home did not offer to carry this app's requests on this page." };
        return { ask: true, account: hello.account };
    };

    const KEYS = "Teams cannot reach your keys in this browser yet.";
    /** The kinds a failure travels with (rust/psibase_client_plugin `kind::ALL`): `kind: words`. A plugin's own failure has none. */
    const KINDS = ["declined", "chain", "unknown-outcome", "instance-ended", "not-signed-in", "host", "needs-user", "no-place", "lost", "too-slow", "reset", "refused", "out-of-fuel", "key-replaced", "unvouch-failed", "not-allowed", "vault-locked", "vault-apart", "other-passkey"];
    /** The kind and the words of a failure's message. */
    const parts = (message) => {
        const at = message.indexOf(": ");
        const kind = at < 0 ? "" : message.slice(0, at);
        return KINDS.includes(kind) ? { kind, words: message.slice(at + 2) } : { kind: "plugin", words: message };
    };
    /**
     * WHAT A REFUSAL SAYS TO THE PERSON: a sentence, and under Details what the machinery said. These are refusals
     * that Home's frame gave AFTER it was asked (the vault's own word, carried back): the page never makes one up
     * for a call it did not send.
     */
    const refusal = (message) => {
        const { kind, words } = parts(String(message));
        if (kind === "vault-apart") return { message: KEYS, detail: words };
        if (kind === "vault-locked") return { message: "Your keys are locked on this device. Unlock them in Home, then try again.", detail: words };
        if (kind === "other-passkey") return { message: "This device's passkey is not the one your teams were locked with.", detail: words };
        if (kind === "not-signed-in") return { message: "Sign in to Home to use Teams." };
        // (A plugin's own sentence is shown as it wrote it: it may begin with somebody's account.)
        return { message: words };
    };

    /** What a field that takes a teammate's account says (common-lib `quietField`): an example, never a description. */
    const FIELDS = {
        inviter: { example: "alice", label: "Who invited you" },
        invitee: { example: "alice", label: "Who to invite" },
    };

    const ways = { where, refusal, parts, FIELDS, KEYS, KINDS };
    if (typeof module === "object" && module.exports) module.exports = ways;
    else root.TeamsWays = ways;
})(typeof window === "undefined" ? globalThis : window);
