import { useState } from 'preact/hooks';

import { ApiError, PanelUser, api, deviceMark, problemOf, sessionStore } from '../api';
import { Mascot } from '../ui/mascot';
import { homeLanguage, language, panelLanguages, setLanguage, tr, useLanguage, usePendingLanguage } from '../i18n';
import { Button, Field, Input, Segments, Select } from '../kit/parts';
import '../kit/areas/windows.css';

/**
 * Язык — первым: определён по системе, его можно сменить до всего остального. Языков немного — сегменты набора,
 * больше четырёх — список.
 */
function AuthLanguage() {
    const current = useLanguage();
    const loading = usePendingLanguage();
    const choose = (code: string): void => void setLanguage(code);
    const languages = panelLanguages();
    if (languages.length > 4)
        return (
            <>
                <Select aria-label={tr.settings.languageLabel} value={loading ?? current} onChange={(event) => choose((event.target as HTMLSelectElement).value)}>
                    {languages.map((entry) => (
                        <option key={entry.code} value={entry.code} lang={entry.code}>
                            {entry.name}
                        </option>
                    ))}
                </Select>
                {loading && (
                    <p class="k-sub" aria-live="polite">
                        {tr.settings.languageLoading}
                    </p>
                )}
            </>
        );
    return (
        <Segments<string>
            role="group"
            size="sm"
            label={tr.settings.languageLabel}
            value={current}
            onChange={choose}
            items={languages.map((entry) => ({ id: entry.code, label: <span lang={entry.code}>{entry.name}</span>, aria: entry.name }))}
        />
    );
}

/**
 * Первый запуск и вход. Визард задаёт пароль администратора — первый вошедший им и становится; дальше вход
 * паролем (имя появится, когда администратор добавит людей). Это же место потом обрастает шагами: люди,
 * обратные звонки, агенты, обновления. The screen is not drawn on the canvas: it takes the kit's look (docs/plans/
 * one-interface.md, stage 9): one card on the ground, the fields with the dark ring on focus, the dark main button.
 *
 * Снаружи дома (через пересылку, docs/plans/self-host-stage3.md, 2.5) за паролем идёт второй шаг: код из приложения
 * или резервный код. Запомненное устройство пропускает этот шаг 30 дней.
 */
export function AuthScreen({
    mode,
    accounts,
    needsCode = false,
    station = false,
    windowOnly = false,
    onDone,
}: {
    mode: 'setup' | 'login';
    /** Сколько людей уже есть: со второго поле имени обязательно. */
    accounts: number;
    /** Первая настройка не с этого компьютера: нужен код из журнала шлюза. */
    needsCode?: boolean;
    /** Шлюз на колонке: где взять код — у установщика, а не в журнале Mac. */
    station?: boolean;
    /** Пароля ещё нет ни у кого: войти может только окно приложения на компьютере (часть K плана onboarding-computer). */
    windowOnly?: boolean;
    onDone: () => void;
}) {
    const [name, setName] = useState('');
    const [password, setPassword] = useState('');
    const [repeat, setRepeat] = useState('');
    const [code, setCode] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    // The code step of a sign-in from outside: its ticket, what was typed, the recovery code instead, «Запомнить».
    const [ticket, setTicket] = useState<string | null>(null);
    const [answer, setAnswer] = useState('');
    const [byRecovery, setByRecovery] = useState(false);
    const [remember, setRemember] = useState(false);
    const codeStep = mode === 'login' && ticket !== null;

    const finish = (session: { token: string; user: PanelUser }): void => {
        sessionStore.set({ token: session.token, name: session.user.name, role: session.user.role });
        // Первая настройка: язык, выбранный здесь, становится языком дома — на нём говорят приложения и уведомления.
        if (mode === 'setup') void api.setLanguage(homeLanguage()).catch(() => undefined);
        onDone();
    };

    /** Back to the password: the ticket ran out of time or tries, or the person asked. */
    const back = (): void => {
        setTicket(null);
        setAnswer('');
        setByRecovery(false);
        setPassword('');
    };

    const submitCode = async (ticketNow: string) => {
        const typed = answer.trim();
        const digits = typed.replace(/\D/g, '');
        if (!byRecovery && digits.length !== 6) return setError(tr.auth.codeNeeded6);
        if (byRecovery && !typed) return setError(tr.auth.recoveryNeeded);
        setBusy(true);
        try {
            const signed = await api.loginCode(ticketNow, byRecovery ? { recovery: typed } : { code: digits }, remember);
            if (signed.device) deviceMark.set(signed.device);
            finish(signed);
        } catch (e) {
            // 409: the ticket is gone (time or tries), 429: too many wrong codes. Both start again from the password.
            if (e instanceof ApiError && (e.status === 409 || e.status === 429)) back();
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    const submit = async () => {
        setError(null);
        if (codeStep && ticket !== null) return submitCode(ticket);
        if (mode === 'setup' && password.length < 8) return setError(tr.auth.passwordShort);
        if (mode === 'setup' && password !== repeat) return setError(tr.auth.passwordsDiffer);
        if (mode === 'setup' && needsCode && !code.trim()) return setError(tr.auth.codeNeeded);
        if (mode === 'login' && accounts > 1 && name.trim().length < 2) return setError(tr.auth.nameNeeded);
        setBusy(true);
        try {
            if (mode === 'setup') return finish(await api.setup(password, needsCode ? code.trim() : undefined));
            const signed = await api.login(name, password);
            if ('next' in signed) {
                // The hub asks for the code: a mark this device kept no longer counts there.
                deviceMark.set(undefined);
                setTicket(signed.ticket);
                setAnswer('');
                return;
            }
            finish(signed);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    // Пароля ещё нет ни у кого: пульт открывает окно приложения DuoWave на этом компьютере, а пароль для браузера и
    // телефона задаётся там (часть K плана onboarding-computer).
    if (mode === 'login' && windowOnly) {
        return (
            <main class="k-win-x-auth">
                <section class="k-win-x-auth-box" aria-labelledby="auth-h">
                    <div class="k-win-x-auth-top">
                        <AuthLanguage />
                    </div>
                    <div class="k-win-x-auth-hero">
                        <Mascot mood="idle" class="k-win-x-auth-mascot" />
                    </div>
                    <div class="k-win-x-auth-head">
                        <h1 id="auth-h" class="k-h1">
                            {tr.auth.panel}
                        </h1>
                    </div>
                    <p class="k-text">{tr.auth.windowOnly}</p>
                    <p class="k-sub">{tr.auth.windowOnlyHow}</p>
                </section>
            </main>
        );
    }

    return (
        <main class="k-win-x-auth">
            <form
                class="k-win-x-auth-box"
                aria-labelledby="auth-h"
                noValidate
                onSubmit={(e) => {
                    e.preventDefault();
                    void submit();
                }}
            >
                {/* Язык — первым: определён по системе, его можно сменить до всего остального. */}
                <div class="k-win-x-auth-top">
                    <AuthLanguage />
                </div>
                {/* The mascot meets you (ui/mascot.tsx, Deevi today): waits, thinks while the gateway checks, is sad while an error is shown. */}
                <div class="k-win-x-auth-hero">
                    <Mascot mood={busy ? 'think' : error ? 'sad' : 'idle'} class="k-win-x-auth-mascot" />
                </div>
                <div class="k-win-x-auth-head">
                    <h1 id="auth-h" class="k-h1">
                        {codeStep ? tr.auth.codeTitle : mode === 'setup' ? tr.auth.welcome : tr.auth.panel}
                    </h1>
                    <p class="k-lead">
                        {codeStep ? tr.auth.codeLead : mode === 'setup' ? tr.auth.setupSteps : accounts > 1 ? tr.auth.loginNamed : tr.auth.loginPassword}
                    </p>
                </div>

                {codeStep && (
                    <>
                        <Field label={byRecovery ? tr.auth.recoveryCode : tr.auth.code}>
                            {(id) => (
                                <Input
                                    id={id}
                                    key={byRecovery ? 'recovery' : 'code'}
                                    value={answer}
                                    onInput={(e) => setAnswer((e.target as HTMLInputElement).value)}
                                    placeholder={byRecovery ? 'abcde-23456' : '123456'}
                                    inputMode={byRecovery ? 'text' : 'numeric'}
                                    autoComplete="one-time-code"
                                    autoCapitalize="off"
                                    spellcheck={false}
                                    mono
                                    autoFocus
                                />
                            )}
                        </Field>
                        <button
                            type="button"
                            class="k-link k-link-button"
                            onClick={() => {
                                setByRecovery(!byRecovery);
                                setAnswer('');
                                setError(null);
                            }}
                        >
                            {byRecovery ? tr.auth.useCode : tr.auth.useRecovery}
                        </button>
                        <label class="k-win-x-auth-check">
                            <input type="checkbox" checked={remember} onChange={(e) => setRemember((e.target as HTMLInputElement).checked)} />
                            <span>
                                <span class="k-text">{tr.auth.remember}</span>
                                <span class="k-sub">{tr.auth.rememberNote}</span>
                            </span>
                        </label>
                    </>
                )}

                {mode === 'setup' && needsCode && (
                    <Field label={tr.auth.setupCode} note={station ? tr.auth.setupCodeHintStation(location.hostname) : tr.auth.setupCodeHint}>
                        {(id) => (
                            <Input
                                id={id}
                                value={code}
                                onInput={(e) => setCode((e.target as HTMLInputElement).value)}
                                placeholder="1234-5678"
                                inputMode="numeric"
                                autoComplete="one-time-code"
                                autoFocus
                            />
                        )}
                    </Field>
                )}
                {mode === 'login' && !codeStep && accounts > 1 && (
                    <Field label={tr.auth.name}>
                        {(id) => <Input id={id} value={name} onInput={(e) => setName((e.target as HTMLInputElement).value)} autoComplete="username" autoFocus />}
                    </Field>
                )}
                {!codeStep && (
                    <Field label={mode === 'setup' ? tr.auth.adminPassword : tr.auth.password}>
                        {(id) => (
                            <Input
                                id={id}
                                type="password"
                                value={password}
                                onInput={(e) => setPassword((e.target as HTMLInputElement).value)}
                                placeholder={mode === 'setup' ? tr.auth.passwordPlaceholder : undefined}
                                autoComplete={mode === 'setup' ? 'new-password' : 'current-password'}
                                autoFocus={!(mode === 'setup' && needsCode) && !(mode === 'login' && accounts > 1)}
                            />
                        )}
                    </Field>
                )}
                {mode === 'setup' && (
                    <Field label={tr.auth.passwordAgain}>
                        {(id) => <Input id={id} type="password" value={repeat} onInput={(e) => setRepeat((e.target as HTMLInputElement).value)} autoComplete="new-password" />}
                    </Field>
                )}

                {error && (
                    <p class="k-win-x-line is-error" role="alert">
                        {error}
                    </p>
                )}

                <Button type="submit" kind="dark" wide busy={busy}>
                    {busy ? tr.auth.wait : mode === 'setup' ? tr.auth.saveAndEnter : tr.auth.enter}
                </Button>
                {codeStep && (
                    <button type="button" class="k-link k-link-button" onClick={back}>
                        {tr.auth.back}
                    </button>
                )}

                <p class="k-sub">
                    {codeStep ? tr.auth.codeNote : mode === 'setup' ? (needsCode ? tr.auth.setupNoteCode : tr.auth.setupNote) : tr.auth.loginNote}
                </p>
            </form>
        </main>
    );
}
