// Safety: the harness's own (sealed-run.mjs), no part of the vault's site. WHAT A SIGN-IN THROUGH THE BROWSER HANDS A
// TERMINAL OF THE VAULT (ui/src/cli-login: handed.ts, terminal-secret.ts, cli-login-link.ts `recordText`), made by
// those functions from the harness's stand-in for a passkey: the same secret the harness seeds its vaults from
// (sealed-run-seed.ts).
import { recordText } from "../ui/src/cli-login/cli-login-link";
import { secretForTerminal } from "../ui/src/cli-login/terminal-secret";
import { accountNumber, rootFrom, vaultSecretOf } from "../ui/src/passkey/account-keys";

/** The record's text for `account` on the network `chain` (hex). It carries no signing key: the terminal's half takes none from it. */
export const recordFor = (account: string, chain: string): string => {
    const id = Uint8Array.from(chain.match(/../g) ?? [], (byte) => parseInt(byte, 16));
    const p = vaultSecretOf(id, rootFrom(id, new Uint8Array(64).fill(0x2a)), accountNumber(account));
    return recordText({ chain, account, privateKey: "", expires: 0, secret: secretForTerminal(p) });
};
