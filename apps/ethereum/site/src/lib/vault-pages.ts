// THE CLIENT'S OWN PAGES FOR THE VAULT, as addresses. The wallet's keys are
// in the user's vault, and three things are done only on the client's own
// pages, never here: opening a vault that is locked (or making one) with
// the account's passkey, showing a recovery phrase, and taking a phrase in.
//
// THE PAGE GOES NOWHERE ITSELF. It is used in Home's frame, which may not
// move the tab, and the vault's pages are shown only at the top of a tab.
// So each of these is the address of a LINK THAT OPENS A TAB OF ITS OWN
// (`target="_blank"`): Home opens it on the person's press, for a host of
// the network that keeps an address of its own, as the vault's and the
// sign-in page's do. When the person comes back to this tab the screen
// asks the vault again.
//
// Nothing secret is in an address: a ticket is the plugin's ask
// (`wallet_ticket`), which the vault's page answers only after the
// passkey, there.

/** What these need of the page library: another app's origin on this network, and this app's address in Home for a place of its own. */
export type VaultPagesDeps = { origin: (app: string) => string; inHome: (path: string) => string };

export type VaultPages = {
    /** The client's screen that opens `account`'s vault with its passkey (and makes one on a device that has none), then leads to `from` in Home. */
    open: (account: string, from: string) => string;
    /** The vault's own page for a ticket: `export` shows a recovery phrase, `import` takes one in. */
    ticket: (account: string, kind: "export" | "import", ticket: string, from: string) => string;
};

export const vaultPages = (deps: VaultPagesDeps): VaultPages => ({
    open: (account, from) => `${deps.origin("supervisor")}/sign-in.html?${new URLSearchParams({ step: "vault", account, return: deps.inHome(from) })}`,
    ticket: (account, kind, ticket, from) => `${deps.origin("vault")}/?${new URLSearchParams({ account, [kind]: ticket, return: deps.inHome(from) })}`,
});
