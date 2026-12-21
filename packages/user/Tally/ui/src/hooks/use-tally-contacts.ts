import { useCallback, useMemo } from "react";

import {
    contactNickname,
    displayAccount,
    isSavedContact,
} from "@/lib/contacts";

import { useContacts } from "@shared/hooks/use-contacts";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { useHasProfilesReadPermission } from "@shared/hooks/use-has-profiles-read-permission";
import { profiles } from "@shared/lib/plugins";
import { type PluginCall } from "@shared/lib/plugins/lib/call-plugin-function";

/** Profiles owns this. Tally has no contacts plugin, so the hosting-app default fails. */
export const profilesReadPermission = profiles.api
    .hasReadPermission as PluginCall<[], boolean>;
export const profilesContactsGet = profiles.contacts.get;

export function useTallyContacts(returnPath: string) {
    const { data: user } = useCurrentUser();
    const permission = useHasProfilesReadPermission({
        enabled: !!user,
        call: profilesReadPermission,
    });
    const hasReadPermission = !!permission.data;
    const contactsQuery = useContacts(
        user,
        {
            enabled: !!user && !!hasReadPermission,
            call: profilesContactsGet,
        },
        { enabled: true, returnPath },
    );
    const contacts = useMemo(
        () => (hasReadPermission && contactsQuery.data) || [],
        [hasReadPermission, contactsQuery.data],
    );

    const label = useCallback(
        (account: string) => displayAccount(contacts, account),
        [contacts],
    );
    const nicknameOf = useCallback(
        (account: string) => contactNickname(contacts, account),
        [contacts],
    );
    const isContact = useCallback(
        (account: string) => isSavedContact(contacts, account),
        [contacts],
    );

    // Only a user gesture should trigger the Profiles permission prompt.
    const requestAccess = async () => {
        const result = await contactsQuery.refetch();
        if (result.isSuccess) await permission.refetch();
    };

    return {
        user,
        requestAccess,
        requesting: permission.isPending || contactsQuery.isFetching,
        contacts,
        hasReadPermission,
        isLoading:
            !!user &&
            (permission.isPending ||
                (hasReadPermission && contactsQuery.isLoading)),
        isError: permission.isError || contactsQuery.isError,
        retry: () => {
            if (permission.isError) void permission.refetch();
            else void requestAccess();
        },
        label,
        nicknameOf,
        isContact,
    };
}
