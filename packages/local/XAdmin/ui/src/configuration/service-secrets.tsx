// SERVICE SECRETS: what a service of this node must present to somebody
// else (a sign-in provider's client secret), kept in the node's vault
// (rust/node/psinode/VAULT.md). A list of names, each set or not; Set and
// Remove, each one touch of the admin's that the node's vault itself
// checks (src/lib/vault-admin.ts): their passkey or, on a node whose admin
// is a secret key, the key, asked for at each one
// (src/admin-login/use-vault-touch.ts). A value is typed, sent once, and
// never shown again: the node tells the page names only.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@shared/shadcn/ui/table";

import { useVaultTouch } from "../admin-login/use-vault-touch";
import { wasCancelled } from "../lib/admin-login";
import { signupAdmin } from "../lib/signup-admin";
import { vaultAdmin } from "../lib/vault-admin";

const vault = vaultAdmin();
const signup = signupAdmin();

export const vaultContentsKey = ["vault", "contents"] as const;
export const signupConfigKey = ["x-signup", "config"] as const;
export const signupSecretsKey = ["x-signup", "secrets"] as const;

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

type Editing = { label: string; fixed: boolean } | undefined;

export const ServiceSecretsContent = () => {
    const client = useQueryClient();
    // How a change is proven on this node: the admin's passkey, or the box that asks for the admin's secret key.
    const vaultTouch = useVaultTouch();
    const { data: contents, error } = useQuery({
        queryKey: vaultContentsKey,
        queryFn: () => vault.contents(),
    });
    // The names a service of this node looks for: the sign-up service's,
    // one for each provider it is set up with. (Nothing, where the
    // service is not installed or does not answer.)
    const { data: expected } = useQuery({
        queryKey: signupSecretsKey,
        queryFn: () => signup.secrets().catch(() => null),
    });

    const [editing, setEditing] = useState<Editing>();
    const [label, setLabel] = useState("");
    const [value, setValue] = useState("");
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");

    const names = [
        ...new Set([
            ...(expected?.secrets.map((s) => s.label) ?? []),
            ...(contents?.secrets ?? []),
        ]),
    ].sort();
    const isSet = (name: string) => contents?.secrets.includes(name) ?? false;
    const touchNote = contents?.development
        ? vaultTouch.byKey
            ? "This is a test node: no secret key is asked for."
            : "This is a test node: no passkey is asked for."
        : vaultTouch.words.before;

    const close = () => {
        setEditing(undefined);
        setLabel("");
        setValue("");
    };
    const act = async (
        method: "set-secret" | "remove-secret",
        name: string,
        secret?: string,
    ) => {
        if (!contents) return;
        setBusy(true);
        setSaid("");
        try {
            const now = await vault.change(method, name, {
                ...vaultTouch.how,
                development: contents.development,
                value: secret,
            });
            client.setQueryData(vaultContentsKey, now);
            void client.invalidateQueries({ queryKey: signupSecretsKey });
            setSaid(
                method === "set-secret"
                    ? `${name} is set.`
                    : `${name} is removed.`,
            );
            close();
        } catch (e) {
            setSaid(wasCancelled(e) ? vaultTouch.words.notGiven : words(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <div data-testid="service-secrets">
            <Dialog
                open={editing !== undefined}
                onOpenChange={(open) => {
                    if (!open) close();
                }}
            >
                <DialogContent>
                    <form
                        onSubmit={(e) => {
                            e.preventDefault();
                            // (Submit events pass through the portal into the Setup form.)
                            e.stopPropagation();
                            void act("set-secret", label.trim(), value);
                        }}
                    >
                        <DialogHeader>
                            <DialogTitle>Set a secret</DialogTitle>
                        </DialogHeader>
                        <div className="grid gap-4 py-4">
                            <div className="grid gap-1.5">
                                <Label htmlFor="secret-name">Name</Label>
                                <Input
                                    id="secret-name"
                                    data-testid="secret-name"
                                    value={label}
                                    readOnly={editing?.fixed}
                                    placeholder="x-signup.github"
                                    autoComplete="off"
                                    onChange={(e) => setLabel(e.target.value)}
                                />
                                <p className="text-muted-foreground text-xs">
                                    The service&apos;s account, a dot, and
                                    the name the service looks for.
                                </p>
                            </div>
                            <div className="grid gap-1.5">
                                <Label htmlFor="secret-value">Secret</Label>
                                <Input
                                    id="secret-value"
                                    data-testid="secret-value"
                                    type="password"
                                    value={value}
                                    autoComplete="off"
                                    onChange={(e) => setValue(e.target.value)}
                                />
                                <p className="text-muted-foreground text-xs">
                                    It is kept in the node&apos;s vault and
                                    is not shown again. {touchNote}
                                </p>
                            </div>
                        </div>
                        <DialogFooter>
                            <Button
                                type="submit"
                                data-testid="secret-save"
                                disabled={busy || !label.trim() || !value}
                            >
                                {busy ? "Saving" : "Save"}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <div className="flex items-center justify-between py-2">
                <div>
                    <h3 className="text-lg font-semibold tracking-tight">
                        Service secrets
                    </h3>
                    <p className="text-muted-foreground text-sm">
                        What a service of this node presents to somebody
                        else, such as a sign-in provider&apos;s client
                        secret. Kept in the node&apos;s vault; a value is
                        never shown again.
                    </p>
                </div>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    data-testid="secret-add"
                    disabled={!contents}
                    onClick={() => setEditing({ label: "", fixed: false })}
                >
                    Set a secret
                </Button>
            </div>
            {error ? (
                <p className="text-muted-foreground text-sm">{words(error)}</p>
            ) : names.length === 0 ? (
                <p className="text-muted-foreground text-sm">
                    No service of this node asks for a secret, and none is
                    set.
                </p>
            ) : (
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Name</TableHead>
                            <TableHead>State</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {names.map((name) => (
                            <TableRow key={name} data-testid={`secret-${name}`}>
                                <TableCell className="font-mono">
                                    {name}
                                </TableCell>
                                <TableCell data-testid={`secret-state-${name}`}>
                                    {isSet(name) ? "Set" : "Not set"}
                                </TableCell>
                                <TableCell className="space-x-2 text-right">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        disabled={busy}
                                        onClick={() => {
                                            setLabel(name);
                                            setEditing({
                                                label: name,
                                                fixed: true,
                                            });
                                        }}
                                    >
                                        {isSet(name) ? "Replace" : "Set"}
                                    </Button>
                                    {isSet(name) && (
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            disabled={busy}
                                            data-testid={`secret-remove-${name}`}
                                            onClick={() =>
                                                void act("remove-secret", name)
                                            }
                                        >
                                            Remove
                                        </Button>
                                    )}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            )}
            {said && (
                <p className="mt-3 text-sm" data-testid="secret-said">
                    {said}
                </p>
            )}
        </div>
    );
};
