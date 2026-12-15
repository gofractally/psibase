// WHILE THE PRODUCER'S ACCOUNT IS HELD BY THIS NODE, the admin pages say so in one banner with the one button that
// takes it (the boot's end offers the same, and "Later" comes here).
import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

import { useProducerStanding } from "../hooks/use-producer-standing";
import { heldSentence, takeLabel } from "../lib/boot-end";
import { TakeProducerAccount } from "./take-producer-account";

export const ProducerTakeBanner = () => {
    const { producer, standing } = useProducerStanding();
    if (producer === "" || standing !== "held") return null;
    return (
        <Alert data-testid="producer-take-banner">
            <AlertTitle>{heldSentence(producer)}</AlertTitle>
            <AlertDescription>
                <TakeProducerAccount producer={producer} size="sm" label={takeLabel(producer)} />
            </AlertDescription>
        </Alert>
    );
};
