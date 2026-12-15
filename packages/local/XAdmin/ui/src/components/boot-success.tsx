import { TakeProducerAccount } from "@/components/take-producer-account";
import { useProducerStanding } from "@/hooks/use-producer-standing";
import { SIGNUP_TAB_PLACE, installedLine, nextSteps, takeLabel } from "@/lib/boot-end";
import { tabBootMark } from "@/lib/boot-mark";
import { CircleCheck } from "lucide-react";
import ConfettiExplosion from "react-confetti-explosion";
import { useNavigate } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

/** `installed`: the packages of the boot, every one of them installed (a boot is all of them or not finished: src/lib/boot-run.ts). */
export const BootSuccess = ({ installed = [] }: { installed?: string[] }) => {
    const navigate = useNavigate();
    // The chain this page just made starts with its producer account held by this node.
    const { producer, standing } = useProducerStanding();

    const next = nextSteps(producer);

    const leaveFor = (place: string) => {
        // (The person has been shown the boot's end: src/lib/boot-mark.ts.)
        tabBootMark().clear();
        navigate(place);
        window.location.reload(); // fixes issue where the dashboard branding is not updated
    };
    const onClickDashboard = () => leaveFor("/dashboard");

    return (
        <div className="flex h-full items-center">
            <Card className="mx-auto mt-4 w-[400px] max-w-full">
                <CardHeader>
                    <div className="relative mx-auto">
                        <CircleCheck className="h-12 w-12" />
                        <div className="absolute bottom-0 left-0 right-0 top-0 flex items-center justify-center">
                            <ConfettiExplosion />
                        </div>
                    </div>
                    <CardTitle>All done!</CardTitle>
                    <CardDescription>
                        The chain has been booted successfully
                    </CardDescription>
                    {installed.length > 0 && (
                        <div className="text-muted-foreground text-sm">
                            <span data-testid="boot-installed">
                                {installedLine(installed.length)}
                            </span>{" "}
                            <details
                                className="inline-block align-top"
                                data-testid="boot-installed-details"
                            >
                                <summary className="cursor-pointer underline">
                                    Details
                                </summary>
                                <p
                                    className="mt-1 break-words text-xs"
                                    data-testid="boot-installed-names"
                                >
                                    {installed.join(", ")}. More can be
                                    installed from the Packages page.
                                </p>
                            </details>
                        </div>
                    )}
                    {producer !== "" && (
                        <div
                            className="grid gap-1 pt-2 text-sm"
                            data-testid="boot-next"
                        >
                            <p className="font-medium">What comes next</p>
                            <ol className="list-decimal space-y-1 pl-5">
                                {next.steps.map((step) => (
                                    <li key={step}>{step}</li>
                                ))}
                            </ol>
                            <p
                                className="text-muted-foreground text-xs"
                                data-testid="boot-next-held"
                            >
                                {next.held}
                            </p>
                        </div>
                    )}
                </CardHeader>
                <CardFooter className="flex flex-col items-center gap-2">
                    <div className="flex w-full flex-wrap items-start justify-center gap-2">
                        <Button
                            variant="outline"
                            data-testid="boot-go-signup"
                            onClick={() => leaveFor(SIGNUP_TAB_PLACE)}
                        >
                            Go to Sign-up
                        </Button>
                        {producer !== "" && standing === "held" && (
                            <span
                                className="grid gap-1"
                                data-testid="boot-take-producer"
                            >
                                <TakeProducerAccount
                                    producer={producer}
                                    label={takeLabel(producer)}
                                />
                            </span>
                        )}
                    </div>
                    <Button asChild variant="link">
                        <a href={siblingUrl("")} onClick={() => tabBootMark().clear()}>
                            Home
                        </a>
                    </Button>
                    <Button variant="link" onClick={onClickDashboard}>
                        Admin Dashboard
                    </Button>
                </CardFooter>
            </Card>
        </div>
    );
};
