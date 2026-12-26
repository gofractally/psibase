// "ERASE WHAT THIS BROWSER KEPT", on the accounts screen (sign-in.html `#mg-kept`): what the apps saved on this
// device (contacts, approvals), which signing out leaves. THE FIRST PRESS ERASES NOTHING: it asks. "Cancel" puts
// the question away. "Erase" erases once, and the screen says so. Nothing here touches a key, a session or the
// list of accounts: that is "Sign out of this browser".

export const ERASED = "Erased. Nothing the apps saved is left in this browser.";
export const NOT_ERASED = "That could not be erased. Close other tabs of this network and try again.";

/** What the control is made of: any element with `hidden`, `textContent` and a click to listen for. */
export type EraseParts = {
    ask: HTMLElement;
    confirm: HTMLElement;
    yes: HTMLElement;
    no: HTMLElement;
    said: HTMLElement;
};

export const wireErase = (parts: EraseParts, erase: () => Promise<unknown>): void => {
    let running = false;
    const asking = (on: boolean) => {
        parts.confirm.hidden = !on;
        parts.ask.hidden = on;
    };
    parts.ask.addEventListener("click", () => {
        parts.said.hidden = true;
        asking(true);
    });
    parts.no.addEventListener("click", () => asking(false));
    parts.yes.addEventListener("click", async () => {
        if (running || parts.confirm.hidden) return;
        running = true;
        let done = true;
        try {
            await erase();
        } catch {
            done = false;
        }
        running = false;
        asking(false);
        parts.said.textContent = done ? ERASED : NOT_ERASED;
        parts.said.hidden = false;
    });
};
