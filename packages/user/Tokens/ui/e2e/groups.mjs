// A TOKEN'S BALANCES IN THREE GROUPS, as the wallet's token screen shows
// them (gofractally/psibase#2404): YOURS, HELD FOR YOU, HELD BY YOU FOR
// OTHERS. For every browser suite that reads what a person holds of a
// token, or does what a row offers: the same selectors, in one place.
//
// A row is one address of the token: `data-what` (balance, sub, waiting,
// fuel, holding), its two accounts and its kind are attributes; what a
// person reads is the other account, the row's name, its figure and its
// buttons. A row's terms as marks, its memo whole, its standing order,
// the issuer's rights and its history are behind "Details".

const T = 30000;

/** One of the three groups of the token's screen: "yours", "held-for-you", "held-by-you". */
export const group = (main, id) => main.locator(`[data-testid="group"][data-group="${id}"]`);

/** What a group adds up to, as written. (YOURS without a sub-account: the balance to spend.) */
export const groupTotal = (main, id) =>
    group(main, id).locator('[data-testid="group-total"], [data-testid="token-balance"]').first();

/**
 * The rows of a group that match: `what`, `trustee`, `beneficiary`, `kind`,
 * `tag` (each optional; a tag is its decimal digits, and `tag: "0"` is the one without a tag). A locator: `.first()`, `.count()` as needed.
 */
export const rows = (main, id, { what, trustee, beneficiary, kind, tag } = {}) => {
    let selector = '[data-testid="address-row"]';
    if (what !== undefined) selector += `[data-what="${what}"]`;
    if (tag !== undefined) selector += `[data-tag="${tag}"]`;
    if (trustee !== undefined) selector += `[data-trustee="${trustee}"]`;
    if (beneficiary !== undefined) selector += `[data-beneficiary="${beneficiary}"]`;
    if (kind !== undefined) selector += `[data-kind="${kind}"]`;
    return group(main, id).locator(selector);
};

/** What `trustee` holds for the signed-in user (a row of HELD FOR YOU). */
export const heldFor = (main, trustee, more = {}) => rows(main, "held-for-you", { trustee, ...more });
/** What the signed-in user holds for `beneficiary` (a row of HELD BY YOU FOR OTHERS). */
export const heldBy = (main, beneficiary, more = {}) => rows(main, "held-by-you", { beneficiary, ...more });

/** A row's three texts as a person reads them: the other account, its name, its figure. */
export const rowSays = async (row) => ({
    party: (await row.locator('[data-testid="row-party"]').innerText()).trim(),
    name: (await row.locator('[data-testid="row-name"]').innerText()).trim(),
    figure: (await row.locator('[data-testid="address-amount"], [data-testid="token-balance"]').first().innerText()).trim(),
});

/** Waits until the row's figure is `text`. */
export const rowFigureIs = (row, text, timeout = T) =>
    row.locator('[data-testid="address-amount"], [data-testid="token-balance"]').first().getByText(text, { exact: true }).waitFor({ timeout });

/** Opens a row's details (its marks, memo, standing order, history), if they are not open. */
export const openRow = async (row) => {
    const details = row.locator('[data-testid="row-details"]');
    await details.waitFor({ timeout: T });
    if ((await details.getAttribute("aria-expanded")) !== "true") await details.click();
    await row.locator('[data-testid="row-opened"]').waitFor({ timeout: T });
};

/** A row's marks (its terms in plain words), read with its details open. */
export const marksOf = async (row) => {
    await openRow(row);
    return (await row.locator('[data-testid="mark"]').allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim());
};
export const hasMark = async (row, text, timeout = T) => {
    await openRow(row);
    await row.locator('[data-testid="mark"]', { hasText: text }).first().waitFor({ timeout });
};
export const noMark = async (row, text, timeout = T) => {
    await openRow(row);
    await row.locator('[data-testid="mark"]', { hasText: text }).first().waitFor({ state: "detached", timeout });
};

/** One of a row's buttons, by what it says. */
export const rowButton = (row, name) => row.getByRole("button", { name, exact: true });

/**
 * Presses one of a row's buttons and answers what it asks: the wallet's
 * form for that action (its title and the sentence that says what it does
 * are in the dialog), with `amount` and `memo` typed where given, then the
 * dialog's own button (`submit`: what it must say; any, if left out).
 * An action that asks nothing (a standing order, a freeze) is done by the
 * press: pass `asks: false`. A button behind "Details" is reached by
 * opening them first (`more: true`).
 *
 * THE FORM IS LOOKED FOR IN THE ROW'S OWN DOCUMENT, not in `page`'s: the wallet is the tab's document on one
 * network and Home's frame on another (gofractally/psibase#2892), and a caller passes the tab it has. `page` is
 * used to wait and for nothing else.
 */
export const act = async (page, row, name, { amount, memo, submit, asks = true, more = false, says = [] } = {}) => {
    if (more) await openRow(row);
    const button = rowButton(row, name);
    const pressed = await button.elementHandle({ timeout: T });
    const own = await pressed.ownerFrame();
    await button.click();
    if (!asks) return;
    const dialog = own.getByRole("dialog");
    await dialog.locator('[data-testid="row-form"]').waitFor({ timeout: T });
    for (const text of says) await dialog.getByText(text).first().waitFor({ timeout: T });
    if (amount !== undefined) await dialog.locator("#row-form-amount").fill(amount);
    if (memo !== undefined) await dialog.locator("#row-form-memo").fill(memo);
    const send = dialog.locator('[data-testid="form-submit"]');
    if (submit !== undefined) await dialog.getByRole("button", { name: submit, exact: true }).waitFor({ timeout: T });
    // (The form is asked of the wallet again with what was typed: its
    // button is live once that answer says it can be done.)
    const end = Date.now() + T;
    while (await send.isDisabled()) {
        if (Date.now() > end) {
            const why = (await dialog.locator('[data-testid="form-problem"], [data-testid="field-problem"]').allInnerTexts()).join(" | ");
            throw new Error(`the form of "${name}" cannot be sent: ${why || "its button stays disabled"}`);
        }
        await page.waitForTimeout(100);
    }
    await send.click();
};

/** Waits until no row matches (any more). */
export const noRows = (locator, timeout = T) => locator.first().waitFor({ state: "detached", timeout });
