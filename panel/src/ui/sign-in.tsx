import { useEffect, useRef, useState } from 'preact/hooks';
import type { JSX } from 'preact';

import { ApiError, SignInStart, api, problemOf } from '../api';
import { Button, Input } from '../kit/parts';
import { tr } from '../i18n';
import '../kit/areas/windows.css';

/** Как часто пульт спрашивает шлюз, вошёл ли человек. */
const POLL_MS = 2000;

export interface SignInFlow {
    /** Кто входит сейчас (id провайдера); null — никто. */
    target: string | null;
    /** Вход начинается: шлюз ещё не дал страницу. */
    starting: boolean;
    /** Начать вход. Вызывать прямо из нажатия: окно для страницы сервиса открывается сразу, иначе браузер его закроет. */
    start: (target: string, service: string, begin: () => Promise<SignInStart>) => void;
    /** Шаги входа под кнопкой: ссылка на страницу, поле для кода, ошибка. */
    steps: JSX.Element | null;
}

/**
 * Вход в аккаунт сервиса вместо ключа — «Войти через OpenRouter», «Continue with ChatGPT». Страница сервиса
 * открывается в новой вкладке, а в приложении DuoWave — в браузере, по ссылке. Пульт открыт на компьютере шлюза —
 * браузер после входа вернётся в шлюз сам. Пульт на другом устройстве — страница сервиса покажет код (OpenRouter) или
 * браузер — ошибку адреса 127.0.0.1 (ChatGPT): код или этот адрес вставляют сюда. Пока вход не закончен, пульт раз в
 * две секунды спрашивает шлюз, как дела.
 */
export function useSignIn(onDone: (target: string, title: string, note?: string) => void): SignInFlow {
    const [target, setTarget] = useState<string | null>(null);
    const [service, setService] = useState('');
    const [started, setStarted] = useState<SignInStart | null>(null);
    const [opened, setOpened] = useState(false);
    const [starting, setStarting] = useState(false);
    const [finishing, setFinishing] = useState(false);
    const [text, setText] = useState('');
    const [error, setError] = useState<string | null>(null);
    const done = useRef(onDone);
    done.current = onDone;

    const close = () => {
        setTarget(null);
        setStarted(null);
        setOpened(false);
        setText('');
        setError(null);
    };

    /** `note` — что осталось сделать после входа («доступа пока нет»): его показывает тот, кто начал вход. */
    const succeed = (who: string, title: string, note?: string) => {
        close();
        done.current(who, title, note);
    };

    useEffect(() => {
        if (!started || !target) return;
        let live = true;
        const timer = setInterval(async () => {
            try {
                const status = await api.signInStatus(started.id);
                if (!live) return;
                if (status.state === 'done') succeed(target, status.title, status.note);
                else if (status.state === 'failed') {
                    setStarted(null);
                    setError(status.message);
                }
            } catch (e) {
                // Шлюз этот вход уже не помнит (устарел, шлюз перезапустился); сбой связи — спросим ещё раз.
                if (live && e instanceof ApiError && e.status === 404) {
                    setStarted(null);
                    setError(problemOf(e));
                }
            }
        }, POLL_MS);
        return () => {
            live = false;
            clearInterval(timer);
        };
    }, [started?.id]);

    const start = (who: string, name: string, begin: () => Promise<SignInStart>) => {
        setTarget(who);
        setService(name);
        setStarted(null);
        setOpened(false);
        setText('');
        setError(null);
        setStarting(true);
        // Окно открывается сейчас, по нажатию: открытое после ответа шлюза браузер сочтёт всплывающим. В приложении
        // окна нет — страницу откроет ссылка ниже, в браузере.
        const page = window.open('about:blank', '_blank');
        if (page) page.opener = null;
        begin()
            .then((fresh) => {
                setStarted(fresh);
                try {
                    if (page && !page.closed) {
                        page.location.href = fresh.url;
                        setOpened(true);
                    }
                } catch {
                    // Окно закрыли, пока шлюз отвечал: страницу откроет ссылка.
                }
            })
            .catch((e) => {
                page?.close();
                setError(problemOf(e));
            })
            .finally(() => setStarting(false));
    };

    const finish = async () => {
        if (!started || !target) return;
        setFinishing(true);
        setError(null);
        try {
            const result = await api.completeSignIn(started.id, text.trim());
            succeed(target, result.title, result.note);
        } catch (e) {
            setError(problemOf(e));
            // Сервис не принял код — этот вход закончен, нужен новый; пустое поле или опечатка в адресе — можно ещё раз.
            const after = await api.signInStatus(started.id).catch(() => null);
            if (after?.state !== 'waiting') setStarted(null);
        } finally {
            setFinishing(false);
        }
    };

    if (!target || (!started && !error)) return { target, starting, start, steps: null };

    const mode = started?.mode;
    const code = mode === 'code';
    const say = {
        here: tr.ui.signInSayHere(service),
        code: tr.ui.signInSayCode(service),
        address: tr.ui.signInSayAddress(service),
    };
    const placeholder = {
        here: tr.ui.signInPlaceholderHere,
        code: tr.ui.signInCodeFrom(service),
        address: 'http://127.0.0.1:…/auth/callback?code=…',
    };
    // The steps under the button, with the kit's look (docs/plans/one-interface.md, stage 9): what to do in a grey
    // line, the link to the service's page, the field with «Завершить вход» (the dark one) and «Отменить».
    const steps = (
        <div class="k-win-x-column">
            {started && mode && (
                <>
                    <p class="k-sub">{say[mode]}</p>
                    <a class="k-link k-sub" href={started.url} target="_blank" rel="noopener noreferrer">
                        {opened ? tr.ui.signInOpenAgain(service) : tr.ui.signInOpen(service)}
                    </a>
                    <form
                        class="k-win-x-form"
                        onSubmit={(e) => {
                            e.preventDefault();
                            void finish();
                        }}
                    >
                        <Input
                            class="k-win-x-grow"
                            autocomplete="off"
                            aria-label={code ? tr.ui.signInCodeFrom(service) : tr.ui.signInAddressAfter}
                            placeholder={placeholder[mode]}
                            value={text}
                            onInput={(e) => setText((e.target as HTMLInputElement).value)}
                        />
                        <Button type="submit" kind="dark" disabled={!text.trim()} busy={finishing}>
                            {tr.ui.signInFinish}
                        </Button>
                        <Button disabled={finishing} onClick={close}>
                            {tr.ui.cancel}
                        </Button>
                    </form>
                </>
            )}
            {error && (
                <div class="k-win-x-form">
                    <p class="k-win-x-line is-error k-win-x-grow" role="alert">
                        {error}
                    </p>
                    {!started && <Button onClick={close}>{tr.ui.close}</Button>}
                </div>
            )}
        </div>
    );
    return { target, starting, start, steps };
}
