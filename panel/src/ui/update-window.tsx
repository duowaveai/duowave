// Окно обновления (owner 03.12: на Windows «Обновить» минуты ничего не показывало, пока приложение качалось с GitHub).
// Пока шлюз ставит новую версию, поверх пульта: сколько скачано, потом установка и перезапуск, и просьба не выключать
// компьютер. Не поставилось — почему, словами шлюза, и «Попробовать ещё раз». Пробу на колонке (status.trial)
// показывает раздел «Обновления»: там своя история.

import { useEffect, useState } from 'preact/hooks';

import { UpdateStatus, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { Progress } from '../kit/parts';
import { setUpdateStatus, useUpdateStatus } from '../updates';
import { Sheet } from './sheet';

/** Как часто окно спрашивает шлюз, пока идёт установка. */
const READ_MS = 1500;
/** Сколько видна строка «Готово», когда новая версия ответила. */
const DONE_MS = 4000;

const megabytes = (bytes: number): string => String(Math.round(bytes / (1024 * 1024)));

/** Установка под присмотром окна: шлюз ставит её сам, не на колонке через пробу. */
function installing(status: UpdateStatus | null): string | null {
    if (!status?.installing || status.trial || !status.available) return null;
    return status.available.version;
}

export function UpdateWindow() {
    const status = useUpdateStatus();
    const [watching, setWatching] = useState<string | null>(null);
    // Шлюз не отвечает: перезапускается новой версией.
    const [away, setAway] = useState(false);
    const [hidden, setHidden] = useState(false);
    const [failed, setFailed] = useState<string | null>(null);
    const [done, setDone] = useState<string | null>(null);
    const [retrying, setRetrying] = useState(false);

    const started = installing(status);
    useEffect(() => {
        if (!started || started === watching) return;
        setWatching(started);
        setHidden(false);
        setFailed(null);
        setDone(null);
        setAway(false);
    }, [started]);

    useEffect(() => {
        if (!watching) return;
        let stopped = false;
        const timer = window.setInterval(() => {
            api.updates()
                .then((answer) => {
                    if (stopped) return;
                    setAway(false);
                    setUpdateStatus(answer);
                    if (answer.installing) return;
                    setWatching(null);
                    if (answer.current === watching) {
                        setDone(watching);
                        window.setTimeout(() => setDone(null), DONE_MS);
                    } else if (answer.error) {
                        setFailed(answer.error);
                        setHidden(false);
                    }
                })
                .catch(() => !stopped && setAway(true));
        }, READ_MS);
        return () => {
            stopped = true;
            window.clearInterval(timer);
        };
    }, [watching]);

    if (!can('system.update')) return null;
    const t = tr.house;

    if (failed) {
        const retry = async (): Promise<void> => {
            setRetrying(true);
            try {
                setFailed(null);
                setUpdateStatus(await api.installUpdate());
            } catch (e) {
                setFailed(problemOf(e));
            } finally {
                setRetrying(false);
            }
        };
        return (
            <Sheet
                layer="confirm"
                shape="dialog"
                title={t.updateWindowFailed}
                onClose={() => setFailed(null)}
                footer={
                    <>
                        <button type="button" class="k-btn" onClick={() => setFailed(null)}>
                            {tr.ui.close}
                        </button>
                        {status?.canInstall && (
                            <button type="button" class="k-btn k-btn-dark" disabled={retrying} onClick={() => void retry()}>
                                {t.updateWindowRetry}
                            </button>
                        )}
                    </>
                }
            >
                <p class="k-confirm-text">{failed}</p>
            </Sheet>
        );
    }

    if (done && !watching) {
        return (
            <Sheet layer="confirm" shape="dialog" title={t.updateWindowDone(done)} onClose={() => setDone(null)}>
                {null}
            </Sheet>
        );
    }

    if (!watching || hidden) return null;
    const progress = away ? undefined : status?.progress;
    const stage = away ? 'restart' : (progress?.stage ?? 'download');
    const share = stage === 'download' && progress?.total ? (progress.done / progress.total) * 100 : undefined;
    const line =
        stage === 'restart'
            ? t.updateWindowRestarting
            : stage === 'install'
              ? t.updateWindowInstalling
              : !progress?.done
                ? t.updateWindowStarting
                : progress.total
                  ? t.updateWindowDownloaded(megabytes(progress.done), megabytes(progress.total))
                  : t.updateWindowDownloadedSoFar(megabytes(progress.done));
    return (
        <Sheet
            layer="confirm"
            shape="dialog"
            title={t.updateWindowTitle(watching)}
            dismissable={false}
            onClose={() => setHidden(true)}
            footer={
                <button type="button" class="k-btn" onClick={() => setHidden(true)}>
                    {t.updateWindowHide}
                </button>
            }
        >
            <div class="k-update-window">
                <Progress value={share} busy={share === undefined} label={line} />
                <p class="k-confirm-text" aria-live="polite">
                    {line}
                </p>
                <p class="k-sub">{t.updateWindowKeepOn}</p>
            </div>
        </Sheet>
    );
}
