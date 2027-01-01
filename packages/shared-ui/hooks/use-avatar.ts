import { z } from "zod";

import { AvatarType, generateAvatar } from "@shared/lib/create-identicon";
import { pictureAddress } from "@shared/lib/pictures";

import { useChainId } from "./use-chain-id";

const defaultAvatar =
    "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cpath fill='%23888888' d='M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10s10-4.48 10-10S17.52 2 12 2zm0 18c-4.41 0-8-3.59-8-8s3.59-8 8-8s8 3.59 8 8s-3.59 8-8 8zm-1-4h2v2h-2zm0-10h2v8h-2z'/%3E%3C/svg%3E";

const Type = z.enum(["default", "generated", "uploaded"]);

export const AvatarState = z.object({
    avatarSrc: z.string(),
    type: Type,
});

/**
 * WHAT IS DRAWN FOR AN ACCOUNT. THE PICTURE IS DATA: NOBODY IS ASKED HERE
 * WHETHER AN ACCOUNT HAS ONE.
 *
 *   - `picture` handed in (the path of the account's picture on the profiles
 *     service's site, as Profiles' client plugin answers it in `picture`):
 *     that picture, at its address (`pictureAddress`, with `pictureBlock`).
 *     `fallbackSrc` is what to draw if the picture's file turns out not to
 *     be there.
 *   - none handed in, or an empty path (the account has no picture), or
 *     text that has no address (it is no path of a picture:
 *     `pictureAddress`, by the bound of lib/picture-path.ts): THE
 *     GENERATED PICTURE, `generateAvatar(chainId, account, type)`: a data
 *     address made in the page from the chain's id and the account's name.
 *     No request is made for the picture.
 *
 * A page that has an account's profile (from its own app's client plugin)
 * hands the two values in; a page that has none draws the generated picture.
 * There is no other road to a picture in here.
 *
 * THE CHAIN'S ID is `useChainId`'s: a GET of `/common/chainid` at this page's
 * own host, made while an account is given (react-query keeps it, and asks
 * again by its own rules, under one key for the page). Until it has
 * answered, an account with no picture handed in is `isLoading`.
 */
export const useAvatar = ({
    account,
    picture,
    pictureBlock,
    type = "identicon",
}: {
    account?: string | null;
    picture?: string;
    pictureBlock?: number;
    type?: AvatarType;
}) => {
    const { data: chainId } = useChainId({
        enabled: Boolean(account),
    });

    if (!account) {
        return {
            avatarSrc: defaultAvatar,
            fallbackSrc: defaultAvatar,
            type: "default",
            isLoading: false,
        };
    }

    const generated = chainId
        ? generateAvatar(chainId, account, type)
        : undefined;

    // (What was handed in and has no address is drawn as no picture.)
    const address = picture
        ? pictureAddress(picture, pictureBlock)
        : undefined;

    if (address !== undefined) {
        return {
            avatarSrc: address,
            fallbackSrc: generated ?? defaultAvatar,
            type: "uploaded",
            isLoading: false,
        };
    }

    if (!generated) {
        return {
            avatarSrc: defaultAvatar,
            fallbackSrc: defaultAvatar,
            type: "default",
            isLoading: true,
        };
    }

    return {
        avatarSrc: generated,
        fallbackSrc: generated,
        type: "generated",
        isLoading: false,
    };
};
