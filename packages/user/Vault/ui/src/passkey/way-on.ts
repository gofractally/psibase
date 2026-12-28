// THE WAY ON from a screen of the vault's passkey page that does nothing.
//
// The page refuses what it was not asked for by whoever sent the visitor
// (intent.ts), and says so. A person who lands there, whatever the reason
// (a link from elsewhere, a browser that did not keep the note), is never
// left with words alone: one button takes them on.
//
//   - Where the address names a way back the page would use anyway (`back`:
//     Supervisor's sign-in page, the invitation, a page of this network),
//     the button goes there. To the sign-in page it says what a visitor's
//     own "Cancel" says (`pk_error=cancelled`), which that page takes as
//     "not done; here is where you were".
//   - Otherwise it goes to the network's own address, which is where
//     signing in starts.
export type Kind = "sign-in" | "invite" | "network";

export interface WayOn {
    label: string;
    href: string;
}

/**
 * `back`: the way back the page accepted for this address (page.ts `back`),
 * if any. `what`: the address's `do`. `root`: the network's host (with its
 * port); `protocol`: this page's.
 */
export const wayOn = (back: URL | undefined, what: string | null, root: string, protocol: string): WayOn => {
    const name = root.replace(/:\d+$/, "");
    if (!back) return { label: `Go to ${name}`, href: `${protocol}//${root}/` };
    if (what === "invite") return { label: "Back to your invitation", href: back.href };
    if (what === "vault") return { label: `Back to ${back.hostname}`, href: back.href };
    const to = new URL(back.href);
    for (const mark of ["pk", "pk_message"]) to.searchParams.delete(mark);
    to.searchParams.set("pk_error", "cancelled");
    to.hash = "";
    return { label: "Back to sign in", href: to.href };
};

/**
 * THE WAY ON TO SIGNING IN, from a screen that says this browser is not signed in to the network (the node refused to
 * be asked about `account`: opened-with-words.ts). The sign-in page of the network, and NOTHING ELSE IN THE ADDRESS: no
 * step, no cause and no way back, so that page sends nobody on by itself, least of all back to the screen they came
 * from. `root`: the network's host (with its port); `protocol`: this page's.
 */
export const toSignIn = (account: string, root: string, protocol: string): WayOn => ({ label: `Sign in to ${account}`, href: `${protocol}//supervisor.${root}/sign-in.html` });

/**
 * THE WAY ON TO THE VAULT'S OWN PAGE FOR `account` (index.html), from a screen that could not open the account's vault
 * with what was used: the vault's backup file is given there (gofractally/psibase#3461). `label`: what the control
 * says. `origin`: the vault's, which is this page's.
 *
 * `back`: the way back this page accepted, if any. It is carried whole as that page's way back, which the vault's page
 * checks for itself before it offers it. WHERE IT IS THE VAULT'S OWN PAGE (that page sent the person to the passkey),
 * the way on is that page for the account with the way back IT was given, and nothing else of its address: a request
 * of an app's, and what the page was to carry on with, are not part of opening the vault with its file.
 *
 * The address opens no panel and carries nothing on (go-mark.ts): the person presses for the file on that page.
 */
export const toVaultPage = (label: string, account: string, back: URL | undefined, origin: string): WayOn => {
    const own = back !== undefined && back.origin === origin && back.pathname === "/";
    const way = own ? back.searchParams.get("return") : back?.href;
    return { label, href: `${origin}/?${new URLSearchParams({ account, ...(way ? { return: way } : {}) })}` };
};
