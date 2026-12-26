import { ArrowDownLeft, Receipt, Send } from "lucide-react";

import { Button } from "@shared/shadcn/ui/button";

export function AccountActions({
    onSend,
    onRequest,
    onRecord,
}: {
    onSend: () => void;
    onRequest: () => void;
    onRecord: () => void;
}) {
    return (
        <div className="grid grid-cols-3 gap-2 sm:flex sm:gap-3">
            <Button
                type="button"
                onClick={onSend}
                className="min-h-11 gap-1.5 px-2 sm:min-h-10 sm:px-6"
            >
                <Send /> Send
            </Button>
            <Button
                type="button"
                variant="outline"
                onClick={onRequest}
                className="min-h-11 gap-1.5 px-2 sm:min-h-10 sm:px-6"
            >
                <ArrowDownLeft /> Request
            </Button>
            <Button
                type="button"
                variant="outline"
                onClick={onRecord}
                className="min-h-11 gap-1.5 px-2 sm:min-h-10 sm:px-6"
            >
                <Receipt /> Record
            </Button>
        </div>
    );
}
