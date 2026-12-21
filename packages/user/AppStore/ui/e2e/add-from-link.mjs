// "YOU WERE SENT A LINK TO @<app>. ADD IT TO OPEN THE LINK", answered in a walk.
//
// An app is used in Home (gofractally/psibase#2892), and Home opens only an app that is on the account's dock: an
// account that types the address of an app it has not added ends at the App Store's page of that app, in Home, with
// that line above it. "Add app" there adds it, and Home then opens the link by itself.
//
//   import { addFromLink } from "<...>/AppStore/ui/e2e/add-from-link.mjs";
//   await appIn(tab, "mining", root).open("/", { between: addFromLink("mining", root) });
//
// `addFromLink(app, root)` answers a function for the `between` of in-home.mjs's `open` and `shown` (it is given the
// tab each time the app's page is not there yet): where the tab is Home with the store's page of `app` and its "Add
// app", that button is pressed, ONCE. `also`: another `between` to call after it (the sign-in page's "Continue as").
// It needs a Playwright Page and nothing else.
export const addFromLink = (app, root, { home = "home", also } = {}) => {
    let added = false;
    return async (tab) => {
        try {
            const at = new URL(tab.url());
            if (!added && at.host === `${home}.${root}` && at.pathname === `/@appstore/app/${app}`) {
                const add = tab.frameLocator('#stage > iframe[data-app="appstore"]').locator(`[data-testid="app-page"][data-app="${app}"] [data-testid="add-app"]`);
                if (await add.isVisible().catch(() => false)) {
                    added = true;
                    await add.click().catch(() => {});
                }
            }
        } catch {
            // (No address yet: looked at again.)
        }
        if (also) await also(tab);
    };
};
