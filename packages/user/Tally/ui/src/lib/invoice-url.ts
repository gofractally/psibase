import type { PayRequest } from "@/lib/graphql";

export function parseInvoiceId(value?: string): number | null {
    if (!value || !/^[1-9]\d{0,9}$/.test(value)) return null;
    const id = Number(value);
    return id <= 0xffffffff ? id : null;
}

export function invoicePayPath(id: number): string {
    return `/pay/${id}`;
}

export function invoicePayUrl(r: PayRequest): string {
    return new URL(invoicePayPath(r.id), window.location.origin).href;
}
