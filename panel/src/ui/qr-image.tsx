import { useMemo } from 'preact/hooks';
import { encodeQr, qrPath } from './qr';

/** A QR of a text: black on white in every theme (cameras need it). Nothing when the text does not fit a code. */
export function QrImage({ text, label, size = 208 }: { text: string; label: string; size?: number }) {
    const code = useMemo(() => encodeQr(text), [text]);
    if (!code) return null;
    const side = code.size + 8;
    return (
        <div class="qr-card">
            <svg viewBox={`0 0 ${side} ${side}`} width={size} height={size} shape-rendering="crispEdges" role="img" aria-label={label}>
                <rect width={side} height={side} fill="#fff" />
                <path d={qrPath(code)} fill="#000" />
            </svg>
        </div>
    );
}
