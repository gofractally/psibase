import type { ComponentProps } from "react";

import { cn } from "@shared/lib/utils";
import { DialogContent as SharedDialogContent } from "@shared/shadcn/ui/dialog";

export {
    Dialog,
    DialogClose,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogOverlay,
    DialogPortal,
    DialogTitle,
    DialogTrigger,
} from "@shared/shadcn/ui/dialog";

/*
 * Centers the dialog in the *visible* part of the screen (see
 * `lib/visual-viewport.ts`) instead of the layout viewport, caps its height to
 * that area and lets it scroll. On iPhones this keeps the bottom of the dialog
 * reachable and out from under the keyboard.
 */
export const VIEWPORT_SAFE_DIALOG =
    "top-[calc(var(--vv-top,0px)_+_var(--vv-height,100dvh)_/_2)] max-h-[calc(var(--vv-height,100dvh)_-_2rem)] overflow-y-auto overscroll-contain";

export function DialogContent({
    className,
    ...props
}: ComponentProps<typeof SharedDialogContent>) {
    return (
        <SharedDialogContent
            className={cn(VIEWPORT_SAFE_DIALOG, className)}
            {...props}
        />
    );
}
