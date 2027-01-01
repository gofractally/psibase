// THE CLICK THAT OPENS SIGN-UP (src/lib/open-signup.ts, `openSignupAtClick`): who bills is asked afresh, and the
// click acts only where the answer is the one the tab was drawn from. Where it is any other, nothing is sent and
// one sentence says so; the tab then holds the fresh answer, so it draws again and the person presses again.
//
// Held here by WHAT IS SENT and WHAT IS SAID. The query client is a real one, which takes the answer it holds to
// be fresh for ever, as a tab long open does. The node is stood in for: who bills is what the test says the chain
// names now; the sign-up service's admin side, the sending as the producer's account and the wait are handed in
// (`SignupDoors`), and each thing sent is written into a list. The page's wasm is stood in for by builders that
// answer with what they were asked to build (test/fixtures/open-signup/outside.ts).
//
// yarn test (from packages/local/XAdmin/ui)
import { QueryClient } from "@tanstack/react-query";
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const ui = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const outside = path.join(ui, "test/fixtures/open-signup/outside.ts");
let server;
let cache;
let opening;

before(async () => {
    // (The bundler's cache: a folder of this run's own making, removed when the file's tests end.)
    cache = mkdtempSync(path.join(os.tmpdir(), "x-admin-open-signup-test-"));
    server = await createServer({
        root: ui,
        configFile: false,
        logLevel: "error",
        appType: "custom",
        cacheDir: cache,
        server: { middlewareMode: true, hmr: false, watch: null, ws: false },
        optimizeDeps: { noDiscovery: true, include: [] },
        resolve: {
            alias: [
                { find: /^@psibase\/common-lib(\/tapos)?$/, replacement: outside },
                { find: /^wasm-transpiled$/, replacement: outside },
                { find: /^\.\/admin-fetch$/, replacement: outside },
            ],
        },
    });
    opening = await server.ssrLoadModule("/src/lib/open-signup.ts");
});
after(async () => {
    await server?.close();
    if (cache) rmSync(cache, { recursive: true, force: true });
});

const SENTENCE = "Who bills on this network is not what this tab showed when you pressed. Nothing was sent. The tab shows it now: look again, then press again.";
const KEY = ["billingService"];
/** The sign-up account as x-signup reports it before it is made, on a network that bills in token 7 to four places. */
const INVITER = { account: "signup-desk", key: "THE NODE'S KEY FOR IT", exists: false, ready: false, token: 7, precision: 4, made_today: 0, made_total: 0 };

/**
 * A tab and its node. `drawn`: the answer the tab was drawn from (`undefined`: it had none). `names`: who the
 * chain names when the click asks (an Error: the read fails). `sent`: each thing sent to the node, in order.
 */
const clicked = async ({ drawn, names, inviter = INVITER }) => {
    // The tab's client: it takes what it holds to be fresh for ever.
    const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } });
    if (drawn !== undefined) client.setQueryData(KEY, drawn);
    const sent = [];
    let asks = 0;
    const query = {
        queryKey: KEY,
        queryFn: async () => {
            asks += 1;
            if (names instanceof Error) throw names;
            return names;
        },
    };
    const doors = {
        signup: () => ({
            inviter: async () => inviter,
            accept: async () => void sent.push({ accepts: inviter.account }),
        }),
        asProducer: async () => ({
            producerKey: "THE PRODUCER'S KEY",
            send: async (what, build) => void sent.push({ what, ...JSON.parse(new TextDecoder().decode(build({}, new Uint8Array(32)))) }),
        }),
        wait: async () => {},
    };
    const progress = [];
    const how = { producer: "prod", fuel: "1000", balance: "2.5", passkeys: {}, development: true, progress: (words) => progress.push(words) };
    const said = await opening.openSignupAtClick(client, query, drawn, how, doors).then(
        (words) => ({ done: words }),
        (error) => ({ error: error.message }),
    );
    const holds = client.getQueryData(KEY);
    client.clear();
    return { sent, said, asks, holds };
};

/** The one transaction that makes the account, with `fuel` as its payment (`null`: none). */
const making = (fuel) => ({
    what: "Making the account signup-desk",
    builds: "makeSignupAccount",
    producer: "prod",
    producerKey: "THE PRODUCER'S KEY",
    account: "signup-desk",
    accountKey: "THE NODE'S KEY FOR IT",
    fuel,
});

// THE FAULT: on a network where nobody bills, a payment in the account's making, or a second transaction.
test("nobody bills, as the tab showed: one transaction, the account's making, with no payment", async () => {
    const { sent, said, asks } = await clicked({ drawn: null, names: null, inviter: { ...INVITER, token: null, precision: null } });
    assert.deepEqual(sent, [making(null)]);
    assert.deepEqual(said, { done: "The sign-up account is made." });
    assert.equal(asks, 1);
});

// THE FAULT: the fuel or the balance left out, paid to another account than the one that bills, or in another order.
test("an account bills, as the tab showed: the fuel with the account's making, the token accepted, then the balance", async () => {
    const { sent, said, asks } = await clicked({ drawn: "biller", names: "biller" });
    assert.deepEqual(sent, [
        making({ billing: "biller", token: 7, amount: "10000000" }),
        { accepts: "signup-desk" },
        {
            what: "Paying 2.5 to signup-desk",
            builds: "pay",
            producer: "prod",
            producerKey: "THE PRODUCER'S KEY",
            to: "signup-desk",
            token: 7,
            amount: "25000",
            memo: "for the sign-up account to give",
        },
    ]);
    assert.deepEqual(said, { done: "The sign-up account is made and paid." });
    assert.equal(asks, 1);
});

// THE FAULT: the tab was drawn while nobody billed, with no amount fields; a billing service was named since, and
// the click paid the two amounts the page held out of sight.
test("nobody billed when the tab was drawn and an account bills now: nothing is sent, and the sentence says so", async () => {
    const { sent, said, holds } = await clicked({ drawn: null, names: "biller" });
    assert.deepEqual(sent, []);
    assert.deepEqual(said, { error: SENTENCE });
    // The tab holds the fresh answer from then on: it draws again, and the next press is of what it shows.
    assert.equal(holds, "biller");
});

// THE FAULT: the tab showed two amounts to pay; nobody bills any more, and the click made the account with no
// payment and no word of it; or another account bills, and the amounts went to that one.
test("an account billed when the tab was drawn and nobody does now, or another does: nothing is sent, and the sentence says so", async () => {
    const nobody = await clicked({ drawn: "biller", names: null });
    assert.deepEqual([nobody.sent, nobody.said, nobody.holds], [[], { error: SENTENCE }, null]);
    const another = await clicked({ drawn: "biller", names: "fuel" });
    assert.deepEqual([another.sent, another.said, another.holds], [[], { error: SENTENCE }, "fuel"]);
});

// THE FAULT: a tab that had no answer (its read had failed, or had not come) taken for a tab that showed "nobody
// bills": the click then acted on an answer the person never saw.
test("the tab had no answer and the chain answers now: nothing is sent, and the sentence says so", async () => {
    const nobody = await clicked({ drawn: undefined, names: null });
    assert.deepEqual([nobody.sent, nobody.said, nobody.holds], [[], { error: SENTENCE }, null]);
    const account = await clicked({ drawn: undefined, names: "biller" });
    assert.deepEqual([account.sent, account.said, account.holds], [[], { error: SENTENCE }, "biller"]);
});

// THE FAULT: a read that failed at the click passed over, and the click acting on the answer the tab held.
test("the read at the click fails: nothing is sent, and the click's error is the read's, asked once", async () => {
    for (const drawn of ["biller", null, undefined]) {
        const { sent, said, asks } = await clicked({ drawn, names: new Error("transact did not answer") });
        assert.deepEqual([sent, said, asks], [[], { error: "transact did not answer" }, 1], String(drawn));
    }
});
