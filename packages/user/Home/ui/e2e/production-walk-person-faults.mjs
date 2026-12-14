// PLANTED FAULTS for the production walk's part 2 (A): each must make the walk FAIL at the step named. They are put
// between a person's browser and the node (the walk's subjects are the node's and the apps' own code).
//   node production-walk-person-faults.mjs <hand-off.json> <fault>
//   development    a test chain's hand-off with nothing saying so        -> refused before the first step
//   wrong-inviter  the hand-off names another inviting account           -> step 1
//   push-lost      A's push is answered 200 and never reaches the node   -> the Send step
//   elsewhere      A's payment goes to another account than B            -> the step where B reads the chain
//   no-passkey     A's device has no passkey after the first payment     -> the sign-in after the sign-out
// (stale-read, B answered its old answers, does NOT fail the walk, and is no gap in it: the plant never fires,
// because the walk opens B's wallet anew for each read and the wallet asks no question a second time in the words
// it used before. B's reads are held to the chain by "elsewhere" (fails at B's read) and by the count after the
// SECOND payment, which must be 2 where the read after the first was 1: no answer of before satisfies it.)
import fs from "node:fs";
import { personWalk } from "./production-walk-person.mjs";
const handOff = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const faults = {
    // The node "takes" A's transaction and it never reaches the chain.
    "push-lost": async ({ a }) => a.context.route(/push_transaction/, (route) => (console.log("     [plant] saw a push while the tab is at " + a.page.url().slice(0, 80)), a.page.url().includes("/@tokens/") ? route.fulfill({ status: 200, contentType: "application/json", body: "{}" }) : route.continue())),
    // B's session is answered what it was answered BEFORE A's payment (every question it asks again gets its old answer).
    "stale-read": async ({ a, b }) => {
        const old = new Map();
        await b.context.route(/.*/, async (route) => {
            const request = route.request();
            if (!b.wallet || request.method() !== "POST" || /push_transaction/.test(request.url())) return route.continue();
            const key = request.url() + "\n" + (request.postData() ?? "");
            const sent = a.wallet && a.pushes.length > (a.base ?? Infinity);
            if (!a.wallet) a.base = a.pushes.length;
            if (sent && old.has(key)) return route.fulfill(old.get(key));
            if (sent) return route.continue();
            const response = await route.fetch().catch(() => null);
            if (!response) return route.abort();
            const kept = { status: response.status(), headers: response.headers(), body: await response.body() };
            old.set(key, kept);
            return route.fulfill(kept);
        });
    },
    // A's payment goes to somebody else than the form says (the wallet's page in A's browser changes the name as Send
    // is pressed): a transaction is pushed and taken, "Sent" is shown, and B was sent nothing.
    "elsewhere": async ({ a }) =>
        a.context.addInitScript((other) => {
            document.addEventListener(
                "pointerdown",
                (event) => {
                    const to = document.querySelector("#send-to");
                    if (!to || !(event.target instanceof Element) || !event.target.closest("button") || event.target.closest("button").textContent.trim() !== "Send") return;
                    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(to, other);
                    to.dispatchEvent(new Event("input", { bubbles: true }));
                    to.dispatchEvent(new Event("change", { bubbles: true }));
                },
                true,
            );
        }, handOff.signup.inviter),
    // A's device loses its passkey after the first payment: the sign-in after the sign-out has nothing to present.
    "no-passkey": async ({ a }) => {
        const timer = setInterval(async () => {
            if (!a.wallet) return void (a.base = a.pushes.length);
            if (a.pushes.length <= a.base) return;
            clearInterval(timer);
            await a.cdp.send("WebAuthn.clearCredentials", { authenticatorId: a.authenticatorId }).catch(() => {});
        }, 200);
    },
    // The hand-off names an inviting account that is not the node's.
    "wrong-inviter": async () => void (handOff.signup.inviter = "nobody"),
    // The hand-off is a test chain's and nothing says the run may be one.
    "development": async () => undefined,
};
const fault = process.argv[3];
if (fault === "development") delete process.env.PRODUCTION_WALK_TEST_CHAIN;
if (fault === "wrong-inviter") await faults[fault]();
const { done } = await personWalk(handOff, { plant: async (people) => { await faults[fault](people); } }).catch((e) => { console.log("REFUSED: " + e.message); process.exit(1); });
await done();
