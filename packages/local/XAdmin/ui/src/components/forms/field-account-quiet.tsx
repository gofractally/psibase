// A FIELD FOR AN ACCOUNT THAT EXISTS AND IS NOBODY'S SIGN-IN (who to add as a node admin). The shared
// `FieldAccountExisting` is for sign-in fields: it gives its input a `name` with "account" in it, which a password
// manager reads. This one is the same field with the same checks (the form of an account's name as the field is
// left and at Add; that the account exists, a moment after the last key and at Add), made quiet by the library's
// words (common-lib `quiet-field.ts`), given last.
import { User, UserX } from "lucide-react";
import { useState } from "react";

import { Avatar } from "@shared/components/avatar";
import { withFieldGroup } from "@shared/components/form/app-form";
import { getAccount } from "@shared/lib/get-account";
import { zAccount } from "@shared/lib/schemas/account";

import { type FieldWords, quietProps } from "@/lib/quiet";

/** What is said of an account nobody has (the shared field's words). */
export const NO_SUCH_ACCOUNT = "Account does not exist";

/** What the mark beside the field shows: a lookup still to answer, or an account nobody has. */
export type Looked = { validating: boolean; missing?: boolean };
/** What a check is given of its field: the form's own parse of the value against a schema. */
type Parsing = { parseValueWithSchema: (schema: typeof zAccount) => unknown };

/** The field's checks, as the form takes them. `tell` is told what the mark beside the field is to show. */
export const existingAccountChecks = (tell: (looked: Looked) => void) => {
    const lookUp = async (value: string) => {
        const missing = !(await getAccount(value))?.accountNum;
        tell({ validating: false, missing });
        return missing;
    };
    return {
        onChange: () => tell({ validating: true }),
        onChangeAsyncDebounceMs: 500,
        onChangeAsync: async ({ value }: { value: string }) => void (await lookUp(value)),
        // The form of the name is checked as the field is left, unless it is empty; all of it at Add.
        onBlur: ({ value, fieldApi }: { value: string; fieldApi: Parsing }) => (value ? fieldApi.parseValueWithSchema(zAccount) : undefined),
        onSubmit: ({ fieldApi }: { fieldApi: Parsing }) => fieldApi.parseValueWithSchema(zAccount) || undefined,
        onSubmitAsync: async ({ value }: { value: string }) => ((await lookUp(value)) ? NO_SUCH_ACCOUNT : undefined),
    };
};

/**
 * Used as the shared field is: in a field group of the form whose one field is `account`.
 *
 * @param label - The label above the field
 * @param words - What the field says to a browser: an example, and an id if a label points at it
 * @param disabled - Whether the field is disabled
 */
export const FieldAccountQuiet = withFieldGroup({
    defaultValues: {
        account: "",
    },
    props: {
        label: undefined as string | undefined,
        words: { example: "alice" } as FieldWords,
        disabled: false,
    },
    render: function Render({ group, label, words, disabled }) {
        const [isValidating, setIsValidating] = useState(false);
        const [notFound, setNotFound] = useState(false);

        return (
            <group.AppField
                name="account"
                children={(field) => (
                    <field.TextField
                        disabled={disabled}
                        label={label}
                        startContent={
                            <div className="mx-1.5 flex h-5 w-5 items-center justify-center">
                                {isValidating ? (
                                    <User size={16} />
                                ) : field.state.value && notFound ? (
                                    <UserX
                                        size={16}
                                        className="text-destructive"
                                    />
                                ) : field.state.meta.isValid &&
                                  field.state.value ? (
                                    <Avatar
                                        account={field.state.value}
                                        className="h-5 w-5"
                                        alt=""
                                    />
                                ) : (
                                    <User size={16} />
                                )}
                            </div>
                        }
                        {...quietProps(words)}
                    />
                )}
                validators={existingAccountChecks(({ validating, missing }) => {
                    setIsValidating(validating);
                    if (missing !== undefined) setNotFound(missing);
                })}
            />
        );
    },
});
