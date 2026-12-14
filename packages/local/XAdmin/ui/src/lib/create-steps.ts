// The steps of the Create flow (src/pages/create-page.tsx). There is no
// security-device step: the node's vault, unlocked by the admin's passkey,
// holds the block-signing key (rust/node/psinode/VAULT.md).

export const Step = {
    ChainType: "CHAIN_TYPE",
    BlockProducer: "BLOCK_PRODUCER",
    PreBootConfirmation: "PRE_BOOT_CONFIRMATION",
    Boot: "BOOT",
    BootComplete: "BOOT_COMPLETE",
} as const;

export type StepKey = (typeof Step)[keyof typeof Step];

export interface CreateStep {
    step: StepKey;
    skip?: boolean;
    noPrev?: boolean;
}

/**
 * The same steps on every template. There is no step that shows a key to
 * save or asks for it back: the producer's account is on a key of the
 * vault's (`node.account.producer`), as its blocks are.
 */
export const createSteps = (): CreateStep[] => [
    { step: Step.ChainType, noPrev: true },
    { step: Step.BlockProducer },
    { step: Step.PreBootConfirmation },
    { step: Step.Boot, noPrev: true },
];
