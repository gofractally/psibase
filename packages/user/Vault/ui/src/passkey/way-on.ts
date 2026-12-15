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
