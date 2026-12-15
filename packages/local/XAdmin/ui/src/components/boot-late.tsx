import { CircleCheck, CircleDashed, Hourglass } from "lucide-react";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

import { type BootView } from "@/lib/boot-run";

interface Props {
    /** The step that is waited for. */
    step: string;
    /** What is waited for and since when, and what the node says. */
    words: string;
    steps: BootView["steps"];
    /** In place of the words about the tab and sending again: what the page said when this step was refused before. */
    note?: string;
    onTryAgain: () => void;
}

/**
 * A step of the boot has not been answered for a while, and the node does
 * not have its transaction (src/lib/boot-run.ts): which step, the words,
 * where every step stands, and "Send it again". The run is still waiting:
 * an answer that comes is taken, and this screen goes.
 */
export const BootLate = ({ step, words, steps, note, onTryAgain }: Props) => (
    <div className="flex h-full items-center">
        <Card className="mx-auto mt-4 w-full max-w-xl" data-testid="boot-late" data-cannot-finish={note ? "true" : undefined}>
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    <Hourglass className="h-5 w-5" />
                    <span data-testid="boot-late-step">
                        Still waiting: {step}
                    </span>
                </CardTitle>
                <CardDescription
                    className="whitespace-pre-wrap break-words"
                    role="status"
                    data-testid="boot-late-words"
                >
                    {words}
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                {note ? (
                    <p className="text-sm" data-testid="boot-late-note">
                        {note}
                    </p>
                ) : (
                    <p className="text-sm">
                        Keep this tab open and do not reload it: the boot&apos;s
                        transactions exist only in it. If the connection to the
                        node was lost, sending this step again is safe: a step
                        is never applied twice.
                    </p>
                )}
                <ul
                    className="max-h-64 space-y-1 overflow-y-auto text-sm"
                    data-testid="boot-steps"
                >
                    {steps.map(({ label, status }, at) => (
                        <li
                            key={at}
                            className="flex items-center gap-2"
                            data-status={status}
                        >
                            {status === "done" ? (
                                <CircleCheck className="h-4 w-4 shrink-0" />
                            ) : (
                                <CircleDashed className="text-muted-foreground h-4 w-4 shrink-0" />
                            )}
                            <span className="flex-1">{label}</span>
                        </li>
                    ))}
                </ul>
            </CardContent>
            <CardFooter>
                <Button onClick={onTryAgain} data-testid="boot-late-again">
                    Send it again
                </Button>
            </CardFooter>
        </Card>
    </div>
);
