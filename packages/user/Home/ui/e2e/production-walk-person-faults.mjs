// PLANTED FAULTS for the production walk's part 2 (A): each must make the walk FAIL at the step named. They are put
// between a person's browser and the node (the walk's subjects are the node's and the apps' own code).
//   node tools/landing/production-walk.mjs <build-dir> <https-port> <chain-dir> person:<fault>   (a chain of its own for each)
//   development    the hand-off says the vault was unlocked for development -> refused before the first step
//   wrong-inviter  the hand-off names another inviting account           -> step 1
//   push-lost      A's push is answered 200 and never reaches the node   -> the Send step
//   elsewhere      A's payment goes to another account than B            -> the step where B reads the chain
//   no-reason      the node's refusal of a push comes with no words      -> the step that sends to no account
//                  (run with NODE_EXTRA_CA_CERTS=<PSIBASE_CA>/ca.pem: the plant asks the node from this process)
//   no-passkey     A's device has no passkey after the first payment     -> the sign-in after the sign-out
//   name-lost      A's push from the Profile page is answered 200 and never reaches the node -> the Profile step
// (stale-read, B answered its old answers, does NOT fail the walk, and is no gap in it: the plant never fires,
// because the walk opens B's wallet anew for each read and the wallet asks no question a second time in the words
// it used before. B's reads are held to the chain by "elsewhere" (fails at B's read) and by the count after the
// SECOND payment, which must be 2 where the read after the first was 1: no answer of before satisfies it.)
/** The faults, by name. `before`: done to the hand-off before the walk reads it. `plant`: given to the walk, which calls it with the two people. */
export const personFaults = (handOff) => ({
    // The node "takes" A's transaction and it never reaches the chain.
    "push-lost": { plant: async ({ a }) => a.context.route(/push_transaction/, (route) => (console.log("     [plant] saw a push while the tab is at " + a.page.url().slice(0, 80)), a.page.url().includes("/@tokens/") ? route.fulfill({ status: 200, contentType: "application/json", body: "{}" }) : route.continue())) },
    // B's session is answered what it was answered BEFORE A's payment (every question it asks again gets its old answer).
    "stale-read": { plant: async ({ a, b }) => {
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
    } },
    // A's payment goes to somebody else than the form says (the wallet's page in A's browser changes the name as Send
    // is pressed): a transaction is pushed and taken, "Sent" is shown, and B was sent nothing.
    "elsewhere": { plant: async ({ a }) =>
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
        }, handOff.signup.inviter) },
    // A's device loses its passkey after the first payment: the sign-in after the sign-out has nothing to present.
    "no-passkey": { plant: async ({ a }) => {
        const timer = setInterval(async () => {
            if (!a.wallet) return void (a.base = a.pushes.length);
            if (a.pushes.length <= a.base) return;
            clearInterval(timer);
            await a.cdp.send("WebAuthn.clearCredentials", { authenticatorId: a.authenticatorId }).catch(() => {});
        }, 200);
    } },
    // The node refuses A's push and says nothing of why (as a node did that lost a refusal's words): the answer is the
    // node's own, with every word of the reason taken out of it.
    "no-reason": { plant: async ({ a }) =>
        a.context.route(/push_transaction/, async (route) => {
            // (Only the wallet's pushes: a sign-up's are left as they are.)
            if (!a.page.url().includes("/@tokens/")) return route.continue();
            // (The walk's own process asks the node here: it must trust the walk's CA, NODE_EXTRA_CA_CERTS=<PSIBASE_CA>/ca.pem.)
            const response = await route.fetch().catch((e) => void console.log("     [plant] could not ask the node itself (NODE_EXTRA_CA_CERTS?): " + e.message.split("\n")[0]));
            if (!response) return route.abort();
            let reply;
            try {
                reply = JSON.parse(await response.text());
            } catch {
                return route.fulfill({ response });
            }
            if (reply?.outcome !== "trial_failed") return route.fulfill({ response });
            const wordless = (x) => {
                if (Array.isArray(x)) return x.map(wordless);
                if (x === null || typeof x !== "object") return x;
                return Object.fromEntries(Object.entries(x).map(([key, value]) => [key, typeof value === "string" && ["error", "text", "bytes"].includes(key) ? "" : wordless(value)]));
            };
            console.log("     [plant] a refusal's words were taken out: " + JSON.stringify(reply.error));
            return route.fulfill({ response, body: JSON.stringify(wordless(reply)) });
        }) },
    // The node "takes" the transaction A's Profile page makes and it never reaches the chain.
    "name-lost": { plant: async ({ a }) =>
        a.context.route(/push_transaction/, (route) => {
            const there = a.page.frames().some((frame) => { try { return new URL(frame.url()).host.startsWith("profiles."); } catch { return false; } });
            if (there) console.log("     [plant] a push made while the Profile page is open is answered 200 and dropped");
            return there ? route.fulfill({ status: 200, contentType: "application/json", body: "{}" }) : route.continue();
        }) },
    // The hand-off names an inviting account that is not the node's.
    "wrong-inviter": { before: () => void (handOff.signup.inviter = "nobody") },
    // The hand-off is a test chain's: its vault was unlocked for development.
    "development": { before: () => void (handOff.admin.development = true) },
});
