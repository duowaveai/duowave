// The updates of DuoWave and the home's other speakers (docs/plans/one-interface.md, stage 8). «Обновления и копии»
// shows `Updates` (in the speaker's window on a computer — also the computer's own); «Устройства» lists the speakers
// that asked to join, are kept out, or are answered but not in the home yet, with «Пустить» and «Не пускать».

import { useEffect, useState } from 'preact/hooks';

import {  StationGatewayView, UpdateStatus, api, can, problemOf } from '../api';
import { locale, tr } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { KRefresh } from '../kit/icons';
import { Button, Note, Row, Section, Tile } from '../kit/parts';
import { clock, timeAgo } from '../time';
import { stationUpdatePressable, stationUpdateStep } from '../station-update';
import { checkIsStale, setOwnUpdateStatus, setUpdateStatus } from '../updates';
import { ask } from '../ui/confirm';
import { byMode } from '../words';
import { VIA } from '../via';

const capital = (text: string): string => text.charAt(0).toLocaleUpperCase() + text.slice(1);

/**
 * Обновления шлюза: какая версия стоит и что предлагает лента выпусков. Ставит обновление только тот, у кого есть
 * право (system.update), и только по своему согласию; шлюз в приложении, Docker или Home Assistant обновляет тот, кто
 * им управляет, — тогда здесь подсказка вместо кнопки. Шлюз на Node этого раздела не знает: раздел молчит.
 * `title` — своё имя части: в пульте Турбо это «Этот компьютер», рядом с частью колонки. `own` — в окне колонки
 * (`?via=`) обновления самого этого компьютера, у его шлюза мимо прохода (owner 20.11: в окне дома не было видно, что
 * отстал сам Mac, — вкладка Mac показывала версию колонки).
 */
export function Updates({ title, own = false }: { title?: string; own?: boolean } = {}) {
    const t = tr.house;
    const [status, setShown] = useState<UpdateStatus | null>(null);
    const [checking, setChecking] = useState(false);
    const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
    const [busy, setBusy] = useState(false);
    // Окно колонки (`?via=`): что о ней знает компьютер, который её ведёт, — что сделает «Обновить» и как идёт.
    const viaStation = !!VIA && !own;
    const [computer, setComputer] = useState<StationGatewayView | null>(null);
    const updates = own
        ? { read: api.ownUpdates, check: api.ownCheckUpdates, install: api.ownInstallUpdate }
        : { read: api.updates, check: api.checkUpdates, install: api.installUpdate };
    // Всё, что раздел узнал, видят и точка у «Настроек», и строка над местом: о шлюзе этого пульта — и, в окне колонки,
    // о самом компьютере (updates.ts — у каждого своё).
    const setStatus = (answer: UpdateStatus | null): void => {
        setShown(answer);
        if (answer) (own ? setOwnUpdateStatus : setUpdateStatus)(answer);
    };
    const readComputer = async (): Promise<void> => {
        if (!viaStation || !VIA) return;
        try {
            setComputer((await api.stationFromComputer(VIA)).station ?? null);
        } catch {
            setComputer(null);
        }
    };
    useEffect(() => {
        let stopped = false;
        const read = () =>
            updates
                .read()
                .then((answer) => {
                    if (stopped) return;
                    setStatus(answer);
                    // Открыли раздел — показываем свежее: шлюз сам смотрит ленту раз в час, а здесь спрашивает её
                    // сейчас, если с прошлой проверки прошло больше 10 минут.
                    if (can('system.update') && !answer.installing && checkIsStale(answer)) {
                        setChecking(true);
                        updates
                            .check()
                            .then((fresh) => !stopped && setStatus(fresh))
                            .catch(() => {})
                            .finally(() => !stopped && setChecking(false));
                    }
                })
                .catch(() => !stopped && setStatus(null));
        void read();
        void readComputer();
        const timer = window.setInterval(() => {
            void read();
            void readComputer();
        }, 60_000);
        return () => {
            stopped = true;
            window.clearInterval(timer);
        };
    }, []);
    useEffect(() => {
        if (!status?.installing) return;
        // Пока ставится, шлюз перезапускается: спрашиваем чаще и ждём, когда ответит новая версия.
        const timer = window.setInterval(() => {
            updates
                .read()
                .then(setStatus)
                .catch(() => undefined);
        }, 3000);
        return () => window.clearInterval(timer);
    }, [status?.installing]);
    // Компьютер обновляет колонку или ждёт себя, чтобы обновить её следом: его вид — чаще, итог виден сразу.
    const computerBusy = !!(computer?.live.updating || computer?.afterComputer);
    useEffect(() => {
        if (!computerBusy) return;
        const timer = window.setInterval(() => void readComputer(), 3000);
        return () => window.clearInterval(timer);
    }, [computerBusy]);
    if (!status) return null;
    const check = async () => {
        setBusy(true);
        setMessage(null);
        try {
            // В окне колонки — и компьютер: что он может дать колонке, решает его лента.
            if (viaStation) await api.ownCheckUpdates().catch(() => undefined);
            const answer = await updates.check();
            setStatus(answer);
            await readComputer();
            if (!answer.available) setMessage({ ok: true, text: answer.error ? t.feedNoAnswer(answer.error) : t.latestInstalled });
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    const install = async () => {
        if (!status.available) return;
        const yes = await ask({
            title: t.installTitle(status.available.version),
            text: own ? t.installTextOwn : byMode(t.installTextStation, t.installTextDevice),
            ok: t.installOk,
        });
        if (!yes) return;
        setBusy(true);
        setMessage(null);
        try {
            setStatus(await updates.install());
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    const offer = status.available;
    // Шлюз колонки обновляет компьютер, который её ведёт (owner 17.11: «обновление есть, а кнопки нет»). В окне колонки
    // через компьютер (`?via=`) кнопка просит компьютер прямо отсюда — и говорит, что он сделает: компьютер ставит
    // колонке только свою версию, выпуск новее него идёт сначала на него (owner 20.11). Без прохода — подсказка шлюза.
    const quiet = !status.canInstall && !status.installing && !status.trial;
    const step = viaStation && quiet ? stationUpdateStep(computer, offer?.version) : null;
    const fromComputer = viaStation && quiet && !!step;
    const installFromComputer = async () => {
        if (!VIA || !stationUpdatePressable(step)) return;
        const yes = await ask({
            title: t.installTitle(step.version),
            text: step.kind === 'computerFirst' ? t.installTextComputerFirst : t.installTextFromComputer,
            ok: t.installOk,
        });
        if (!yes) return;
        setBusy(true);
        setMessage(null);
        try {
            const started = await api.updateStationFromComputer(VIA, offer?.version);
            setMessage({ ok: true, text: started.way === 'computerFirst' ? t.computerFirstStarted(started.version) : t.fromComputerStarted });
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
            await readComputer();
        }
    };
    // «Колонка без компьютера» (owner 20.11): пульт самой колонки, её обновляет компьютер, а его нет рядом.
    const installAlone = async () => {
        if (!offer) return;
        const yes = await ask({ title: t.installAloneTitle(offer.version), text: t.installAloneText, ok: t.installOk });
        if (!yes) return;
        setBusy(true);
        setMessage(null);
        try {
            setStatus(await api.installUpdateAlone());
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    const date = offer?.date ? new Date(offer.date).toLocaleDateString(locale()) : null;
    const lead = !status.feed ? t.noFeed : checking ? t.checking : status.checkedAt ? t.noNewVersions(timeAgo(status.checkedAt)) : t.notChecked;
    const mayUpdate = can('system.update') && status.feed;
    return (
        <Section title={offer ? (title ?? t.updates) : title} label={title ?? t.updates} aside={offer ? t.version(status.current) : undefined}>
            {offer?.critical && (
                <Note tone="danger">
                    <p class="k-h3">{t.urgent}</p>
                    <p class="k-text">
                        {t.urgentText.trim()} {status.autoCritical ? t.urgentAuto : status.managedBy === 'pc' ? t.urgentByComputer : t.urgentManual}
                    </p>
                </Note>
            )}
            <div class="k-group">
                {offer ? (
                    <Row title={`${t.availableVersion}${offer.version}`} sub={offer.notes ? <span class="k-set-home-notes">{offer.notes}</span> : undefined} value={date ?? undefined} top={!!offer.notes} />
                ) : (
                    /* Nothing new: one row with the version and «Проверить». */
                    <Row
                        icon={
                            <Tile>
                                <KRefresh size={16} />
                            </Tile>
                        }
                        title={t.updates}
                        sub={`${capital(t.version(status.current))}. ${lead}`}
                        end={
                            mayUpdate && !status.canInstall && !stationUpdatePressable(step) ? (
                                <Button disabled={busy || status.installing} busy={busy} onClick={() => void check()}>
                                    {t.check}
                                </Button>
                            ) : undefined
                        }
                    />
                )}
                {mayUpdate && (offer || status.canInstall || stationUpdatePressable(step)) && (
                    <div class="k-set-home-block">
                        <div class="k-set-home-actions">
                            {status.canInstall && (
                                <Button kind="accent" busy={busy && !status.installing} disabled={busy || status.installing} onClick={() => void install()}>
                                    {status.installing ? t.installingShort : t.update}
                                </Button>
                            )}
                            {stationUpdatePressable(step) && (
                                <Button kind="dark" busy={busy} disabled={busy || !!computer?.live.updating} onClick={() => void installFromComputer()}>
                                    {busy || computer?.live.updating ? t.installingShort : step.kind === 'computerFirst' ? t.updateBoth(step.version) : tr.desk.updateTo(step.version)}
                                </Button>
                            )}
                            <Button disabled={busy || status.installing} onClick={() => void check()}>
                                {t.check}
                            </Button>
                            {!VIA && status.canInstallAlone && (
                                <Button disabled={busy} onClick={() => void installAlone()}>
                                    {t.installAlone}
                                </Button>
                            )}
                        </div>
                    </div>
                )}
            </div>
            {status.hint && offer && !fromComputer && <p class="k-sub">{status.hint}</p>}
            {/* Что компьютер сделает или почему не может — его словами (gateway/src/placement/watch.rs). */}
            {step?.kind === 'blocked' && <Note>{step.why}</Note>}
            {step?.kind === 'stationAhead' && <Note tone="warn">{t.stationAhead(step.station, step.computer)}</Note>}
            {step?.kind === 'follows' && <Done>{t.followsComputer(step.version)}</Done>}
            {viaStation && computer?.live.updating && <Done>{t.fromComputerStarted}</Done>}
            {viaStation && !computer?.live.updating && computer?.live.updateError && <Note tone="danger">{t.computerFailed(computer.live.updateError)}</Note>}
            {/* Пока ставится — об этом; не поставилось — почему, словами шлюза. На колонке новая версия сначала пробуется
                из памяти (gateway/src/updates/trial.rs). */}
            {status.trial ? (
                <Note tone={status.trial.phase === 'stuck' ? 'warn' : undefined}>
                    {status.trial.phase === 'trying'
                        ? t.trialTrying(status.trial.version, clock(status.trial.until))
                        : status.trial.phase === 'waiting'
                          ? t.trialWaiting(status.trial.version)
                          : t.trialStuck(status.trial.version, status.trial.message ?? '')}
                    {status.trial.appsPaused && ` ${t.trialAppsPaused}`}
                </Note>
            ) : (
                status.installing && <Done>{t.installing}</Done>
            )}
            {status.error && !status.installing && <Note tone="danger">{status.error}</Note>}
            {message && (message.ok ? <Done>{message.text}</Done> : <Note tone="danger">{message.text}</Note>)}
        </Section>
    );
}
