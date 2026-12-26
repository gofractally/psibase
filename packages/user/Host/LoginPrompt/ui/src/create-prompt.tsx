import { useStore } from "@tanstack/react-form";
import { useState } from "react";
import { z } from "zod";

import { prompt } from "@psibase/common-lib";

import { ConfirmKeyStep } from "@shared/components/account-key/confirm-key-step";
import { SaveKeyStep } from "@shared/components/account-key/save-key-step";
import { BrandedGlowingCard } from "@shared/components/branded-glowing-card";
import { useAppForm } from "@shared/components/form/app-form";
import { useBranding } from "@shared/hooks/use-branding";
import { pemToB64 } from "@shared/lib/b64-key-utils";
import { getAccount } from "@shared/lib/get-account";
import {
    MAX_ACCOUNT_NAME_LENGTH,
    MIN_FREE_ACCOUNT_NAME_LENGTH,
    zAccountFree,
} from "@shared/lib/schemas/account";
import {
    CardContent,
    CardDescription,
    CardFooter,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Progress } from "@shared/shadcn/ui/progress";
import { Spinner } from "@shared/shadcn/ui/spinner";

import { FailureNote } from "./components/failure-note";
import { useConnectAccount } from "./hooks/use-connect-account";
import { useCreateAccount } from "./hooks/use-create-account";
import { NOT_CREATED, NOT_SIGNED_IN, linesOf } from "./lib/failure";
import { CALLED_WORDS, leaveField, quietProps } from "./lib/quiet";

export const CreatePrompt = () => {
    const [key, setKey] = useState<string>("");
    const [step, setStep] = useState<"1_CREATE" | "2_SAVE" | "3_CONFIRM">(
        "1_CREATE",
    );

    const { data: networkName } = useBranding();

    const createAccountMutation = useCreateAccount();
    const connectAccountMutation = useConnectAccount();

    const createForm = useAppForm({
        defaultValues: {
            account: "",
        },
        validators: {
            onSubmit: z.object({
                account: zAccountFree,
            }),
            onSubmitAsync: async ({ value }) => {
                const account = await getAccount(value.account);
                const taken = Boolean(account?.accountNum);

                return {
                    fields: {
                        account: taken
                            ? "This account name is not available"
                            : undefined,
                    },
                };
            },
        },
        onSubmit: async (data) => {
            await handleCreate(data.value.account);
        },
    });

    const handleCreate = async (account: string) => {
        const name = account.trim();
        if (!name) return;
        try {
            const privateKey = await createAccountMutation.mutateAsync(name);
            setKey(pemToB64(privateKey));
            // (The key's step takes this one's place: the field the person was in is left.)
            leaveField();
            setStep("2_SAVE");
        } catch (error) {
            console.error("Failed to secure account:");
            console.error(
                error instanceof Error ? error.message : "Unknown error",
            );
            // (The page's sentence, and the reason under it as it came: lib/failure.ts. A name that is refused
            // has the page's own words, as before.)
            const lines =
                error instanceof Error &&
                error.message.includes("Invalid account name")
                    ? ["This account name is not available"]
                    : linesOf(NOT_CREATED, error);
            createForm.setFieldMeta("account", (prev) => ({
                ...prev,
                isTouched: true,
                errors: lines,
                errorMap: { onSubmit: lines },
            }));
        }
    };

    const createdAccount = useStore(
        createForm.store,
        (state) => state.values.account,
    );

    const validateAccountOnChangeAsync = async ({
        value: rawValue,
    }: {
        value: string;
    }) => {
        try {
            const value = zAccountFree.parse(rawValue);

            const account = await getAccount(value);
            const taken = Boolean(account?.accountNum);
            if (taken) return "Account name is already taken";
        } catch (e) {
            if (e instanceof z.ZodError) return;
            console.error("Failed to validate account name");
            console.error(e);
            return "Failed to validate account name. Please try again.";
        }
    };

    const validatingEndContent = () => (
        <createForm.Subscribe selector={(state) => [state.isFieldsValidating]}>
            {([isFieldsValidating]) =>
                isFieldsValidating ? (
                    <span className="shrink-0 pr-3 text-green-500">
                        <Spinner className="size-3.5 shrink-0" />
                    </span>
                ) : null
            }
        </createForm.Subscribe>
    );

    return (
        <BrandedGlowingCard>
            <div className="-mt-6 px-6">
                <Progress
                    value={
                        step === "1_CREATE" ? 33 : step === "2_SAVE" ? 67 : 100
                    }
                />
            </div>
            {step === "1_CREATE" && (
                <createForm.AppForm>
                    <form
                        id="create-account-form"
                        onSubmit={(e) => {
                            e.preventDefault();
                            void createForm.handleSubmit();
                        }}
                        className="flex flex-col gap-6"
                    >
                        <CardContent className="flex flex-col">
                            <div className="mb-6 flex-1 space-y-2">
                                <CardTitle className="text-3xl font-normal">
                                    Create a {networkName} account
                                </CardTitle>
                                <CardDescription>
                                    Account names can be{" "}
                                    {MIN_FREE_ACCOUNT_NAME_LENGTH}-
                                    {MAX_ACCOUNT_NAME_LENGTH} characters long:
                                    lowercase letters and numbers, with single
                                    hyphens between them. A name cannot start
                                    with &quot;x-&quot;.
                                </CardDescription>
                            </div>
                            <createForm.AppField
                                name="account"
                                children={(field) => (
                                    // (Nobody's sign-in: the library's words, given last. What a
                                    // name may be is said above the field.)
                                    <field.TextField
                                        endContent={validatingEndContent()}
                                        {...quietProps(CALLED_WORDS)}
                                    />
                                )}
                                asyncDebounceMs={500}
                                validators={{
                                    onChangeAsync: validateAccountOnChangeAsync,
                                }}
                            />
                        </CardContent>
                        <CardFooter className="flex flex-1 justify-end">
                            <createForm.SubmitButton
                                labels={["Create", "Creating..."]}
                            />
                        </CardFooter>
                    </form>
                </createForm.AppForm>
            )}

            {step === "2_SAVE" && (
                <SaveKeyStep
                    accountName={createdAccount}
                    keyB64={key}
                    onContinue={() => setStep("3_CONFIRM")}
                />
            )}

            {step === "3_CONFIRM" && connectAccountMutation.isError && (
                <div className="px-6">
                    <FailureNote
                        sentence={NOT_SIGNED_IN}
                        failure={connectAccountMutation.error}
                    />
                </div>
            )}

            {step === "3_CONFIRM" && (
                <ConfirmKeyStep
                    expectedAccount={createdAccount}
                    onBack={() => setStep("2_SAVE")}
                    onImported={async (account) => {
                        try {
                            await connectAccountMutation.mutateAsync(account);
                        } catch (e) {
                            // (The key was taken: the step does not blame it. Said over the step; the
                            // prompt is not finished.)
                            console.error("Login failed");
                            console.error(e);
                            return;
                        }
                        prompt.finished();
                    }}
                />
            )}
        </BrandedGlowingCard>
    );
};
