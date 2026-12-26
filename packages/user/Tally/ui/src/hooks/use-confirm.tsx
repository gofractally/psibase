import { useCallback, useRef, useState } from "react";

import { VIEWPORT_SAFE_DIALOG } from "@/components/ui/dialog";
import { cn } from "@shared/lib/utils";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@shared/shadcn/ui/alert-dialog";
import { buttonVariants } from "@shared/shadcn/ui/button";

export type ConfirmOptions = {
    title: string;
    description: string;
    /** Defaults to "Continue". */
    confirmLabel?: string;
    /** Defaults to "Keep". */
    cancelLabel?: string;
    /** Red button, for something that cannot be taken back. */
    destructive?: boolean;
};

/**
 * Ask before a destructive action, the same way everywhere.
 *
 * ```tsx
 * const { confirm, confirmDialog } = useConfirm();
 * if (await confirm({ title, description, destructive: true })) run();
 * // ...and render {confirmDialog} once.
 * ```
 */
export function useConfirm() {
    const [options, setOptions] = useState<ConfirmOptions | null>(null);
    const resolver = useRef<((ok: boolean) => void) | null>(null);

    const settle = useCallback((ok: boolean) => {
        resolver.current?.(ok);
        resolver.current = null;
        setOptions(null);
    }, []);

    const confirm = useCallback(
        (next: ConfirmOptions) =>
            new Promise<boolean>((resolve) => {
                // A second question while one is open cancels the first.
                resolver.current?.(false);
                resolver.current = resolve;
                setOptions(next);
            }),
        [],
    );

    const confirmDialog = (
        <AlertDialog
            open={options !== null}
            onOpenChange={(open) => {
                if (!open) settle(false);
            }}
        >
            <AlertDialogContent className={VIEWPORT_SAFE_DIALOG}>
                <AlertDialogHeader>
                    <AlertDialogTitle>{options?.title}</AlertDialogTitle>
                    <AlertDialogDescription>
                        {options?.description}
                    </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>
                        {options?.cancelLabel ?? "Keep"}
                    </AlertDialogCancel>
                    <AlertDialogAction
                        className={cn(
                            options?.destructive &&
                                buttonVariants({ variant: "destructive" }),
                        )}
                        onClick={() => settle(true)}
                    >
                        {options?.confirmLabel ?? "Continue"}
                    </AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );

    return { confirm, confirmDialog };
}
