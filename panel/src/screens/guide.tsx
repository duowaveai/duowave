// Окно-подсказка рядом с «Системными настройками» Mac (docs/plans/permissions.md; приложение — desktop/src-tauri/src/
// guide.rs): `#/guide/<item>`. Маленькое окно без рамки у правого края окна настроек. Its left edge, the one facing
// System Settings, is a lime strip with an arrow; then the section by name (the settings may open on the list of
// sections), a small copy of the row the person looks for (DuoWave's own icon, its name and a switch a cursor turns on,
// owner 19.12: «иконку приложения поместить, чтобы понятно было», «сделай его более интересным»), and one line of what
// to do. Само следит за разрешением: включили — «Готово» и окно закрывается; × — закрыть сразу. No drag of the icon
// into the list (owner 19.12: «перетаскивание не делаем»).

import { useEffect, useState } from 'preact/hooks';

import { type PermissionItem, api } from '../api';
import { tr } from '../i18n';
import appIcon from '../ui/guide-app-icon.png';
import '../ui/permissions.css';
import '../ui/guide.css';

/** Сколько «Готово» видно, прежде чем окно закроется. */
const DONE_MS = 1500;

/** The System Settings pane the guide names for an item (macOS 15 calls screen recording «Screen & System Audio Recording»). */
function sectionOf(item: PermissionItem): string {
    const t = tr.permissions;
    switch (item) {
        case 'microphone':
            return t.guideMicrophone;
        case 'notifications':
            return t.guideNotifications;
        case 'accessibility':
            return t.guideAccessibility;
        case 'screenRecording':
            return t.guideScreenRecording;
        default:
            return t.guideLocalNetwork;
    }
}

export function GuidePage({ item }: { item: PermissionItem }) {
    const t = tr.permissions;
    const [done, setDone] = useState(false);
    const close = () => void api.permissionGuide(item, false).catch(() => undefined);
    useEffect(() => {
        document.documentElement.classList.add('guide-page');
    }, []);
    useEffect(() => {
        let alive = true;
        const read = () =>
            api
                .permissions()
                .then((view) => {
                    const row = view.items.find((entry) => entry.item === item);
                    if (alive && row?.state === 'granted') setDone(true);
                })
                .catch(() => undefined);
        void read();
        const timer = window.setInterval(() => void read(), 1000);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, [item]);
    useEffect(() => {
        if (!done) return;
        const timer = window.setTimeout(close, DONE_MS);
        return () => window.clearTimeout(timer);
    }, [done]);
    return (
        <main class={`guide${done ? ' is-done' : ''}`}>
            <span class="guide-tab" aria-hidden="true">
                <svg viewBox="0 0 24 24">{done ? <path d="M5 12.5l4.5 4.5L19 7.5" /> : <path d="M15 5l-7 7 7 7" />}</svg>
            </span>
            <div class="guide-body">
                <header class="guide-head">
                    <span class="guide-where">{done ? t.guideDoneTitle : t.guideIn}</span>
                    <b class="guide-title">{sectionOf(item)}</b>
                </header>
                <div class="guide-row" aria-hidden="true">
                    <img src={appIcon} alt="" width={28} height={28} />
                    <span class="guide-name">DuoWave</span>
                    <span class="guide-switch">
                        <i />
                    </span>
                    <svg class="guide-cursor" viewBox="0 0 24 24">
                        <path d="M5 3l14 8.5-6.2 1.3L16 19.5l-2.6 1.2-3.2-6.7L5 18.5z" />
                    </svg>
                </div>
                <p class="guide-hint" role="status">
                    {done ? t.guideDone : t.guideFind}
                </p>
            </div>
            <button type="button" class="guide-x" aria-label={t.guideClose} title={t.guideClose} onClick={close}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M6 6l12 12M18 6 6 18" />
                </svg>
            </button>
        </main>
    );
}
