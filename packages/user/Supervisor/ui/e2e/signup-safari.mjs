// SIGNING UP IN A BROWSER THAT KEEPS COOKIES AS SAFARI DOES
// (gofractally/psibase#2523), in Chromium with virtual passkeys, against a
// running node.
//
// By hand, in Safari, a sign-up on a development chain ended twice with
//   "This sign-up was started in another browser; start again here."
// in the browser that began it: on the sign-up service's first page over
// plain http, and on the vault's page over https. Chromium does neither,
// because it differs from WebKit in two rules about cookies. This suite
// makes Chromium follow WebKit's rule in both, FOR THE SIGN-UP SERVICE'S
// HOST, and walks the sign-up a new person makes:
//
//   A  OVER PLAIN HTTP A `Secure` COOKIE IS NOT KEPT, nor one whose name
//      begins `__Host-` or `__Secure-`. (Chromium and Firefox keep them
//      from `http://*.localhost`; WebKit keeps them from https only.) The
//      response is held until the browser has forgotten what it would not
//      have kept, so the page never acts with it.
//
//   B  EVERY HOST UNDER `.localhost` IS A SITE OF ITS OWN, and a request
//      to another site that is not a top-level navigation carries NO
//      cookie, and what it sets is not kept (Safari's default, "Prevent
//      cross-site tracking"). Under a name with a public suffix
//      (`<name>.lvh.me`, a real network) the network's hosts are one site
//      and the rule changes nothing: there this half of the suite is the
//      plain sign-up, unless SITES=per-host asks for it anyway. A request
//      with an Origin that is not the host's own is answered from outside
//      the browser, with no cookie, and its Set-Cookie is dropped.
//
// (Both rules were read off Playwright's WebKit with a page that sets and
// echoes cookies at `a.probe.localhost` and `b.probe.localhost`, and at
// `a.probe.lvh.me`/`b.probe.lvh.me` for the comparison; real Safari is the
// owner's pass by hand. WebKit has no virtual passkey, so it cannot walk a
// sign-up to its end: Chromium does, under these rules.)
//
// WHAT IS ASSERTED is what the person sees: the sign-up completes and they
// are in the app as the new account; or the page stops and says plainly
// what to do (TOLD, below). NEVER the sentence above.
//
//   https, `.localhost`:  PSIBASE_HOST=<name>.localhost NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//                         node signup-safari.mjs <port>
//   plain http:           SCHEME=http PSIBASE_HOST=<name>.localhost node signup-safari.mjs <port>
//   with frames' storage kept apart per top-level page as well (Vault/e2e/partitioned.mjs beside it):
//                         VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 \
//                         node --import ./partitioned.mjs signup-safari.mjs <port>
//   ALL_HOSTS=1           applies both rules to every host of the network, not the sign-up
//                         service's alone (what Safari really does; more than this issue).
//
// Run from a directory that holds this file and signin-lib.mjs, and a
// node_modules with playwright-core. APP names the app signed up from
// (default tokens). Each run makes one account.
import { request as outsideTheBrowser } from "playwright-core";

process.env.APP ??= "tokens";
const { S, app, carryOn, check, done, person, PROVIDER, rand, root, sessionSub, step, toFirstScreen } = await import("./signin-lib.mjs");

const SENTENCE = /started in another browser/i;
const rootName = root.replace(/:\d+$/, "");
const plain = S === "http";
const perHost = process.env.SITES === "per-host" || rootName === "localhost" || rootName.endsWith(".localhost");
const allHosts = process.env.ALL_HOSTS === "1";
const SIGNUP = `x-signup.${root}`;
/** A host this suite's rules apply to. */
const ruled = (host) => (allHosts ? host === root || host.endsWith(`.${root}`) : host === SIGNUP);

/** What the rules did, for the report of a failure: nothing here is asserted on. */
const withheld = [];
const notKept = [];

/**
 * Rule B. A request from a page of ANOTHER host (it names that page's
 * origin) is cross-site where every host is a site: answered from outside
 * the browser, which sends no cookie, and nothing it sets is kept.
 * Navigations name no origin, or are documents: they go as they are, with
 * the host's cookies (a SameSite=Lax cookie rides a top-level GET).
 */
const crossSiteWithoutCookies = async (p) => {
    const outside = await outsideTheBrowser.newContext({ ignoreHTTPSErrors: true });
    await p.context.route(
        (url) => ruled(url.host),
        async (route) => {
            const request = route.request();
            const headers = request.headers();
            const from = headers.origin;
            const to = new URL(request.url());
            if (!from || from === to.origin || request.resourceType() === "document") return route.fallback();
            delete headers.cookie;
            withheld.push(`${request.method()} ${to.host}${to.pathname} from ${from}`);
            let reply;
            try {
                reply = await outside.fetch(request.url(), { method: request.method(), headers, data: request.postDataBuffer() ?? undefined, maxRedirects: 0, timeout: 60000 });
            } catch {
                return route.abort();
            }
            const kept = {};
            for (const { name, value } of reply.headersArray()) if (name.toLowerCase() !== "set-cookie") kept[name] = value;
            await route.fulfill({ status: reply.status(), headers: kept, body: await reply.body() });
        },
    );
};

/**
 * Rule A. Each response of a ruled host over plain http is held (the page
 * has not seen it) while the browser forgets every cookie of that host
 * that needs a secure connection. Chromium has stored it by then; nothing
 * has been sent with it.
 */
const secureCookiesNotKeptOverHttp = async (p) => {
    await p.cdp.send("Fetch.enable", { patterns: [{ urlPattern: "http://*", requestStage: "Response" }] });
    p.cdp.on("Fetch.requestPaused", async (paused) => {
        try {
            const url = new URL(paused.request.url);
            if (ruled(url.host))
                for (const cookie of await p.context.cookies(url.origin))
                    if (cookie.secure || /^__(Host|Secure)-/.test(cookie.name)) {
                        await p.context.clearCookies({ name: cookie.name, domain: cookie.domain });
                        notKept.push(`${cookie.name.replace(/[0-9a-f]{8}$/, "…")} from ${url.host}${url.pathname}`);
                    }
        } finally {
            await p.cdp.send("Fetch.continueRequest", { requestId: paused.requestId }).catch(() => undefined);
        }
    });
};

/**
 * TOLD: the sign-up did not complete, and the page the person is on says
 * what to do instead: it names an address to open (an https one, or a
 * link or button to go on by), and does not say the sentence.
 */
const told = async (page) => {
    const host = new URL(page.url()).host;
    if (host !== SIGNUP && host !== `vault.${root}`) return undefined;
    const text = ((await page.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
    if (!text || SENTENCE.test(text)) return undefined;
    return /https:\/\//.test(text) ? text : undefined;
};

const p = await person("S", true);
if (perHost) await crossSiteWithoutCookies(p);
if (plain) await secureCookiesNotKeptOverHttp(p);
const name = `sf${rand()}1`;
const rules = [plain ? "A (Secure cookies are not kept over http)" : "", perHost ? "B (every host a site: no cookie on a request from another host)" : ""].filter(Boolean);
console.log(`${S}://${root}, rules: ${rules.join(" and ") || "none (one site, https: the plain sign-up)"}${allHosts ? ", for every host" : `, for ${SIGNUP}`}`);

await step(p, `A NEW PERSON SIGNS UP AS ${name} from ${app}.${rootName}: in as the account, or told plainly what to do; never "started in another browser"`, async (page) => {
    await toFirstScreen(page);
    // What the person reads, at every moment of the walk.
    let said;
    let walking = true;
    const reading = (async () => {
        while (walking && !said) {
            const text = (await page.locator("body").innerText().catch(() => "")) ?? "";
            if (SENTENCE.test(text)) said = { at: new URL(page.url()).host + new URL(page.url()).pathname, text: text.replace(/\s+/g, " ").trim().slice(0, 300) };
            else await page.waitForTimeout(150);
        }
    })();
    await page.click(PROVIDER);
    const walk = carryOn(p, name).then(
        () => "in",
        (e) => e,
    );
    const outcome = await Promise.race([walk, reading.then(() => "said")]);
    walking = false;
    await reading;
    const report = () => [withheld.length ? `sent without cookies: ${[...new Set(withheld)].join("; ")}` : "", notKept.length ? `not kept: ${[...new Set(notKept)].join("; ")}` : ""].filter(Boolean).join(" | ");
    check(!said, `the page at ${said?.at} said: "${said?.text}" (${report()})`);
    if (outcome === "in") {
        // (Over plain http under rule A for every host, no host keeps a session cookie: then the app is not entered either.)
        const sub = await sessionSub(p);
        check(sub === name, `arrived at ${page.url().split("?")[0]} with the session of ${sub}, not ${name}`);
        return `in ${app} as ${name}${report() ? ` (${report()})` : ""}`;
    }
    const instead = await told(page);
    check(instead, `the sign-up did not complete and the page does not say what to do: ${outcome instanceof Error ? outcome.message.split("\n")[0] : outcome} (${report()})`);
    return `TOLD: "${instead.slice(0, 200)}"`;
});

await done();
