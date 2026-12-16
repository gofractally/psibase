// WHETHER THE SIGN-IN PAGE SIGNS AN ACCOUNT IN TO AN APP THROUGH ITS OWN FRAME OF THE VAULT, before the last step.
//
// The sign-in for an app is signed with the account's key, by the vault's frame in this page. Where that frame
// sees the vault's own storage (`shared`), a key that is not there is nowhere in this browser, and the passkey
// is what brings it back: the page asks its frame, and on "no key" asks for the passkey.
//
// Where the browser keeps the frame's storage apart from the vault's own page (gofractally/psibase#2376), what
// the frame lacks says nothing of the vault: an account made on the vault's own page has its key THERE and never
// under this page. The frame is then not asked for what it cannot hold. The visitor goes by the vault's own page,
// as every entry does in such a browser (main.ts `submitSession`): it has the key, or it asks for the passkey
// itself, after its own question. The app's pages are signed in by the frame under them, from the keys placed
// there (supervisor.ts `seedFromVault`).
//
// A page in a frame never goes by the vault's page (it refuses to be framed), so it asks its own frame as ever.

export type Place = {
    /** This page is the top-level page. */
    top: boolean;
    /** The vault's frame in this page sees the vault's own storage. */
    shared: boolean;
    /** The vault's frame in this page keeps a signing key for the account; undefined: it could not be asked. */
    kept: boolean | undefined;
};

export const signsInHere = (place: Place): boolean => !place.top || place.shared || place.kept !== false;
