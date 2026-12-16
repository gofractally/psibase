// no-keyroots.mjs: a chain made WITHOUT the KeyRoots package, with this build's Supervisor, Vault and Home.
// Headless Chromium, a virtual passkey device a context (walk-lib.mjs).
//   PSIBASE_HOST=<the chain's name> PSIBASE_PORT=<its TLS port> WALK_ACCOUNTS=<file> PLAYWRIGHT_CORE=<…> CHROME=<a Chromium told the
//   scratch certificate> NODE_EXTRA_CA_CERTS=<the scratch CA> /opt/homebrew/opt/node@22/bin/node no-keyroots.mjs
// THE DOCK DOES NOT ASK WHERE THE SERVICE IS ABSENT. What is shown:
//   1. sign-up works, and the dock's look at its start (for the notice in the top bar) asks the node NOTHING about
//      key roots: that look is answered from the marks the supervisor's frame keeps, and a new account has none;
//   0. signed out, the key-roots host answers 404 (no service) or 401 (a chain that asks who reads, as boot-chain.sh
//      makes it, answers every signed-out request so); that the service is ABSENT is then held signed in, in 2;
//   2. the account panel, opened, asks ONCE (the read it makes on any chain: one query), is answered 404, and shows nothing
//      about keys: no "Published keys" head, no "could not be read" sentence, no "Keys that changed";
//   3. opened AGAIN, nothing more is asked of the key-roots host: the frame remembers that the network has no key
//      directory, and Home asks for neither the rows nor the changed keys again while the page lives;
//   4. the wallet and Contacts open in the dock; a second device signs in; and the dock's look at its start was
//      ANSWERED by the supervisor's frame (a request it drops is given up by the dock after twenty seconds).
// Prints PASS/FAIL lines; exit 1 if any FAIL.
import { launch, newDevice, signUp, signIn, openApp, dockAccount, testName, originOf, sleep } from "./walk-lib.mjs";
import { openSettingsAt, leaveSettings } from "../../Home/ui/e2e/settings-steps.mjs";

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
};
const step = async (what, fn) => {
    try {
        say(true, what, (await fn()) ?? "");
    } catch (e) {
        say(false, what, e.message.split("\n")[0].slice(0, 500));
    }
};
const name = testName("nokr");
console.log(`account: ${name}   chain: ${originOf("home")}`);
const browser = await launch();
const A = await newDevice(browser, { label: "A" });
const A2 = await newDevice(browser, { label: "A2" });
const asked = [];
for (const d of [A, A2]) d.context.on("request", (r) => r.url().includes("//key-roots.") && asked.push(`${r.method()} ${r.url()}`));
// What the key-roots host ANSWERED the account's own reads (made signed in, by the supervisor's frame): the status of each POST.
const answered = [];
A.context.on("response", (r) => r.url().includes("//key-roots.") && r.request().method() === "POST" && answered.push(r.status()));
const pushes = [];
A.context.on("request", (r) => r.url().includes("push_transaction") && pushes.push(r.url()));
/** The account panel, opened and left time to read; what it has about keys; then closed. */
const panel = async () => {
    await A.page.locator("#me").click();
    await A.page.locator("#panel-me #me-who").waitFor({ timeout: 20000 });
    await sleep(5000);
    const has = {};
    for (const id of ["me-changed-keys", "me-changed-keys-unread"]) has[id] = await A.page.locator(`#panel-me #${id}`).count();
    // (The published keys are in the dock's Settings > Published keys.)
    await openSettingsAt(A.page, "keys");
    for (const id of ["me-key-rows", "me-key-rows-unread"]) has[id] = await A.page.locator(`#settings #${id}`).count();
    has.rows = await A.page.locator("#settings [data-key-row]").count();
    await leaveSettings(A.page);
    return has;
};
const none = (has) => Object.values(has).every((n) => n === 0);
try {
    const there = await fetch(`${originOf("key-roots")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ __typename }" });
    // SIGNED OUT, a chain answers this in one of two ways, and only one of them says whether the service is there:
    // 404 (nobody is asked who reads: a host with no service), or 401 (the chain asks who reads, as boot-chain.sh
    // makes it: EVERY signed-out request is answered so, service or none). Anything else is a service answering.
    // On a chain that asks who reads, that the service is absent is seen SIGNED IN, below: the panel's own read is
    // answered 404, and that is required there on every chain.
    say(
        there.status === 404 || there.status === 401,
        there.status === 401 ? "signed out, the chain asks who reads (401): whether it has a key-roots service is seen signed in, below" : "the chain has no key-roots service (signed out: its host answers 404)",
        `its host answers ${there.status}`,
    );
    await step(`${name} signs up`, async () => `dock says ${(await signUp(A, name), await dockAccount(A))}`);
    const pushedAtSignUp = pushes.length;
    const signedUpAt = Date.now();
    // (The dock's look for its notice is 4 s after it settles.)
    await sleep(9000);
    say(asked.length === 0, "nine seconds on Home, past the dock's look at its start: nothing was asked of a key-roots host", asked.join(" | ").slice(0, 200));
    say(pushes.length === pushedAtSignUp, "and no transaction was sent after the sign-up's own", `${pushes.length - pushedAtSignUp} more`);
    await step("the account panel, opened: one read, answered 404, and nothing about keys is shown", async () => {
        const has = await panel();
        if (!none(has)) throw new Error(`the panel has ${JSON.stringify(has)}`);
        // (One read is the query, after the ask for the service's schema that any first query of a service makes.)
        const queries = asked.filter((r) => r.startsWith("POST "));
        if (queries.length !== 1 || asked.length > 2) throw new Error(`${asked.length} request(s) to the key-roots host: ${asked.join(" | ").slice(0, 300)}`);
        // SIGNED IN, the one read is answered 404: the chain has no key-roots service (a chain that has one answers
        // 200, and one that did not take the account's word for who reads answers 401: neither is this chain).
        if (answered.length !== 1 || answered[0] !== 404) throw new Error(`the account's read of the key-roots host was answered ${JSON.stringify(answered)}, not 404: this chain has a key-roots service, or the read was not made as the account`);
        return `${asked.join(" | ")}  answered ${answered[0]}`;
    });
    await step("opened again: nothing more is asked of the key-roots host, and nothing about keys is shown", async () => {
        const before = asked.length;
        const has = await panel();
        if (!none(has)) throw new Error(`the panel has ${JSON.stringify(has)}`);
        if (asked.length !== before) throw new Error(`${asked.length - before} more request(s): ${asked.slice(before).join(" | ").slice(0, 300)}`);
    });
    await step("an existing app, the wallet, opens in the dock and shows the account's page", async () => {
        const f = await openApp(A, "tokens");
        return (await f.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 100);
    });
    await step("and Contacts", async () => (await (await openApp(A, "contacts")).locator("body").innerText()).replace(/\s+/g, " ").slice(0, 80));
    await step(`${name} signs in on a second device (the same passkey, carried)`, async () => `dock says ${(await signIn(A2, name), await dockAccount(A2))}`);
    // (A request the supervisor's frame DROPS is given up by the dock after twenty seconds, in a line of its console:
    // the look at the start must have been ANSWERED.)
    await sleep(Math.max(0, 30000 - (Date.now() - signedUpAt)));
    const unsaid = A.log.filter((l) => l.includes("published keys were not said"));
    say(unsaid.length === 1 && unsaid[0].includes("no-directory"), "the dock's look at its start was answered (no request of the dock was left unanswered), and the one refusal is `no-directory`", unsaid.join(" | ").slice(0, 300));
    const errors = [...A.log, ...A2.log].filter((l) => /pageerror/.test(l));
    say(errors.length === 0, "no page raised an error", errors.slice(0, 3).join(" | ").slice(0, 300));
} finally {
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
