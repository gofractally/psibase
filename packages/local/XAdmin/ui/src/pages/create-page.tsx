import { CHOICE_DEFAULTS, type ChoiceFields, SIGNUP_ACCOUNT, canBeMade, coversWords, signupChoices, switchSignupOn } from "@/lib/boot-opening";
import { signupAdmin } from "@/lib/signup-admin";
import { zodResolver } from "@hookform/resolvers/zod";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { useNavigate } from "react-router-dom";
import { z } from "zod";

import { useToast } from "@/components/ui/use-toast";

import { BootFailure } from "@/components/boot-failure";
import { BootLate } from "@/components/boot-late";
import { BootSuccess } from "@/components/boot-success";
import { BlockProducerForm } from "@/components/forms/block-producer";
import {
    ChainTypeForm,
    chainTypeSchema,
} from "@/components/forms/chain-mode-form";
import { InstallationSummary } from "@/components/installation-summary";
import { SetupProgress } from "@/components/setup-progress";
import { PrevNextButtons } from "@/components/prev-next-buttons";
import { Steps } from "@/components/steps";

import { ANSWER, bootSender, prepareBoot } from "@/lib/boot-chain";
import { type BootView, CANNOT_FINISH, CANNOT_FINISH_AGAIN, bootRun } from "@/lib/boot-run";
import { type PrepProgress, type SetupRun, type SetupView, setupRun, setupView } from "@/lib/boot-setup";
import { within } from "@/lib/boot-state";
import {
    bootPackageList,
    chainPackages,
    producerNameRefusal,
    signupAccountOfBoot,
    signupAccountRefusal,
} from "@/lib/chain-packages";
import { chain } from "@/lib/chain-endpoints";
import { Step, type StepKey, createSteps } from "@/lib/create-steps";
import { getId } from "@/lib/get-id";
import { getRequiredPackages } from "@/lib/get-required-packages";
import { tabBootMark } from "@/lib/boot-mark";
import { holdReload } from "@/lib/new-build-page";

import { queryClient } from "@shared/lib/query-client";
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
import { PackageInfo } from "../types";
import { DependencyDialog } from "./dependency-dialog";
import { SetupWrapper } from "./setup-wrapper";

import { leaveField } from "@/lib/quiet";

/** The vault's key for the producer's account (rust/node/psinode/VAULT.md, section 4). */
const PRODUCER_ACCOUNT_KEY = "node.account.producer";

export const BlockProducerSchema = z.object({
    name: zAccount,
});

interface DependencyState {
    show: boolean;
    removingPackage?: PackageInfo;
    dependencies: PackageInfo[];
}

let prom: (value: boolean) => void;

/** What the set-up's screen shows before its first view (the node's configuration is still being read). */
/**
 * Where the boot stands changed by this page's own run (it ended, or
 * stopped at a step): the banner of every admin page reads it again.
 * Nothing else would, since the shared query client reads nothing again by
 * itself (gofractally/psibase#2583).
 */
const bootMoved = () => void queryClient.invalidateQueries({ queryKey: ["boot-state"] });

const NOT_STARTED = setupView({ startedAt: 0, now: 0, applied: 0, finished: false });

export const CreatePage = () => {
    const navigate = useNavigate();
    // The block-signing key is the node's vault's, which the admin's
    // passkey unlocked: no device is chosen (src/lib/vault-key.ts).
    const { mutateAsync: vaultBlockSigningKey } = useAddServerKey();

    // (What the stepper's check reads when Boot is pressed: the index and the selection as they are then.)
    const indexRef = useRef<PackageInfo[]>([]);
    const rowsRef = useRef<Record<string, boolean>>({});
    const [nameRefusal, setNameRefusal] = useState("");
    // (The refusal is of ONE name: it is shown only while that name is still the one chosen.)
    const [refusedName, setRefusedName] = useState("");
    /** Why the network cannot be made with the sign-up account's name as the node has it set (said at Boot). */
    const [signupRefusal, setSignupRefusal] = useState("");

    const blockProducerForm = useForm<z.infer<typeof BlockProducerSchema>>({
        resolver: zodResolver(BlockProducerSchema),
        defaultValues: {
            name: "",
        },
    });

    const { toast } = useToast();

    // THE SIGN-UP CHOICES, asked once, here, with the defaults filled in (src/lib/boot-opening.ts): what the boot
    // pays the sign-up account and the miner's pot, and the gift the node gives each new person.
    const [choiceFields, setChoiceFields] = useState<ChoiceFields>({ ...CHOICE_DEFAULTS });
    /** What the stepper's check and the boot read: the choices as they are when Boot is pressed; nothing where the boot opens no sign-up. */
    const choicesRef = useRef<ReturnType<typeof signupChoices>>({});

    const { data: config } = useConfig();

    const chainTypeForm = useForm<z.infer<typeof chainTypeSchema>>({
        resolver: zodResolver(chainTypeSchema),
    });

    const template = chainTypeForm.watch("type") as BootTemplate | undefined;
    const isDev = template == "dev";

    const {
        canNext,
        canPrev,
        next,
        previous,
        currentStepNum,
        currentStep,
        maxSteps,
    } = useStepper<StepKey>(
        createSteps().map((each) => ({
            ...each,
            checkCanProceed: {
                [Step.ChainType]: () => chainTypeForm.trigger(),
                [Step.BlockProducer]: () => blockProducerForm.trigger(),
                // A producer name that one of the boot's packages holds
                // is refused here, when Boot is pressed: before anything
                // is set on the node, fetched, built or sent.
                [Step.PreBootConfirmation]: async () => {
                    // (Said under the fields themselves, before anything is asked of the node.)
                    if (choicesRef.current.refusal) return false;
                    let taken: string | undefined;
                    let signupTaken: string | undefined;
                    try {
                        const list = bootPackageList(
                            indexRef.current,
                            Object.keys(rowsRef.current),
                            getRequiredPackages,
                        );
                        taken = producerNameRefusal(
                            list,
                            blockProducerForm.getValues("name"),
                        );
                        // THE SIGN-UP ACCOUNT'S NAME, as the node has it
                        // set: the boot's own last step makes it, and a
                        // name one of the boot's packages holds would stop
                        // the boot there (src/lib/chain-packages.ts).
                        if (!taken) {
                            const setting = await within(ANSWER, "asking how sign-up is set", signupAdmin().config()).then(
                                (config) => config.inviter,
                                () => undefined,
                            );
                            if (setting !== undefined)
                                signupTaken = signupAccountRefusal(
                                    list,
                                    signupAccountOfBoot(setting, canBeMade, SIGNUP_ACCOUNT),
                                    blockProducerForm.getValues("name"),
                                );
                        }
                    } catch (e) {
                        taken = e instanceof Error ? e.message : String(e);
                    }
                    setNameRefusal(taken ?? "");
                    setRefusedName(taken ? blockProducerForm.getValues("name") : "");
                    setSignupRefusal(signupTaken ?? "");
                    return !taken && !signupTaken;
                },
            }[each.step as string],
        })),
    );

    // The chain's packages only: the node's own services (scope "local")
    // are not offered, and are refused at the boot whatever was chosen
    // (src/lib/chain-packages.ts).
    const { data: index } = usePackages();
    const packages = useMemo(() => chainPackages(index), [index]);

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

    indexRef.current = index ?? [];
    rowsRef.current = rows;

    // (What the boot will be of: the fields are shown for what it will pay. A set with no token opens no sign-up;
    // one with no mining service pays no pot.)
    const bootNames = useMemo(() => {
        try {
            return bootPackageList(index ?? [], Object.keys(rows), getRequiredPackages).map((pack) => pack.name);
        } catch {
            return [];
        }
    }, [index, rows]);
    const withSignup = bootNames.includes("Genesis");
    const withPot = bootNames.includes("Mining");
    const checked = useMemo(() => (withSignup ? signupChoices(choiceFields, withPot) : {}), [withSignup, withPot, choiceFields]);
    choicesRef.current = checked;

    useEffect(() => {
        if (currentStep === Step.PreBootConfirmation) {
            const state = suggestedSelection.reduce(
                (acc, item) => ({ ...acc, [getId(item)]: true }),
                {},
            );

            overWriteRows(state);
        }
    }, [currentStep, overWriteRows, suggestedSelection]);

    // THE BOOT (src/lib/boot-run.ts). `view`: every step and where it
    // stands, from the first push on. `prepError`: what failed before
    // anything was sent. Either failure is a screen with its words and
    // "Try again"; neither leaves the loader up with nothing to press.
    const [view, setView] = useState<BootView>();
    const [prepError, setPrepError] = useState("");
    const [attempt, setAttempt] = useState(0);
    const [bootedPackages, setBootedPackages] = useState<string[]>([]);
    /** The set-up from the press on: its one view, and the run inside it (src/lib/boot-setup.ts). */
    const setup = useRef<SetupRun>(undefined);
    const [progress, setProgress] = useState<SetupView>();
    const installRan = useRef(false);
    const wentOn = useRef(false);
    /** From the first step of the boot to the wizard's end the page is not reloaded for a new build of itself: the boot's transactions are only here. */
    const release = useRef<(() => void) | undefined>(undefined);
    useEffect(() => () => release.current?.(), []);

    useEffect(() => {
        const setKeysAndBoot = async () => {
            // ONE SET-UP, shown from this moment on (src/lib/boot-setup.ts): what is read, built, sent and applied,
            // with the time since the press. Whatever fails before the first push is its `prepError`.
            setup.current?.stop();
            setProgress(undefined);
            const prepare = async (onProgress: (progress: PrepProgress) => void) => {
                // The producer signs with the key in the node's vault, on
                // every template: a chain is never left with a producer
                // that has no key.
                const blockSigningPubKey = await within(
                    ANSWER,
                    "the node's block-signing key",
                    vaultBlockSigningKey(),
                );
                // THE PRODUCER'S ACCOUNT IS HELD BY THE NODE, on every
                // template: it is left on auth-delegate, owned by the
                // account `fndrkey`, which is on auth-sig with a key of
                // the vault's (`node.account.producer`). No key is made
                // in this page, shown, saved or typed back. What is
                // signed as the account after the boot is signed by the
                // vault, after an admin's touch; the person later moves
                // the account to a key of their own.
                const accountKeyPem = await within(
                    ANSWER,
                    "the key the node holds for the producer's account",
                    chain.vaultAccountKeyPem(PRODUCER_ACCOUNT_KEY),
                );
                const requiredPackages = bootPackageList(
                    index,
                    Object.keys(rows),
                    getRequiredPackages,
                );
                const plan = await prepareBoot({
                    packages: requiredPackages,
                    producerName: blockProducerForm.getValues("name"),
                    blockSigningPubKey,
                    txSigningPubKeyPem: accountKeyPem,
                    compression: isDev ? 4 : 7,
                    choices: choicesRef.current.choices,
                    onProgress,
                });
                setBootedPackages(requiredPackages.map((pack) => pack.name));
                // (Kept by the tab until its person has been shown the boot's end, whatever becomes of this page.)
                tabBootMark().set(requiredPackages.map((pack) => pack.name));
                return plan;
            };
            setup.current = setupRun({
                prepare,
                run: (plan, onBoot) => bootRun(plan, bootSender, onBoot),
                state: bootSender.state,
                // THE PAGE'S OWN LAST THING, the last step on the screen: the boot made and paid the sign-up account,
                // and the node's own switch is set, with no prompt (lib/boot-opening.ts). It waits for the node to
                // see the account, which is seconds; where it cannot be done the set-up ends all the same (Setup,
                // Sign-up then says so).
                finish: () =>
                    within(ANSWER, "switching sign-up on", switchSignupOn(signupAdmin() as never, isDev)).then(
                        () => undefined,
                        (e) => console.warn("Sign-up was not switched on after the boot:", e),
                    ),
                onView: (now) => {
                    setProgress(now);
                    if (now.boot) setView(now.boot);
                    if (now.prepError !== undefined) {
                        console.error(now.prepError);
                        setPrepError(now.prepError);
                    }
                },
                // (For whoever measures a run: the walk prints them, e2e/production-walk.mjs.)
                onMark: (mark) => void performance.mark(`create:${mark}`),
            });
            await setup.current.start().finally(bootMoved);
        };

        if (currentStep === Step.Boot && !installRan.current && config) {
            installRan.current = true;
            release.current ??= holdReload();
            void setKeysAndBoot();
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
        index,
        vaultBlockSigningKey,
        blockProducerForm,
        attempt,
    ]);
    useEffect(() => () => setup.current?.stop(), []);

    // Every transaction of the boot is in a block and the page's last thing is done (the set-up's `finish`, above):
    // on to the next step, once.
    const booted = progress?.done === true;
    useEffect(() => {
        if (!booted || wentOn.current) return;
        wentOn.current = true;
        toast({ title: "Success", description: "Successfully booted chain." });
        next();
    }, [booted, toast, next]);

    if (currentStep === Step.BootComplete) {
        release.current?.();
        return (
            <SetupWrapper>
                <BootSuccess installed={bootedPackages} />
            </SetupWrapper>
        );
    }

    if (currentStep === Step.Boot && prepError) {
        return (
            <SetupWrapper>
                <BootFailure
                    step="Preparing transactions"
                    words={prepError}
                    note="Nothing was sent to the chain: it is not booted, and nothing is installed. Try again prepares the boot again."
                    onTryAgain={() => {
                        installRan.current = false;
                        setPrepError("");
                        setAttempt((n) => n + 1);
                    }}
                />
            </SetupWrapper>
        );
    }

    if (currentStep === Step.Boot && view?.phase === "failed" && view.failure) {
        return (
            <SetupWrapper>
                <BootFailure
                    step={view.failure.step}
                    words={view.failure.words}
                    lines={view.failure.lines}
                    steps={view.steps}
                    note={
                        view.failure.cannotFinish
                            ? view.failure.again
                                ? CANNOT_FINISH_AGAIN
                                : CANNOT_FINISH
                            : "The chain is part-way through its boot and takes nothing else until every step below is done: a step cannot be skipped, and the boot cannot stop here. Try again sends this step again exactly as it was; a step is never applied twice. Keep this tab open: the boot's transactions exist only in it."
                    }
                    cannotFinish={view.failure.cannotFinish}
                    onTryAgain={() => void setup.current?.tryAgain().finally(bootMoved)}
                />
            </SetupWrapper>
        );
    }

    // A push has not been answered for a while and the node does not have
    // the transaction: said, with what can be pressed; the run still waits.
    if (currentStep === Step.Boot && view?.phase === "running" && view.late) {
        return (
            <SetupWrapper>
                <BootLate
                    step={view.late.step}
                    words={view.late.words}
                    note={view.late.cannotFinish ? CANNOT_FINISH : undefined}
                    steps={view.steps}
                    onTryAgain={() => void setup.current?.tryAgain().finally(bootMoved)}
                />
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
                        {currentStep === Step.PreBootConfirmation &&
                            nameRefusal &&
                            refusedName ===
                                blockProducerForm.getValues("name") && (
                                <p
                                    className="text-destructive mb-4 text-sm"
                                    data-testid="producer-name-refused"
                                >
                                    {nameRefusal} Nothing was sent to the
                                    chain: go back and change the name.
                                </p>
                            )}
                        {currentStep === Step.PreBootConfirmation &&
                            signupRefusal && (
                                <p
                                    className="text-destructive mb-4 text-sm"
                                    data-testid="signup-account-refused"
                                >
                                    {signupRefusal} Nothing was sent to the
                                    chain.
                                </p>
                            )}
                        {currentStep === Step.PreBootConfirmation && (
                            <InstallationSummary
                                template={template ?? "prod"}
                                bpName={blockProducerForm.getValues("name")}
                                rows={rows}
                                setRows={setRows}
                                packages={packages}
                                signup={
                                    withSignup
                                        ? {
                                              fields: choiceFields,
                                              onChange: (change) => setChoiceFields((was) => ({ ...was, ...change })),
                                              withPot,
                                              refusal: checked.refusal,
                                              ...(checked.choices ? coversWords(checked.choices.covers) : {}),
                                              covers: checked.choices?.covers,
                                          }
                                        : undefined
                                }
                            />
                        )}
                        {/* THE SET-UP, from the press on: one screen, nothing to press (components/setup-progress.tsx). */}
                        {currentStep === Step.Boot && (
                            <SetupProgress
                                view={progress ?? NOT_STARTED}
                                network={window.location.hostname.replace(/^x-admin\./, "")}
                            />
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
                                    next={() => {
                                        // (A step takes another's place: the field the person was in is left first.)
                                        leaveField();
                                        return next();
                                    }}
                                    previous={() => {
                                        leaveField();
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
