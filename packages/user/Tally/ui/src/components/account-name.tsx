import { Link } from "react-router-dom";

import { accountHref } from "@/lib/account-groups";

export function AccountName({ account }: { account: string }) {
    return (
        <Link
            to={accountHref(account)}
            className="text-foreground inline-block font-mono whitespace-nowrap underline underline-offset-2"
        >
            <bdi>@{account}</bdi>
        </Link>
    );
}
