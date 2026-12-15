// WHAT THE BOOT'S END SAYS: how many packages were installed, in one line (their names are behind "Details"), and
// what comes next, in order, so that nobody tries the producer's name at Home before the account is theirs.

/**
 * The one line. A boot from this page is all of its packages or it is not finished (src/lib/boot-run.ts), so a boot
 * that ended has none failed and none skipped; `failed` and `skipped` are named in the line itself if a caller ever
 * has any.
 */
export const installedLine = (installed: number, failed: string[] = [], skipped: string[] = []): string => {
    const packages = `${installed} ${installed === 1 ? "package" : "packages"} installed.`;
    if (failed.length === 0 && skipped.length === 0) return `${packages} None failed, none skipped.`;
    const said = [failed.length ? `Failed: ${failed.join(", ")}.` : "None failed.", skipped.length ? `Skipped: ${skipped.join(", ")}.` : "None skipped."];
    return `${packages} ${said.join(" ")}`;
};

/** The boot's end: the one sentence, and the one button. */
export const heldSentence = (producer: string) => `${producer} is held by this node. Take it with your passkey to use it.`;
/** The button that takes the producer's account. */
export const takeLabel = (producer: string) => `Take ${producer} with your passkey`;

/** The page the return from the sign-in page comes to (pages/handover-page.tsx). */
export const handoverWords = (producer: string) => ({
    sending: `Handing ${producer} over…`,
    /** Only where the node's vault wants the admin's passkey at that moment. */
    ready: `${producer}'s passkey is ready`,
    done: `${producer} is yours.`,
    openHome: `Open Home as ${producer}`,
    failed: `${producer} was not handed over`,
    refusedTitle: "Nothing was done",
});

/** Setup's address with the Sign-up tab selected (the router's place: the page's fragment). */
export const SIGNUP_TAB_PLACE = "/configuration?tab=sign-up";
/** The tab an address of Setup's names; any other value is none. */
export const tabNamed = (query: string): "sign-up" | undefined => (new URLSearchParams(query).get("tab") === "sign-up" ? "sign-up" : undefined);
