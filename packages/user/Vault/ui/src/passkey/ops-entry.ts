// What the vault's frame loads when Supervisor's sign-in page asks about a
// passkey (frame.ts). The frame, which every app's first signature loads,
// is one small script with nothing else to wait for; this is loaded by its
// address when it is needed, and leaves what the frame calls where the
// frame finds it (the bundler renames what a file exports).
//
// AND WHAT SIGNS AN ACCOUNT OUT OF THIS PLACE (keystore.ts `signedOutHere`), as `pk/forget-account` calls it in the
// frame's page: the page calls the same for the dock's sign-out where its worker failed (frame.ts).
import { signedOutHere } from "../keystore";
import { PasskeyError, passkeyOp } from "./ops";

export interface PasskeyOps {
    PasskeyError: typeof PasskeyError;
    passkeyOp: typeof passkeyOp;
    signedOutHere: typeof signedOutHere;
}

(globalThis as unknown as { vaultPasskeyOps?: PasskeyOps }).vaultPasskeyOps = { PasskeyError, passkeyOp, signedOutHere };
