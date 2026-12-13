// The steps of the Create flow (src/pages/create-page.tsx). There is no
// security-device step: the node's vault, unlocked by the admin's passkey,
// holds the block-signing key (rust/node/psinode/VAULT.md).

export const Step = {
    ChainType: "CHAIN_TYPE",
    BlockProducer: "BLOCK_PRODUCER",
    PreBootConfirmation: "PRE_BOOT_CONFIRMATION",
    Boot: "BOOT",
    SaveKey: "SAVE_KEY",
    ConfirmKey: "CONFIRM_KEY",
    BootComplete: "BOOT_COMPLETE",
} as const;

export type StepKey = (typeof Step)[keyof typeof Step];

export interface CreateStep {
    step: StepKey;
    skip?: boolean;
    noPrev?: boolean;
}

/** `isDev`: the Development template, whose account has no key to save and confirm. */
export const createSteps = (isDev: boolean): CreateStep[] => [
    { step: Step.ChainType, noPrev: true },
    { step: Step.BlockProducer },
    { step: Step.PreBootConfirmation },
    { step: Step.Boot, noPrev: true },
    { step: Step.SaveKey, skip: isDev, noPrev: true },
    { step: Step.ConfirmKey, skip: isDev },
];
