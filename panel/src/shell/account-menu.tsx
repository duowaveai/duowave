// Аватар в верхней строке (docs/plans/panel-rebuild.md): кто вошёл, тема в одно нажатие — светлая, тёмная или «Авто», «Оформление»,
// «Люди и доступ» и выход. Луна в шапке переехала сюда; всё остальное об оформлении — «Настройки» → «Оформление».

import { useEffect, useRef, useState } from 'preact/hooks';

import { sessionStore } from '../api';
import { KUser } from '../kit/icons';
import { Segments } from '../kit/parts';
import { ModePick, useTheme } from './theme';
import { tr } from '../i18n';

/** Тема в одно нажатие; «Авто» — как у системы: светлая днём, тёмная вечером, и в темноте не режет глаза. */
const modes = (): Array<{ id: ModePick; label: string }> => [
    { id: 'light', label: tr.shell.modeLight },
    { id: 'dark', label: tr.shell.modeDark },
    { id: 'auto', label: tr.shell.modeAuto },
];

export function AccountMenu({
    onLook,
    onAccess,
    onSignOut,
    other,
}: {
    onLook: () => void;
    onAccess: () => void;
    onSignOut: () => void;
    /** Турбо: другой пульт этого компьютера — свой стол или пульт дома (этап 7 плана home-setup-flow). */
    other?: { label: string; open: () => void };
}) {
    const [open, setOpen] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    const button = useRef<HTMLButtonElement>(null);
    const theme = useTheme();
    const me = sessionStore.get();
    // Нажатие мимо меню и Esc закрывают его; фокус — обратно на аватар.
    useEffect(() => {
        if (!open) return;
        const away = (event: PointerEvent) => {
            if (!box.current?.contains(event.target as Node)) setOpen(false);
        };
        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented) return;
            event.preventDefault();
            setOpen(false);
            button.current?.focus();
        };
        window.addEventListener('pointerdown', away, true);
        window.addEventListener('keydown', key, true);
        return () => {
            window.removeEventListener('pointerdown', away, true);
            window.removeEventListener('keydown', key, true);
        };
    }, [open]);
    const pick = (job: () => void) => {
        setOpen(false);
        job();
    };
    return (
        <div class="k-menu-box" ref={box}>
            <button
                ref={button}
                type="button"
                class="k-icon-btn"
                aria-label={tr.shell.accountButton(me?.name ?? tr.shell.signIn)}
                title={me?.name ?? tr.shell.signIn}
                aria-haspopup="menu"
                aria-expanded={open}
                onClick={() => setOpen(!open)}
            >
                <KUser size={18} />
            </button>
            {open && (
                <div class="k-menu" role="menu" aria-label={tr.shell.account}>
                    <div class="k-menu-label">
                        <span class="k-h3">{me?.name ?? tr.shell.you}</span>
                        {me?.role && <span class="k-small"> · {tr.shell.roleWords[me.role] ?? me.role}</span>}
                    </div>
                    <div class="k-menu-pad" role="group" aria-label={tr.shell.themeLabel}>
                        <Segments<ModePick>
                            role="group"
                            size="sm"
                            fill
                            label={tr.shell.themeLabel}
                            value={theme.pick}
                            onChange={(id) => theme.setMode(id)}
                            items={modes().map(({ id, label }) => ({ id, label }))}
                        />
                    </div>
                    <span class="k-menu-line" aria-hidden="true" />
                    <button role="menuitem" class="k-menu-item" onClick={() => pick(onLook)}>
                        {tr.shell.look}
                    </button>
                    <button role="menuitem" class="k-menu-item" onClick={() => pick(onAccess)}>
                        {tr.shell.peopleAccess}
                    </button>
                    {other && (
                        <button role="menuitem" class="k-menu-item" onClick={() => pick(other.open)}>
                            {other.label}
                        </button>
                    )}
                    <span class="k-menu-line" aria-hidden="true" />
                    <button role="menuitem" class="k-menu-item" onClick={() => pick(onSignOut)}>
                        {tr.shell.signOut}
                    </button>
                </div>
            )}
        </div>
    );
}
