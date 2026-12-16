// A FIELD FOR AN ACCOUNT THAT EXISTS AND IS NOBODY'S SIGN-IN (who the billing fees are paid to). The shared
// `FieldAccountExisting` is for sign-in fields: it gives its input a `name` with "account" in it, which a password
// manager reads. This one is the same field with the same checks (the form of an account's name as the field is
// left and at Save; that the account exists, a moment after the last key and at Save), made quiet by the library's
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

/** Whether nobody has the account `value`. */
const missing = async (value: string) => !(await getAccount(value))?.accountNum;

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
                validators={{
                    onChange: () => setIsValidating(true),
                    onChangeAsyncDebounceMs: 500,
                    onChangeAsync: async ({ value }) => {
                        const isMissing = await missing(value);
                        setIsValidating(false);
                        setNotFound(isMissing);
                    },
                    // The form of the name is checked as the field is left, unless it is empty; all of it at Save.
                    onBlur: ({ value, fieldApi }) => {
                        if (!value) return undefined;
                        return fieldApi.parseValueWithSchema(zAccount);
                    },
                    onSubmit: ({ fieldApi }) => {
                        const errors = fieldApi.parseValueWithSchema(zAccount);
                        if (errors) return errors;
                    },
                    onSubmitAsync: async ({ value }) => {
                        const isMissing = await missing(value);
                        setIsValidating(false);
                        setNotFound(isMissing);
                        if (isMissing) return NO_SUCH_ACCOUNT;
                    },
                }}
            />
        );
    },
});
