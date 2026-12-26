// Fetching ahead what apps are made of (Supervisor/ui/src/warm.ts): never for
// a visitor, and for someone signed in only from the network's home page.
// In Chromium with a virtual passkey, against a running node with the home
// page (`www`) and the wallet (`tokens`) installed from builds that carry
// their lists (/warm.json), and the development sign-up provider.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node warm.mjs <port>
//
// The rules it holds the pages to:
//   - a visitor's browser asks for no app's list and none of another app's
//     files: not on the public landing page, not on the sign-in page, and
//     not during a sign-up, before its account exists;
//   - once someone is signed in and on the home page, their apps' lists
//     and files are fetched, once, and their plugins noted as theirs;
//   - a page that is not the home page is told no, and nothing is fetched;
//   - the app opened afterwards finds its files in the browser's cache;
//   - signed out again, nothing is fetched.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { S, SIGN_IN, accounts, carryOn, check, done, person, readableName, root, signOutEverywhere, step, toNameScreen, wallet, welcome } from "./signin-lib.mjs";

const HOME = `${S}://www.${root}/`;
const A = readableName("wa1");
accounts({ A });

/** Every request the visitor's browser makes, in any tab or frame. */
const watch = (p) => {
    const urls = [];
    p.context.on("request", (r) => urls.push(r.url()));
    return urls;
};
const host = (app) => `//${app}.${root}/`;
/** Requests for an app's list. */
const lists = (urls) => urls.filter((u) => u.endsWith("/warm.json"));
/** Files of the wallet asked for by a page that is not the wallet. */
const walletFiles = (urls) => urls.filter((u) => u.includes(host(wallet)) && u.includes("/assets/"));
const supervisorOf = (page) => page.frames().find((f) => new URL(f.url()).host === `supervisor.${root}`);
const kept = (frame, key) => frame.evaluate((k) => JSON.parse(localStorage.getItem(k) ?? "{}"), key);
const ask = (page, apps) =>
    page.evaluate(async (apps) => (await import("/common/common-lib.js")).getSupervisor().warm(apps), apps);

const v = await person("V", true);
const seen = watch(v);

await step(v, "a visitor on the public landing page: no supervisor frame, no app's list and no other app's file is asked for", async (page) => {
    await page.goto(HOME);
    await page.waitForLoadState("networkidle");
    await page.waitForTimeout(6000);
    check(!supervisorOf(page), "the landing page holds a supervisor frame");
    check(lists(seen).length === 0, `a list was asked for: ${lists(seen)[0]}`);
    check(walletFiles(seen).length === 0, `a file of the wallet was asked for: ${walletFiles(seen)[0]}`);
    return `${seen.length} requests, all the page's own`;
});

await step(v, "the same visitor on the sign-in page: nothing is fetched ahead", async (page) => {
    seen.length = 0;
    await page.goto(`${SIGN_IN}?app=www&path=%2F`);
    await welcome(page);
    await page.waitForTimeout(6000);
    check(lists(seen).length === 0, `a list was asked for: ${lists(seen)[0]}`);
    check(walletFiles(seen).length === 0, `a file of the wallet was asked for: ${walletFiles(seen)[0]}`);
    return `${seen.length} requests`;
});

await step(v, "during a sign-up, before the account exists (the sign-up's own session): nothing is fetched ahead", async (page) => {
    seen.length = 0;
    await toNameScreen(v, A);
    await page.waitForTimeout(6000);
    check(lists(seen).length === 0, `a list was asked for: ${lists(seen)[0]}`);
    check(walletFiles(seen).length === 0, `a file of the wallet was asked for: ${walletFiles(seen)[0]}`);
    return `${seen.length} requests`;
});

await step(v, `${A} is made and lands on the home page signed in: the wallet's list and files are fetched, and its plugins noted as the wallet's`, async (page) => {
    seen.length = 0;
    await carryOn(v, A, { host: `www.${root}` });
    const end = Date.now() + 40000;
    let warmed = {};
    while (Date.now() < end) {
        const frame = supervisorOf(page);
        warmed = frame ? await kept(frame, "psibase.warmed.v1").catch(() => ({})) : {};
        if (warmed[wallet]?.version) break;
        await page.waitForTimeout(250);
    }
    check(warmed[wallet]?.version, `the wallet was not fetched ahead in 40 s; kept: ${JSON.stringify(warmed)}`);
    check(lists(seen).some((u) => u.includes(host(wallet))), "the wallet's list was not asked for");
    const files = walletFiles(seen);
    check(files.length > 0, "none of the wallet's files was asked for");
    const graph = await kept(supervisorOf(page), "psibase.plugin-graph.v1");
    check((graph[wallet] ?? []).includes(`${wallet}:plugin`), `the wallet's plugins were not noted: ${JSON.stringify(Object.keys(graph))}`);
    v.files = files.length;
    return `${files.length} file(s) of the wallet, ${graph[wallet].length} plugins noted; lists asked for: ${lists(seen).map((u) => new URL(u).hostname.split(".")[0]).join(", ")}`;
});

await step(v, "asked again, the supervisor does nothing: once per app and version", async (page) => {
    seen.length = 0;
    const report = await ask(page, [wallet]);
    check(report.length === 1 && report[0].skipped === "done before" && report[0].files === 0, `it answered ${JSON.stringify(report)}`);
    check(lists(seen).length === 0 && walletFiles(seen).length === 0, "something was fetched again");
    return JSON.stringify(report[0]);
});

await step(v, "the wallet, opened for the first time, finds its files in the browser's cache", async (page) => {
    await v.cdp.send("Network.enable");
    const served = new Map();
    const onResponse = (e) => {
        if (e.response.url.includes(host(wallet)) && e.response.url.includes("/assets/")) served.set(e.response.url, e.response.fromDiskCache);
    };
    v.cdp.on("Network.responseReceived", onResponse);
    await page.goto(`${S}://${wallet}.${root}/`);
    await carryOn(v, A, { host: `${wallet}.${root}` });
    await page.waitForLoadState("networkidle");
    v.cdp.off("Network.responseReceived", onResponse);
    check(served.size > 0, "the wallet asked for none of its files");
    const fromNetwork = [...served].filter(([, cached]) => !cached).map(([u]) => u.split("/").pop());
    check(fromNetwork.length === 0, `asked of the network again: ${fromNetwork.join(", ")}`);
    return `${served.size} file(s), all from the cache`;
});

await step(v, "a page that is not the home page asks: it is told no, and nothing is fetched", async (page) => {
    seen.length = 0;
    const frame = supervisorOf(page);
    // As if this browser had never looked: the answer must not depend on that.
    await frame.evaluate(() => localStorage.removeItem("psibase.warmed.v1"));
    const report = await ask(page, ["www", "vault"]);
    check(report.length === 2 && report.every((r) => r.skipped === "not asked by a page that may" && r.files === 0 && r.plugins === 0), `it answered ${JSON.stringify(report)}`);
    check(lists(seen).length === 0, `a list was asked for: ${lists(seen)[0]}`);
    return report[0].skipped;
});

await step(v, "signed out of this browser, back on the landing page: nothing is fetched ahead", async (page) => {
    await signOutEverywhere(v);
    seen.length = 0;
    await page.goto(HOME);
    await page.waitForLoadState("networkidle");
    await page.waitForTimeout(6000);
    check(lists(seen).length === 0, `a list was asked for: ${lists(seen)[0]}`);
    check(walletFiles(seen).length === 0, `a file of the wallet was asked for: ${walletFiles(seen)[0]}`);
    return `${seen.length} requests`;
});

await done(`account: ${A}`);
