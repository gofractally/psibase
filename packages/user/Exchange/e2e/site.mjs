// The exchange's page and its files as they are SERVED, in Chromium with a
// virtual passkey against a running node (gofractally/psibase#2443): the
// page, its script and style, and `/client/client-plugin.wasm` come from the
// folder `site` of the `exchange` account's files in Files, through the
// exchange's own server. Needs no market: on a chain that has none the
// page says so, which it learns through the client plugin it loaded.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   node site.mjs <port> [name]
//
// Run from a directory that holds this file, signin-lib.mjs (of
// packages/user/Supervisor/ui/e2e) and node_modules/playwright-core.
// Every step prints "ok" or "FAIL"; the first failure ends the run.
process.env.APP = "exchange";
const { S, check, done, person, rand, root, signUp, snap, step, toFirstScreen } = await import("./signin-lib.mjs");

const APP = `${S}://exchange.${root}`;
const NAME = process.argv[3] ?? `exs${rand()}`;
const T = 60000;
const ID = /^"b[a-z2-7]{58}"$/;

// Every answer the exchange's own host gave, whoever in the tab asked.
const answers = [];
const p = await person("visitor", true);
const { page } = p;
page.on("response", (r) => {
    const url = new URL(r.url());
    if (url.host === `exchange.${root}`)
        answers.push({ path: url.pathname, status: r.status(), type: r.headers()["content-type"] ?? "", etag: r.headers()["etag"] ?? "", version: r.headers()["psibase-site-version"] ?? "", policy: r.headers()["content-security-policy"] ?? "" });
});
// (The first full answer: a later one may be "not changed", which carries no type.)
const of = (path) => answers.find((a) => a.path === path && a.status === 200);

await step(p, "a new visitor signs up on the way to the exchange", async () => {
    await toFirstScreen(page);
    await signUp(p, NAME);
    return NAME;
});

await step(p, "signed in, the exchange's page loads and names the account", async () => {
    await page.goto(`${APP}/`);
    await page.waitForFunction((name) => document.querySelector("#account-name")?.textContent?.includes(name), NAME, { timeout: T });
    await snap(p, "exchange-site");
    return (await page.locator("#account-name").innerText()).trim();
});

await step(p, "the page read the markets through its client plugin, which it loaded from the site", async () => {
    await page.waitForFunction(() => { const o = document.querySelector("#market-select option"); return o && !/Loading/.test(o.textContent ?? ""); }, null, { timeout: T });
    // (The supervisor's host loads it in a worker, whose requests this page is not told of: the file is asked for
    // here as the host asks for it, at the same address, and its answer joins the others.)
    const plugin = await page.evaluate(async () => {
        const r = await fetch("/client/client-plugin.wasm");
        const bytes = new Uint8Array(await r.arrayBuffer());
        return { status: r.status, type: r.headers.get("content-type") ?? "", etag: r.headers.get("etag") ?? "", version: r.headers.get("psibase-site-version") ?? "", policy: r.headers.get("content-security-policy") ?? "", length: bytes.length, magic: [...bytes.slice(0, 4)].join(",") };
    });
    check(plugin.status === 200 && plugin.type === "application/wasm", `its answer: ${plugin.status} ${plugin.type}`);
    check(plugin.magic === "0,97,115,109" && plugin.length > 1 << 20, `not a module of more than one chunk, whole: ${plugin.length} bytes, begins ${plugin.magic}`);
    answers.push({ path: "/client/client-plugin.wasm", ...plugin });
    return `${(await page.locator("#market-select option").first().innerText()).trim()}; client/client-plugin.wasm ${plugin.length} bytes ${plugin.etag}`;
});

await step(p, "every file of the page is the site folder's: one version, each named by its content id, under the default policy", async () => {
    const files = ["/", "/style.css", "/src/app.js", "/client/client-plugin.wasm"].map((path) => [path, of(path)]);
    for (const [path, a] of files) {
        check(a, `no answer for ${path}`);
        check(ID.test(a.etag), `${path}: its ETag is not a content id: ${a.etag}`);
        check(a.policy.startsWith("default-src 'self';script-src 'self';"), `${path}: its policy: ${a.policy.slice(0, 80)}`);
    }
    const versions = [...new Set(files.map(([, a]) => a.version))];
    check(versions.length === 1 && /^bafybei[a-z2-7]{52}$/.test(versions[0]), `the versions: ${versions.join(", ")}`);
    const bad = answers.filter((a) => a.status >= 400 && !a.path.startsWith("/proxy/"));
    check(bad.length === 0, `refused or missing: ${bad.map((a) => `${a.status} ${a.path}`).join(", ")}`);
    const blocked = p.log.filter((l) => /Content Security Policy|Refused to/.test(l));
    check(blocked.length === 0, `the policy stopped something: ${blocked[0]}`);
    return `version ${versions[0]}; ${files.map(([path, a]) => `${path} ${a.type}`).join(", ")}`;
});

await step(p, "the account page (a folder of the site) is its index page", async () => {
    await page.goto(`${APP}/account/`);
    await page.waitForFunction((name) => document.querySelector("#account-view-user")?.textContent?.includes(name), NAME, { timeout: T });
    check(of("/account/"), "no answer for /account/");
    return `${APP}/account/`;
});

await done(`account: ${NAME}`);
