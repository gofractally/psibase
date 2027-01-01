// DOES A BROWSER HAND A PAGE THE NODE'S SIGN OF A TOKEN IT PASSED OVER? (gofractally/psibase#3440), asked on a node
// from the sign-in page, one engine a run (ENGINE=chromium|webkit).
//
// THE SIGN. A request that carries a bearer of a session token's form which is no session of the node's is answered
// as if it had carried none, and the node marks that answer: the header `WWW-Authenticate` holds
// `Bearer error="invalid_token"`, joined to a challenge that is there already where there is one, and the node names
// the header in `Access-Control-Expose-Headers` (packages/local/XHttp/src/XHttp.cpp `signPassedOver`). So far the
// sign was seen ON THE WIRE only, by the browser library's reading. Whether a PAGE gets it is another question: the
// request is to ANOTHER HOST of the network, WITH CREDENTIALS, and, as the supervisor's host of client plugins sends
// its requests, SYNCHRONOUS (Supervisor ui src/plugin/plugin-host.ts `sendRequestNow`).
//
// THE LINES a, b AND c ARE HOLDS, WITH THE MEND FOR gofractally/psibase#3440. That mend reads the sign from the
// answer of a request the page sends itself: so it stands on the browser handing the page that header for a request
// under a token the node passed over (a, b), and on the node's answer to a request under NO token carrying no such
// sign (c). That is why the question has a file of its own and not a corner of another walk.
// NOT RUN AS HOLDS: each of the three says so in its own line. A hold that fails does not end the walk: the others
// are judged and d is told all the same. The line d is told, and holds nothing.
//
// THE ROAD, the same in both engines, walked as a person goes: the network's front page, its "Sign in" pressed where
// it is drawn (as walk-lib.mjs `signUp` presses it), and the sign-in page at rest at its first screen, with nobody
// signed in and no account listed. Nobody signs up; no passkey is made or asked for; no transaction is sent.
//
// WHAT IS ASKED, from that page's own document, by the page's own means:
//   a. a synchronous XMLHttpRequest with `withCredentials`, POST to the accounts host's `/graphql` (a question for a
//      name, as text; the sign-in page asks the same host for a name by a prepared query at its `/pql`, device.ts
//      `accountExists`; the answer's body is not read), with `Authorization: Bearer <the made-up bearer>`;
//   b. the same request by `fetch` with `credentials: "include"`;
//   c. THE CONTROL: the request of a once more with NO `Authorization` header and nothing else changed. The node
//      passed no token over there, so its answer should carry no sign: a line that could not say "no" would tell
//      nothing apart, and could not become a hold.
// WHAT IS HELD. Of a and of b: the page is given a `WWW-Authenticate`, and that value holds the sign AS ONE MEMBER
// OF ITS LIST. Of c: the answer the page is handed carries NO sign. THE STATUS IS TOLD AND NOT HELD: it does not
// tell the two apart (the request under no token is refused with the same 401 as the one under the made-up bearer),
// and it hangs on the browser's cookies (d).
// WHAT IS SAID in each line, and nothing else: the status; whether the page is given a `WWW-Authenticate` at all
// (yes / no); whether that value holds the sign as one member of its list (yes / no); and, of a and b, the NAMES of
// the answer's headers the page can read. And, in a told line of its own (d), the names of the cookies the browser
// holds for the accounts host (the status hangs on them: 401 only where the request carries no cookie the node bills
// or takes as a session; with one, 200 with the sign all the same).
// NEVER WRITTEN: the value of any header, the value of any cookie, a token.
//
// "ONE MEMBER OF ITS LIST" is read here as the mend is to read it: the value is cut at the commas that stand outside
// a quoted string, each member with the spaces around it taken off, and a member is the sign where its scheme is
// `Bearer` in any case and the rest is `error="invalid_token"` to the letter. The whole value being the sign would
// miss a sign joined to another challenge; the words being somewhere in it would take a quoted string for it.
//
// THE MADE-UP BEARER is nobody's token and is made here from constants: three parts joined by dots. The first is
// the base64url of {"typ":"JWT","alg":"HS256"}; the second the base64url of the six members a session token's
// middle part has and no other (sub, a made-up name; aud; exp, a whole number; gst ""; jti; anon ""); the third is
// 43 times "A", which is no signature of any node's. The node takes it for the form, finds it "not signed by this
// key" and passes it over: nothing in it is looked at, and no account's row is read for it.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with no test flag, every visitor
// signs in, sign-up open). Chromium knows the chain's names as this machine; Playwright's WebKit goes through the
// keeper's proxy. PLAYWRIGHT'S WEBKIT IS NOT SAFARI: what an iPhone's or a Mac's Safari hands a page is not shown
// here.
//
//   [ENGINE=webkit] node passed-over-sign.mjs
import { originOf } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { atRest } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { ENGINE, T, WWW, check, closeBrowser, counts, notes, person, press, red, reds, refusedNames, step, tally, until } from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore

const SIGN_IN = new URL(originOf("supervisor"));
const ACCOUNTS = originOf("accounts");
/** The name the made-up bearer says and the query asks for: no account's (it is asked of nobody's records). */
const MADE_UP_NAME = "nobodysname";
/** The made-up bearer (the top of this file): the form of a session token, and no session. */
const madeUpBearer = () => {
    const first = "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9";
    const second = Buffer.from(JSON.stringify({ sub: MADE_UP_NAME, aud: "a-walk", exp: 4102444800, gst: "", jti: "1", anon: "" })).toString("base64url");
    return `${first}.${second}.${"A".repeat(43)}`;
};
/** A question to the accounts host for a name, as text. (The sign-in page asks its own prepared, at `/pql`: Supervisor ui src/sign-in/device.ts `accountExists`.) */
const QUERY = `query { getAccount(accountName: ${JSON.stringify(MADE_UP_NAME)}) { accountNum } }`;

/**
 * RUNS IN THE PAGE: one request to `to` under `bearer` (null: with no `Authorization` header at all), made `how`
 * ("sync": a synchronous XMLHttpRequest with credentials; else `fetch` with credentials), and what the page was
 * handed of its answer: the status, whether it reads a `WWW-Authenticate` at all, whether that value holds the sign
 * as one member of its list, and the names of the headers it can read. A request that ended in an error: the
 * error's name. No value leaves the page.
 */
const asked = ([to, bearer, query, how]) => {
    /** The value's members: cut at the commas outside a quoted string, the spaces around each taken off. */
    const members = (value) => {
        const all = [];
        let one = "";
        let quoted = false;
        for (let i = 0; i < value.length; i += 1) {
            const c = value[i];
            if (c === "," && !quoted) {
                all.push(one);
                one = "";
                continue;
            }
            one += c;
            // (Inside a quoted string a backslash takes the next character with it, a quote's too.)
            if (quoted && c === "\\" && i + 1 < value.length) one += value[(i += 1)];
            else if (c === '"') quoted = !quoted;
        }
        return [...all, one].map((member) => member.trim()).filter(Boolean);
    };
    const isSign = (member) => {
        const [scheme, ...rest] = member.split(/ +/);
        return scheme.toLowerCase() === "bearer" && rest.join(" ") === 'error="invalid_token"';
    };
    const handed = (status, value, names) => ({
        status,
        given: value !== null,
        member: value !== null && members(value).some(isSign),
        names: [...new Set(names.map((name) => name.trim().toLowerCase()).filter(Boolean))].sort(),
    });
    const failed = (err) => ({ failed: String(err?.name ?? "an error") });
    const under = bearer === null ? {} : { Authorization: `Bearer ${bearer}` };
    if (how === "sync") {
        try {
            const request = new XMLHttpRequest();
            request.open("POST", to, false);
            request.withCredentials = true;
            request.overrideMimeType("text/plain; charset=x-user-defined");
            request.setRequestHeader("Content-Type", "application/graphql");
            for (const [name, value] of Object.entries(under)) request.setRequestHeader(name, value);
            request.send(query);
            const lines = request.getAllResponseHeaders().split(/[\r\n]+/);
            return handed(request.status, request.getResponseHeader("WWW-Authenticate"), lines.map((line) => line.split(":")[0])); // prettier-ignore
        } catch (err) {
            return failed(err);
        }
    }
    return fetch(to, { method: "POST", credentials: "include", cache: "no-store", headers: { "Content-Type": "application/graphql", ...under }, body: query }).then(
        (reply) => handed(reply.status, reply.headers.get("WWW-Authenticate"), [...reply.headers.keys()]),
        failed,
    );
};
const yesNo = (is) => (is ? "yes" : "no");
/** What the page was handed, in the line's words (yes / no, the status, names; never a value). */
const handedSaid = (got) =>
    got.untold
        ? `COULD NOT BE TOLD: ${got.untold}`
        : got.failed
          ? `THE PAGE WAS HANDED NO REPLY (its request ended in ${got.failed}); the page is given a WWW-Authenticate: no; the sign is one member of its list: no; the names of the answer's headers the page can read: none`
          : `status ${got.status}; the page is given a WWW-Authenticate: ${yesNo(got.given)}; the sign is one member of its list: ${yesNo(got.member)}; the names of the answer's headers the page can read: ${got.names.join(", ") || "none"}`;
/** The same of the control (c): the status, whether a WWW-Authenticate is given, and only where one is, whether the sign is a member of it. */
const controlSaid = (got) =>
    got.untold
        ? `COULD NOT BE TOLD: ${got.untold}`
        : got.failed
          ? `THE PAGE WAS HANDED NO REPLY (its request ended in ${got.failed})`
          : `status ${got.status}; the page is given a WWW-Authenticate: ${yesNo(got.given)}${got.given ? `; the sign is one member of its list: ${yesNo(got.member)}` : ""}`;
/** `promise`, waited for `ms` at the most: `late` where it has not come by then. */
const within = (promise, ms, late) => {
    let bound;
    return Promise.race([promise, new Promise((over) => (bound = setTimeout(() => over(late), ms)))]).finally(() => clearTimeout(bound));
};
/** Of what could not be done: its first line, with nothing an address asks. */
const firstLine = (err) => String(err?.message ?? err).split("\n")[0].replace(/\?\S*/g, "").slice(0, 240); // prettier-ignore
/** The names of the cookies the browser holds for the accounts host, each once; null where they cannot be read. Never what they hold. */
const cookieNames = (p) => p.context.cookies(`${ACCOUNTS}/`).then((all) => [...new Set(all.map((cookie) => cookie.name))].sort().join(", ") || "none", () => null); // prettier-ignore

/** WHAT IS HELD of an answer under the made-up bearer (a, b): the page is given the header, and the sign is one member of its list. */
const HANDED_THE_SIGN = { says: "THE PAGE IS GIVEN A WWW-Authenticate, AND THE SIGN IS ONE MEMBER OF ITS LIST", is: (got) => got.given === true && got.member === true };
/** WHAT IS HELD of the control's answer (c): the page is handed no sign (no such header, or one of which the sign is no member). */
// (THE SIGN'S ABSENCE IS HELD, NOT THE HEADER'S: a bare answer that carries another challenge is still right for the mend.)
const HANDED_NO_SIGN = { says: "THE PAGE IS HANDED NO SIGN", is: (got) => got.member === false };

const from = Date.now();
/** The told lines, as they were printed. */
const told = [];
/** How many of the hold lines a, b and c held. */
let held = 0;
/** How many steps of the walk's own road were walked (they hold nothing of the product). */
let road = 0;
let visitor;
try {
    visitor = await person("visitor", { width: 1280, height: 800 });
    const tell = (line) => void (told.push(line), console.log(`     told: ${visitor.tag} ${line}`));
    const tab = visitor.page;
    await step(visitor, `THE ROAD (the walk's own way to the page; it holds nothing of the product): the front page's "Sign in", pressed where it is drawn, and the sign-in page at rest with nobody signed in`, async () => {
        await tab.goto(`${WWW}/`);
        await tab.waitForFunction(() => [...document.querySelectorAll("[data-sign-in]")].some((a) => a.href.includes("/sign-in.html?")), null, { timeout: T });
        await press(visitor, tab, tab, tab.locator("[data-sign-in]:visible").first(), "the front page: Sign in");
        await tab.waitForURL((u) => u.host === SIGN_IN.host && u.pathname === "/sign-in.html", { timeout: T });
        const first = tab.locator("#view-welcome:not([hidden]) #start-providers button").first();
        const known = tab.locator('#acct-list button[data-signup="provider"]').first();
        await until("the sign-in page's way to a new account", async () => (await first.isVisible()) || (await known.isVisible()));
        check(await first.isVisible(), "the sign-in page shows a list of accounts, not its first screen: this browser is not nobody's, and the lines after this would not be of a browser with nobody signed in");
        check(await atRest(tab, first), "the sign-in page's first screen is not drawn at rest");
        return `the tab rests at ${SIGN_IN.host.split(".")[0]}${new URL(tab.url()).pathname}, at its first screen: a new account is offered and no account is listed`;
    });
    road = counts.ok;
    const before = await cookieNames(visitor);
    const bearer = madeUpBearer();
    /** Each request: its mark, how it is made, what it is, the bearer it goes under (null: none), how its answer is said, and what is held of it. */
    const requests = [
        ["a", "sync", "A SYNCHRONOUS REQUEST WITH CREDENTIALS (XMLHttpRequest with `withCredentials`, as the supervisor's host of client plugins sends its requests)", bearer, handedSaid, HANDED_THE_SIGN],
        ["b", "fetch", 'THE SAME REQUEST BY `fetch` WITH CREDENTIALS (`credentials: "include"`)', bearer, handedSaid, HANDED_THE_SIGN],
        ["c", "sync", "THE CONTROL: THE SYNCHRONOUS REQUEST OF a ONCE MORE WITH NO BEARER (no `Authorization` header, nothing else changed)", null, controlSaid, HANDED_NO_SIGN],
    ];
    for (const [mark, how, what, under, said, holds] of requests) {
        const label = `${mark}. HELD (NOT RUN as a hold): ${what}, from the sign-in page: POST accounts/graphql ${under === null ? "under no bearer" : "under the made-up bearer"}: ${holds.says}`;
        // (A hold that fails does not end the walk: the lines after it are judged and told all the same.)
        const ok = await step(
            visitor,
            label,
            async () => {
                const got = await within(
                    tab.evaluate(asked, [`${ACCOUNTS}/graphql`, under, QUERY, how]).catch((err) => ({ untold: firstLine(err) })),
                    30000,
                    { untold: "the page did not answer the walk in 30 s" },
                );
                const line = said(got);
                check(!got.untold && !got.failed && holds.is(got), line);
                return line;
            },
            { fatal: false },
        );
        if (ok) held += 1;
    }
    const after = await cookieNames(visitor);
    const cookiesSaid = before === null || after === null ? "could not be read" : after === before ? before : `${before} BEFORE the requests; ${after} AFTER them`;
    tell(`d. THE COOKIES THE BROWSER HOLDS FOR THE ACCOUNTS HOST, by name and never by value: ${cookiesSaid}`);
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    if (visitor?.outside.length) red(visitor.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(visitor.outside)].slice(0, 5).join(", ")}`);
    const cost = visitor ? await tally(visitor).catch((e) => `not counted: ${e?.message ?? e}`) : "";
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    console.log(`cost [${ENGINE}] ${cost}`);
    const failed = counts.fail + (reds.length ? 1 : 0);
    console.log(`passed-over-sign walk ${ENGINE}: ${held} held, ${told.length} told, ${failed} failed (its road: ${road} step(s) walked), ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = failed ? 1 : 0;
}
