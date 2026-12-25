// THE PAGE THAT IS NOT ON THE NETWORK (OUTSIDE_PAGE): what its address is, whether a walk may use it, and why not.
// The one rule for the walks that start from such a page (flows.mjs, partition.mjs).
//
// HOW THE PAGE IS TO BE SERVED: over https, on a host name that is not the network's, with a leaf of the rig's own
// CA (the CA the walk is run with, NODE_EXTRA_CA_CERTS, as for the network's own pages). Any page that answers
// there will do: a walk only starts from it.
//
// THERE IS NO DEFAULT ADDRESS (gofractally/psibase#3222: the default was a plain-http address on the machine itself,
// and a rig that followed it served plain http). Without OUTSIDE_PAGE, the parts of a walk that need the page are
// NOT WALKED, and the walk says why (`outsideLacking`). AN OUTSIDE_PAGE THAT IS NOT AN https ADDRESS IS REFUSED: the
// walk ends with 2 and the reason, before anything is walked and before a browser is started (`outsidePageOrEnd`,
// which a walk asks BEFORE IT LOADS signin-lib.mjs: loading that starts the browser).
//
// Held by outside-page.selftest.mjs.

/** How the page is to be served, in a line: said wherever an address is refused or missing. */
export const SERVED = "a page that is not on this network is served over https, on a host name that is not the network's, with a leaf of the rig's own CA";

/**
 * WHAT `OUTSIDE_PAGE` SAYS (`set`: the variable as it is, undefined where it is not set). One of:
 *   { address }  an https address: the page a walk starts from, as the browser is given it;
 *   { unset }    nothing is set: why the parts that need the page are not walked (there is no default);
 *   { refused }  something is set that may not be used, and why: it is not an address, or not an https one.
 */
export const outsidePage = (set) => {
    if (set === undefined || set.trim() === "") return { unset: `OUTSIDE_PAGE is not set, and there is no default (${SERVED})` };
    let url;
    try {
        url = new URL(set.trim());
    } catch {
        return { refused: `OUTSIDE_PAGE is not an address: ${JSON.stringify(set)} (${SERVED})` };
    }
    if (url.protocol !== "https:") return { refused: `OUTSIDE_PAGE is not an https address: ${JSON.stringify(set)} (${SERVED})` };
    return { address: url.href };
};

/**
 * FOR A WALK, BEFORE IT LOADS ANYTHING THAT STARTS A BROWSER: what OUTSIDE_PAGE says, where the walk may go on
 * (`{ address }` or `{ unset }`). Where it is refused THE WALK ENDS HERE, with 2, and says why. `walk`: the walk's
 * name, as it is said.
 */
export const outsidePageOrEnd = (walk, set = process.env.OUTSIDE_PAGE) => {
    const page = outsidePage(set);
    if (page.refused === undefined) return page;
    console.error(`${walk}: not started: ${page.refused}. Nothing was walked, and no browser was started.`);
    process.exit(2);
};

/**
 * WHY THE PARTS OF A WALK THAT NEED THE PAGE ARE NOT WALKED, in words; "" where they are walked: a page is named,
 * and it answers. `page`: what `outsidePage` gave. `request`: what asks an address for the walk (a Playwright request
 * context: `get(address, { timeout })` gives an answer with `ok()`). Nothing is asked where no page may be used.
 */
export const outsideLacking = async (page, request) => {
    if (page.address === undefined) return page.unset ?? page.refused;
    const answered = await request.get(page.address, { timeout: 5000 }).then(
        (answer) => answer.ok(),
        () => false,
    );
    return answered ? "" : `nothing answers at ${page.address} (OUTSIDE_PAGE; ${SERVED})`;
};
