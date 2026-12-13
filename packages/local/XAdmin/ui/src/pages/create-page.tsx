import { zodResolver } from "@hookform/resolvers/zod";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { useNavigate } from "react-router-dom";
import { crypto } from "wasm-transpiled";
import { z } from "zod";

import { useToast } from "@/components/ui/use-toast";

import { BootSuccess } from "@/components/boot-success";
import { BlockProducerForm } from "@/components/forms/block-producer";
import {
    ChainTypeForm,
    chainTypeSchema,
} from "@/components/forms/chain-mode-form";
import { PromptConfirmSigningKey } from "@/components/forms/prompt-confirm-signing-key";
import { PromptSaveSigningKey } from "@/components/forms/prompt-save-signing-key";
import { InstallationSummary } from "@/components/installation-summary";
import { MultiStepLoader } from "@/components/multi-step-loader";
import { PrevNextButtons } from "@/components/prev-next-buttons";
import { Steps } from "@/components/steps";

import { bootChain } from "@/lib/boot-chain";
import { Step, type StepKey, createSteps } from "@/lib/create-steps";
import { getId } from "@/lib/get-id";
import { getRequiredPackages } from "@/lib/get-required-packages";

import { ErrorCard } from "@shared/components/error-card";
import { useAppForm } from "@shared/components/form/app-form";
import { pemToB64 } from "@shared/lib/b64-key-utils";
import { cn } from "@shared/lib/utils";
import { zAccount } from "@shared/lib/schemas/account";

import { useConfig } from "../hooks/use-config";
import { useAddServerKey } from "../hooks/use-key-devices";
import { usePackages } from "../hooks/use-packages";
import { useSelectedRows } from "../hooks/use-selected-rows";
import { useStepper } from "../hooks/use-stepper";
import {
    type BootTemplate,
    getDefaultSelectedPackages,
} from "../hooks/use-templated-packages";
import {
    BootCompleteSchema,
    BootCompleteUpdate,
    PackageInfo,
    RequestUpdate,
    RequestUpdateSchema,
} from "../types";
import { DependencyDialog } from "./dependency-dialog";
import { SetupWrapper } from "./setup-wrapper";

export const BlockProducerSchema = z.object({
    name: zAccount,
});

interface DependencyState {
    show: boolean;
    removingPackage?: PackageInfo;
    dependencies: PackageInfo[];
}

let prom: (value: boolean) => void;

const isRequestingUpdate = (data: unknown): data is RequestUpdate =>
    RequestUpdateSchema.safeParse(data).success;

const isBootCompleteUpdate = (data: unknown): data is BootCompleteUpdate =>
    BootCompleteSchema.safeParse(data).success;

const initialLoadingStates = [{ text: "Preparing transactions" }];

export const CreatePage = () => {
    const navigate = useNavigate();
    const [didSaveKey, setDidSaveKey] = useState(false);
    const [txSigningPrivateKey, setTxSigningPrivateKey] = useState<string>();

    // The block-signing key is the node's vault's, which the admin's
    // passkey unlocked: no device is chosen (src/lib/vault-key.ts).
    const { mutateAsync: vaultBlockSigningKey } = useAddServerKey();

    const blockProducerForm = useForm<z.infer<typeof BlockProducerSchema>>({
        resolver: zodResolver(BlockProducerSchema),
        defaultValues: {
            name: "",
        },
    });

    const { toast } = useToast();

    const { data: config } = useConfig();

    const chainTypeForm = useForm<z.infer<typeof chainTypeSchema>>({
        resolver: zodResolver(chainTypeSchema),
    });

    const template = chainTypeForm.watch("type") as BootTemplate | undefined;
    const isDev = template == "dev";

    const importForm = useAppForm({
        defaultValues: {
            account: "",
            privateKey: "",
        },
        validators: {
            onChange: z.object({
                account: zAccount.or(z.literal("")),
                privateKey: z.string(),
            }),
            onSubmit: z.object({
                account: zAccount.refine(
                    (val) =>
                        val.trim() ===
                        blockProducerForm.getValues("name")?.trim(),
                    {
                        message:
                            "Account name must match the block producer account name you just created",
                    },
                ),
                privateKey: z
                    .string()
                    .refine(
                        (val) => val === pemToB64(txSigningPrivateKey ?? ""),
                        {
                            message:
                                "Private keys do not match. Go back and try again.",
                        },
                    ),
            }),
        },
        onSubmit: () => {
            next();
        },
    });

    const {
        canNext,
        canPrev,
        next,
        previous,
        currentStepNum,
        currentStep,
        maxSteps,
    } = useStepper<StepKey>(
        createSteps(isDev).map((each) => ({
            ...each,
            checkCanProceed: {
                [Step.ChainType]: () => chainTypeForm.trigger(),
                [Step.BlockProducer]: () => blockProducerForm.trigger(),
                [Step.SaveKey]: async () => didSaveKey,
                [Step.ConfirmKey]: async () =>
                    Object.keys(importForm.validate("submit")).length === 0,
            }[each.step as string],
        })),
    );

    const { data: packages } = usePackages();

    const suggestedSelection = useMemo(
        () =>
            getDefaultSelectedPackages(template, packages),
        [template, packages],
    );
    const devTemplate = packages.find((pack) => pack.name === "DevDefault");
    const prodTemplate = packages.find((pack) => pack.name === "ProdDefault");

    const [
        { dependencies, show: showDependencyDialog, removingPackage },
        setWarningState,
    ] = useState<DependencyState>({
        dependencies: [],
        show: false,
    });

    const confirmRowChange = useCallback(async (warning: {
        removedPackage: PackageInfo;
        dependencies: PackageInfo[];
    }) => {
        setWarningState({
            removingPackage: warning.removedPackage,
            dependencies: warning.dependencies,
            show: true,
        });
        return new Promise<boolean>((resolve) => {
            prom = resolve;
        });
    }, []);

    const [rows, setRows, overWriteRows] = useSelectedRows(
        packages,
        confirmRowChange,
    );

    useEffect(() => {
        if (currentStep === Step.PreBootConfirmation) {
            const state = suggestedSelection.reduce(
                (acc, item) => ({ ...acc, [getId(item)]: true }),
                {},
            );

            overWriteRows(state);
        }
    }, [currentStep, overWriteRows, suggestedSelection]);

    const [loading, setLoading] = useState(false);

    const [loadingStates, setLoadingStates] =
        useState<{ text: string }[]>(initialLoadingStates);

    const installRan = useRef(false);
    const [errorMessage, setErrorMessage] = useState<string>("");

    const [currentState, setCurrentState] = useState<[number, number]>([0, 0]);

    useEffect(() => {
        const setKeysAndBoot = async () => {
            try {
                // The producer signs with the key in the node's vault, on
                // every template: a chain is never left with a producer
                // that has no key.
                const blockSigningPubKey = await vaultBlockSigningKey();
                let txSigningKeyPair: [string, string] | undefined; // bp account tx signing key
                if (!isDev) {
                    txSigningKeyPair = crypto.generateKeypair();
                    setTxSigningPrivateKey(txSigningKeyPair?.[1]);
                }
                const desiredPackageIds = Object.keys(rows);
                const desiredPackages = packages.filter((pack) =>
                    desiredPackageIds.some((id) => id == getId(pack)),
                );
                const requiredPackages = getRequiredPackages(
                    packages,
                    desiredPackages.map((pack) => pack.name),
                );
                bootChain({
                    packages: requiredPackages,
                    producerName: blockProducerForm.getValues("name"),
                    blockSigningPubKey,
                    txSigningPubKeyPem: txSigningKeyPair?.[0],
                    compression: isDev ? 4 : 7,
                    onProgressUpdate: (state) => {
                        if (isRequestingUpdate(state)) {
                            const [, completed, started, labels] = state;
                            setLoadingStates([
                                ...initialLoadingStates,
                                ...labels.map((label) => ({ text: label })),
                            ]);
                            setCurrentState([
                                initialLoadingStates.length + completed,
                                initialLoadingStates.length + started,
                            ]);
                        } else if (isBootCompleteUpdate(state)) {
                            if (state.success) {
                                toast({
                                    title: "Success",
                                    description: "Successfully booted chain.",
                                });

                                next();
                            } else {
                                setLoading(false);
                                const message = "Something went wrong.";
                                toast({
                                    title: "Error",
                                    description: message,
                                });
                                setErrorMessage(message);
                            }
                        } else {
                            console.warn(state, "Unrecognised message.");
                        }
                    },
                });
            } catch (e) {
                console.error("Error booting chain");
                console.error(e);
            }
        };

        if (currentStep === Step.Boot && !installRan.current && config) {
            setLoading(true);
            installRan.current = true;
            setKeysAndBoot();
        } else if (currentStep === Step.PreBootConfirmation) {
            // This case allows the user to retry after a failed step 4.
            if (installRan.current) {
                installRan.current = false;
            }
        }
    }, [
        currentStep,
        rows,
        config,
        isDev,
        packages,
        vaultBlockSigningKey,
        blockProducerForm,
        toast,
        next,
    ]);

    if (currentStep === Step.BootComplete) {
        return (
            <SetupWrapper>
                <BootSuccess />
            </SetupWrapper>
        );
    }

    if (errorMessage) {
        return (
            <SetupWrapper>
                <ErrorCard error={new Error(errorMessage)} />
            </SetupWrapper>
        );
    }

    return (
        <SetupWrapper>
            <DependencyDialog
                removingPackage={removingPackage}
                show={showDependencyDialog}
                dependencies={dependencies}
                onResponse={(confirmed) => {
                    setWarningState((res) => ({
                        ...res,
                        show: false,
                    }));
                    prom(confirmed);
                }}
            />
            {currentStep === Step.Boot && (
                <MultiStepLoader
                    loadingStates={loadingStates}
                    loading={loading}
                    completed={currentState[0]}
                    started={currentState[1]}
                />
            )}
            <div className="relative flex min-h-0 flex-1 flex-col">
                <div className="min-h-0 flex-1 overflow-y-auto px-4 sm:px-8">
                    <div
                        className={cn(
                            "mx-auto flex flex-col pb-6",
                            currentStep === Step.ChainType
                                ? "max-w-6xl"
                                : "max-w-3xl",
                        )}
                    >
                        <div className="mb-8">
                            <Steps
                                currentStep={currentStepNum}
                                numberOfSteps={maxSteps}
                            />
                        </div>
                        {currentStep === Step.ChainType && (
                            <div>
                                <h1 className="mb-6 text-2xl font-semibold tracking-tight">
                                    Boot template
                                </h1>
                                {devTemplate && prodTemplate && (
                                    <ChainTypeForm
                                        form={chainTypeForm}
                                        next={next}
                                    />
                                )}
                            </div>
                        )}
                        {currentStep === Step.BlockProducer && (
                            <div>
                                <h1 className="mb-6 text-2xl font-semibold tracking-tight">
                                    Name yourself
                                </h1>
                                <BlockProducerForm
                                    form={blockProducerForm}
                                    next={next}
                                />
                            </div>
                        )}
                        {currentStep === Step.PreBootConfirmation && (
                            <InstallationSummary
                                template={template ?? "prod"}
                                bpName={blockProducerForm.getValues("name")}
                                rows={rows}
                                setRows={setRows}
                                packages={packages}
                            />
                        )}
                        {currentStep === Step.SaveKey && (
                            <PromptSaveSigningKey
                                account={blockProducerForm.getValues("name")}
                                privateKey={txSigningPrivateKey}
                                didSaveKey={didSaveKey}
                                setDidSaveKey={setDidSaveKey}
                            />
                        )}
                        {currentStep === Step.ConfirmKey && (
                            <PromptConfirmSigningKey form={importForm} />
                        )}
                        {/* Directly under the step's form, and scrolled with it: not pinned to the window's bottom. */}
                        {currentStep !== Step.Boot && (
                            <div
                                className="mx-auto mt-8 w-full max-w-3xl"
                                data-testid="setup-buttons"
                            >
                                <PrevNextButtons
                                    canNext={canNext}
                                    canPrev={
                                        canPrev ||
                                        currentStep === Step.ChainType
                                    }
                                    next={next}
                                    previous={() => {
                                        if (currentStep === Step.ChainType) {
                                            navigate("/setup");
                                            return;
                                        }
                                        previous();
                                    }}
                                    nextLabel={
                                        currentStep ===
                                        Step.PreBootConfirmation
                                            ? "Boot"
                                            : "Continue"
                                    }
                                />
                            </div>
                        )}
                    </div>
                </div>
            </div>
        </SetupWrapper>
    );
};
