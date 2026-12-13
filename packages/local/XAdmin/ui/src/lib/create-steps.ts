// The steps of the Create flow (src/pages/create-page.tsx). There is no
// security-device step: the node's vault, unlocked by the admin's passkey,
// holds the block-signing key (rust/node/psinode/VAULT.md). And there is no
// key to save or type back: the producer's account is booted with no key of
// its own, and its person claims it after the boot with the passkey they
// make in the chain's Vault (src/lib/claim-account.ts;
// gofractally/psibase#2529).

export const Step = {
    ChainType: "CHAIN_TYPE",
    BlockProducer: "BLOCK_PRODUCER",
    PreBootConfirmation: "PRE_BOOT_CONFIRMATION",
    Boot: "BOOT",
    Claim: "CLAIM_ACCOUNT",
    BootComplete: "BOOT_COMPLETE",
} as const;

export type StepKey = (typeof Step)[keyof typeof Step];

export interface CreateStep {
    step: StepKey;
    skip?: boolean;
    noPrev?: boolean;
}

/** The same steps on every template. */
export const createSteps = (): CreateStep[] => [
    { step: Step.ChainType, noPrev: true },
    { step: Step.BlockProducer },
    { step: Step.PreBootConfirmation },
    { step: Step.Boot, noPrev: true },
    { step: Step.Claim, noPrev: true },
];
