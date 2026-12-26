import { useStore } from "@tanstack/react-form";
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { z } from "zod";

import { prompt } from "@psibase/common-lib";

import { BrandedGlowingCard } from "@shared/components/branded-glowing-card";
import { useAppForm } from "@shared/components/form/app-form";
import { FieldAccountExisting } from "@shared/components/form/field-account-existing";
import { useBranding } from "@shared/hooks/use-branding";
import { useImportExisting } from "./hooks/use-import-existing";
import { b64ToPem, validateB64 } from "@shared/lib/b64-key-utils";
import { zAccount } from "@shared/lib/schemas/account";
import { Button } from "@shared/shadcn/ui/button";
import {
    CardAction,
    CardContent,
    CardDescription,
    CardFooter,
    CardTitle,
} from "@shared/shadcn/ui/card";
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { FailureNote } from "./components/failure-note";
import { useCanCreateAccount } from "./hooks/use-can-create-account";
import { useConnectAccount } from "./hooks/use-connect-account";
import { CHECK_FAILED, NOT_SIGNED_IN, reasonOf } from "./lib/failure";
import { AuthServices } from "./types";

export const ImportPrompt = ({ isPrompt }: { isPrompt?: boolean }) => {
    const navigate = useNavigate();

    const [authService, setAuthService] = useState<string>(
        AuthServices.AUTH_SIG,
    );

    // modal state
    const [showCannotCreate, setShowCannotCreate] = useState(false);
    const [showCheckFailed, setShowCheckFailed] = useState(false);

    // queries
    const { data: networkName } = useBranding();
    // (A check that FAILED is not "no account can be created here": lib/failure.ts.)
    const canCreateQuery = useCanCreateAccount();
    const checkFailedBecause = reasonOf(canCreateQuery.error);

    // mutations
    const importExistingMutation = useImportExisting();
    const connectAccountMutation = useConnectAccount();

    /** What "Create account" does with the check's answer: on to the form, or why not. */
    const onCanCreate = (canCreate: boolean) => {
        if (canCreate) navigate("/plugin/web/prompt/create");
        else setShowCannotCreate(true);
    };

    const checkAgain = async () => {
        const again = await canCreateQuery.refetch();
        // (Failed again: the note stays, with the reason it failed with now.)
        if (again.isError || again.data === undefined) return;
        setShowCheckFailed(false);
        onCanCreate(again.data);
    };

    const handleImportAndLogin = async (account: string, b64: string) => {
        const pemFormatted = b64ToPem(b64);

        try {
            await importExistingMutation.mutateAsync({
                account: account,
                key: pemFormatted,
            });
        } catch (e) {
            console.error("Import failed");
            console.error(e);
            const message =
                "Error signing in. Check your private key and try again.";
            form.setFieldMeta("privateKey", (prev) => ({
                ...prev,
                isTouched: true,
                errors: [message],
                errorMap: { onSubmit: message },
            }));
            return;
        }

        if (!isPrompt) {
            navigate(-1);
            return;
        }

        try {
            await connectAccountMutation.mutateAsync(account);
        } catch (e) {
            // (The key was taken: it is not blamed. Said in the card; the prompt is not finished.)
            console.error("Login failed");
            console.error(e);
            return;
        }
        prompt.finished();
    };

    const form = useAppForm({
        defaultValues: {
            account: {
                account: "",
            },
            privateKey: "",
        },
        validators: {
            onChange: z.object({
                account: z.object({
                    account: zAccount.or(z.literal("")),
                }),
                privateKey: z.string(),
            }),
            onSubmit: z.object({
                account: z.object({
                    account: zAccount,
                }),
                privateKey: z.string().refine(
                    (val) => {
                        if (authService !== AuthServices.AUTH_SIG) return true;
                        return validateB64(val);
                    },
                    {
                        message:
                            authService === AuthServices.AUTH_SIG
                                ? "Private key must be a valid base64 string"
                                : "Invalid private key",
                    },
                ),
            }),
        },
        onSubmit: async (data) => {
            await handleImportAndLogin(
                data.value.account.account.trim(),
                data.value.privateKey,
            );
        },
    });

    const isSubmitting = useStore(form.store, (state) => state.isSubmitting);

    return (
        <>
            <form.AppForm>
                <form
                    id="import-account-form"
                    onSubmit={(e) => {
                        e.preventDefault();
                        form.handleSubmit();
                    }}
                >
                    <BrandedGlowingCard>
                        <CardContent className="flex flex-col">
                            <div className="mb-6 flex-1 space-y-2">
                                <CardTitle className="text-3xl font-normal">
                                    Sign in
                                </CardTitle>
                                <CardDescription>
                                    Use your {networkName} account
                                </CardDescription>
                            </div>
                            {connectAccountMutation.isError && (
                                <FailureNote
                                    sentence={NOT_SIGNED_IN}
                                    failure={connectAccountMutation.error}
                                />
                            )}
                            <div className="flex flex-1 flex-col gap-4">
                                <FieldAccountExisting
                                    form={form}
                                    fields="account"
                                    label="Account name"
                                    description={undefined}
                                    placeholder="Account name"
                                    disabled={isSubmitting}
                                    onValidate={(account) => {
                                        const authService =
                                            account?.authService;
                                        if (!authService) return;

                                        setAuthService(authService); // so that we know whether to render the private key field

                                        if (
                                            authService ===
                                            AuthServices.AUTH_ANY
                                        ) {
                                            // clear any validation errors on the hidden private key field so that the form can be submitted
                                            form.validateField(
                                                "privateKey",
                                                "change",
                                            );
                                        }
                                    }}
                                />
                                {authService === AuthServices.AUTH_SIG && (
                                    <form.AppField
                                        name="privateKey"
                                        children={(field) => {
                                            return (
                                                <field.TextField
                                                    type="password"
                                                    label="Private key"
                                                    placeholder="Private key"
                                                />
                                            );
                                        }}
                                    />
                                )}
                            </div>
                        </CardContent>
                        <CardFooter className="mt-4 flex flex-1 justify-between">
                            <CardAction>
                                {!isPrompt ? (
                                    <Button
                                        type="button"
                                        variant="link"
                                        onClick={() => navigate(-1)}
                                        className="px-0 focus-visible:underline focus-visible:underline-offset-4 focus-visible:ring-0"
                                    >
                                        Back
                                    </Button>
                                ) : canCreateQuery.isPending ? (
                                    <Skeleton className="h-5 w-28" />
                                ) : (
                                    <Button
                                        type="button"
                                        variant="link"
                                        onClick={() => {
                                            if (
                                                canCreateQuery.isError ||
                                                canCreateQuery.data ===
                                                    undefined
                                            ) {
                                                setShowCheckFailed(true);
                                            } else {
                                                onCanCreate(
                                                    canCreateQuery.data,
                                                );
                                            }
                                        }}
                                        disabled={isSubmitting}
                                        className="px-0 focus-visible:underline focus-visible:underline-offset-4 focus-visible:ring-0"
                                    >
                                        Create account
                                    </Button>
                                )}
                            </CardAction>
                            <CardAction>
                                <form.SubmitButton
                                    labels={["Import", "Importing..."]}
                                />
                            </CardAction>
                        </CardFooter>
                    </BrandedGlowingCard>
                </form>
            </form.AppForm>

            <Dialog
                open={showCannotCreate}
                onOpenChange={(open) => !open && setShowCannotCreate(false)}
            >
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Cannot create account</DialogTitle>
                    </DialogHeader>
                    <DialogDescription>
                        To create an account, you must either be logged in as an
                        existing account or have an active invite.
                    </DialogDescription>
                    <DialogFooter>
                        <DialogClose asChild>
                            <Button>Okay</Button>
                        </DialogClose>
                    </DialogFooter>
                </DialogContent>
            </Dialog>

            <Dialog
                open={showCheckFailed}
                onOpenChange={(open) => !open && setShowCheckFailed(false)}
            >
                <DialogContent
                    {...(checkFailedBecause
                        ? {}
                        : { "aria-describedby": undefined })}
                >
                    <DialogHeader>
                        <DialogTitle>{CHECK_FAILED}</DialogTitle>
                    </DialogHeader>
                    {checkFailedBecause && (
                        <DialogDescription className="break-words">
                            {checkFailedBecause}
                        </DialogDescription>
                    )}
                    <DialogFooter>
                        <DialogClose asChild>
                            <Button variant="outline">Close</Button>
                        </DialogClose>
                        <Button
                            onClick={() => void checkAgain()}
                            disabled={canCreateQuery.isFetching}
                        >
                            {canCreateQuery.isFetching
                                ? "Checking..."
                                : "Try again"}
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    );
};
