// What the vault's frame loads when Supervisor's sign-in page asks about a
// passkey (frame.ts). The frame, which every app's first signature loads,
// is one small script with nothing else to wait for; this is loaded by its
// address when it is needed, and leaves what the frame calls where the
// frame finds it (the bundler renames what a file exports).
//
// AND WHAT THE DOCK'S SIGN-OUT AS AN ACCOUNT TAKES AWAY FROM THIS PLACE (keystore.ts `leftDockHere`: the account is
// signed out here as `pk/forget-account` signs it out in the frame's page, and the dock's grants that carry a vault
// secret go): the page calls it for that sign-out where its worker failed (frame.ts).
import { leftDockHere } from "../keystore";
import { PasskeyError, passkeyOp } from "./ops";

export interface PasskeyOps {
    PasskeyError: typeof PasskeyError;
    passkeyOp: typeof passkeyOp;
    leftDockHere: typeof leftDockHere;
}

(globalThis as unknown as { vaultPasskeyOps?: PasskeyOps }).vaultPasskeyOps = { PasskeyError, passkeyOp, leftDockHere };
