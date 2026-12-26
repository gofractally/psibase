// What the terminal sign-in page says (words.ts; gofractally/psibase#3314): where the approval is given with the
// account's secret key nothing says "passkey", and an approval with a passkey reads what it read before, word for
// word.
import { describe, expect, it } from "vitest";

import { terminalWords } from "./words";

const words = terminalWords;

/** What is said, for an approval with the key and for one with a passkey. */
const SAID: [string, (byKey: boolean) => string, string, string][] = [
    [
        "what the terminal is given",
        (k) => words(k).whatItGets("kay"),
        "act as kay until you replace the account's signing key. It will also be able to read everything sealed to kay on this network, in every app, including apps you have not opened yet: what was sealed before today and what is sealed later. It is handed the secret your secret key makes for kay: while the terminal's vault is unlocked it can open your apps' sealed data and settings, and your wallets could be derived from that secret. Replacing the signing key does not take that back. The terminal's vault keeps that secret in its memory only, never in a file: it is gone when that vault stops or you sign the terminal out.",
        "act as kay until you replace the account's signing key. It will also be able to read everything sealed to kay on this network, in every app, including apps you have not opened yet: what was sealed before today and what is sealed later. It is handed your passkey's secret for kay: while the terminal's vault is unlocked it can open your apps' sealed data and settings, and your wallets could be derived from that secret. Replacing the signing key does not take that back. The terminal's vault keeps that secret in its memory only, never in a file: it is gone when that vault stops or you sign the terminal out.",
    ],
    ["the title of the screen the approval is given on", (k) => words(k).confirm, "Confirm with your secret key", "Confirm with your passkey"],
    [
        "what is being handed, on that screen",
        (k) => words(k).handing("kay"),
        "Handing the signing key of kay, and the secret your secret key makes for kay (what reads everything sealed to kay in every app, opens your apps' sealed data, and what your wallets could be derived from), to the terminal whose code you typed. It stays in that terminal's vault until the vault stops or you sign the terminal out.",
        "Handing the signing key of kay, and your passkey's secret for kay (what reads everything sealed to kay in every app, opens your apps' sealed data, and what your wallets could be derived from), to the terminal whose code you typed. It stays in that terminal's vault until the vault stops or you sign the terminal out.",
    ],
    [
        "the warning over the text to paste",
        (k) => words(k).pasteLead("kay"),
        "This text lets whoever has it act as kay until its signing key is replaced, and read everything sealed to kay, in every app, which cannot be taken back. It carries the secret your secret key makes for kay: your apps' sealed data opens with it, and your wallets could be derived from it.",
        "This text lets whoever has it act as kay until its signing key is replaced, and read everything sealed to kay, in every app, which cannot be taken back. It carries your passkey's secret for kay: your apps' sealed data opens with it, and your wallets could be derived from it.",
    ],
    [
        "the page's standing line",
        (k) => words(k).about,
        "The account's owner key stays with its secret key. Replacing the signing key ends the terminal's acting as the account. It does not end its reading what is sealed to the account or opening your apps' sealed data: the terminal is handed the secret your secret key makes for the account, which its vault keeps in memory only. Stopping that vault, or signing the terminal out, ends it.",
        "The account's owner key stays with its passkey. Replacing the signing key ends the terminal's acting as the account. It does not end its reading what is sealed to the account or opening your apps' sealed data: the terminal is handed your passkey's secret for the account, which its vault keeps in memory only. Stopping that vault, or signing the terminal out, ends it.",
    ],
    ["what was given does not open the account", (k) => words(k).notOpened("kay"), "That secret key does not open kay.", "That passkey does not open kay."],
    [
        "what was given does not hold the account's owner key",
        (k) => words(k).notOwner("kay"),
        "This secret key does not hold the owner key of kay, so it cannot hand its signing key to a terminal.",
        "This passkey does not hold the owner key of kay, so it cannot hand its signing key to a terminal.",
    ],
    [
        "what was given does not make the signing key the network has",
        (k) => words(k).notSigning("kay"),
        "The signing key kay has on the network is not one this secret key makes, so there is nothing here to hand over.",
        "The signing key kay has on the network is not one this passkey makes, so there is nothing here to hand over.",
    ],
];

describe("what the terminal sign-in page says of what the approval is given with", () => {
    it.each(SAID)("%s, WITH THE ACCOUNT'S SECRET KEY: the key, and nothing of a passkey", (_what, say, key) => {
        expect(say(true)).toBe(key);
    });
    it.each(SAID)("%s, with a passkey: as before, word for word", (_what, say, _key, passkey) => {
        expect(say(false)).toBe(passkey);
    });
});
