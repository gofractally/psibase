// A PERSON'S PICTURE ON A NODE, for a person whose name does not fit its number and for one whose name does
// (gofractally/psibase#2718).
//
// An account is a number. A name that does not fit the number is HASHED: the number's own text is `#` and 13
// characters. Profiles' host serves a person's picture at `/avatar/<the text of the account's number>`, so for a
// hashed person the picture's path has a `#` in it. Written into an address as it is, `#` begins the address's own
// last part, which no browser sends: the page asked the node for `/avatar/`, was answered "not found", and drew no
// picture for exactly the people whose names are hashed. The page writes the path as an address (`%23`).
//
// Each of two people signs up by passkey, opens Profile by its icon on Home's home screen and adds a picture. The
// walk then reads the picture the page SHOWS: it is loaded and drawn, its address is the picture's path written as
// an address, and the node was asked for it there and answered a picture. It also says what the node answers for
// the three ways the account could be written into the path (said, not judged: the service is not this walk's).
//
// THE PICTURE JUST CHOSEN is shown from the device's own bytes until the network has it (an address the browser
// makes for them, `blob:…`). The policy Profiles' package sets for its site named no such source for pictures, so
// the browser kept that picture out and the console said so. The walk holds that the picture from the device was
// drawn, and that the console said nothing of the site's policy (ui/e2e/preview-walk.mjs holds the same with no node).
//
// The chain is one that runs already (chain-lib.mjs: the hand-over), with Profiles installed. Nothing is waited for
// by the clock, and every press is made where the thing is drawn (walk-lib.mjs).
//
// WHAT WALK-LIB IT NEEDS: the one that opens an app by its icon on Home's home screen (`fromHomeScreen`).
//
//   cd packages/user/Profiles/ui/e2e
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> [ENGINE=webkit] [VIEW=phone] node picture-walk.mjs
import { ROOT } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { ENGINE, T, check, closeBrowser, costs, counted, counts, fromHomeScreen, notes, person, press, reds, signUp, step, tally, toldTo, until } from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore
import { isHashed, kindOf, numberText } from "../../../Tokens/ui/e2e/names.mjs";

const APP = "profiles";
const VIEW = process.env.VIEW === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 800 };
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
/** A name of the kind asked for: `prefix`, letters and two digits, eight characters. */
const named = (prefix, hashed) => {
    for (let i = 0; i < 10000; i += 1) {
        const name = `${prefix}${letters(6 - prefix.length)}${Math.floor(Math.random() * 90) + 10}`;
        if (isHashed(name) === hashed) return name;
    }
    throw new Error(`no ${hashed ? "hashed" : "readable"} name was found under ${prefix} in 10000 tries`);
};
/** A picture to choose: a PNG of one red dot. */
const PICTURE = { name: "walker.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64") };

const from = Date.now();
const people = [];
try {
    for (const [tag, hashed] of [["hashed", true], ["readable", false]]) {
        const name = named("pw", hashed);
        const text = numberText(name);
        console.log(`the walk: ${ENGINE} ${VIEW.width}x${VIEW.height}; ${kindOf(name)} at https://home.${ROOT}`);
        const p = await person(tag, VIEW);
        people.push(p);
        // WHAT THE PAGE DRAWS OF THE PERSON'S FACE is written down in the page as it happens: each picture when it
        // is drawn or fails, from the device's bytes or from an address.
        await p.context.addInitScript(() => {
            const faces = (window.__faces = []);
            const face = (loaded) => (e) => {
                const img = e.target;
                if (!(img instanceof HTMLImageElement) || !img.closest("#face")) return;
                const src = img.getAttribute("src") ?? "";
                faces.push({ from: src.startsWith("blob:") ? "the device" : src, drawn: loaded && img.naturalWidth > 0 });
            };
            document.addEventListener("load", face(true), true);
            document.addEventListener("error", face(false), true);
        });
        /** Every request for a picture this person's browser made, as it was sent, and what the node answered. */
        const asked = [];
        p.context.on("response", (response) => {
            const url = new URL(response.url());
            if (url.pathname.startsWith("/avatar")) asked.push({ host: url.host.split(".")[0], path: url.pathname, query: url.search, status: response.status(), type: response.headers()["content-type"] ?? "" });
        });
        let frame;
        await step(p, `1. ${name} signs up by passkey and is in Home`, () => signUp(p, name));
        await step(p, `2. ${name} opens Profile by its icon on the home screen`, async () => {
            frame = await fromHomeScreen(p, APP, 'the home screen: "Profile"');
            await frame.locator("#choose-picture:not([disabled])").waitFor({ state: "visible", timeout: T });
            const told = await toldTo(frame);
            check(told === name, `the page is told ${told}, not ${name}`);
            return `the page is told ${told}`;
        });
        await step(p, `3. ${name} adds a picture: the page shows it from the network, drawn, asked for at the path of the account's number written as an address`, async () => {
            const before = counted(p);
            const chooser = p.page.waitForEvent("filechooser", { timeout: T });
            await press(p, p.page, frame, "#choose-picture", 'Profile: "Add a picture"');
            await (await chooser).setFiles(PICTURE);
            const face = () => frame.evaluate(() => ((img) => ({ src: img?.getAttribute("src") ?? "", natural: img?.naturalWidth ?? 0, complete: img?.complete ?? false, pending: !document.getElementById("pending").hidden }))(document.querySelector("#face img")));
            // (First the page shows the chosen file itself, from the device: that one is not the network's.)
            await until("the picture, from the network", async () => {
                const now = await face();
                return now.src && !now.src.startsWith("blob:") && !now.pending && now.complete ? now : undefined;
            });
            const cost = await costs(p, before, { pushes: 1 }, "the picture set");
            const shown = await face();
            const want = `/avatar/${encodeURIComponent(text)}`;
            const [path] = shown.src.split("?");
            check(path === want, `the picture's address is "${shown.src}": its path is not "${want}" (the text of the account's number, written as an address)`);
            const answered = asked.filter((a) => a.host === APP && a.path === want);
            check(answered.length > 0 && answered.every((a) => a.status === 200 && a.type.startsWith("image/")), `the node was asked for the picture at ${JSON.stringify(asked)}, not at ${want} with a picture for an answer`);
            check(shown.complete && shown.natural > 0, `the picture is not drawn (it is ${shown.natural} wide): its address "${shown.src}"; the node was asked ${JSON.stringify(asked)}`);
            return `${cost}; the picture's address "${shown.src}", drawn ${shown.natural} wide; the node was asked ${answered.map((a) => `${a.path}${a.query} -> ${a.status} ${a.type}`).join(", ")}`;
        });
        await step(p, `4. ${name}: the picture just chosen was drawn from the device first, and the browser kept nothing out by the site's policy`, async () => {
            const faces = await frame.evaluate(() => window.__faces ?? []);
            const device = faces.filter((f) => f.from === "the device");
            const kept = p.all.filter((line) => /content security policy/i.test(line));
            check(device.length > 0 && device.every((f) => f.drawn) && kept.length === 0, `the face's pictures, in order: ${JSON.stringify(faces)}; the console said of the policy: ${JSON.stringify(kept)}`);
            return `the face's pictures, in order: ${JSON.stringify(faces)}; the console said nothing of the policy`;
        });
        await step(p, `5. said, not judged: what the node answers ${name}'s page for the picture by three texts of the account`, async () => {
            const answers = await frame.evaluate(
                async ([name, text]) => {
                    const one = async (path) => {
                        const reply = await fetch(path);
                        return `${path} -> ${new URL(reply.url).pathname} ${reply.status} ${reply.headers.get("content-type") ?? ""}`;
                    };
                    return [await one(`/avatar/${name}`), await one(`/avatar/${text}`), await one(`/avatar/${encodeURIComponent(text)}`)];
                },
                [name, text],
            );
            return answers.join(" | ");
        });
    }
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    const costsOf = [];
    for (const p of people) costsOf.push(await tally(p).catch((e) => `not counted: ${e?.message ?? e}`));
    await closeBrowser();
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 6. every press was made where the thing is drawn, in the window, with nothing over it${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const cost of costsOf) console.log(`cost [${ENGINE}] ${cost}`);
    console.log(`profiles picture walk ${ENGINE} ${VIEW.width}x${VIEW.height}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
