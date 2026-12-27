// The browser part of site.py: an account's website from its `site` folder,
// opened in Chromium at the account's own address; and the node's "nothing
// here yet" page for an account without one.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node site-browser.mjs <port> <account with a site> <account with none>
//
// Prints "ok <what>" or "FAIL <what>" for each check.
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const { chromium } = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "package.json"))("playwright-core");
const [port, site, none] = process.argv.slice(2);
const root = `${process.env.PSIBASE_HOST}:${port}`;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
let failed = false;
const check = (what, ok, detail = "") => {
    console.log(`${ok ? "ok" : "FAIL"} ${what}${detail ? `   [${detail}]` : ""}`);
    failed ||= !ok;
};
try {
    const context = await browser.newContext();
    await context.addInitScript(() => {
        window.__refused = [];
        document.addEventListener("securitypolicyviolation", (e) => window.__refused.push(`${e.violatedDirective} ${e.blockedURI}`));
    });
    const page = await context.newPage();
    const replies = [];
    page.on("response", (r) => replies.push(`${r.status()} ${new URL(r.url()).pathname}`));

    // The site, at the account's own address.
    await page.goto(`https://${site}.${root}/`, { waitUntil: "load" });
    await page.waitForFunction(() => document.getElementById("ran")?.textContent === "the script ran", null, { timeout: 15000 }).catch(() => {});
    const seen = await page.evaluate(() => {
        const logo = document.getElementById("logo");
        return {
            width: logo?.naturalWidth ?? 0,
            height: logo?.naturalHeight ?? 0,
            ran: document.getElementById("ran")?.textContent,
            colour: getComputedStyle(document.getElementById("h")).color,
            refused: window.__refused,
        };
    });
    check("the page's picture has a size (natural width > 0)", seen.width > 0, `${seen.width}x${seen.height}`);
    check("the page's script ran", seen.ran === "the script ran", String(seen.ran));
    check("the page's stylesheet applies", seen.colour === "rgb(0, 128, 0)", seen.colour);
    check("the content policy refused nothing of the site", seen.refused.length === 0, seen.refused.join("; "));
    check("page, stylesheet, script and picture were each answered 200", ["/", "/css/site.css", "/js/app.js", "/img/logo.png"].every((p) => replies.includes(`200 ${p}`)), replies.join(", "));

    // An account with no site: the node's page says where to put one.
    const other = await context.newPage();
    const first = await other.goto(`https://${none}.${root}/`, { waitUntil: "load" });
    await other.waitForFunction(() => document.querySelector('[data-link="files"]')?.getAttribute("href"), null, { timeout: 15000 }).catch(() => {});
    const said = await other.evaluate(() => ({
        href: document.querySelector('[data-link="files"]')?.href ?? "",
        link: document.querySelector('[data-link="files"]')?.textContent?.trim(),
        text: document.querySelector("main")?.innerText ?? "",
        shown: !document.querySelector("[data-files]")?.hidden,
    }));
    check('an account with no site gets the "nothing here yet" page (404)', first.status() === 404 && said.text.toLowerCase().includes("nothing here yet"), `${first.status()}`);
    check(`its "publish one here" leads to https://ipfs.${root}/@${none}/site/`, said.href === `https://ipfs.${root}/@${none}/site/` && said.link === "publish one here", said.href);
    check('it says where the files are kept, that the folder is shown once Publish is pressed in Files, then the command line, and nothing of the Workshop',
        said.shown && said.text.replace(/\s+/g, " ").includes("Keep its files in your site folder in Files: the address opens the folder's index.html. The folder is shown at this address once you press Publish there. From a command line, psibase files upload --to site or psibase files deploy publishes it too.") && !said.text.includes("Workshop"), said.text.replace(/\s+/g, " ").slice(0, 300));
} finally {
    await browser.close();
}
process.exit(failed ? 1 : 0);
