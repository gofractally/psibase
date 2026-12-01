import qrcode from "qrcode-generator";
import { useMemo } from "react";

/**
 * A QR code as one SVG path. Always dark on white with a quiet zone, in
 * both themes: scanners expect it, and a dark-theme inversion fails on many.
 */
export const QrCode = ({
    value,
    label,
    className,
}: {
    value: string;
    /** What the code holds, for someone who cannot see it. */
    label: string;
    className?: string;
}) => {
    const { path, size } = useMemo(() => {
        // Type 0 picks the smallest version that fits; M recovers 15% damage.
        const qr = qrcode(0, "M");
        qr.addData(value, "Byte");
        qr.make();
        const n = qr.getModuleCount();
        const quiet = 3;
        let d = "";
        for (let r = 0; r < n; r++)
            for (let c = 0; c < n; c++)
                if (qr.isDark(r, c)) d += `M${c + quiet} ${r + quiet}h1v1h-1z`;
        return { path: d, size: n + quiet * 2 };
    }, [value]);
    return (
        <svg
            viewBox={`0 0 ${size} ${size}`}
            role="img"
            aria-label={label}
            shapeRendering="crispEdges"
            className={className}
        >
            <rect width={size} height={size} fill="#fff" />
            <path d={path} fill="#000" />
        </svg>
    );
};
