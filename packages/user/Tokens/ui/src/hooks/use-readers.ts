import { thisApp } from "@/lib/host";
import { useMutation } from "@tanstack/react-query";

import { account } from "@psibase/common-lib";

import { readersQuery } from "@/generated/readers.pql";
import { readersOf } from "@/lib/readers";

import { useLiveQuery } from "./use-live-query";

/** The wallet's own app: this page's host names it. */
const wallet = () => thisApp();

/**
 * THE READ GRANT (`../../../APP-READ-GRANT.md`): kept by the wallet's
 * client plugin on this device, for this account. A live query, open
 * while the page that shows it is: the plugin answers it again when the
 * user decided about an app, here or where the app asked.
 */
export const useReaders = (user: string) =>
    useLiveQuery("readers", readersQuery, user !== "" ? {} : undefined, user, (data) =>
        data.readers ? readersOf(data.readers) : undefined,
    );

/**
 * Takes an app's grant back (or forgets a refusal): the app reads nothing
 * more, and if it asks again the user is asked again.
 */
export const useForgetReader = (user: string) =>
    useMutation({
        mutationFn: (app: string) =>
            account.callAs(user, wallet(), "forget_reader", { app }),
    });
