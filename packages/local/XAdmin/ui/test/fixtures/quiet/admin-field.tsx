// "Add node admin"'s field as the page makes it: in a form whose `admin` group has the one field `account`.
import { useAppForm } from "@shared/components/form/app-form";

import { FieldAccountQuiet } from "@/components/forms/field-account-quiet";
import { ADMIN_WORDS } from "@/lib/quiet";

export const AdminField = () => {
    const form = useAppForm({ defaultValues: { admin: { account: "" } } });
    return <FieldAccountQuiet form={form} fields="admin" label="Account name" words={ADMIN_WORDS} disabled={false} />;
};
