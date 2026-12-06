// The script of a token's terms page (/token/<symbol or number>/terms on
// the issuer's host): it says where the signed-in account stands with the
// token and connects the two buttons. What it says and what a button does
// are decided in terms-logic.js; this file asks and draws.
//
// IT IS TRUSTED WITH NOTHING. It runs on the issuer's origin. It holds no
// token and no key and sets no session. Who is signed in is what this
// host's node answers (`account`, /common/account.js). Where the account
// stands and its choice are calls of the tokens2 plugin through the
// supervisor, as any app's page makes them: before this app may read
// where the user stands or act for them, the user is asked, on the
// supervisor's own page, and comes back to this address to press again.
// Signing is the supervisor's.
import { account } from "/common/account.js";
import { afterAsking, call, done, returnAddress, view } from "/token/terms-logic.js";

const data = document.body.dataset;
const token = Number(data.token);
/** @type {import("./terms-logic.js").Facts} */
const facts = {
    name: data.name ?? "",
    issuer: data.issuer ?? "",
    cancelled: data.cancelled === "true",
    approves: data.approves === "true",
    user: undefined,
    standing: null,
};
/** Where the user comes back to after being asked on the supervisor's page: this address, with what it was given. */
const HERE = window.location.pathname + window.location.search;

const el = (id) => document.getElementById(id);
const show = (id, text) => {
    const node = el(id);
    node.textContent = text ?? "";
    node.hidden = !text;
};
let busy = false;

const draw = () => {
    const v = view(facts);
    el("standing").textContent = v.status;
    document.body.dataset.standing = !facts.user ? "nobody" : (facts.standing ?? "unknown");
    for (const [id, choice] of [["accept", v.accept], ["reject", v.reject]]) {
        el(id).hidden = !choice;
        el(id).disabled = busy;
        el(id).dataset.does = choice?.does ?? "";
    }
    el("sign-in").hidden = !v.signIn;
    el("check").hidden = !v.check;
    el("check").disabled = busy;
    el("says").textContent = [v.accept?.says, v.reject?.says].filter(Boolean).join(" ");
};

// The way back to the app that sent the visitor here, as a link the
// visitor may press: shown from the start, never followed by this page,
// and nothing is added to it.
const back = returnAddress(new URLSearchParams(window.location.search).get("return"), window.location.href);
if (back) {
    el("back-link").href = back;
    el("back-link").textContent = back;
    el("back-host").textContent = new URL(back).host;
    el("back").hidden = false;
}

// Whether the user has let this page's app ask the wallet before, on this
// browser: only then is the wallet asked as the page loads, since asking
// for the first time takes the user away to the supervisor's page. A hint
// and nothing else (a name and "1"): the supervisor decides.
const hint = () => `token-terms:asked:${facts.user}`;
const askedBefore = () => {
    try {
        return window.localStorage.getItem(hint()) === "1";
    } catch {
        return false;
    }
};
const noteAsked = () => {
    try {
        window.localStorage.setItem(hint(), "1");
    } catch {
        // No storage: the wallet is asked on a press only.
    }
};

/** A call of the tokens2 plugin, as the signed-in user. */
const plugin = async (intf, method, params) => {
    const { getSupervisor } = await import("/common/common-lib.js");
    return getSupervisor().functionCall(
        { service: "tokens2", plugin: "plugin", intf, method, params },
        { enabled: true, returnPath: HERE },
    );
};

/** Asks the wallet where the account stands with the token. */
const read = async () => {
    const found = await plugin("helpers", "acceptance", [token]);
    noteAsked();
    facts.standing = found === "accepted" || found === "rejected" ? found : "none";
};

const message = (e) => (e && typeof e === "object" && "message" in e ? String(e.message) : String(e));

/** Runs `work` with the buttons held, and says what went wrong. */
const during = async (work) => {
    if (busy) return;
    busy = true;
    show("error", "");
    draw();
    try {
        await work();
    } catch (e) {
        show("error", message(e));
    } finally {
        busy = false;
        draw();
    }
};

const press = (pressed) =>
    during(async () => {
        show("note", "");
        const v = view(facts);
        let choice = pressed === "accept" ? v.accept : v.reject;
        if (choice && facts.standing === null) {
            await read();
            // It stands otherwise than the button said: shown, not acted on.
            choice = afterAsking(pressed, view(facts));
        }
        if (!choice) return;
        const sent = call(choice.does, token);
        if (sent) {
            // The account the page shows is the one that acts, or nobody:
            // this host may have been entered as another meanwhile (a
            // switch in another tab). The node is asked now.
            const now = await account.refresh();
            if (now !== facts.user) {
                const shownAs = facts.user;
                facts.user = now ?? null;
                facts.standing = null;
                const is = now === undefined ? "the node could not say who is signed in now" : now ? `this host is now signed in as ${now}` : "nobody is signed in now";
                throw new Error(`This page was open as ${shownAs}; ${is}. Nothing was done.`);
            }
            await plugin(sent.intf, sent.method, sent.params);
            await read();
        }
        show("note", done(choice.does, facts));
    });

el("accept").addEventListener("click", () => press("accept"));
el("reject").addEventListener("click", () => press("reject"));
el("check").addEventListener("click", () => during(read));
el("sign-in").addEventListener("click", () => void account.signIn());

const start = async () => {
    const who = await account.ready;
    if (who === undefined) {
        // The node could not be asked. Nothing is concluded.
        show("error", "This page could not ask the node who is signed in. Load it again.");
        return;
    }
    facts.user = who;
    draw();
    if (facts.user && !facts.cancelled && askedBefore()) await during(read);
};
account.on("change", (who) => {
    if (who === facts.user) return;
    facts.user = who;
    facts.standing = null;
    show("note", "");
    draw();
    if (who && !facts.cancelled && askedBefore()) void during(read);
});
draw();
void start();
