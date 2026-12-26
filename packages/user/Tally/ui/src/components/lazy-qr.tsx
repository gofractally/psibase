import { lazy, Suspense, type ComponentProps } from "react";

// The QR encoder is only needed once a QR dialog opens, so it is its own
// chunk instead of part of the first load.
const QRCodeSVGLazy = lazy(() =>
    import("qrcode.react").then((m) => ({ default: m.QRCodeSVG })),
);

export function QRCodeSVG(props: ComponentProps<typeof QRCodeSVGLazy>) {
    const size = typeof props.size === "number" ? props.size : 128;
    return (
        <Suspense
            fallback={
                <div
                    aria-hidden
                    style={{ width: size, height: size }}
                    className="bg-muted animate-pulse rounded"
                />
            }
        >
            <QRCodeSVGLazy {...props} />
        </Suspense>
    );
}
