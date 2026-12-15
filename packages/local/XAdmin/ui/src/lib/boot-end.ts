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

/** The two steps after a boot, in their order, and why nobody can log in as the producer before the second. */
export const nextSteps = (producer: string): { steps: string[]; held: string } => ({
    steps: [
        "Open sign-up and pay the sign-up account: Setup, Sign-up. (Do this first: after step 2 this page can no longer do it for you.)",
        `Take ${producer} with your passkey: the button below.`,
    ],
    held: `${producer} is held by this node until step 2: you cannot log in as it before then.`,
});
/** The button that takes the producer's account, at the boot's end. */
export const takeLabel = (producer: string) => `Take ${producer} with your passkey`;

/** Setup's address with the Sign-up tab selected (the router's place: the page's fragment). */
export const SIGNUP_TAB_PLACE = "/configuration?tab=sign-up";
/** The tab an address of Setup's names; any other value is none. */
export const tabNamed = (query: string): "sign-up" | undefined => (new URLSearchParams(query).get("tab") === "sign-up" ? "sign-up" : undefined);
