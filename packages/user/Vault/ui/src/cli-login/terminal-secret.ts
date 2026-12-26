// What a terminal is handed of the account beside its signing key (cli-login): P, THE VAULT SECRET FROM THE PASSKEY.
//
// In this browser nothing ever leaves the vault but an operation's result (session.ts). A terminal has no passkey,
// so signing a terminal in hands its vault process P itself: in the same sealed record as the signing key, to the
// same one-time key, after the same passkey prompt (the owner, 2026-12-13: "the passkey root, in memory only, never
// exported (terminal is trusted like a browser)"). There P goes into the terminal's vault process (rust/psibase_vault
// `roots`, `sealing`), which makes from it, by the same derivations as this vault, exactly what this vault makes:
//   - the account's two key roots and its app-keys master (key-roots.ts, app-keys.ts): what opens everything sealed
//     to the account, in every app;
//   - each app's settings key (derive.ts `settingsKey`): what seals and opens an app's data in the account's files.
// The terminal's vault gives none of them out, nor P: its apps get operations, as here (bytes sealed and opened,
// a box's secret, a signature, a public key). It keeps P IN MEMORY ONLY: in no file, behind its lock while locked,
// gone when the vault process ends or the terminal is signed out.
//
// WHAT THAT GIVES THE TERMINAL, said plainly, because it is everything the passkey gives a vault on this network:
// while its vault is unlocked it can open everything sealed to the account and every app's sealed data, and P IS
// ALSO WHAT THE ACCOUNT'S VAULT WALLETS COME FROM (derive.ts sub-seeds). The terminal's vault makes no wallet and has
// no operation that would; but a program that could read that process's memory while it is unlocked would have P.
// Replacing the account's signing key ("Sign out other devices") ends what the terminal can sign as the account on
// the chain; it does NOT take P back. Stopping the terminal's vault, or signing the terminal out, does.
// WHAT IT DOES NOT GIVE: the passkey, its own secret (`root`), or the owner and active keys' source.
//
// This is the ONE place P is written out. It is P as THIS passkey makes it: the page has just checked that the
// passkey is the account's (page.ts `adopted`).
// (The account's secret key typed in a passkey's place, gofractally/psibase#3314, gives the same root and so the
// same P, after the same check: handed.ts.)

import { bytesToHex } from "@noble/hashes/utils";

/** P as the record carries it: 32 bytes, hex. `p` is the caller's, and the caller wipes it. */
export const secretForTerminal = (p: Uint8Array): string => {
    if (!(p instanceof Uint8Array) || p.length !== 32) throw new Error("the vault secret is 32 bytes");
    return bytesToHex(p);
};
