// WHAT THE TERMINAL SIGN-IN PAGE SAYS, by what the approval is given with: the account's passkey, or the account's
// secret key typed in a passkey's place (gofractally/psibase#3314). Where the key is asked for, nothing here says
// "passkey": such an account has none. The passkey's sentences are the ones the page always had.
//
// What the terminal is handed is the same either way (handed.ts). An approval with a passkey calls it what the page
// always called it; an approval with the key calls it by what it is, the account's vault secret.

export const terminalWords = (byKey: boolean) => {
    const opener = byKey ? "secret key" : "passkey";
    /** What the terminal is handed besides the signing key, as its holder knows it. */
    const secretFor = (who: string) => (byKey ? `${who}'s vault secret` : `your passkey's secret for ${who}`);
    return {
        /** WHAT THE TERMINAL IS GIVEN, in the same words wherever the page says it. */
        whatItGets: (who: string) =>
            `act as ${who} until you replace the account's signing key. It will also be able to read everything sealed to ${who} on this network, in every app, including apps you have not opened yet: what was sealed before today and what is sealed later. It is handed ${secretFor(who)}: while the terminal's vault is unlocked it can open your apps' sealed data and settings, and your wallets could be derived from that secret. Replacing the signing key does not take that back. The terminal's vault keeps that secret in its memory only, never in a file: it is gone when that vault stops or you sign the terminal out.`,
        /** The screen on which the approval is given: its title, and what is being handed. */
        confirm: `Confirm with your ${opener}`,
        handing: (name: string) =>
            `Handing the signing key of ${name}, and ${secretFor(name)} (what reads everything sealed to ${name} in every app, opens your apps' sealed data, and what your wallets could be derived from), to the terminal whose code you typed. It stays in that terminal's vault until the vault stops or you sign the terminal out.`,
        /** The warning over the text that can be pasted into the terminal. */
        pasteLead: (account: string) =>
            `This text lets whoever has it act as ${account} until its signing key is replaced, and read everything sealed to ${account}, in every app, which cannot be taken back. It carries ${secretFor(account)}: your apps' sealed data opens with it, and your wallets could be derived from it.`,
        /** The page's standing line of what stays and what does not. */
        about: `The account's owner key stays with its ${opener}. Replacing the signing key ends the terminal's acting as the account. It does not end its reading what is sealed to the account or opening your apps' sealed data: the terminal is handed ${secretFor("the account")}, which its vault keeps in memory only. Stopping that vault, or signing the terminal out, ends it.`,
        /** Why nothing was handed over. */
        notOpened: (name: string) => `That ${opener} does not open ${name}.`,
        notOwner: (name: string) => `This ${opener} does not hold the owner key of ${name}, so it cannot hand its signing key to a terminal.`,
        notSigning: (name: string) => `The signing key ${name} has on the network is not one this ${opener} makes, so there is nothing here to hand over.`,
    };
};
