// key-roots-cost.mjs: what the publication of an account's roots is billed, on the scratch chain (billing is on).
// A new account signs up; the session's token is read from one of the dock's own requests (this automation's own
// throwaway account); the account's billed events are read from vserver before and after the publication.
import { launch, newDevice, signUp, testName, originOf, sleep, until } from "./chat-lib.mjs";

const name = process.argv[2] ?? testName("krco");
const browser = await launch();
const D = await newDevice(browser, { label: "D" });
let token;
D.context.on("request", (r) => {
    const a = r.headers()["authorization"];
    if (a?.startsWith("Bearer ") && !token) token = a.slice(7);
});
const pushes = [];
D.context.on("response", async (r) => {
    if (!r.url().includes("push_transaction")) return;
    const body = await r.text().catch(() => "");
    pushes.push({ url: r.url().slice(0, 90), sent: r.request().postDataBuffer()?.length ?? 0, body });
});
const usage = async () => (await (await fetch(`${originOf("vserver")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `query { blockUsageHistory(last: 40) { edges { node { __typename } } } }` })).text()).slice(0, 300);
const billed = async () => {
    const r = await fetch(`${originOf("vserver")}/graphql`, {
        method: "POST",
        headers: { "Content-Type": "application/graphql", Authorization: `Bearer ${token}` },
        body: `query { billedHistory(account: "${name}", last: 20) { edges { node { block netBytes cpuMs diskBytes diskAdded writeOnlyBytes netCost cpuCost diskCost cost costUnits } } } userResources(account: "${name}") { balance billingEvents } }`,
    });
    return (await r.json());
};
try {
    await signUp(D, name);
    // (The person's press: nothing publishes the roots by itself.)
    await D.page.locator("#me").click();
    await D.page.locator('#panel-me #me-keys[data-do="publish-keys"]').click({ timeout: 30000 });
    await until("the publication", () => D.log.find((l) => l.includes(`key roots of ${name}: published`)), 60000);
    await until("a token", () => token, 20000);
    await sleep(2500);
    const fs = await import("node:fs");
    fs.writeFileSync(process.env.OUT ?? "/tmp/key-roots-push.json", JSON.stringify(pushes));
    for (const p of pushes) console.log(`push ${p.url} sent ${p.sent} bytes -> ${p.body.length} bytes of reply`);
    console.log(await usage());
    const said = await billed();
    console.log(JSON.stringify(said).slice(0, 300));
} finally {
    await browser.close();
}
