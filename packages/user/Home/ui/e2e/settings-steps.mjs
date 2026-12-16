// SETTINGS, AS A WALK REACHES IT: the dock's own full frame (src/settings.ts), opened from the account's menu as a
// person opens it. No browser is started here: every walk of Home's can take these steps.

const T = 30000;

/** The account's menu, then its "Settings" row: the frame is on the stage. */
export const openSettings = async (page) => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await page.click("#me");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await page.click('#panel-me [data-do="me-settings"]');
    await page.waitForSelector("#settings:not([hidden])", { timeout: T });
};

/** A section of Settings, by the list's own row (wide: beside the section; narrow: the list comes first). */
export const toSection = async (page, section) => {
    const shown = page.locator(`#settings .st-pane[data-section="${section}"]`);
    if (!(await shown.isVisible().catch(() => false))) {
        // (Narrow, in another section: the row back to the list.)
        const back = page.locator("#settings .st-back");
        if (await back.isVisible().catch(() => false)) await back.click();
        await page.click(`#settings [data-settings-go="${section}"]`, { timeout: T });
    }
    await shown.waitFor({ timeout: T });
};

/** The account's menu, "Settings", and one section. */
export const openSettingsAt = async (page, section) => {
    await openSettings(page);
    await toSection(page, section);
};

/** Leaves Settings as a person does with the browser's Back: to where they were before they opened it. */
export const leaveSettings = async (page) => {
    for (let i = 0; i < 3 && (await page.locator("#settings").isVisible().catch(() => false)); ++i) {
        const from = page.url();
        await page.goBack({ waitUntil: "commit" }).catch(() => undefined);
        await page.waitForFunction((was) => location.href !== was, from, { timeout: T }).catch(() => undefined);
    }
    await page.waitForSelector("#settings", { state: "hidden", timeout: T });
};
