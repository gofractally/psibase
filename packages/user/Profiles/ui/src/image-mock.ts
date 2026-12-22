// THE MOCK OF THE IMAGE PAGE (image-mock.html; `yarn mock:image` writes mock-dist/image-mock.html, one file that
// opens from disk): the page (image-page.ts) with the dummy hooks, sample data (image-sample.ts) and the stand-in
// prices (image-price-stand-in.ts). Nothing leaves the page, and nothing is charged.
//
// A strip ABOVE the page (not part of it) chooses what is shown, `?show=<state>` in the address:
//
//   (none), ?show=people   Who is who: the people of a list, as rows and large; two of them are a copy
//   ?show=name             Pick a name: the image of a name as it is typed
//   ?show=none             Your profile: nothing bought
//   ?show=picture          Your profile: a picture bought, so another is half
//   ?show=all              Your profile: a picture, no rim and a name shown, all bought
//   ?show=short            Your profile: 60 PSI, which pays for a name shown and for neither of the others
//   ?show=unread           Your profile: the prices could not be read (Refresh reads them)
//   ?show=free             Your profile: a network that has set no prices
//
// A strip BELOW the page says once what of this is not decided or not real.
//
// THE ROBOTS' PARTS are in this file's build whole: a page opened from disk can fetch nothing, so the mock does not
// ask for them as a live page does (the library's `robotParts()`).
import { tokenCoin } from "../../../CommonApi/common/packages/common-lib/src/coin";
import { ROBOT_PARTS } from "../../../CommonApi/common/packages/common-lib/src/robot-parts";

import { figure } from "./image-cost";
import { makeImageDummy } from "./image-hooks-dummy";
import { mountPeople, mountPickName, mountProfile } from "./image-page";
import { STAND_IN_AVERAGE, STAND_IN_DEAREST, STAND_IN_NAME, standInImagePrices } from "./image-price-stand-in";
import { ME, PROFILE_STATES, SHOW, type Show, sampleFor } from "./image-sample";
import { chooseFile, shrink } from "./picture-file";

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "people";

const PSI = { name: "PSI", coin: `data:image/svg+xml,${encodeURIComponent(tokenCoin("psi", "psi").svg)}` };
const PAID = { token: PSI, precision: 4 };

/** The browser's own file chooser; the picture made small and square on the device, as Profiles does, and kept in the page. */
const pick = async (): Promise<string | null> => {
    const file = await chooseFile();
    if (!file) return null;
    const { contentType, image } = await shrink(file);
    let binary = "";
    for (const byte of image) binary += String.fromCharCode(byte);
    return `data:${contentType};base64,${btoa(binary)}`;
};

const dummy = makeImageDummy({ paid: PAID, ...sampleFor(show, standInImagePrices(PAID)), pick, settleAfterMs: 1200 });

const strip = "display:flex;flex-wrap:wrap;gap:6px 14px;padding:8px 12px;font:13px system-ui;background:#fff3c4;color:#3a2f00";
const bar = document.createElement("nav");
bar.setAttribute("aria-label", "Mock states");
bar.style.cssText = strip;
const link = (state: Show) => {
    const to = document.createElement("a");
    to.textContent = SHOW[state];
    to.href = `?show=${state}`;
    to.style.cssText = `color:inherit;${state === show ? "font-weight:700" : ""}`;
    return to;
};
bar.append(`Mock with sample data. You are ${ME}.`, link("people"), link("name"), "Your profile:", ...PROFILE_STATES.map(link));
document.body.prepend(bar);

const foot = document.createElement("footer");
foot.style.cssText = strip;
/** A price of a name of `letters` letters, `times` the stand-in's figure by length, as it is written. */
const named = (letters: 4 | 7, times: number) => figure({ units: Math.round(STAND_IN_NAME[letters] * times * 10), precision: 1 });
foot.textContent =
    `The prices are stand-ins: a name's price moves with the market, and nobody is charged today. ` +
    `Not decided: "as much as a 4-letter name" and "a 7-letter name" are priced here as an average name of that length (${named(4, STAND_IN_AVERAGE)} and ${named(7, STAND_IN_AVERAGE)} PSI); ` +
    `the plain price is ${named(4, 1)} and ${named(7, 1)}, the dearest ${named(4, STAND_IN_DEAREST)} and ${named(7, STAND_IN_DEAREST)}. ` +
    `The robots are generated from the account and never stored.`;
document.body.append(foot);

const page = document.getElementById("page")!;
page.dataset.show = show === "people" || show === "name" ? show : "profile";
if (show === "people") mountPeople(page, dummy.hooks, ROBOT_PARTS);
else if (show === "name") mountPickName(page, ROBOT_PARTS);
else mountProfile(page, dummy.hooks, ROBOT_PARTS);
