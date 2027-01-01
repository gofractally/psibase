import { useState } from "react";

import { useAvatar } from "@shared/hooks/use-avatar";
import { AvatarType } from "@shared/lib/create-identicon";
import { cn } from "@shared/lib/utils";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

interface Props extends React.ComponentProps<"img"> {
    account: string | null;
    type?: AvatarType;
    /**
     * The account's picture, HANDED IN by a page that has the account's
     * profile: its path on the profiles service's site (Profiles' client
     * plugin, `picture`). Empty, not given, or text that is no path of a
     * picture: the generated picture.
     */
    picture?: string;
    /**
     * The block in which that picture was last seen to change
     * (`pictureBlock`); 0 or not given: not seen to change.
     */
    pictureBlock?: number;
}

/**
 * An account's picture: the one handed in, else the generated one
 * (../hooks/use-avatar.ts). It asks nobody whether the account has a
 * picture.
 */
export const Avatar = ({
    account,
    type,
    picture,
    pictureBlock,
    onError,
    ...props
}: Props) => {
    const { avatarSrc, fallbackSrc, isLoading } = useAvatar({
        account,
        picture,
        pictureBlock,
        type,
    });
    // THE PICTURE'S FILE WAS NOT THERE AFTER ALL (removed since the page was
    // handed its path): the ADDRESS that failed is kept, and the generated
    // picture is drawn in its place. While this component stands, that
    // address is not drawn again; another one (the picture changed: another
    // block) is.
    const [failed, setFailed] = useState<string>();

    if (isLoading) {
        return (
            <Skeleton className={cn("size-6 rounded-full", props.className)} />
        );
    }

    const src = avatarSrc === failed ? fallbackSrc : avatarSrc;

    return (
        <img
            src={src}
            {...props}
            onError={(event) => {
                if (src !== fallbackSrc) setFailed(src);
                onError?.(event);
            }}
            className={cn(
                "aspect-square rounded-full border-2 border-white object-cover shadow-sm dark:border-slate-700",
                props.className,
            )}
        />
    );
};
