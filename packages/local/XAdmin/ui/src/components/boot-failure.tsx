import { CircleAlert, CircleCheck, CircleDashed, CircleX } from "lucide-react";

import { type BootView, type StepStatus } from "@/lib/boot-run";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

const said: Record<StepStatus, string> = {
    done: "installed",
    failed: "failed",
    running: "in progress",
    waiting: "waiting",
};

const Mark = ({ status }: { status: StepStatus }) =>
    status === "done" ? (
        <CircleCheck className="h-4 w-4 shrink-0" />
    ) : status === "failed" ? (
        <CircleX className="text-destructive h-4 w-4 shrink-0" />
    ) : (
        <CircleDashed className="text-muted-foreground h-4 w-4 shrink-0" />
    );

interface Props {
    /** The step that failed. */
    step: string;
    /** The node's own words, or what happened in plain words. */
    words: string;
    /** The actions on the way to the failure, where the node gave them. */
    lines?: string[];
    /** Every step and where it stands; none before the first push. */
    steps?: BootView["steps"];
    /** What the state of the chain is, and what "Try again" does. */
    note: string;
    /** The chain refused the boot's own last step: this boot cannot finish, and the note says to start over. */
    cannotFinish?: boolean;
    onTryAgain: () => void;
}

/**
 * A step of the boot failed (src/lib/boot-run.ts): which, the words, where
 * every step stands, and "Try again". Never a screen with nothing to press.
 */
export const BootFailure = ({ step, words, lines, steps, note, cannotFinish, onTryAgain }: Props) => (
    <div className="flex h-full items-center">
        <Card className="mx-auto mt-4 w-full max-w-xl" data-testid="boot-failure" data-cannot-finish={cannotFinish ? "true" : undefined}>
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    <CircleAlert className="text-destructive h-5 w-5" />
                    <span data-testid="boot-failure-step">{step} failed</span>
                </CardTitle>
                <CardDescription
                    className="text-destructive whitespace-pre-wrap break-words"
                    role="alert"
                    data-testid="boot-failure-words"
                >
                    {words}
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                {lines && lines.length > 1 && (
                    <pre className="text-muted-foreground whitespace-pre-wrap break-words text-xs">
                        {lines.slice(0, -1).join("\n")}
                    </pre>
                )}
                <p className="text-sm" data-testid="boot-failure-note">
                    {note}
                </p>
                {steps && (
                    <ul className="max-h-64 space-y-1 overflow-y-auto text-sm" data-testid="boot-steps">
                        {steps.map(({ label, status }, at) => (
                            <li key={at} className="flex items-center gap-2" data-status={status}>
                                <Mark status={status} />
                                <span className="flex-1">{label}</span>
                                <span className="text-muted-foreground text-xs">{said[status]}</span>
                            </li>
                        ))}
                    </ul>
                )}
            </CardContent>
            <CardFooter>
                {/* (Where the boot cannot finish, sending the step again is not the way on: it is offered, and not as the thing to do.) */}
                <Button onClick={onTryAgain} variant={cannotFinish ? "outline" : "default"} data-testid="boot-try-again">
                    {cannotFinish ? "Send it again anyway" : "Try again"}
                </Button>
            </CardFooter>
        </Card>
    </div>
);
