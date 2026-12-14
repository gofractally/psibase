// THE PRODUCTION WALK, PART 2 (A): A PERSON. On the chain part 1 leaves running (packages/local/XAdmin/ui/e2e: a
// node started as an operator starts it, its vault made and unlocked by the admin's passkey, the chain made through
// the admin page), a person signs up BY PASSKEY through an invite, lands in Home, and sends a second person one
// PSI: a transaction signed in their own browser, which the second person's own session then reads from the chain.
//
// Nothing here is given a key, a flag or a secret. Everything it knows of the chain is THE HAND-OFF, one object
// (part 1's last act; in a file between two runs):
//   network: { host, httpsPort, socket, caCert, chainDir }
//   tools:   { psibase, packages, clpsi }
//   signup:  { open, url, provider, inviter, gift, fuel }
//   chain:   { producer, tokenId, packageSet }
//   admin:   { vault: "unlocked", development: false }
// A hand-off that says `admin.development` (a vault unlocked by --insecure-test-mode or a development secret) is
// refused: that is a test chain. For developing this walk against one, PRODUCTION_WALK_TEST_CHAIN=1 says so, and
// every line of the run is then headed "TEST CHAIN".
//
// NOT SHOWN: the sign-up provider's own round trip. A production network vouches by GitHub, which no test can
// press; part 1 turns the development provider on for the walk and says so in `signup.provider`.
//
//   node production-walk-person.mjs <hand-off.json>      (from a directory with node_modules/playwright-core)
//   import { personWalk } from ".../production-walk-person.mjs"; await personWalk(handOff)
import { execFileSync } from "node:child_process";
import fs from "node:fs";

/** The walk. `handOff`: see above. `plant`: a fault to put in first (the walk's own proof, see the runner). Returns what it made (the two accounts), for the walks after it. */
export const personWalk = async (handOff, { plant } = {}) => {
    const { network, signup, chain, admin } = handOff;
    const TEST = process.env.PRODUCTION_WALK_TEST_CHAIN === "1";
    if (admin?.development !== false && !TEST) throw new Error(`this is not a production chain: the hand-off says admin.development = ${JSON.stringify(admin?.development)}`);
    if (admin?.vault !== "unlocked") throw new Error(`the node's vault is ${JSON.stringify(admin?.vault)}: nobody can sign up at a locked node`);
    if (TEST) console.log("TEST CHAIN: this run shows the walk, not production mode\n");
    // (Home's walk library takes the port and the host as its own script would be given them.)
    process.argv[2] = String(network.httpsPort);
    process.env.PSIBASE_HOST = network.host;
    process.env.PSIBASE_TLS_CERT = network.caCert;
    const { person, step, check, carryOn, frameOf, root, originOf, HOME, T, rand, done, browser } = await import(new URL("./lib.mjs", import.meta.url).href);

    /** What only the node's operator may ask: over its socket. */
    const operator = (service, pathAndQuery) =>
        JSON.parse(execFileSync("curl", ["-sS", "-m", "20", "--unix-socket", network.socket, `http://${service}.${network.host}${pathAndQuery}`], { encoding: "utf8" }));
    /** A question a signed-in page asks through its own host (the network answers who is signed in). */
    const asks = async (page, service, query) => {
        const said = await page.evaluate(
            async ([service, query]) => {
                const reply = await fetch(`/proxy/${service}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
                return { status: reply.status, text: await reply.text() };
            },
            [service, query],
        );
        try {
            return JSON.parse(said.text).data;
        } catch {
            throw new Error(`${service} answered ${said.status}: ${said.text.slice(0, 200)}`);
        }
    };
    /** Every transaction a person's browser pushed: the node's answer to each. */
    const pushesOf = (p) => {
        const pushes = [];
        p.context.on("response", async (response) => {
            if (response.request().method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
            const entry = { status: response.status(), host: new URL(response.url()).host, text: "" };
            pushes.push(entry);
            entry.text = await response.text().catch(() => "");
        });
        return pushes;
    };
    const atHome = (p, who) => async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === who;
    const PSI = chain.tokenId;
    const gift = Number(signup.gift);
    const fixed = (n) => {
        const [whole, part] = n.toFixed(4).split(".");
        return `${whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${part}`;
    };

    const A = `a${rand()}pw`;
    const B = `b${rand()}pw`;
    const a = await person();
    const b = await person();
    a.pushes = pushesOf(a);
    b.pushes = pushesOf(b);
    // (For showing that a step fails when what it asserts is not so: a fault put between a browser and the node.)
    await plant?.({ a, b });
    let madeBefore;

    await step(a, "the node's sign-up is open, and its operator's inviting account is the one the hand-off names", async () => {
        const said = operator("x-signup", "/inviter");
        check(said.ready === true && said.account === signup.inviter, `the inviting account is not ready: ${JSON.stringify(said)}`);
        madeBefore = said.made_total;
        return `@${said.account}, ${said.made_total} invites made so far`;
    });

    /** One person signs up: the sign-up service's page, the provider, the invite's page, a passkey in the vault's window, Home. */
    const signsUp = async (p, name) => {
        await p.page.goto(signup.url ?? `${originOf("x-signup")}/?${new URLSearchParams({ app: "home", path: "/" })}`);
        await p.page.waitForSelector("#providers button", { timeout: T });
        const lede = (await p.page.locator("#lede").innerText()).trim();
        check(lede.includes(`@${signup.inviter} invites you`), `the page does not say who invites: "${lede}"`);
        const made = await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId });
        check(made.credentials.length === 0, "the device had a passkey before the sign-up");
        p.arrived = undefined;
        await carryOn(p, name, async () => p.arrived !== undefined && (await atHome(p, name)()), 150000);
        // THE PASSKEY: one, made on this person's device in this sign-up, for the network's vault.
        const keys = (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials;
        check(keys.length === 1, `the device has ${keys.length} passkeys after the sign-up`);
        check(keys[0].rpId === network.host || keys[0].rpId.endsWith(`.${network.host}`), `the passkey is for ${keys[0].rpId}`);
        check(keys[0].signCount >= 1, "the passkey was made and never used: nothing was unlocked with it");
        // WHAT THE CHAIN SAYS: the account, with a key (auth-sig), and the operator's account as its recovery partner.
        const record = (await asks(p.page, "auth-sig", `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`))?.account;
        check(record && record.partner === signup.inviter, `the chain's record of ${name}: ${JSON.stringify(record)}`);
        return `${name}: invited by @${signup.inviter}, passkey for ${keys[0].rpId} (used ${keys[0].signCount}x), record ${JSON.stringify(record)}`;
    };
    await step(a, `a person signs up by passkey through the operator's invite and is in Home as ${A}; the chain has the account, keyed, with @${signup.inviter} as its partner`, () => signsUp(a, A));
    await step(b, `a second person, on another device, the same: ${B}`, () => signsUp(b, B));
    await step(a, "the sign-up service counted the two invites", async () => {
        const said = operator("x-signup", "/inviter");
        check(said.made_total === madeBefore + 2, `the service made ${said.made_total - madeBefore} invites in this walk, not 2`);
        return `${madeBefore} -> ${said.made_total}`;
    });

    /** The wallet, IN THE PERSON'S HOME (the dock), as `name`: its frame, on its home screen with the network's token. */
    const wallet = async (p, name) => {
        await p.page.goto(`${HOME}/@tokens/`);
        const end = Date.now() + 90000;
        for (;;) {
            const frame = frameOf(p.page, "tokens");
            const row = frame?.locator(`main [data-testid="token-row"][data-token="${PSI}"]`);
            if (row && (await row.isVisible().catch(() => false))) {
                check((await p.page.evaluate(() => window.__home?.account)) === name, `the dock is not ${name}'s`);
                p.wallet = frame;
                return row;
            }
            if (Date.now() > end) throw new Error(`${name}'s wallet did not come up in Home: "${(await p.page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
            await p.page.waitForTimeout(300);
        }
    };
    const amountOf = async (row) => Number((await row.locator('[data-testid="token-amount"]').innerText()).replace(/,/g, ""));

    let hadA, hadB;
    await step(a, `${A}'s wallet shows the invite's gift, ${fixed(gift)} of the network's token, and ${B}'s the same`, async () => {
        const rowA = await wallet(a, A);
        await rowA.locator('[data-testid="token-amount"]').getByText(fixed(gift), { exact: true }).waitFor({ timeout: T });
        const rowB = await wallet(b, B);
        await rowB.locator('[data-testid="token-amount"]').getByText(fixed(gift), { exact: true }).waitFor({ timeout: T });
        hadA = await amountOf(rowA);
        hadB = await amountOf(rowB);
        return `${hadA} and ${hadB}`;
    });

    const memo = `production walk ${rand()}`;
    await step(a, `${A} sends ${B} 1 of it from the wallet's Send form: ONE transaction, signed in ${A}'s browser, which the node took`, async () => {
        await wallet(a, A);
        const page = a.wallet;
        const from = a.pushes.length;
        await page.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
        await page.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
        await page.fill("#send-to", B);
        await page.fill("#send-amount", "1");
        await page.fill("#send-memo", memo);
        await page.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        await page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
        const sent = a.pushes.slice(from);
        check(sent.length === 1, `${A}'s browser pushed ${sent.length} transactions for one Send`);
        check(sent[0].status === 200, `the node answered the push ${sent[0].status}: ${sent[0].text.slice(0, 200)}`);
        check(b.pushes.every((push) => push !== sent[0]), "the push was the other person's");
        return `pushed to ${sent[0].host}: ${sent[0].status}`;
    });

    await step(b, `THE CHAIN, AS ${B}'S OWN SESSION READS IT: 1 from @${A} with the memo, waiting for ${B} or in ${B}'s balance; and ${A} has 1 less`, async () => {
        const row = await wallet(b, B);
        const end = Date.now() + T;
        let how = "";
        for (;;) {
            const text = (await row.innerText().catch(() => "")).replace(/\s+/g, " ");
            if ((await amountOf(row).catch(() => NaN)) === hadB + 1) how = "in the balance";
            else if ((await row.locator('[data-testid="token-held-for-you"]').innerText().catch(() => "")).replace(/\s+/g, " ").includes("1.0000")) how = "held for them, to be taken";
            if (how || Date.now() > end) break;
            await b.page.waitForTimeout(400);
        }
        check(how, `${B}'s wallet shows nothing from ${A}: "${(await row.innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 200)}"`);
        // The memo, from the chain, on the receiver's Activity.
        await b.wallet.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).click();
        await b.wallet.locator("main").getByText(memo, { exact: false }).first().waitFor({ timeout: T });
        const said = (await b.wallet.locator("main").innerText()).replace(/\s+/g, " ");
        check(said.includes(A), `${B}'s Activity has the memo and does not name ${A}: "${said.slice(0, 300)}"`);
        const rowA = await wallet(a, A);
        const left = await amountOf(rowA);
        check(left === hadA - 1, `${A} had ${hadA} and has ${left}`);
        return `${how}; ${A}: ${hadA} -> ${left}`;
    });

    return { accounts: [A, B], people: [a, b], done, browser };
};

if (import.meta.url === new URL(`file://${process.argv[1]}`).href) {
    const file = process.argv[2];
    if (!file || !fs.existsSync(file)) {
        console.error("usage: production-walk-person.mjs <hand-off.json>");
        process.exit(2);
    }
    const { done } = await personWalk(JSON.parse(fs.readFileSync(file, "utf8")));
    await done();
}
