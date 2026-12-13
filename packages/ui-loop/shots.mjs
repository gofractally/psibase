// Pictures of every screen an app lists, for looking at without running anything, and the review index.
//
//   PLAYWRIGHT_CORE=<a folder holding playwright-core> node packages/ui-loop/shots.mjs <out folder> <app ui folder>…
//
// Each app's dummy server must be running (`yarn dev` in its ui folder). Headless Chromium only. For each screen of
// `src/data/screens.json`: every scenario at a phone's width (390 x 844) and a desk's (1280 x 800), in Dark; and
// the first scenario in Light as well (every scenario, for a screen listed with `"light": "all"`). `<out>/index.html` lists them all, each picture linking to the same screen
// in the running stand-in (packages/user/UI-LOOP.md). With `--index-only` no picture is taken; with
// `--only=<screen id>,<screen id>` only those screens' pictures are taken again (the index still lists all).
import fs from "fs";
import { createRequire } from "module";
import path from "path";

const args = process.argv.slice(2);
const indexOnly = args.includes("--index-only");
const only = args.find((arg) => arg.startsWith("--only="))?.slice(7).split(",");
const [out, ...apps] = args.filter((arg) => !arg.startsWith("--"));
if (!out || !apps.length) {
    console.error("usage: node shots.mjs [--index-only] <out folder> <app ui folder>…");
    process.exit(2);
}
const SIZES = { narrow: { width: 390, height: 844 }, wide: { width: 1280, height: 800 } };
const esc = (text) => String(text).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

const shots = [];
for (const dir of apps) {
    const facts = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8")).psibase;
    const { screens } = JSON.parse(fs.readFileSync(path.join(dir, "src/data/screens.json"), "utf8"));
    for (const screen of screens)
        for (const [n, scenario] of screen.scenarios.entries())
            for (const width of ["narrow", "wide"])
                for (const look of n === 0 || screen.light === "all" ? ["dark", "light"] : ["dark"]) {
                    const at = new URLSearchParams({ screen: screen.id, scenario, width, look });
                    shots.push({ facts, screen, scenario, width, look, url: `http://127.0.0.1:${facts.devPort}/__loop?${at}`, file: `${facts.account}-${screen.id}-${scenario}-${width}-${look}.png` });
                }
}

fs.mkdirSync(out, { recursive: true });
if (!indexOnly) {
    if (!process.env.PLAYWRIGHT_CORE) {
        console.error("set PLAYWRIGHT_CORE to a folder that holds playwright-core (node_modules)");
        process.exit(2);
    }
    const { chromium } = createRequire(path.join(path.resolve(process.env.PLAYWRIGHT_CORE), "x.js"))("playwright-core");
    const browser = await chromium.launch({ headless: true });
    let failed = 0;
    for (const shot of shots) {
        if (only && !only.includes(shot.screen.id)) continue;
        const context = await browser.newContext({ viewport: SIZES[shot.width], deviceScaleFactor: shot.width === "narrow" ? 2 : 1, colorScheme: shot.look === "light" ? "light" : "dark" });
        const page = await context.newPage();
        const errors = [];
        page.on("pageerror", (error) => errors.push(String(error)));
        page.on("console", (said) => said.type() === "error" && errors.push(said.text()));
        try {
            await page.goto(`${shot.url}&bare=1`, { waitUntil: "networkidle" });
            // (`slow` is looked at while it waits; the rest once their answers have come.)
            await page.waitForTimeout(shot.scenario === "slow" ? 500 : 700);
            await page.screenshot({ path: path.join(out, shot.file) });
            if (errors.length) throw new Error(errors[0]);
        } catch (error) {
            failed++;
            console.error(`FAILED ${shot.file}: ${error.message}`);
        }
        await context.close();
    }
    await browser.close();
    console.log(`${shots.length - failed} pictures in ${out}${failed ? `, ${failed} FAILED` : ""}`);
    if (failed) process.exitCode = 1;
}

// The review index: every app, screen, scenario and width, on one page.
const byApp = Map.groupBy(shots, (shot) => shot.facts.account);
const body = [...byApp.values()]
    .map((list) => {
        const facts = list[0].facts;
        const byScreen = Map.groupBy(list, (shot) => shot.screen.id);
        return `<h2 id="${facts.account}">${esc(facts.title)} <small>dummy server: <a href="http://127.0.0.1:${facts.devPort}/__loop">http://127.0.0.1:${facts.devPort}/__loop</a></small></h2>${[...byScreen.values()]
            .map(
                (of) =>
                    `<h3>${esc(of[0].screen.title)}</h3><div class="row">${of
                        .map(
                            (shot) =>
                                `<a class="${shot.width}" href="${esc(shot.url)}" title="Opens this screen in the running stand-in"><img loading="lazy" src="${esc(shot.file)}" alt=""><span>${esc(shot.scenario)} · ${shot.width === "narrow" ? "phone" : "desk"} · ${shot.look}</span></a>`,
                        )
                        .join("")}</div>`,
            )
            .join("")}`;
    })
    .join("");
fs.writeFileSync(
    path.join(out, "index.html"),
    `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>UI track: screens for review</title>
<style>
body { font:14px/1.45 system-ui,-apple-system,sans-serif; margin:0; padding:20px 24px 80px; background:#101114; color:#e8eaf0; }
a { color:#9aa8ff; } h1 { font-size:22px; margin:0 0 4px; } p { color:#a3aabc; max-width:90ch; margin:4px 0; }
h2 { margin:36px 0 0; padding-top:14px; border-top:1px solid #2a2d38; font-size:20px; } h2 small { font-size:13px; font-weight:400; color:#a3aabc; margin-left:10px; }
h3 { margin:20px 0 8px; font-size:15px; } nav a { margin-right:14px; }
.row { display:flex; gap:12px; overflow-x:auto; padding-bottom:10px; align-items:flex-start; }
.row a { flex:none; text-decoration:none; color:#a3aabc; font-size:12px; } .row img { display:block; height:340px; border:1px solid #2a2d38; border-radius:8px; background:#000; }
.row a:hover img { border-color:#9aa8ff; } .row span { display:block; margin-top:4px; }
</style>
<h1>UI track: screens for review</h1>
<p>Every screen × scenario × width, drawn from dummy data inside a stand-in for the dock. The pictures are files beside this page. Each one links to the same screen in its app's dummy server, where the scenario, the width and Dark / Auto / Light can be switched and the page can be used (the servers must be running: <code>yarn dev</code> in the app's <code>ui</code> folder).</p>
<nav>${[...byApp.values()].map((list) => `<a href="#${list[0].facts.account}">${esc(list[0].facts.title)}</a>`).join("")}</nav>
${body}
</html>
`,
);
console.log(`index: ${path.join(out, "index.html")} (${shots.length} entries)`);
