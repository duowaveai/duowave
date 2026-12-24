// «Скачать оригинал» of a photo, a film, a sound, a model. A browser takes it by its address, however big it is. In the
// DuoWave app of a phone such a link saves nothing, and an iPhone's web view goes to the file in place of the panel: there
// the file is read and given to the phone.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { ApiError, type MediaLink, problemOf } from '../api';
import { tr } from '../i18n';
import { IconDownload } from '../icons';
import { inPhoneApp } from '../phone-app';
import { giveFile } from '../ui/give-file';
import { mediaSrc } from './links';

/** Имя файла для «Скачать»: из адреса, с расширением. */
export function fileName(link: MediaLink): string {
    return link.name ?? link.address.split('/').pop() ?? link.title ?? 'file';
}

async function read(link: MediaLink): Promise<File> {
    const response = await fetch(mediaSrc(link));
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    const bytes = await response.blob();
    return new File([bytes], fileName(link), { type: bytes.type });
}

/** `say`: the words of how it went, for whoever shows the button. `children`: words beside its picture. */
export function Original({ link, look, say, children }: { link: MediaLink; look: string; say: (words: string | null) => void; children?: ComponentChildren }) {
    const [busy, setBusy] = useState(false);
    const name = { class: look, 'aria-label': tr.media.original, title: tr.media.original };
    if (!inPhoneApp())
        return (
            <a {...name} href={mediaSrc(link)} download={fileName(link)}>
                <IconDownload size={18} />
                {children}
            </a>
        );
    const give = (): void => {
        setBusy(true);
        say(null);
        giveFile(link.address, () => read(link))
            .then(say)
            .catch((error: unknown) => say(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <button type="button" {...name} disabled={busy} aria-busy={busy || undefined} onClick={give}>
            {busy ? <span class="k-spinner" aria-hidden="true" /> : <IconDownload size={18} />}
            {children}
        </button>
    );
}
