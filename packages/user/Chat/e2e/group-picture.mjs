// group-picture.mjs: THE NEW GROUP FORM AND A GROUP'S PICTURE, as brand-new accounts, in Home, on a chain started as
// an operator starts one, in Chromium or in Playwright's WebKit (chat-lib.mjs: the browser, the devices with a
// software passkey each, the sign-up, the app added and opened, the end of a run).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit]
//       node packages/user/Chat/e2e/group-picture.mjs <https-port>
//
// NEEDS: the Chat package installed; the host's sign-up open with two invitations.
//
// WHAT IT PROVES (the owner, 2026-12-12: "We don't need a 'group with only me' button, it should just pre-populate
// the group with me, and have a + button... also, where do I set the group icon?")
//   - New group: the member list starts with the maker ("You"), there is no "only me" button and no rule text,
//     Create is offered as soon as a name is typed, "+" opens the picker and adds (and a row's own button takes
//     out again).
//   - A picture is chosen in the form (a PNG made here, larger than the cap): the page makes it a 128 px square
//     of at most 8192 bytes, shows it, and the group is created with it. The maker's list, conversation and sheet
//     show it: an <img> that decodes, with the SHA-256 the plugin reports for its bytes.
//   - A second account is added LATER from the group's sheet: after accepting the request it sees THE SAME
//     picture (the same hash from its own plugin, the same pixels) and the line that says who set it.
//   - The second account, a member and not the admin, changes the picture from the sheet: the maker's open
//     conversation shows the new one and says who changed it; after a reload it is still the new one.
//
// Two NEW accounts each run (names with a digit; readable, or hashed with HASHED_USER=1: an account the page shows
// is compared under either of its texts). PASS / FAIL lines; exit 1 on any FAIL, on a RED (a press on something
// that is not in the window) and on a refused passkey prompt. Pictures: the run folder (chat-lib.mjs).
import path from "node:path";
import zlib from "node:zlib";

import { appFrame, byAccount, finish, isAccount, kindWords, launch, newDevice, openChat, originOf, press, runFolder, saysAccount, sheetOf, signUp, sleep, TAG, testName, textsOf, until } from "./chat-lib.mjs";

const SHOTS = runFolder("group-picture");

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`     ${text}`);
const flat = (text) => text.replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const shot = (d, name) => d.page.screenshot({ path: path.join(SHOTS, `${name}.png`) }).catch(() => undefined);
const F = (d) => appFrame(d, "chat");
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        for (const d of devices) {
            await shot(d, `fail-${failed}-${d.label}`);
            const frame = F(d);
            const sheet = sheetOf(d);
            note(`${d.label} shows: ${frame ? flat(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 400) : "(no Chat frame)"}${sheet ? ` | sheet ${sheet.url()}: ${flat(await sheet.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 300)}` : ""}`);
        }
        return false;
    }
};

/**
 * For as long as the device is open, the questions other apps put over Chat on a first run (Files: may Chat keep
 * files; Profiles: may Chat show names) are answered as a person who agrees answers them: the sheet's own
 * "Allow ..." button. (Which questions a first run raises, and that each has a button, is first-run.mjs's proof.)
 */
const watch = (d) => {
    d.watching = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const allow = sheet.locator("button:visible", { hasText: /^Allow/ }).first();
                if (await allow.count()) await press(allow);
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
};
const device = async (browser, label) => {
    const d = await newDevice(browser, { width: 393, height: 852, label });
    devices.push(d);
    d.closed = false;
    watch(d);
    return d;
};

const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const person = (d, account) => F(d).locator(byAccount("person", "data-person", account));
/** Whether one of `lines` is `words` said of the account, under either of its texts. */
const saidOf = (lines, account, words) => textsOf(account).some((text) => lines.includes(`@${text} ${words}`));
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const stateOf = (d, text) => msg(d, text).first().getAttribute("data-state");
/** Writes `text` and presses Send; waits until its bubble says one of `states`. Its state. */
const write = async (d, text, states = ["sent", "delivered", "read"]) => {
    const box = at(d, "composer-text");
    await wait("the composer", () => box.isVisible());
    await press(box);
    await box.pressSequentially(text, { delay: 5 });
    // (A phone's width: Enter makes a line, the button sends.)
    await press(at(d, "send"));
    await wait(`the bubble to say one of: ${states.join(", ")}`, async () => states.includes(await stateOf(d, text)), 40000);
    return stateOf(d, text);
};
/** A press target is at least 44 px high at a phone's width. */
const tall = async (locator, what) => {
    const box = await locator.boundingBox();
    hold(box && box.height >= 44, `${what} is ${box?.height} px high`);
    return Math.round(box.height);
};
const typeName = async (d, name) => {
    await at(d, "people-filter").fill("");
    await at(d, "people-filter").pressSequentially(name, { delay: 25 });
};
const newMessage = async (d) => {
    if (await at(d, "back").count()) await press(at(d, "back"));
    await press(at(d, "nav-new"));
    await wait("the picker", () => at(d, "people-filter").isVisible());
};
const rowOf = (d, title) => F(d).locator('[data-testid="conv-row"]', { hasText: title });

// ------------------------------------------------------------------ a PNG

/** A PNG of `side` x `side` pixels, each coloured by `paint(x, y) -> [r, g, b]`: made here, no file and no library. */
const png = (side, paint) => {
    const raw = Buffer.alloc(side * (1 + 3 * side));
    for (let y = 0; y < side; y++)
        for (let x = 0; x < side; x++) raw.set(paint(x, y), y * (1 + 3 * side) + 1 + 3 * x);
    const chunk = (type, data) => {
        const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
        const out = Buffer.alloc(8 + body.length);
        out.writeUInt32BE(data.length, 0);
        body.copy(out, 4);
        out.writeUInt32BE(zlib.crc32(body) >>> 0, 4 + body.length);
        return out;
    };
    const header = Buffer.alloc(13);
    header.writeUInt32BE(side, 0);
    header.writeUInt32BE(side, 4);
    header.set([8, 2, 0, 0, 0], 8);
    return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", header), chunk("IDAT", zlib.deflateSync(raw, { level: 0 })), chunk("IEND", Buffer.alloc(0))]);
};
/** (Noise does not compress: the first is far over the cap as a file, so the page's making-small is what is proved.) */
const noisy = (seed) => png(400, (x, y) => [(x * 7 + y * 13 + seed * 31) & 255, (x * y + seed * 17) & 255, (Math.imul(x + 1, y + seed + 1) >> 3) & 255]);
const plain = (rgb) => png(64, (x, y) => (x < 32 === y < 32 ? rgb : [255 - rgb[0], 255 - rgb[1], 255 - rgb[2]]));

/**
 * What an <img> of a group's picture is: its decoded size, the hash the plugin reported for its bytes (`data-hash`:
 * the SHA-256 the signed log names, which the plugin checked the bytes against; an <img> of a preview has none),
 * and the SHA-256 of ITS DECODED PIXELS, taken here on a canvas (the page may not `fetch` its own blob: the site's
 * `connect-src` is 'self'), so that two devices can be held to showing the same picture, pixel for pixel.
 */
const drawnOf = (locator) =>
    locator.first().evaluate(async (img) => {
        await img.decode().catch(() => undefined);
        if (!img.complete || !img.naturalWidth) return { complete: false, width: 0, height: 0, said: "", pixels: "" };
        const canvas = document.createElement("canvas");
        canvas.width = img.naturalWidth;
        canvas.height = img.naturalHeight;
        const context = canvas.getContext("2d");
        context.drawImage(img, 0, 0);
        const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", context.getImageData(0, 0, canvas.width, canvas.height).data));
        return {
            width: img.naturalWidth,
            height: img.naturalHeight,
            complete: img.complete,
            said: img.dataset.hash ?? "",
            pixels: Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join(""),
            blob: img.src.startsWith("blob:"),
        };
    });
const CAP = 8192;
/** The picture of `locator`, once it decodes (and, with `not`, once it is another than that one); held to what every group picture is. */
const picture = async (what, locator, not = "") => {
    const drawn = await wait(what, async () => {
        if (!(await locator.count())) return undefined;
        const d = await drawnOf(locator).catch(() => undefined);
        return d && d.complete && d.width > 0 && (!not || d.said !== not) ? d : undefined;
    }, 60000);
    hold(drawn.width === drawn.height && drawn.width <= 128, `${what} is ${drawn.width}x${drawn.height}`);
    hold(drawn.blob, `${what} is not drawn from bytes the plugin gave`);
    hold(drawn.said === "" || /^[0-9a-f]{64}$/.test(drawn.said), `${what}: the plugin's hash is "${drawn.said}"`);
    return drawn;
};
const words = (d) => `${d.width}x${d.height}${d.said ? `, the plugin's sha-256 ${d.said.slice(0, 12)}…` : ""}, pixels ${d.pixels.slice(0, 12)}…`;
const sysLines = async (d) => (await at(d, "system-line").allInnerTexts()).map((t) => flat(t).replace(/ \d\d:\d\d$/, ""));

// ------------------------------------------------------------------ the walk

const [maker, joiner] = [testName("m"), testName("j")];
const group = `Pictures ${Math.random().toString(36).slice(2, 6)}`;
console.log(`${TAG} accounts: ${maker} (makes the group), ${joiner} (added later)   chain: ${originOf("home")}`);
console.log(`${TAG} ${kindWords(maker, joiner)}`);
const browser = await launch();
const A = await device(browser, "maker");
const B = await device(browser, "joiner");
const row = (d) => rowOf(d, group);
let first, second;

try {
    for (const [d, name] of [[A, maker], [B, joiner]]) if (!(await step(`${name} signs up (a new account, a browser context of its own)`, async () => void (await signUp(d, name))))) throw new Error("stopped");
    for (const d of [A, B]) {
        if (!(await step(`${d.account} opens Chat for the first time and reaches the empty list`, async () => {
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible());
        }))) throw new Error("stopped");
    }

    // ============================================================ the form
    await step(`${maker}: New group starts with "You" in it, has no "only me" button and no rule text, and Create waits only for a name`, async () => {
        await press(at(A, "nav-new-group"));
        await wait("the form", () => at(A, "group-name").isVisible());
        const members = await at(A, "group-member").evaluateAll((rows) => rows.map((r) => r.dataset.member));
        hold(members.length === 1 && isAccount(members[0], maker), `the member list starts as: ${members}`);
        const you = flat(await at(A, "group-member").first().innerText());
        hold(/^You\b/.test(you) && saysAccount(you, maker), `the maker's row says "${you}"`);
        hold((await at(A, "group-member").first().locator(textsOf(maker).map((text) => `[data-account="${text}"]`).join(", ")).count()) === 1, "the maker's account is not drawn by the account component");
        hold((await at(A, "group-member-remove").count()) === 0, "the maker can be taken out of the group");
        const form = flat(await at(A, "new-group").innerText());
        hold(!/only me|2 to 32|32 members/i.test(form), `the form says: "${form}"`);
        const buttons = (await F(A).locator('[data-testid="new-group"] button').allInnerTexts()).map(flat);
        hold(!buttons.some((b) => /only me/i.test(b)), `buttons: ${buttons.join(" | ")}`);
        hold(await at(A, "group-create").isDisabled(), "Create is offered before a name is typed");
        await at(A, "group-name").fill(group);
        hold(await at(A, "group-create").isEnabled(), "Create is not offered with a name and no other member");
        return `members: "${you}"; buttons: ${buttons.filter(Boolean).join(" | ")}; Create ${await tall(at(A, "group-create"), "Create")} px, "+" ${await tall(at(A, "group-add"), '"+"')} px`;
    });
    await step(`${maker}: "+" opens the picker; ${joiner} is added and taken out again by its row's own button`, async () => {
        await press(at(A, "group-add"));
        await typeName(A, joiner);
        await wait(`${joiner} in the picker`, () => person(A, joiner).isVisible(), 15000);
        hold((await person(A, maker).count()) === 0, "the account itself is offered as a member to pick");
        await press(person(A, joiner));
        await wait("two members in the form", async () => (await at(A, "group-member").count()) === 2);
        const remove = F(A).locator(textsOf(joiner).map((text) => `[data-testid="group-member"][data-member="${text}"] [data-testid="group-member-remove"]`).join(", "));
        const height = await tall(remove, "the row's remove button");
        await press(remove);
        await wait("one member again", async () => (await at(A, "group-member").count()) === 1);
        hold(await at(A, "group-create").isEnabled(), "Create is not offered for the maker alone");
        await press(at(A, "group-add"));
        return `the remove button is ${height} px high`;
    });
    await step(`${maker} taps the round picture and chooses a PNG far over the cap: the page makes it small and shows it`, async () => {
        const file = noisy(1);
        hold(file.length > 10 * CAP, `the file is only ${file.length} bytes`);
        const round = await at(A, "picture-pick").boundingBox();
        hold(round.width >= 44 && round.height >= 44 && Math.abs(round.width - round.height) < 1, `the round picture is ${round.width}x${round.height}`);
        hold((await at(A, "picture-input").getAttribute("accept")) === "image/*", "the file input does not ask for pictures");
        const said = flat(await at(A, "picture-cap").innerText());
        hold(said.includes("8 KB"), `the cap is not said: "${said}"`);
        await at(A, "picture-input").setInputFiles({ name: "noise.png", mimeType: "image/png", buffer: file });
        const shown = await picture("the preview", at(A, "picture-preview"));
        hold(shown.width === 128, `the preview is ${shown.width} px`);
        await tall(at(A, "picture-remove"), "Remove picture");
        await shot(A, "maker-form-with-picture");
        return `the PNG: 400x400, ${file.length} bytes; made: ${words(shown)}; the form says "${said}"`;
    });
    await step(`${maker} creates the group: its sheet, its conversation and the list show the picture, with the hash the plugin reports`, async () => {
        await press(at(A, "group-create"));
        await wait("the sheet", () => at(A, "info").isVisible());
        await wait("one member", async () => (await at(A, "member").count()) === 1);
        const onSheet = await picture("the picture on the sheet", at(A, "picture-preview"));
        await press(at(A, "info-back"));
        await wait("the conversation", () => at(A, "conversation").isVisible());
        first = await picture("the picture in the conversation's header", F(A).locator('[data-testid="conversation"] [data-testid="group-picture"]'));
        hold(first.said.length === 64 && first.pixels === onSheet.pixels, `the header's picture is not the sheet's`);
        const lines = await sysLines(A);
        hold(lines.includes("You changed the group’s picture"), `the lines: ${lines.join(" | ")}`);
        await shot(A, "maker-conversation");
        await press(at(A, "back"));
        await wait("the group in the list", () => row(A).isVisible());
        const inList = await picture("the picture in the list", row(A).locator('[data-testid="group-picture"]'));
        hold(inList.said === first.said && inList.pixels === first.pixels, "the list shows another picture");
        await shot(A, "maker-list");
        return `${words(first)}; lines: ${lines.join(" | ")}`;
    });

    // ============================================================ a member added later
    await step(`${maker} adds ${joiner} later, from the group's sheet`, async () => {
        await press(row(A));
        await press(at(A, "open-info"));
        await wait("the sheet", () => at(A, "members-add").isVisible());
        await press(at(A, "members-add"));
        await typeName(A, joiner);
        await wait(`${joiner} in the picker`, () => person(A, joiner).isVisible(), 15000);
        await press(person(A, joiner));
        await press(at(A, "members-add-done"));
        await wait("two members", async () => (await at(A, "member").count()) === 2, 40000);
        await press(at(A, "info-back"));
    });
    await step(`${joiner} accepts the request and sees THE SAME picture, and who set it`, async () => {
        const request = F(B).locator('[data-testid="request-row"]', { hasText: group });
        await wait(`the group at ${joiner}`, () => request.isVisible(), 60000);
        hold((await F(B).locator('[data-testid="request-row"] img').count()) === 0, "a request shows a picture before it is accepted");
        await press(request.locator("button", { hasText: /^Accept$/ }));
        await wait("the conversation", () => at(B, "conversation").isVisible(), 20000);
        const theirs = await picture(`the picture at ${joiner}`, F(B).locator('[data-testid="conversation"] [data-testid="group-picture"]'));
        hold(theirs.said === first.said, `${joiner}'s plugin says ${theirs.said}, ${maker}'s ${first.said}`);
        hold(theirs.width === first.width && theirs.pixels === first.pixels, `${words(theirs)} is not ${words(first)}`);
        const lines = await sysLines(B);
        hold(saidOf(lines, maker, "changed the group’s picture"), `the lines: ${lines.join(" | ")}`);
        await shot(B, "joiner-conversation");
        return `${words(theirs)}; lines: ${lines.join(" | ")}`;
    });

    // ============================================================ a member changes it
    await step(`${joiner}, a member and not the admin, changes the picture from the sheet`, async () => {
        await press(at(B, "open-info"));
        await wait("the sheet", () => at(B, "picture-pick").isVisible());
        hold((await at(B, "member-remove").count()) === 0, `${joiner} is shown a way to remove members`);
        const before = await picture("the picture on the sheet", at(B, "picture-preview"));
        hold(before.pixels === first.pixels, "the sheet shows another picture than the conversation");
        await tall(at(B, "picture-choose"), "Change picture");
        await at(B, "picture-input").setInputFiles({ name: "checks.png", mimeType: "image/png", buffer: plain([220, 40, 40]) });
        await wait("the sheet to show another picture", async () => (await drawnOf(at(B, "picture-preview")).catch(() => before)).pixels !== before.pixels, 60000);
        if (await at(B, "info-error").count()) throw new Error(`the sheet says: ${flat(await at(B, "info-error").innerText())}`);
        await press(at(B, "info-back"));
        second = await picture(`the new picture at ${joiner}`, F(B).locator('[data-testid="conversation"] [data-testid="group-picture"]'), first.said);
        hold(second.said !== first.said && second.pixels !== first.pixels, "the picture did not change");
        const lines = await sysLines(B);
        hold(lines.at(-1) === "You changed the group’s picture", `the lines: ${lines.join(" | ")}`);
        await shot(B, "joiner-changed");
        return `${words(second)}`;
    });
    await step(`${maker}, whose conversation is open, sees the new picture and who changed it`, async () => {
        const theirs = await picture(`the new picture at ${maker}`, F(A).locator('[data-testid="conversation"] [data-testid="group-picture"]'), first.said);
        hold(theirs.said === second.said && theirs.pixels === second.pixels, `${maker} has ${theirs.said}, ${joiner} set ${second.said}`);
        const lines = await wait("the line", async () => (saidOf(await sysLines(A), joiner, "changed the group’s picture") ? sysLines(A) : undefined), 30000);
        await shot(A, "maker-sees-the-change");
        return `${words(theirs)}; lines: ${lines.join(" | ")}`;
    });
    await step(`${maker} reloads: the list and the conversation still show the new picture`, async () => {
        await openChat(A);
        await wait("the group in the list", () => row(A).isVisible(), 30000);
        const inList = await picture("the picture in the list", row(A).locator('[data-testid="group-picture"]'));
        hold(inList.said === second.said && inList.pixels === second.pixels, `after the reload the list shows ${inList.said}`);
        await press(row(A));
        const inHead = await picture("the picture in the conversation", F(A).locator('[data-testid="conversation"] [data-testid="group-picture"]'));
        hold(inHead.said === second.said && inHead.pixels === second.pixels, "after the reload the conversation shows another picture");
        await shot(A, "maker-after-reload");
        return words(inList);
    });
    await step(`${joiner} reloads: the same`, async () => {
        await openChat(B);
        await wait("the group in the list", () => row(B).isVisible(), 30000);
        const inList = await picture("the picture in the list", row(B).locator('[data-testid="group-picture"]'));
        hold(inList.said === second.said && inList.pixels === second.pixels, `after the reload the list shows ${inList.said}`);
    });
} catch (e) {
    say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
}
await finish(failed);
