import { Package, X } from "lucide-react";
import { useState } from "react";

import { PackageItem } from "@/components/package-item";

import { useInstallPackages } from "@/hooks/use-install-packages";
import { usePackages } from "@/hooks/use-packages";
import { useSelectedPackages } from "@/hooks/use-selected-packages";
import { useSetAccountSources } from "@/hooks/use-set-sources";
import { useSources } from "@/hooks/use-sources";

import { useAppForm } from "@shared/components/form/app-form";
import { PageContainer } from "@shared/components/page-container";
import { zAccount } from "@shared/lib/schemas/account";
import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

export const Packages = () => {
    const { data, isLoading } = usePackages();

    const { mutateAsync: installPackages, isPending } = useInstallPackages();
    const { mutateAsync: setAccountSources } = useSetAccountSources();

    const { data: sources } = useSources();
    const [showModal, setShowModal] = useState(false);

    const {
        selectedIds,
        selectedPackageNames,
        requestedPackageNames,
        onSelect,
        clear,
        resolvingId,
    } = useSelectedPackages(data);

    const onInstall = async () => {
        await installPackages(requestedPackageNames);
        clear();
    };

    const form = useAppForm({
        defaultValues: {
            accounts:
                sources?.map((source) => source.account!) || ([] as string[]),
        },
        onSubmit: async (data) => {
            await setAccountSources([
                zAccount.array().parse(data.value.accounts),
            ]);
            clear();
        },
    });

    return (
        <PageContainer className="space-y-6">
            <div className="flex flex-col gap-3">
                <div className="flex justify-between">
                    <div>
                        <h2 className="text-lg font-medium">Packages</h2>
                        <p className="text-muted-foreground text-sm">
                            Upload and deploy packages
                        </p>
                    </div>
                    <div className="flex items-center">
                        <Dialog
                            open={showModal}
                            onOpenChange={(showModal) => {
                                if (!showModal) {
                                    setShowModal(false);
                                }
                            }}
                        >
                            <div className="flex gap-3">
                                <Button
                                    variant="outline"
                                    size="icon"
                                    onClick={() => setShowModal(true)}
                                >
                                    <Package />
                                </Button>
                                <Button
                                    onClick={() => onInstall()}
                                    disabled={
                                        isPending ||
                                        Boolean(resolvingId) ||
                                        selectedPackageNames.length == 0
                                    }
                                >
                                    Install {selectedPackageNames.length}{" "}
                                    packages
                                </Button>
                            </div>
                            <DialogContent>
                                <DialogHeader>
                                    <DialogTitle>Sources</DialogTitle>
                                    <DialogDescription>
                                        Enter account sources to fetch packages
                                        from.
                                    </DialogDescription>
                                    <form
                                        className="py-2"
                                        onSubmit={(e) => {
                                            e.preventDefault();
                                            void form.handleSubmit();
                                        }}
                                    >
                                        <form.AppField
                                            name="accounts"
                                            mode="array"
                                        >
                                            {(field) => {
                                                return (
                                                    <div className="flex flex-col gap-2 ">
                                                        {field.state.value.map(
                                                            (_, i) => (
                                                                <form.AppField
                                                                    key={i}
                                                                    name={`accounts[${i}]`}
                                                                >
                                                                    {(
                                                                        subField,
                                                                    ) => {
                                                                        return (
                                                                            <div className="flex w-full items-center gap-2">
                                                                                <subField.TextField />

                                                                                <Button
                                                                                    type="button"
                                                                                    variant={
                                                                                        "outline"
                                                                                    }
                                                                                    onClick={(
                                                                                        e,
                                                                                    ) => {
                                                                                        e.preventDefault();
                                                                                        field.removeValue(
                                                                                            i,
                                                                                        );
                                                                                    }}
                                                                                >
                                                                                    <X />
                                                                                </Button>
                                                                            </div>
                                                                        );
                                                                    }}
                                                                </form.AppField>
                                                            ),
                                                        )}
                                                    </div>
                                                );
                                            }}
                                        </form.AppField>

                                        <div className="flex justify-between py-2">
                                            <Button
                                                variant="outline"
                                                onClick={(e) => {
                                                    e.preventDefault();
                                                    form.setFieldValue(
                                                        "accounts",
                                                        (accounts) => [
                                                            ...accounts,
                                                            "",
                                                        ],
                                                    );
                                                }}
                                            >
                                                New source
                                            </Button>
                                            <div className="flex gap-2">
                                                <form.AppForm>
                                                    <form.SubmitButton
                                                        labels={[
                                                            "Save",
                                                            "Saving",
                                                        ]}
                                                    />
                                                </form.AppForm>
                                            </div>
                                        </div>
                                    </form>
                                </DialogHeader>
                            </DialogContent>
                        </Dialog>
                    </div>
                </div>
                <div>
                    <div className="flex flex-col gap-2">
                        {data.map((pack) => (
                            <PackageItem
                                pack={pack}
                                isSelected={!!selectedIds[pack.id]}
                                onClick={(id) => {
                                    onSelect(id);
                                }}
                                key={pack.id}
                                isLoading={isLoading && selectedIds[pack.id]}
                                isMutating={
                                    (isPending && selectedIds[pack.id]) ||
                                    resolvingId === pack.id
                                }
                            />
                        ))}
                    </div>
                    {data.some(
                        (pack) =>
                            pack.status === "UpdateAvailable" && pack.changed,
                    ) && (
                        <p className="text-muted-foreground mt-2 text-sm">
                            Some installed packages have changed since they
                            were installed.
                        </p>
                    )}
                </div>
            </div>
        </PageContainer>
    );
};
