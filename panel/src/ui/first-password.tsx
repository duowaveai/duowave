// Первый пароль владельца компьютера (docs/plans/onboarding-computer.md, часть K): пока его нет, в пульт входит только
// окно приложения DuoWave. Пароль спрашивают там, где он нужен: у второй двери первых шагов (путь колонки), в
// «Добавить устройство» и у ссылки для телефона. С первым паролем шлюз начинает слушать домашнюю сеть.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, sessionStore } from '../api';
import { Button, Input } from '../kit/parts';
import { tr } from '../i18n';
import '../kit/areas/windows.css';
import { forgetPlace, forgetPlaceSoon, rememberPlaceForRestart } from '../return-to';

/** Пароля ещё нет ни у кого (`/api/v1/auth/state` → `windowOnly`); null — пока не прочитано. */
export function useWindowOnly(): { windowOnly: boolean | null; reread: () => void } {
    const [windowOnly, setWindowOnly] = useState<boolean | null>(null);
    const [nonce, setNonce] = useState(0);
    useEffect(() => {
        api.panelState()
            .then((state) => setWindowOnly(!!state.windowOnly))
            .catch(() => setWindowOnly(false));
    }, [nonce]);
    return { windowOnly, reread: () => setNonce((n) => n + 1) };
}

/** Форма первого пароля: два поля и «Задать пароль». `onDone` — пароль задан. */
export function FirstPassword({ onDone, lead }: { onDone: () => void; lead?: string }) {
    const t = tr.auth;
    const [password, setPassword] = useState('');
    const [repeat, setRepeat] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const submit = async () => {
        setProblem(null);
        if (password.length < 8) return setProblem(t.passwordShort);
        if (password !== repeat) return setProblem(t.passwordsDiffer);
        setBusy(true);
        // С паролем шлюз перезапускается для домашней сети, окно открывает пульт заново: вернуться сюда же.
        rememberPlaceForRestart();
        try {
            const { token } = await api.setFirstPassword(password);
            const session = sessionStore.get();
            if (session) sessionStore.set({ ...session, token });
            forgetPlaceSoon();
            onDone();
        } catch (error) {
            forgetPlace();
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    // The kit's look (docs/plans/one-interface.md, stage 9): the words, two fields, the dark button, a grey note.
    return (
        <form
            class="k-win-x-column"
            onSubmit={(event) => {
                event.preventDefault();
                void submit();
            }}
        >
            <p class="k-text">{lead ?? t.firstPasswordLead}</p>
            <Input
                type="password"
                autocomplete="new-password"
                aria-label={t.firstPasswordNew}
                placeholder={t.firstPasswordNew}
                value={password}
                disabled={busy}
                onInput={(event) => setPassword((event.target as HTMLInputElement).value)}
            />
            <Input
                type="password"
                autocomplete="new-password"
                aria-label={t.firstPasswordRepeat}
                placeholder={t.firstPasswordRepeat}
                value={repeat}
                disabled={busy}
                onInput={(event) => setRepeat((event.target as HTMLInputElement).value)}
            />
            <div>
                <Button type="submit" kind="dark" busy={busy}>
                    {busy ? t.firstPasswordSaving : t.firstPasswordSave}
                </Button>
            </div>
            <p class="k-sub">{t.firstPasswordNote}</p>
            {problem && (
                <p class="k-win-x-line is-error" role="alert">
                    {problem}
                </p>
            )}
        </form>
    );
}
