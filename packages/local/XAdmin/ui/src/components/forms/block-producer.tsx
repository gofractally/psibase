import { UseFormReturn } from "react-hook-form";
import { z } from "zod";

import { type BlockProducerSchema } from "@/pages/create-page";

import {
    Form,
    FormControl,
    FormDescription,
    FormField,
    FormItem,
    FormMessage,
} from "@shared/shadcn/ui/form";
import { Input } from "@shared/shadcn/ui/input";

import { NEW_PRODUCER_WORDS, leaveField, quietProps } from "@/lib/quiet";

interface Props {
    form: UseFormReturn<z.infer<typeof BlockProducerSchema>>;
    next: () => Promise<void>;
}

export const BlockProducerForm = ({ form, next }: Props) => (
    <Form {...form}>
        <form
            className="space-y-6"
            onSubmit={form.handleSubmit(() => {
                // (The next step takes this one's place: the field is left first.)
                leaveField();
                return next();
            })}
        >
            <FormField
                control={form.control}
                name="name"
                render={({ field }) => (
                    <FormItem>
                        {/* (What the person is told is ABOVE the field: a list a browser draws under a field then
                            covers nothing they have to read.) */}
                        <FormDescription>
                            Block producer name. Must be a valid psibase
                            account name.
                        </FormDescription>
                        <FormControl>
                            {/* (A name being made, not a sign-in: no `name`, an example as the placeholder, the
                                password managers' opt-outs. Given last.) */}
                            <Input
                                {...field}
                                data-testid="create-producer"
                                {...quietProps(NEW_PRODUCER_WORDS)}
                            />
                        </FormControl>
                        <FormMessage />
                    </FormItem>
                )}
            />
        </form>
    </Form>
);
