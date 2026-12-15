import { TakeProducerAccount } from "@/components/take-producer-account";
import { useProducerStanding } from "@/hooks/use-producer-standing";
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

    const onClickDashboard = () => {
        // (The person has been shown the boot's end: src/lib/boot-mark.ts.)
        tabBootMark().clear();
        navigate("/dashboard");
        window.location.reload(); // fixes issue where the dashboard branding is not updated
    };

    return (
        <div className="flex h-full items-center">
            <Card className="mx-auto mt-4 w-[350px]">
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
                        <CardDescription data-testid="boot-installed">
                            Installed, all {installed.length} packages:{" "}
                            {installed.join(", ")}. None failed and none
                            was skipped. More can be installed from the
                            Packages page.
                        </CardDescription>
                    )}
                </CardHeader>
                <CardFooter className="flex flex-col items-center gap-2">
                    {producer !== "" && standing === "held" && (
                        <div className="grid gap-1 text-center" data-testid="boot-take-producer">
                            <TakeProducerAccount producer={producer} />
                            <p className="text-muted-foreground text-xs" data-testid="boot-take-order">
                                First open sign-up, pay the sign-up
                                account and pay the miner&apos;s pot
                                under Setup, Sign-up: this page can do
                                those only before the hand-over.
                                Afterwards you send them from your
                                Wallet as {producer}.
                            </p>
                        </div>
                    )}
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
