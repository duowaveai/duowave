// Первый пароль владельца компьютера (docs/plans/onboarding-computer.md, часть K): пока его нет, в пульт входит только
// окно приложения DuoWave. Пароль спрашивают там, где он нужен: у второй двери первых шагов (путь колонки), в
// «Добавить устройство» и у ссылки для телефона. С первым паролем шлюз начинает слушать домашнюю сеть.
//
// For that the app starts the gateway again and its window opens the panel anew (desktop engine.rs,
// `watch_first_password`). So the form says so before the press, holds «перезапускается» until the page goes, and the
// panel comes back to the same place (return-to.ts) and the same window (onb/record.ts, `window`), at its next step.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, sessionStore } from '../api';
import { Button, Field, Input } from '../kit/parts';
import { tr } from '../i18n';
import { useUid } from '../kit/uid';
import '../kit/areas/windows.css';
import { forgetPlace, forgetPlaceSoon, rememberPlaceForRestart } from '../return-to';
import { Sheet } from './sheet';
import './first-password.css';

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

/** The app starts the gateway again within seconds of the password. A page alive after this long had no restart (the
 * address is set in .env): the next step opens here. */
const NO_RESTART_MS = 12_000;

interface PasswordForm {
    /** The form's id: a button outside it (a window's footer) submits it. */
    id: string;
    stage: 'form' | 'saving' | 'restart';
    password: string;
    repeat: string;
    problem: string | null;
    setPassword: (value: string) => void;
    setRepeat: (value: string) => void;
    submit: () => Promise<void>;
}

function usePasswordForm(onDone: () => void): PasswordForm {
    const t = tr.auth;
    const id = useUid();
    const [password, setPassword] = useState('');
    const [repeat, setRepeat] = useState('');
    const [stage, setStage] = useState<PasswordForm['stage']>('form');
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        if (stage !== 'restart') return;
        const timer = window.setTimeout(onDone, NO_RESTART_MS);
        return () => window.clearTimeout(timer);
    }, [stage]);
    const submit = async (): Promise<void> => {
        if (stage !== 'form') return;
        setProblem(null);
        if (password.length < 8) return setProblem(t.passwordShort);
        if (password !== repeat) return setProblem(t.passwordsDiffer);
        setStage('saving');
        rememberPlaceForRestart();
        try {
            const { token } = await api.setFirstPassword(password);
            const session = sessionStore.get();
            if (session) sessionStore.set({ ...session, token });
            forgetPlaceSoon();
            setStage('restart');
        } catch (error) {
            forgetPlace();
            setProblem(problemOf(error));
            setStage('form');
        }
    };
    return { id, stage, password, repeat, problem, setPassword, setRepeat, submit };
}

/** The two fields and what comes after the press; once the password is set, the wait for the restart. */
function PasswordFields({ form, first, children }: { form: PasswordForm; first?: boolean; children?: ComponentChildren }) {
    const t = tr.auth;
    if (form.stage === 'restart')
        return (
            <div class="k-pass-wait" role="status">
                <span class="k-spinner" aria-hidden="true" />
                <div>
                    <p class="k-text">{t.firstPasswordSet}</p>
                    <p class="k-sub">{t.firstPasswordRestarts}</p>
                </div>
            </div>
        );
    const field = (label: string, value: string, set: (value: string) => void, extra?: { first?: boolean; note?: string; error?: string | null }) => (
        <Field label={label} note={extra?.note} error={extra?.error}>
            {(id) => (
                <Input
                    id={id}
                    type="password"
                    autocomplete="new-password"
                    data-autofocus={extra?.first || undefined}
                    value={value}
                    disabled={form.stage === 'saving'}
                    onInput={(event) => set((event.currentTarget as HTMLInputElement).value)}
                />
            )}
        </Field>
    );
    return (
        <form
            id={form.id}
            class="k-pass-form"
            onSubmit={(event) => {
                event.preventDefault();
                void form.submit();
            }}
        >
            {field(t.firstPasswordNew, form.password, form.setPassword, { first })}
            {field(t.firstPasswordRepeat, form.repeat, form.setRepeat, { note: t.firstPasswordNote, error: form.problem })}
            {children}
        </form>
    );
}

/** Форма первого пароля на странице: слова, два поля и «Задать пароль». `onDone` — пароль задан, перезапуска не было. */
export function FirstPassword({ onDone, lead }: { onDone: () => void; lead?: string }) {
    const t = tr.auth;
    const form = usePasswordForm(onDone);
    return (
        <div class="k-win-x-column k-pass-inline">
            {lead && form.stage !== 'restart' && <p class="k-text">{lead}</p>}
            <PasswordFields form={form}>
                <div>
                    <Button type="submit" kind="dark" busy={form.stage === 'saving'}>
                        {form.stage === 'saving' ? t.firstPasswordSaving : t.firstPasswordSave}
                    </Button>
                </div>
            </PasswordFields>
        </div>
    );
}

/**
 * The window of a device while the home has no password (owner, 26.12): one thing to do and one button. The same title
 * and picture as the device's own window, which is the next step, so it reads as one window: «Пароль хаба», then `next`.
 */
export function PasswordSheet({ title, icon, next, onDone, onClose }: { title: string; icon?: ComponentChildren; next: string; onDone: () => void; onClose: () => void }) {
    const t = tr.auth;
    const form = usePasswordForm(onDone);
    const set = form.stage === 'restart';
    return (
        <Sheet
            title={title}
            icon={icon}
            onClose={onClose}
            footer={
                set ? undefined : (
                    <Button type="submit" form={form.id} kind="dark" busy={form.stage === 'saving'}>
                        {form.stage === 'saving' ? t.firstPasswordSaving : t.firstPasswordNext}
                    </Button>
                )
            }
        >
            <ol class="k-pass-steps">
                <li class={set ? 'is-done' : 'is-now'} aria-current={set ? undefined : 'step'}>
                    {t.firstPasswordStep}
                </li>
                <li class={set ? 'is-now' : undefined}>{next}</li>
            </ol>
            {!set && <p class="k-text">{t.firstPasswordLead}</p>}
            <PasswordFields form={form} first />
        </Sheet>
    );
}
