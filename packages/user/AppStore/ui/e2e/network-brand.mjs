// The network's name and logo, in a real browser (gofractally/psibase#2524):
// they show on the dock's front page and in the Wallet; the `branding`
// account sets a new name and a new logo and both change where they are
// shown; what is not a PNG, JPEG or WebP image is refused in plain words;
// the logo's address opened by itself is an image that runs nothing, and a
// page put at the logo's path by the account's own hand is not served; the
// logo is a file of `branding`'s own files in Files and `sites` holds
// nothing of that account. What is asserted is what the pages show.
//
//   node network-brand.mjs <port>
//   env: PSIBASE_HOST, NODE_EXTRA_CA_CERTS, SHOTS,
//        BUILD (the build directory: the client, the packages, fuel),
//        CHAIN_DIR (the node's directory, which holds its socket)
//
// The chain: ../../live/own-apps-chain.sh. Beside this file:
// packages/user/Home/ui/e2e/lib.mjs, and node_modules/playwright-core.
//
// WHO SETS THEM: the account `branding`, by its own transaction (on a real
// network that is the network's governance). The script sends it with the
// command-line client, as packages/user/Supervisor/ui/e2e/renamed-network.mjs
// does; the Config app's page, which proposes the same actions through the
// `branding:plugin`, is walked last, as far as this chain lets an account go.
//
// THE CHAIN IS LEFT RENAMED: run it on a chain that is thrown away.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import zlib from "node:zlib";
import { HOME, T, carryOn, check, done, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const BUILD = process.env.BUILD;
const DIR = process.env.CHAIN_DIR;
if (!BUILD || !DIR || !fs.existsSync(`${DIR}/socket`)) {
    console.error("cannot run: set BUILD (the build directory) and CHAIN_DIR (the node's directory, which holds its socket)");
    process.exit(2);
}
const TREE = new URL("../../../../../", import.meta.url).pathname;
const FUEL = process.env.FUEL_SH ?? (fs.existsSync(`${TREE}tools/apps-demo/fuel.sh`) ? `${TREE}tools/apps-demo/fuel.sh` : undefined);
const cli = (args, input) => execFileSync(`${BUILD}/rust/release/psibase`, [...args, "-a", `http://${process.env.PSIBASE_HOST}/`, "--proxy", `unix:${DIR}/socket`], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], maxBuffer: 256 * 1024 * 1024 });
/** Pushes the actions; "": done; otherwise why not, in the chain's words. */
const push = (actions) => {
    try {
        cli(["push", "-"], JSON.stringify(actions));
        return "";
    } catch (e) {
        return `${e.stderr ?? ""}${e.stdout ?? ""}`.trim() || String(e);
    }
};
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const asBranding = (method, data) => push([{ sender: "branding", service: "branding", method, data }]);

/** A PNG of one colour, `side` pixels square: a real image, which a browser draws. */
const png = (side, [r, g, b]) => {
    const chunk = (type, data) => {
        const body = Buffer.concat([Buffer.from(type), data]);
        const out = Buffer.alloc(body.length + 8);
        out.writeUInt32BE(data.length, 0);
        body.copy(out, 4);
        out.writeUInt32BE(zlib.crc32(body) >>> 0, body.length + 4);
        return out;
    };
    const head = Buffer.alloc(13);
    head.writeUInt32BE(side, 0);
    head.writeUInt32BE(side, 4);
    head.set([8, 2, 0, 0, 0], 8);
    const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(side * 3).map((_, i) => [r, g, b][i % 3])]);
    return Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), chunk("IHDR", head), chunk("IDAT", zlib.deflateSync(Buffer.concat(Array(side).fill(row)))), chunk("IEND", Buffer.alloc(0))]);
};
const RED = png(16, [200, 30, 30]);
const BLUE = png(16, [30, 60, 200]);
const HOSTILE_PAGE = Buffer.from("<!doctype html><html><head><title>ran</title></head><body><script>document.title='ran';console.log('HOSTILE-RAN page')</script></body></html>");
const HOSTILE_SVG = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><script>console.log("HOSTILE-RAN svg")</script><rect width="16" height="16" fill="red"/></svg>');
/** A real image that goes on as a page. */
const BOTH = Buffer.concat([RED, HOSTILE_PAGE]);

const A = `nb${rand()}`;
const NAME = `wk${rand()}`;
const TOKENS = originOf("tokens");
const LOGO = `${TOKENS}/proxy/branding/network_logo`;

const p = await person({ width: 1280, height: 900 });
const { page, context } = p;
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});
const hostIs = (app) => new URL(page.url()).host === `${app}.${root}`;
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) throw new Error(`waited for ${what}`);
        await page.waitForTimeout(200);
    }
};
// What ran that should not have, and what a content policy stopped, in any page or frame.
const ran = [];
const violations = [];
await context.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => console.error(`CSP-VIOLATION ${location.host}: ${e.violatedDirective} blocked ${e.blockedURI}`));
});
page.on("console", (m) => {
    const text = m.text();
    if (text.includes("HOSTILE-RAN")) ran.push(text.slice(0, 80));
    if (/CSP-VIOLATION/.test(text) && /branding|network_logo/.test(text)) violations.push(text.slice(0, 300));
});
// Every request for the logo, and what it was answered.
const logoAnswers = [];
page.on("response", (r) => {
    const url = new URL(r.url());
    if (url.pathname.endsWith("/network_logo")) logoAnswers.push({ url: r.url(), status: r.status(), type: r.headers()["content-type"] });
});

/** What the node answers a GET of `url` (as this browser, with its session). */
const answer = async (url) => {
    const r = await context.request.get(url, { maxRedirects: 0 });
    return { status: r.status(), headers: r.headers(), body: await r.body() };
};
/** The Wallet's header: the network's name as shown, and the logo it draws (its address, and whether the browser drew an image). */
const walletShows = () =>
    page.evaluate(() => {
        const header = document.querySelector("header");
        const img = header?.querySelector('img[src*="network_logo"]');
        const name = header?.querySelector('[role="button"] span.font-semibold')?.textContent ?? "";
        return { name, logo: img ? { src: img.getAttribute("src"), drawn: img.complete && img.naturalWidth > 0, width: img.naturalWidth } : null };
    });
const openWallet = async () => {
    await page.goto(`${TOKENS}/`);
    await carryOn(p, A, async () => hostIs("tokens") && (await walletShows()).name !== "", 90000);
};
/** The front page's greeting ("Welcome to <the network>"), once it names `name` (the name comes from the supervisor after the page is drawn); what it says, if it never does. */
const openHome = async (name) => {
    await page.goto(`${HOME}/`);
    const says = async () => (await page.locator("#hello").innerText()).replace(/^Welcome to /, "");
    await carryOn(p, A, async () => hostIs("home") && /^Welcome to /.test(await page.locator("#hello").innerText()), 90000);
    await until("the front page to name the network", async () => (await says()) === name, 20000).catch(() => {});
    return says();
};
/** The network's name as the branding service says it, asked through the Wallet's own host. */
const nameSaid = () =>
    page.evaluate(async () => {
        const ask = async (query) => (await (await fetch("/proxy/branding/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query })).json()).data;
        return { ...(await ask("{ networkName logo }")), logoId: (await ask("{ logoId }"))?.logoId ?? null };
    });

let before;
await step(p, `${A} signs up; the front page and the Wallet show the network's name, and no logo is asked for on a network that has none`, async () => {
    await signUpAtWww(p, A);
    if (FUEL) execFileSync("bash", [FUEL, BUILD, DIR, "branding"], { env: { ...process.env }, stdio: "ignore" });
    await openWallet();
    await page.waitForTimeout(1500);
    const wallet = await walletShows();
    before = await nameSaid();
    await shot("1-wallet-before");
    const home = await openHome(before.networkName);
    await shot("1-home-before");
    check(home === before.networkName, `the front page says "${home}"; the network's name is "${before.networkName}"`);
    check(wallet.name === before.networkName, `the Wallet says "${wallet.name}"; the network's name is "${before.networkName}"`);
    check(before.logo === "" && before.logoId === null, `a new network says its logo is ${JSON.stringify(before.logo)} (${before.logoId})`);
    check(wallet.logo === null && logoAnswers.length === 0, `a logo was asked for on a network without one: ${JSON.stringify(logoAnswers)}`);
    const direct = await answer(LOGO);
    check(direct.status === 404 && !/html/.test(direct.headers["content-type"] ?? ""), `the logo's address answers ${direct.status} ${direct.headers["content-type"]}`);
    return `"${home}" on the front page and in the Wallet; no logo, and none asked for`;
});

await step(
    p,
    "the branding account sets a logo and a new name: both change on the front page and in the Wallet",
    async () => {
        const logo = asBranding("setLogo", { content: hex(RED) });
        check(logo === "", `setLogo was refused: ${logo.slice(0, 300)}`);
        const named = push([
            { sender: "accounts", service: "accounts", method: "preapproveAcc", data: { name: NAME } },
            { sender: "branding", service: "branding", method: "setNetworkName", data: { name: NAME } },
        ]);
        check(named === "", `setNetworkName was refused: ${named.slice(0, 300)}`);
        await openWallet();
        const wallet = await until("the Wallet to draw the logo", async () => {
            const shows = await walletShows();
            return shows.logo?.drawn && shows.name === NAME ? shows : undefined;
        }).catch(async () => {
            throw new Error(`the Wallet shows ${JSON.stringify(await walletShows())}; asked: ${JSON.stringify(logoAnswers.slice(-3))}`);
        });
        check(new URL(wallet.logo.src, TOKENS).pathname === "/proxy/branding/network_logo", `the Wallet's logo is ${wallet.logo.src}`);
        check(wallet.logo.width === 16, `the logo drawn is ${wallet.logo.width} pixels wide`);
        check(violations.length === 0, `a content policy stopped the logo: ${violations.join(" | ")}`);
        await shot("2-wallet-after");
        const home = await openHome(NAME);
        check(home === NAME, `the front page says "${home}" after the name was set to "${NAME}"`);
        await shot("2-home-after");
        const got = await answer(LOGO);
        check(got.status === 200 && got.body.equals(RED), `the logo's address answers ${got.status} with ${got.body.length} bytes`);
        // Another logo in its place: the Wallet draws the new one.
        check(asBranding("setLogo", { content: hex(BLUE) }) === "", "the second logo was refused");
        await until("the logo's address to answer with the new one", async () => (await answer(LOGO)).body.equals(BLUE));
        await openWallet();
        await until("the Wallet to draw the new logo", async () => (await walletShows()).logo?.drawn);
        const colour = await page.evaluate(async () => {
            const img = document.querySelector('header img[src*="network_logo"]');
            const bitmap = await createImageBitmap(await (await fetch(img.src)).blob());
            const canvas = new OffscreenCanvas(1, 1);
            canvas.getContext("2d").drawImage(bitmap, 0, 0);
            return Array.from(canvas.getContext("2d").getImageData(0, 0, 1, 1).data.slice(0, 3)).join(",");
        });
        check(colour === "30,60,200", `the logo the Wallet draws is of the colour ${colour}`);
        return `"${NAME}" on the front page and in the Wallet, with the logo at ${wallet.logo.src}; a second logo replaces the first`;
    },
    false,
);

await step(
    p,
    "what is not an image is refused in plain words: an SVG, a page, a page called a PNG, an image of more than 32 KiB; the logo stays as it was",
    async () => {
        const said = [];
        for (const [what, bytes, words] of [
            ["an SVG", HOSTILE_SVG, "a network's logo is a PNG, JPEG or WebP image"],
            ["a page (logo.png, by its name)", HOSTILE_PAGE, "a network's logo is a PNG, JPEG or WebP image"],
            ["text", Buffer.from("hello"), "a network's logo is a PNG, JPEG or WebP image"],
            ["an image of more than 32 KiB", Buffer.concat([RED, Buffer.alloc(32 * 1024)]), "a network's logo is at most 32 KiB"],
        ]) {
            const refused = asBranding("setLogo", { content: hex(bytes) });
            check(refused.includes(words), `${what}: ${refused === "" ? "it was stored" : refused.slice(0, 300)}`);
            said.push(`${what}: "${words}"`);
        }
        // Another account cannot set it at all.
        const other = push([{ sender: A, service: "branding", method: "setLogo", data: { content: hex(RED) } }]);
        check(other !== "", `${A} set the network's logo`);
        const got = await answer(LOGO);
        check(got.status === 200 && got.body.equals(BLUE), `the logo's address answers ${got.status} with ${got.body.length} bytes after the refusals`);
        return said.join("; ");
    },
    false,
);

await step(
    p,
    "the logo's address opened by itself in a tab: an image, sandboxed, that runs nothing; a page or an SVG put at the logo's path by the account's own hand is not served; an image that goes on as a page is an image",
    async () => {
        const opened = async () => {
            const response = await page.goto(LOGO);
            await page.waitForTimeout(700);
            const kind = await Promise.race([page.evaluate(() => document.contentType), new Promise((resolve) => setTimeout(() => resolve("(the document runs no script)"), 1500))]).catch(() => "(the document runs no script)");
            return { status: response.status(), headers: response.headers(), kind };
        };
        const safe = (got, what) => {
            check(got.headers["x-content-type-options"] === "nosniff", `${what}: X-Content-Type-Options is ${got.headers["x-content-type-options"]}`);
            check(!/html|svg|xml|javascript|octet-stream/.test(got.headers["content-type"] ?? ""), `${what}: Content-Type is ${got.headers["content-type"]}`);
            check(ran.length === 0, `${what}: something ran (${ran.join(", ")})`);
        };
        const logo = await opened();
        check(logo.status === 200 && logo.headers["content-type"] === "image/png", `the logo is answered ${logo.status} ${logo.headers["content-type"]}`);
        check(logo.headers["content-security-policy"] === "sandbox; default-src 'none'", `Content-Security-Policy is ${logo.headers["content-security-policy"]}`);
        check(!("set-cookie" in logo.headers) && !("location" in logo.headers), "the logo's reply sets a cookie or names another address");
        safe(logo, "the logo");
        const said = await page.goto(`${TOKENS}/`).then(() => carryOn(p, A, async () => hostIs("tokens") && (await walletShows()).name !== "", 90000)).then(nameSaid);
        check(logo.headers.etag === `"${said.logoId}"`, `the logo's tag is ${logo.headers.etag}; the file's id is ${said.logoId}`);
        await page.goto(LOGO);
        await shot("4-the-logo-in-a-tab");
        fs.writeFileSync(`${shots}/logo-headers.json`, JSON.stringify(logo.headers, null, 1));
        const lines = ["content-type", "x-content-type-options", "content-security-policy", "cache-control", "etag", "cross-origin-resource-policy", "access-control-allow-origin", "content-disposition", "content-encoding"].map((name) => `${name}: ${logo.headers[name] ?? "(not sent)"}`);
        console.log(`     the logo's response headers (through the Wallet's host):\n       ${lines.join("\n       ")}`);
        // At the branding service's own host it is the same reply.
        const own = await answer(`${originOf("branding")}/network_logo`);
        check(own.status === 200 && own.headers["content-type"] === "image/png" && own.headers["content-security-policy"] === "sandbox; default-src 'none'" && own.headers["x-content-type-options"] === "nosniff", `at branding's own host: ${own.status} ${own.headers["content-type"]}; ${own.headers["content-security-policy"]}`);
        // The file is in Files, under the branding account, with the same id.
        const file = await answer(`${originOf("ipfs")}/@branding/network_logo`);
        check(file.status === 200 && file.body.equals(BLUE), `Files answers ${file.status} for /@branding/network_logo`);

        // A page, and an SVG, put at the logo's path in Files by the branding account itself (the file store's own
        // actions, not this service's): not an image, so not served.
        for (const [what, bytes] of [["a page", HOSTILE_PAGE], ["an SVG", HOSTILE_SVG]]) {
            const hash = createHash("sha256").update(bytes).digest("hex");
            const id = cidOf(hash);
            const put = push([
                { sender: "branding", service: "ipfs", method: "putChunks", data: { chunks: [{ hash, data: hex(bytes) }], tier: 0 } },
                { sender: "branding", service: "ipfs", method: "setPath", data: { path: "/network_logo", id } },
            ]);
            check(put === "", `${what} could not be put at the path by hand: ${put.slice(0, 300)}`);
            const got = await until(`${what} at the path to be answered as no logo`, async () => {
                const got = await answer(LOGO);
                return got.status === 404 ? got : undefined;
            }, 15000).catch(async () => {
                const got = await answer(LOGO);
                throw new Error(`${what} at the logo's path is answered ${got.status} ${got.headers["content-type"]}`);
            });
            safe(got, `${what} at the path (asked for)`);
            const tab = await opened();
            check(tab.status === 404, `${what} at the path is answered ${tab.status} in a tab`);
            safe(tab, `${what} at the path (in a tab)`);
            check((await page.title().catch(() => "")) !== "ran", `${what} at the path ran its script`);
        }
        // An image that goes on as a page: by its first bytes it IS an image, so it is stored, and served as the
        // image it begins as. Nothing of the rest runs, in a tab or where a page shows it.
        check(asBranding("setLogo", { content: hex(BOTH) }) === "", "an image that goes on as a page was refused");
        await until("the logo's address to answer with it", async () => (await answer(LOGO)).body.equals(BOTH));
        const tab = await opened();
        check(tab.status === 200 && tab.headers["content-type"] === "image/png" && tab.headers["content-security-policy"] === "sandbox; default-src 'none'", `in a tab: ${tab.status} ${tab.headers["content-type"]}; ${tab.headers["content-security-policy"]}`);
        safe(tab, "an image that goes on as a page");
        check((await page.title().catch(() => "")) !== "ran", "an image that goes on as a page ran its script");
        await openWallet();
        await until("the Wallet to draw it", async () => (await walletShows()).logo?.drawn);
        await page.waitForTimeout(500);
        check(ran.length === 0 && (await page.title()) !== "ran", `shown in the Wallet, something ran (${ran.join(", ")})`);
        return `in a tab the document is ${logo.kind}; a page and an SVG at the path: 404; an image that goes on as a page: ${tab.headers["content-type"]}, nothing ran`;
    },
    false,
);

/** The content id (text) of one raw chunk whose sha-256 is `hash` (hex): CIDv1, raw, sha2-256, in base32. */
function cidOf(hash) {
    const bytes = Buffer.concat([Buffer.from([1, 0x55, 0x12, 0x20]), Buffer.from(hash, "hex")]);
    const letters = "abcdefghijklmnopqrstuvwxyz234567";
    let bits = "";
    for (const b of bytes) bits += b.toString(2).padStart(8, "0");
    let out = "b";
    for (let i = 0; i < bits.length; i += 5) out += letters[parseInt(bits.slice(i, i + 5).padEnd(5, "0"), 2)];
    return out;
}

await step(
    p,
    "the logo is removed: the Wallet shows none and asks for none; `sites` holds nothing of the branding account, and its plugin is a file of its site in Files",
    async () => {
        check(asBranding("removeLogo", {}) === "", "removeLogo was refused");
        await until("the logo's address to answer not found", async () => (await answer(LOGO)).status === 404);
        logoAnswers.length = 0;
        await openWallet();
        await page.waitForTimeout(1500);
        const wallet = await walletShows();
        check(wallet.logo === null && logoAnswers.length === 0, `with the logo removed the Wallet shows ${JSON.stringify(wallet.logo)} and asked ${JSON.stringify(logoAnswers)}`);
        // What `sites` holds for the account: asked of sites itself, through the Wallet's host.
        const held = await page.evaluate(async () => {
            const r = await fetch("/proxy/sites/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: '{ getContent(account: "branding", first: 99) { edges { node { path } } } }' });
            return { status: r.status, text: await r.text() };
        });
        let rows;
        try {
            rows = JSON.parse(held.text).data.getContent.edges.map((e) => e.node.path);
        } catch {
            throw new Error(`sites did not say what it holds for branding: ${held.status} ${held.text.slice(0, 200)}`);
        }
        check(rows.length === 0, `sites holds for branding: ${rows.join(", ")}`);
        const plugin = await answer(`${originOf("branding")}/plugin.wasm`);
        check(plugin.status === 200 && plugin.headers["content-type"] === "application/wasm" && plugin.body.subarray(0, 4).equals(Buffer.from("\0asm")), `branding's plugin is answered ${plugin.status} ${plugin.headers["content-type"]}`);
        const inFiles = await answer(`${originOf("ipfs")}/@branding/site/plugin.wasm`);
        check(inFiles.status === 200, `Files answers ${inFiles.status} for /@branding/site/plugin.wasm`);
        // The package as it is installed.
        const names = execFileSync("unzip", ["-Z1", `${BUILD}/share/psibase/packages/Branding.psi`]).toString().split("\n");
        check(!names.some((n) => n.startsWith("data/")) && names.some((n) => n === "site/branding/plugin.wasm" || n === "site/branding/plugin.wasm.br"), `the package Branding carries ${names.filter((n) => /^(data|site)\//.test(n)).join(", ")}`);
        const meta = JSON.parse(execFileSync("unzip", ["-p", `${BUILD}/share/psibase/packages/Branding.psi`, "meta.json"]).toString());
        return `sites holds no row for branding; the plugin is /@branding/site/plugin.wasm; the package depends on ${meta.depends.map((d) => d.name).join(", ")}`;
    },
    false,
);

await step(
    p,
    "the Config app's Branding page (the legacy page an administrator uses): a file chosen there is drawn as an image by the page and goes to the branding plugin, which adds the branding service's own action",
    async () => {
        const CONFIG = originOf("config");
        await page.goto(`${CONFIG}/branding`);
        await carryOn(p, A, async () => hostIs("config") && (await page.locator("#icon-upload").count()) === 1, 90000);
        await page.waitForTimeout(1500);
        const pushed = [];
        const onRequest = (r) => {
            if (r.method() === "POST" && /push_transaction/.test(r.url())) pushed.push(r.url());
        };
        context.on("request", onRequest);
        const notes = () => page.locator("[data-sonner-toast]").allInnerTexts().catch(() => []);
        // A page called logo.png: the page cannot draw it, and says so. Nothing is sent.
        await page.locator("#icon-upload").setInputFiles([{ name: "logo.png", mimeType: "image/png", buffer: HOSTILE_PAGE }]);
        const refused = await until("the page to say something of the file", async () => (await notes()).find((t) => /decode|Failed/i.test(t)), 30000);
        check(pushed.length === 0, "a page called logo.png was sent in a transaction");
        await until("the page's note to go", async () => (await notes()).length === 0, 30000);
        // An image: the page draws it again as its own image and hands it to the plugin.
        await page.locator("#icon-upload").setInputFiles([{ name: "logo.png", mimeType: "image/png", buffer: RED }]);
        const outcome = await until("the page to say what became of the image", async () => (await notes()).find((t) => /Uploaded icon|Failed uploading|staged|proposed|Proposed/i.test(t)), 60000);
        context.off("request", onRequest);
        await shot("6-config-branding");
        check(ran.length === 0, `something ran (${ran.join(", ")})`);
        check(!/Failed/i.test(outcome), `the page said "${outcome.replace(/\s+/g, " ")}"`);
        // What was sent: one transaction that PROPOSES, as this account, what the branding account would do. What
        // it proposes is the branding service's own action, and no action of `sites` or of the file store.
        const staged = await page.evaluate(async (who) => {
            const r = await fetch("/proxy/staged-tx/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ getStagedByProposer(proposer: "${who}", last: 1) { edges { node { id txid actionList { actions { sender service method } } } } } }` });
            return { status: r.status, text: await r.text() };
        }, A);
        let proposal;
        try {
            proposal = JSON.parse(staged.text).data.getStagedByProposer.edges[0].node;
        } catch {
            throw new Error(`the proposal could not be read: ${staged.status} ${staged.text.slice(0, 200)}`);
        }
        const actions = proposal.actionList.actions.map((a) => `${a.sender} => ${a.service}::${a.method}`);
        // (A method's name is kept as a number, which is read back in small letters.)
        check(actions.length === 1 && actions[0].toLowerCase() === "branding => branding::setlogo", `the page proposed: ${actions.join("; ")}`);
        const unset = await answer(LOGO);
        check(unset.status === 404, `a proposal alone set the logo (${unset.status})`);
        // The network agrees (here: its one producer accepts the proposal), and the logo is the image the page drew.
        const accepted = push([{ sender: "prod", service: "staged-tx", method: "accept", data: { id: proposal.id, txid: proposal.txid } }]);
        check(accepted === "", `the proposal could not be accepted: ${accepted.slice(0, 300)}`);
        const now = await until("the logo's address to answer with an image", async () => {
            const got = await answer(LOGO);
            return got.status === 200 ? got : undefined;
        }, 20000);
        check(/^image\/(png|jpeg|webp)$/.test(now.headers["content-type"]) && now.headers["content-security-policy"] === "sandbox; default-src 'none'", `after the proposal was accepted the logo is ${now.headers["content-type"]}; ${now.headers["content-security-policy"]}`);
        // The Config page shows it (through its own host, by its content id), and offers to remove it.
        await page.goto(`${CONFIG}/branding`);
        await carryOn(p, A, async () => hostIs("config") && (await page.locator("#icon-upload").count()) === 1, 90000);
        const shown = await until("the Config page to draw the logo", async () => {
            const got = await page.evaluate(() => {
                const img = document.querySelector('img[alt="Network icon"]');
                return img && img.complete && img.naturalWidth > 0 ? img.getAttribute("src") : undefined;
            });
            return got;
        }, 30000);
        const said = await page.evaluate(async () => (await (await fetch("/proxy/branding/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ logoId }" })).json()).data.logoId);
        check(shown.endsWith(`/network_logo?v=${said}`), `the Config page draws ${shown}; the logo's id is ${said}`);
        check((await page.getByRole("button", { name: "Remove" }).count()) === 1, "the Config page does not offer to remove the logo");
        check(violations.length === 0 && ran.length === 0, `a content policy stopped the logo, or something ran: ${violations.concat(ran).join(" | ")}`);
        await shot("6-config-branding-set");
        return `a page called logo.png: "${refused.replace(/\s+/g, " ")}"; an image: "${outcome.replace(/\s+/g, " ")}", which proposed ${actions[0]}; accepted by the producer, the logo is ${now.headers["content-type"]} (${now.body.length} bytes) and the Config page draws ${new URL(shown, CONFIG).pathname}`;
    },
    false,
);

await done();
