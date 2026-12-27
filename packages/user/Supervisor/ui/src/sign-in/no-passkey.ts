// WHAT THE FIRST SCREEN SAYS WHEN A LOG-IN TO A NAME THAT IS AN ACCOUNT ENDED WITH NO PASSKEY USED (main.ts `signIn`:
// the device offered none, or the person closed its question).
//
// IT SAYS ONLY WHAT THIS BROWSER KNOWS TO BE TRUE (gofractally/psibase#3310). "<name> needs the passkey it was
// created with" was said of every account, and an account made with a secret key was never created with a passkey.
//
//   - `passkey`: this browser knows a passkey of the account (its record names one, device.ts): the old sentence.
//   - `unknown`: this browser knows nothing of how the account signs in: that no passkey was used for it, and where
//     an account made with a secret key signs in, which is the link under the "Log in" button.
//   - `key`: the account signs in here with its secret key. The pages never ask it for a passkey by themselves
//     (device.ts `chooseWayFor`), so this is reached only where the person asked for the passkey: it says how the
//     account signs in here, and "Log in" then goes to the key.
//   - `key-file`: the account's key was brought in here from a key file (device.ts `wayBackHere`;
//     gofractally/psibase#3409). It has no passkey here and "Log in" opens the form for its key file, so this is
//     reached only where the person asked for another way (the link under the button): it says how the account
//     signs in here, and claims neither a passkey nor a secret key typed.
//
// AND WHAT THE PAGE SAYS WHILE IT SENDS THE PERSON TO THE VAULT'S PAGE (`sendingWords`): "Checking your passkey" only
// where a passkey is what will be asked for there. On the way to the secret key nothing is said of a passkey.
import type { WayBack } from "../opened-by";

/** The title and the line under it. `key`: the vault's page is asked for the secret key in place of the passkey. */
export const sendingWords = (key: boolean): [title: string, detail: string] => (key ? ["One moment", ""] : ["Checking your passkey", "Follow the prompt from your device."]);

export const noPasskeyNotice = (name: string, by: WayBack): string =>
    by === "passkey"
        ? `No passkey was used. ${name} needs the passkey it was created with.`
        : by === "key"
          ? `No passkey was used. ${name} signs in here with its secret key.`
          : by === "key-file"
            ? `No passkey was used. ${name} signs in here with its key file.`
            : `No passkey was used for ${name}; an account made with a secret key signs in by "Other options".`;
