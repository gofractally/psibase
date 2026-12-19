// "SWITCH TO IT": the page's ask of the dock, its parent frame, to go on as an account THIS PAGE JUST MADE.
//
// One message, to the dock's origin and to no other page (the browser hands it to nobody else):
//
//     { dock: 1, type: "enter-account", account }
//
// `account` is the account to go on as, and the ask says nothing else (no transaction: the browser's host does not
// tell a plugin the id of what it sent). The page asks only for an account it made since it was loaded
// (`noteMade`), and only from the person's press. THE DOCK DECIDES, by what it knows itself
// (packages/user/Home/ui/src/enter-ask.ts): it answers nothing, and an ask it does not honour changes nothing. When
// it does, this page is loaded anew as the account.
import { dockOrigin } from "@psibase/common-lib";

/** The dock's message protocol (common-lib dock.ts `DOCK_PROTOCOL`). */
const DOCK = 1;
export const ENTER_ACCOUNT = "enter-account";

export type EnterAccount = { dock: typeof DOCK; type: typeof ENTER_ACCOUNT; account: string };

/** The accounts this page made since it was loaded. */
const made = new Set<string>();
export const noteMade = (account: string) => void made.add(account);
/** Whether the dock can be asked to go on as `account`: only one made here. */
export const madeHere = (account: string): boolean => made.has(account);

const toDock = (message: EnterAccount) => {
    const to = dockOrigin();
    if (to && window.parent !== window) window.parent.postMessage(message, to);
};

/** Asks the dock. Rejects, with words for a person, for an account this page did not make. */
export const askSwitch = async (account: string, post: (message: EnterAccount) => void = toDock): Promise<void> => {
    if (!made.has(account)) throw new Error("Choose it in the account menu.");
    post({ dock: DOCK, type: ENTER_ACCOUNT, account });
};
