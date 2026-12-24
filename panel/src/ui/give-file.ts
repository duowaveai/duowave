// A file given to the person. A browser downloads it. A phone's own «Поделиться» takes it into «Файлы», a messenger, a
// printer, and in the DuoWave app of a phone it is the only way: its web view downloads nothing.

import { onPhone } from '../chat/state';
import { tr } from '../i18n';
import { inPhoneApp } from '../phone-app';

/** The file that came too late for its press: the next press gives it at once. */
let late: { of: string; file: File } | null = null;

/** The browser's own download. */
export function downloadFile(file: File): void {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(file);
    link.download = file.name;
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

/**
 * Gives the file that `read` brings; `of` tells it from the others. What to say then; null: the system has shown it, or
 * the person closed its window.
 */
export async function giveFile(of: string, read: () => Promise<File>): Promise<string | null> {
    const file = late?.of === of ? late.file : await read();
    late = null;
    const app = inPhoneApp();
    if ((app || onPhone()) && navigator.canShare?.({ files: [file] })) {
        try {
            await navigator.share({ files: [file] });
            return null;
        } catch (error) {
            const { name, message } = error as DOMException;
            if (name === 'AbortError') return null;
            // The system opens its window for a few seconds after a press (5 in WebKit). A browser still downloads.
            if (app && name === 'NotAllowedError') {
                late = { of, file };
                return tr.common.fileReady;
            }
            if (app) return tr.share.menuFailed(message);
        }
    }
    if (app) return tr.common.appSavesNothing;
    downloadFile(file);
    return null;
}
