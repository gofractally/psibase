// The rules of a token's terms page: what it says and what its two
// buttons do, for each way an account can stand with a token, and which
// return address it shows. No page, no chain: `terms.js` draws what this
// says (and the wallet's unit tests run it,
// `ui/src/lib/terms-page.test.ts`).
//
// WHERE THE ACCOUNT STANDS is one fact the tokens2 plugin tells an app the
// user has allowed (`helpers.acceptance`): "none", "accepted" or
// "rejected". Until the user has allowed this page's app, it is not known
// here, and the first press of a button asks.
//
// WHAT THE BUTTONS DO, with what the token service has today:
//
//   accept   `accept(token)`: the account agrees to the issuer's terms
//            and holds a balance of the token from then on (empty at
//            first). Once; there is no un-accept. What is sent to the
//            account afterwards still waits to be claimed, unless the
//            account chooses otherwise in its wallet.
//   refuse   `setState(token, reject)`, for an account that HAS accepted:
//            from now on nobody can send it the token, not even a payment
//            that would wait. It keeps what it holds. Undone by `allow`.
//   allow    `setState(token, ask)`: payments are taken again, and wait
//            to be claimed.
//   decline  for an account that has NOT accepted: nothing is sent. The
//            token service keeps no record of an account's own refusal
//            before it accepts (`setState` needs the balance acceptance
//            opens), and such an account already holds nothing and can be
//            given nothing in its balance. The page says so.

/**
 * @typedef {"none" | "accepted" | "rejected"} Standing
 *
 * @typedef {object} Facts
 * @property {string} name the token, as the page calls it ("PSI", "Token #7")
 * @property {string} issuer
 * @property {boolean} cancelled the issuance is cancelled
 * @property {boolean} approves the issuer chooses its holders now
 * @property {string | null | undefined} user who is signed in; null: nobody; undefined: not known yet
 * @property {Standing | null} standing null: the wallet has not been asked
 *
 * @typedef {object} Choice one button
 * @property {"accept" | "allow" | "refuse" | "decline"} does
 * @property {string} says what pressing it does, in a sentence
 *
 * @typedef {object} View
 * @property {string} status where the reader stands
 * @property {Choice | null} accept
 * @property {Choice | null} reject
 * @property {boolean} signIn offer to sign in
 * @property {boolean} check offer to ask the wallet where the account stands
 */

/** @param {Facts} f @returns {View} */
export const view = (f) => {
    const none = { accept: null, reject: null, signIn: false, check: false };
    if (f.cancelled)
        return { ...none, status: `${f.issuer} has cancelled ${f.name}: nothing of it moves again, and there is nothing to accept.` };
    if (f.user === undefined) return { ...none, status: "" };
    if (f.user === null)
        return { ...none, signIn: true, status: `You are not signed in. Sign in to accept ${f.name} or to refuse it.` };
    const accept = { does: /** @type {const} */ ("accept"), says: `Accept: you agree to these terms and can hold ${f.name} from then on. It is not undone.` };
    const decline = { does: /** @type {const} */ ("decline"), says: `Reject: you do not accept ${f.name}.` };
    if (f.standing === null)
        return {
            ...none,
            accept,
            reject: decline,
            check: true,
            status: `Signed in as ${f.user}. This page has not asked your wallet whether you have accepted ${f.name}: either button asks it first, and you are asked to allow that.`,
        };
    if (f.standing === "none")
        return {
            ...none,
            accept,
            reject: decline,
            status:
                `${f.user} has not accepted ${f.name}.` +
                (f.approves
                    ? ` ${f.issuer} chooses who may hold it: accepting asks the issuer, and if it does not approve your account, nothing is accepted and you are told why.`
                    : ""),
        };
    if (f.standing === "rejected")
        return {
            ...none,
            accept: { does: "allow", says: `Accept: ${f.name} can be sent to you again. Payments wait until you claim them.` },
            status: `${f.user} accepted ${f.name}'s terms and now refuses it: nobody can send you ${f.name}. You keep what you hold.`,
        };
    return {
        ...none,
        reject: { does: "refuse", says: `Reject: from now on nobody can send you ${f.name}. You keep what you hold, and you can change this back.` },
        status: `${f.user} has accepted ${f.name}.`,
    };
};

/**
 * Whether a press made BEFORE the wallet was asked goes on once it has
 * answered. It does only where the button still means what it said:
 * accepting the terms, or declining them. An account that turns out to
 * have accepted already is shown where it stands and presses again,
 * knowing it.
 * @param {"accept" | "reject"} pressed
 * @param {View} now the view with the standing known
 * @returns {Choice | null}
 */
export const afterAsking = (pressed, now) => {
    const choice = pressed === "accept" ? now.accept : now.reject;
    return choice && (choice.does === "accept" || choice.does === "decline") ? choice : null;
};

/** What the page says once a choice has been made. @param {Choice["does"]} did @param {Facts} f */
export const done = (did, f) =>
    ({
        accept: `You accepted ${f.name}.`,
        allow: `${f.name} can be sent to you again.`,
        refuse: `You refuse ${f.name} from now on.`,
        decline: `Nothing was sent, and nothing needs to be: an account that has not accepted ${f.name} holds none of it, and nothing of it can land in its balance. A payment of ${f.name} sent to you waits with its sender until you accept the token or send the payment back from your wallet. The network keeps no record of a refusal by an account that has not accepted.`,
    })[did];

/**
 * The plugin call a choice is, of `tokens2:plugin`; null for `decline`,
 * which sends nothing.
 * @param {Choice["does"]} does @param {number} token
 */
export const call = (does, token) =>
    does === "accept"
        ? { intf: "settings", method: "acceptToken", params: [token] }
        : does === "refuse"
          ? { intf: "settings", method: "setTokenState", params: [token, "reject"] }
          : does === "allow"
            ? { intf: "settings", method: "setTokenState", params: [token, "ask"] }
            : null;

/**
 * THE RETURN ADDRESS an app sent the visitor with (`?return=`), where the
 * page will show it as a link: only an https address of an app's host on
 * this network (the page's own host with its first label replaced, the
 * same port), with no user or password in it. Anything else is null and
 * is not shown. The page never follows it by itself and adds nothing to
 * it: no token, no session, not what the user chose. The app asks the
 * tokens2 plugin again when the user is back.
 * @param {string | null} given the parameter as it came
 * @param {string} here this page's address
 * @returns {string | null}
 */
export const returnAddress = (given, here) => {
    if (!given || given.length > 2048) return null;
    let to, at;
    try {
        to = new URL(given);
        at = new URL(here);
    } catch {
        return null;
    }
    if (to.protocol !== "https:" || to.username || to.password) return null;
    const dot = at.host.indexOf(".");
    if (dot < 1) return null;
    const root = at.host.slice(dot); // ".network" with its port
    if (!to.host.endsWith(root)) return null;
    const app = to.host.slice(0, -root.length);
    // One label, an account's name; the node's own hosts (x-…) are no app's.
    if (!/^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/.test(app) || app.startsWith("x-")) return null;
    return to.href;
};
