import type { ReactNode } from "react";

import {
    TextInput,
    type TextInputProps,
} from "@shared/components/form/internal/text-input";
import { cn } from "@shared/lib/utils";
import { Label } from "@shared/shadcn/ui/label";

import { useFieldContext } from "../app-form";
import { FieldErrors } from "./field-errors";

type TextFieldProps = Omit<
    TextInputProps,
    "value" | "name" | "onChange" | "onBlur" | "aria-invalid" | "ariaInvalid"
> & {
    label?: string;
    rightLabel?: ReactNode;
    description?: string;
    startContent?: React.ReactNode;
    endContent?: React.ReactNode;
};

export const TextField = ({
    label,
    description,
    rightLabel,
    startContent,
    endContent,
    ...props
}: TextFieldProps) => {
    const field = useFieldContext<string>();

    const isError = field.state.meta.errors.length > 0;
    // const isBlurred = field.state.meta.isBlurred;
    const isTouched = field.state.meta.isTouched;

    return (
        <div className="flex flex-col gap-2">
            {/* (No label given: no label element and no row for one, so nothing empty stands above the field.) */}
            {(label || rightLabel) && (
                <div className="flex items-center justify-between">
                    {label ? (
                        <Label
                            className={cn(
                                isError && isTouched && "text-destructive",
                            )}
                        >
                            {label}
                        </Label>
                    ) : (
                        <span />
                    )}
                    {rightLabel}
                </div>
            )}
            <TextInput
                startContent={startContent}
                endContent={endContent}
                value={field.state.value}
                name={field.name}
                onChange={(e) => {
                    field.handleChange(e.target.value);
                }}
                onBlur={field.handleBlur}
                aria-invalid={isError && isTouched}
                {...props}
            />
            {description && (
                <p className="text-muted-foreground text-sm">{description}</p>
            )}
            <FieldErrors meta={field.state.meta} />
        </div>
    );
};
