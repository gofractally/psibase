import { useAccountGroups } from "@/hooks/use-account-groups";
import { useTallyContacts } from "@/hooks/use-tally-contacts";

/** Suggest familiar people, but always put the actual account name in the field. */
export function AccountSuggestions({ id }: { id: string }) {
    const { user, savings, loans } = useAccountGroups();
    const { contacts } = useTallyContacts("/accounts?view=all");
    const people = new Map<string, string>();
    for (const { account, nickname } of contacts) {
        people.set(account, nickname?.trim() || account);
    }
    for (const { counterparty } of [...savings, ...loans]) {
        if (!people.has(counterparty)) people.set(counterparty, counterparty);
    }
    if (user) people.delete(user);
    return (
        <datalist id={id}>
            {[...people].map(([account, name]) => (
                <option key={account} value={account} label={name} />
            ))}
        </datalist>
    );
}
