// WHO IS IN FRONT ON THIS DEVICE, for every page of the network: the dock says it in the cookie of the network's own
// domain as its account changes (common-lib preferences.ts `keepPreferences`: `now`). The person who signs out of
// THE BROWSER on a sign-in page has no dock open to say it: this page says it, by the library's own writer, so that
// no page of the network goes on showing the account that left (the network's front page shows its mark from it).

/** Nobody is in front on this device from now. The accounts' choices of how things look are kept. */
export const nobodyInFront = async (): Promise<void> => {
    const { keepPreferences } = await import("@psibase/common-lib");
    keepPreferences(null);
};
