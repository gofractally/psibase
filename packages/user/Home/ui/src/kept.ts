// THE DOCK'S TWO STORES ON THIS DEVICE, BY NETWORK: the one door (by-network.ts `deviceStores`) over this browser's
// own. Whatever the dock keeps of an account, or of what a person arranged, is read and written through `kept.local`
// (this device) or `kept.tab` (this tab); the page names no storage of the browser for such an item. Until this
// load's chain id is in (`kept.took`, main.ts `filedBy`) both say "nothing kept" and write nothing.
//
// A browser that gives no storage (it throws when one is asked for): nothing is kept, as wherever the id is not had.
import { deviceStores } from "./by-network";

export const kept = deviceStores({
    local: () => {
        try {
            return window.localStorage;
        } catch {
            return undefined;
        }
    },
    tab: () => {
        try {
            return window.sessionStorage;
        } catch {
            return undefined;
        }
    },
});
