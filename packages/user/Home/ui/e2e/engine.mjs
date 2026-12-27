// THE WALK LIBRARY'S BROWSERS, BY ENGINE (lib.mjs `browserOf`, `person`): the environment names the engine of the
// walk's MAIN browser and nothing else; a browser asked for by name is of that engine whatever the environment says;
// and a visitor with a virtual passkey device, which only Chromium has, is refused in WebKit in a sentence.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] node engine.mjs <port>
//
// Run it once with WALK_BROWSER=webkit and once without: the same steps hold in both. (WebKit here is Playwright's
// WebKit, not Safari.) The node is asked for Home's page only: nothing is signed and no account is made.
import { ENGINE, HOME, T, browser, browserOf, check, done, person, step } from "./lib.mjs";

// (No visitor's page to picture when a step fails: the steps here are about opening one.)
const nobody = { log: [], page: { screenshot: async () => {}, url: () => "", locator: () => ({ innerText: async () => "" }) } };
const typeOf = (b) => b.browserType().name();
const refused = async (asking) => {
    try {
        await asking();
    } catch (e) {
        return e.message;
    }
    return undefined;
};
const OTHER = ENGINE === "webkit" ? "chromium" : "webkit";

await step(nobody, `[${ENGINE}] the walk's main browser is of the engine the environment names, and asking for that engine by name answers the same browser`, async () => {
    check(typeOf(browser) === ENGINE, `the main browser is ${typeOf(browser)}`);
    check((await browserOf()) === browser && (await browserOf(ENGINE)) === browser, "asking again launched another browser");
    return `${typeOf(browser)} ${browser.version()}`;
}, false);

await step(nobody, `[${ENGINE}] a visitor asked for in Chromium by name has Chromium's passkey device and opens Home, whatever the environment says`, async () => {
    const v = await person({ width: 1280, height: 800 }, { engine: "chromium" });
    check(v.engine === "chromium" && typeOf(v.context.browser()) === "chromium", `the visitor's browser is ${typeOf(v.context.browser())} (said: ${v.engine})`);
    const { credentials } = await v.cdp.send("WebAuthn.getCredentials", { authenticatorId: v.authenticatorId });
    check(Array.isArray(credentials) && credentials.length === 0, `the new device holds ${JSON.stringify(credentials)}`);
    await v.page.goto(`${HOME}/`, { timeout: T });
    check(new URL(v.page.url()).origin === HOME, `the visitor is at ${v.page.url()}`);
    // (The main browser was not swapped for it.)
    check(typeOf(browser) === ENGINE, `the main browser became ${typeOf(browser)}`);
    await v.context.close();
    return `a device with no passkey, at ${HOME}`;
}, false);

await step(nobody, `[${ENGINE}] a visitor asked for in WebKit by name is refused in a sentence that says who has a passkey device and how to ask`, async () => {
    const said = await refused(() => person(undefined, { engine: "webkit" }));
    check(said !== undefined, "a visitor was opened in WebKit");
    check(/only Chromium has one/.test(said) && said.includes('{ engine: "chromium" }') && !/CDP session is only available/.test(said), `the refusal says: ${said}`);
    return said.slice(0, 90);
}, false);

await step(nobody, `[${ENGINE}] a visitor asked for with no engine is of the walk's own: ${ENGINE === "webkit" ? "refused in the same sentence" : "Chromium's, with its device"}`, async () => {
    const said = await refused(async () => {
        const v = await person();
        check(v.engine === ENGINE && typeOf(v.context.browser()) === ENGINE, `the visitor's browser is ${typeOf(v.context.browser())}`);
        await v.context.close();
    });
    if (ENGINE === "webkit") check(said !== undefined && /only Chromium has one/.test(said), `in WebKit the answer was: ${said}`);
    else check(said === undefined, said);
}, false);

await step(nobody, `[${ENGINE}] the other engine's browser (${OTHER}) is another browser, launched once; an engine nobody has is refused by name`, async () => {
    const other = await browserOf(OTHER);
    check(typeOf(other) === OTHER && other !== browser && (await browserOf(OTHER)) === other, `asked for ${OTHER}: ${typeOf(other)}`);
    const said = await refused(() => person(undefined, { engine: "firefox" }));
    check(said !== undefined && said.includes('"firefox"') && said.includes('"chromium" or "webkit"'), `asked for firefox: ${said}`);
}, false);

await done();
