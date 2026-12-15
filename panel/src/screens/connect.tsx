import { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { ConnectJob, ConnectStepId, FoundStation, HubReach, StationCheck, StationNeighbour, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { KCheck, KChevron, KPhone, KSpeaker } from '../kit/icons';
import { Button, Chip, Field, Input, Note, Row, RowGroup, Section, SkeletonRows, TextArea, Tile } from '../kit/parts';
import { drawingOf } from '../stations';
import { confetti } from '../ui/confetti';
import { DuoWaveMark } from '../ui/duowave';
import { Mascot } from '../ui/mascot';
import { QrImage } from '../ui/qr-image';
import { Sheet, WinSection } from '../ui/sheet';
import { CharactersTab } from './characters';
import { FirstPassword, useWindowOnly } from '../ui/first-password';
import { VIA } from '../via';
import { outsideAddress } from './outside-access';
import '../kit/areas/set-home-connect.css';

/** «Шаг 2 из 4» — меткой в шапке мастера. */
const stepChip = (step: number) => <Chip>{tr.connect.stepOf(step, 4)}</Chip>;

/** A command, a path or an address inside a sentence. */
const Code = ({ children }: { children: ComponentChildren }) => <code class="k-set-home-connect-code">{children}</code>;

/** The buttons of a window's footer stand on the right, the main one last (boards `PcWindow`, `PhWindow`). */
const Foot = ({ children }: { children: ComponentChildren }) => (
    <>
        <span class="k-win-grow" />
        {children}
    </>
);

// «Подключить колонку»: мастер из плана открытия (docs/plans/open-source.md, раздел 6). Шлюз находит колонку,
// с согласия читает её настройки, показывает построчно, что изменит, и только по «Подключить» меняет: копия,
// два адреса, проверка, перезагрузка, «колонка пришла». Не пришла за 3 минуты — «Вернуть как было». Для тех, кто не
// пускает шлюз на колонку, — одна команда. Без root и SSH по вики шлюз колонку не подключает.

export const WIKI_ROOT = 'https://hackalice.me/start/';
export const WIKI_SSH = 'https://hackalice.me/start/ssh/';
/**
 * DuoWave на колонку без компьютера: строка, которую человек вводит на самой колонке, зайдя на неё по SSH
 * (station-client/station.sh). HTTP, а не HTTPS: в busybox колонки нет TLS.
 */
export const STATION_INSTALL_COMMAND = 'wget -qO- http://get.duowave.app/station.sh | sh';

const stepLabels = (): Record<ConnectStepId, string> => ({
    copy: tr.connect.stepCopy,
    remove: tr.connect.uninstallRemove,
    write: tr.connect.stepWrite,
    verify: tr.connect.stepVerify,
    reboot: tr.connect.stepReboot,
    arrive: tr.connect.stepArrive,
});

const restoreLabels = (): Partial<Record<ConnectStepId, string>> => ({
    write: tr.connect.restoreWrite,
    verify: tr.connect.restoreVerify,
    reboot: tr.connect.restoreReboot,
});

const uninstallLabels = (): Partial<Record<ConnectStepId, string>> => ({
    remove: tr.connect.uninstallRemove,
    verify: tr.connect.uninstallVerify,
    reboot: tr.connect.uninstallReboot,
});

/** Адрес шлюза, каким его видит колонка: адрес страницы, если он домашний; иначе его вводят. */
export function suggestedGateway(): string {
    const host = location.hostname;
    const home = /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(host) || host.endsWith('.local') || !host.includes('.');
    return home && host !== 'localhost' ? location.host : '';
}

/**
 * Свой пароль root колонки — когда вход без пароля не прошёл (тест на Windows 21.11: колонку с паролем подключить можно
 * было только строкой в .env). Шлюз хранит его зашифрованным и входит с ним дальше; не подошёл — не хранит. Берут и
 * первые шаги (screens/onb/speaker.tsx).
 */
export function RootPassword({ address, gateway, onChecked }: { address: string; gateway?: string; onChecked: (check: StationCheck) => void }) {
    const [password, setPassword] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const submit = async (event: Event): Promise<void> => {
        event.preventDefault();
        if (!password || busy) return;
        setBusy(true);
        setError(null);
        try {
            const result = await api.checkStation(address, gateway, password);
            setPassword('');
            if (result.problem === 'auth-failed') setError(tr.connect.rootPasswordWrong);
            onChecked(result);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <form class="flex flex-col gap-6" onSubmit={(event) => void submit(event)}>
            <label class="flex flex-col gap-6">
                <span class="win-label">{tr.connect.rootPasswordLabel}</span>
                <input
                    class="field"
                    type="password"
                    autoComplete="off"
                    value={password}
                    aria-label={tr.connect.rootPasswordLabel}
                    onInput={(event) => setPassword((event.target as HTMLInputElement).value)}
                />
                <span class="win-hint">{tr.connect.rootPasswordAbout}</span>
            </label>
            <button type="submit" class="dw-btn dw-btn-light" style={{ alignSelf: 'flex-start' }} disabled={!password || busy} aria-busy={busy || undefined}>
                {tr.connect.rootPasswordCheck}
            </button>
            {error && (
                <p class="win-callout m-0" role="alert">
                    {error}
                </p>
            )}
        </form>
    );
}

/**
 * «Разрешить в брандмауэре» прямо в мастере: компьютер — Windows, а колонка его не видит или не находится.
 * Брандмауэр Windows закрывает входящие: поиск колонок не слышит их ответов, а колонка не достучится до центра на
 * этом компьютере (тест 21.11). Одно разрешение DuoWave для частной сети, Windows спросит права на экране компьютера.
 * Не на Windows или без права менять настройки — ничего не рисует. `onAllowed` — поискать или проверить снова.
 */
export function AllowFirewall({ onAllowed }: { onAllowed?: () => void }) {
    const [windows, setWindows] = useState(false);
    const [busy, setBusy] = useState(false);
    const [done, setDone] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const allowed = can('settings.edit');
    useEffect(() => {
        if (!allowed) return;
        let alive = true;
        api.windowsNetwork()
            .then((view) => alive && setWindows(view.windows))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [allowed]);
    if (!allowed || !windows) return null;
    const allow = async (): Promise<void> => {
        if (busy) return;
        setBusy(true);
        setError(null);
        try {
            const view = await api.allowWindowsFirewall();
            // Разрешили, а сеть в Windows «Общедоступная» — входящие всё равно закрыты: совет шлюза, что сделать.
            setDone(view.likelyClosed && view.advice ? `${tr.connect.firewallDone} ${view.advice}` : tr.connect.firewallDone);
            onAllowed?.();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <div class="flex flex-col gap-6">
            {!done && <span class="win-hint">{tr.connect.firewallHint}</span>}
            {!done && (
                <button
                    type="button"
                    class="dw-btn dw-btn-light"
                    style={{ alignSelf: 'flex-start' }}
                    disabled={busy}
                    aria-busy={busy || undefined}
                    onClick={() => void allow()}
                >
                    {busy ? tr.connect.firewallAsking : tr.connect.firewallAllow}
                </button>
            )}
            {done && (
                <p class="win-callout is-calm m-0" role="status">
                    {done}
                </p>
            )}
            {error && (
                <p class="win-callout m-0" role="alert">
                    {error}
                </p>
            )}
        </div>
    );
}

/** Что пошло не так — словами, с тем, что делать. Берут и первые шаги (screens/onb/speaker.tsx). */
export function problemText(problem: string | undefined): string {
    switch (problem) {
        case 'no-ssh':
            return tr.connect.problemNoSsh;
        case 'no-config':
            return tr.connect.problemNoConfig;
        case 'host-key-changed':
            return tr.connect.problemHostKeyChanged;
        case 'auth-failed':
            return tr.connect.problemAuthFailed;
        case 'unreachable':
            return tr.connect.problemUnreachable;
        case 'station-off':
            return tr.connect.problemStationOff;
        case 'no-route':
            return tr.connect.problemNoRoute;
        case 'ssh-slow':
            return tr.connect.problemSshSlow;
        case 'ssh-closed':
            return tr.connect.problemSshClosed;
        case 'no-connect':
            return tr.connect.problemNoConnect;
        case 'no-arrival':
            return tr.connect.problemNoArrival;
        default:
            return problem ?? tr.connect.problemOther;
    }
}

function where(pointsTo: 'yandex' | 'gateway' | 'other' | undefined): string {
    return pointsTo === 'yandex' ? tr.connect.pointsYandex : pointsTo === 'gateway' ? tr.connect.pointsGateway : tr.connect.pointsOther;
}

type StepState = ConnectJob['steps'][number]['state'];

/**
 * The steps of a job on the speaker, drawn as the steps of the board `SetAdd`: a round mark (its number, a tick when
 * done, a spinner while it runs), the step, and a word for its state.
 */
function Steps({ job, labels }: { job: ConnectJob; labels: Partial<Record<ConnectStepId, string>> }) {
    const t = tr.connect;
    const words: Partial<Record<StepState, string>> = {
        done: t.stateDone,
        running: t.stateRunning,
        failed: t.stateFailed,
        skipped: t.stateSkipped,
    };
    return (
        <ol class="k-group k-set-home-connect-steps">
            {job.steps.map((step, at) => (
                <li key={step.id} class={`k-row is-compact k-set-home-connect-step is-${step.state}`}>
                    <span class={`k-set-home-connect-mark is-${step.state}`} aria-hidden="true">
                        {step.state === 'done' ? (
                            <KCheck size={14} />
                        ) : step.state === 'running' ? (
                            <span class="k-spinner" />
                        ) : step.state === 'failed' ? (
                            '!'
                        ) : step.state === 'skipped' ? (
                            '–'
                        ) : (
                            at + 1
                        )}
                    </span>
                    <span class="k-row-main">
                        <span class="k-row-t">{labels[step.id] ?? step.id}</span>
                    </span>
                    {words[step.state] && <span class="k-row-value">{words[step.state]}</span>}
                </li>
            ))}
        </ol>
    );
}

/**
 * Команда, которую нельзя ни потерять, ни опечатать: выделяется целиком, копируется кнопкой. Ею же лист «Подключить
 * шлюз» даёт текст подключения (screens/helper-pc.tsx), а лист «Подключить агента» — строки для его настроек
 * (screens/agent-connect.tsx): со своей подписью поля и своей высотой.
 */
export function Command({ text, label = tr.connect.commandLabel, rows = 3 }: { text: string; label?: string; rows?: number }) {
    const [copied, setCopied] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    // Другой текст — ещё не скопирован.
    useEffect(() => setCopied(false), [text]);
    const copy = async () => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
        } catch {
            // Буфер обмена — только на HTTPS: выделим, а скопирует человек.
            box.current?.querySelector('textarea')?.select();
        }
    };
    return (
        <div class="k-set-home-connect-command" ref={box}>
            <TextArea
                class="k-set-home-connect-cmd"
                readOnly
                rows={rows}
                value={text}
                aria-label={label}
                onFocus={(event) => event.currentTarget.select()}
            />
            <Button size="sm" onClick={() => void copy()}>
                {copied ? tr.connect.copied : tr.connect.copy}
            </Button>
        </div>
    );
}

// Первый запуск в четыре шага (docs/plans/panel-rebuild.md, этап 5): найти → проверить → кто будет отвечать → «скажите…».
// Шаг 2 — проверка и подключение (consent, plan, manual, progress); шаг 3 — персонаж (who); шаг 4 — готово (ready).
type Step = 'find' | 'consent' | 'plan' | 'manual' | 'progress' | 'who' | 'ready';

/** Порт, на который колонка пойдёт к шлюзу: из адреса «хост:порт», без него — порт самого шлюза (own). */
export function gatewayPort(address: string, own = 80): number {
    const port = /:(\d+)\s*$/.exec(address.trim())?.[1];
    return port ? Number(port) : own;
}

/**
 * Главный экран, пока колонок нет: что нужно, что сделает мастер и как вернуть как было — и кнопка, которая его
 * открывает. Без права управлять колонками — только что их подключает администратор.
 */
export function ConnectFirstCard({ onConnect }: { onConnect: () => void }) {
    const mayManage = can('stations.manage');
    return (
        <section class="card glass flex flex-col gap-12" aria-labelledby="connect-first-h">
            <h2 id="connect-first-h" class="t-title m-0">
                {tr.connect.firstTitle}
            </h2>
            <p class="t-meta m-0 c-text">
                {tr.connect.firstIntro}
            </p>
            <ol class="t-meta m-0 connect-first-steps">
                <li>
                    {tr.connect.firstStep1Before}{' '}
                    <a href={WIKI_ROOT} target="_blank" rel="noreferrer">
                        {tr.connect.wikiHackalice}
                    </a>
                    {tr.connect.firstStep1After}
                </li>
                <li>{tr.connect.firstStep2}</li>
                <li>{tr.connect.firstStep3}</li>
            </ol>
            {mayManage ? (
                <button class="dash-done" onClick={onConnect}>
                    {tr.connect.connectSpeaker}
                </button>
            ) : (
                <p class="t-caption m-0">{tr.connect.adminConnects}</p>
            )}
        </section>
    );
}

/**
 * «Пульт на телефоне»: адрес этого компьютера в домашней сети — открыть на телефоне в той же сети. Пока пароля нет
 * (вошли окном приложения), сначала пароль: без него телефон не войдёт (docs/plans/onboarding-computer.md, часть K).
 * A section of framed rows: it stands the same in the wizard's last window and on the page «Добавить устройство».
 */
export function PhoneLine() {
    const { windowOnly, reread } = useWindowOnly();
    const [addresses, setAddresses] = useState<string[] | null>(null);
    // The hub's addresses in its private networks (docs/plans/self-host.md, stage 1): a hub on a server has no home
    // Wi-Fi, a phone reaches it through Tailscale, NetBird or WireGuard. Only those that count as home: others would
    // not let the panel in.
    const [privates, setPrivates] = useState<HubReach[]>([]);
    // The address whose QR is open: a phone's camera opens the panel by it (docs/plans/self-host.md, stage 1).
    const [shown, setShown] = useState<string | null>(null);
    // The panel at the home's outside address, while «Внешний пульт» is on (docs/plans/self-host-stage3.md, 2.9).
    const [outside, setOutside] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        if (can('users.manage') && !VIA)
            void Promise.all([api.outsideAccess(), api.outsideRelay()])
                .then(([access, relay]) => alive && setOutside(access.on ? outsideAddress(relay.relay) : null))
                .catch(() => undefined);
        void api
            .placement()
            .then((view) => alive && setAddresses(view.homeAddresses ?? []))
            .catch(() => alive && setAddresses([]));
        if (can('settings.edit'))
            void api
                .homeNetworks()
                .then((view) => alive && setPrivates(view.reaches.filter((reach) => reach.kind !== 'lan' && reach.home && !reach.public)))
                .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);
    const t = tr.connect;
    if (windowOnly) {
        return (
            <Section title={t.phoneTitle} group>
                <div class="k-set-home-connect-box">
                    <FirstPassword onDone={reread} />
                </div>
            </Section>
        );
    }
    // Пока адрес идёт — место под строкой, чтобы она не сдвинула окно, когда придёт.
    if (addresses === null)
        return (
            <Section title={t.phoneTitle}>
                <SkeletonRows rows={1} icon label={tr.ui.loading} />
            </Section>
        );
    const host = addresses[0];
    if (!host && !privates.length && !outside) return null;
    // Шлюз отдаёт адрес уже с портом, если он не 80 (station_connect.rs, home_addresses): свой порт — только адресу без него.
    const withPort = !host || /:\d+$/.test(host) || !location.port ? host : `${host}:${location.port}`;
    const port = location.port ? `:${location.port}` : '';
    const phone = (
        <Tile>
            <KPhone size={16} />
        </Tile>
    );
    const home = host ? `http://${withPort}/panel/` : '';
    return (
        <>
            <Section title={t.phoneTitle} group>
                {host && <Row icon={phone} title={<span class="k-mono">{home}</span>} sub={t.phoneText} onClick={() => setShown(home)} label={t.phoneQrOpen} />}
                {privates.map((reach) => {
                    const address = reach.address.includes(':') ? `[${reach.address}]` : reach.address;
                    const name = tr.settings.homeNetworksKind[reach.kind];
                    const url = `http://${address}${port}/panel/`;
                    return (
                        <Row
                            key={reach.address}
                            icon={phone}
                            title={<span class="k-mono">{url}</span>}
                            sub={t.phonePrivate(name)}
                            onClick={() => setShown(url)}
                            label={t.phoneQrOpen}
                        />
                    );
                })}
                {outside && (
                    <Row
                        icon={phone}
                        title={<span class="k-mono">{outside}</span>}
                        sub={tr.outside.phoneOutside}
                        onClick={() => setShown(outside)}
                        label={t.phoneQrOpen}
                    />
                )}
            </Section>
            {shown && (
                <Sheet title={t.phoneTitle} icon={phone} onClose={() => setShown(null)}>
                    <p class="k-text">{t.phoneQrText}</p>
                    <QrImage text={shown} label={t.phoneQrOpen} />
                    <p class="k-text k-mono">{shown}</p>
                </Sheet>
            )}
        </>
    );
}

/**
 * Мастер подключения: от поиска колонки до «скажите колонке…» (этап 5). onConnected — на главную: имя и вид предложит плашка
 * там же; onOpenBrain — «Мозг»,
 * где добавляют свою модель (без неё отвечает Яндекс).
 */
export function ConnectSheet({
    onClose,
    onConnected,
    onOpenBrain,
    initial,
    bare = false,
}: {
    onClose: () => void;
    onConnected: (device: string) => void;
    onOpenBrain?: () => void;
    /** Колонка и адрес шлюза заранее: «Переподключить», когда шлюз сменил порт. */
    initial?: { address: string; gateway: string };
    /** Первые шаги (docs/plans/onboarding.md): персонаж и «готово» — их шаги, мастер кончается подключением. */
    bare?: boolean;
}) {
    const [step, setStep] = useState<Step>('find');
    const [found, setFound] = useState<FoundStation[] | null>(null);
    // Поиск на Windows ничего не нашёл: что на компьютере может его закрывать (брандмауэр, общедоступная сеть).
    const [whyNone, setWhyNone] = useState<string | null>(null);
    const [address, setAddress] = useState(initial?.address ?? '');
    const [gateway, setGateway] = useState(initial?.gateway ?? suggestedGateway());
    /** Порт самого шлюза: на него колонка пойдёт, если адрес введён без порта. */
    const [ownPort, setOwnPort] = useState(80);
    const [check, setCheck] = useState<StationCheck | null>(null);
    const [job, setJob] = useState<ConnectJob | null>(null);
    /** Что сейчас делается: прочитать колонку, подключить, вернуть как было. Кнопки ждут, крутится — у того, что нажали. */
    const [doing, setDoing] = useState<'read' | 'connect' | 'restore' | null>(null);
    const busy = doing !== null;
    const [error, setError] = useState<string | null>(null);

    // Колонка вышла на связь — салют, один раз за подключение.
    const cheered = useRef<string | null>(null);
    useEffect(() => {
        if (job?.status !== 'done' || job.kind === 'restore' || cheered.current === job.id) return;
        cheered.current = job.id;
        confetti();
    }, [job?.id, job?.status]);

    /** ДиВи ведёт мастер: в шапке каждого шага он живой и оглядывается (mascot/src/mark.ts, 'lively'). */
    const guide = <DuoWaveMark size={40} live idle="lively" />;

    useEffect(() => {
        let live = true;
        api.discoverStations(true)
            .then((result) => {
                if (!live) return;
                setFound(result.stations);
                setWhyNone(result.whyNone ?? null);
                if (result.port) setOwnPort(result.port);
                // Пульт открыт с этого компьютера (127.0.0.1): адрес для колонки подскажет сам шлюз.
                if (result.gateway?.length) setGateway((current) => current || result.gateway![0]);
            })
            .catch(() => live && setFound([]));
        return () => {
            live = false;
        };
    }, []);

    // Подключение идёт на шлюзе: пульт смотрит на него, пока оно не кончится.
    useEffect(() => {
        if (!job || job.status !== 'running') return;
        const timer = setInterval(() => {
            api.connectJob(job.id)
                .then(setJob)
                .catch(() => undefined);
        }, 1200);
        return () => clearInterval(timer);
    }, [job?.id, job?.status]);

    const run = async (what: 'read' | 'connect' | 'restore', work: () => Promise<void>) => {
        setDoing(what);
        setError(null);
        try {
            await work();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setDoing(null);
        }
    };

    const read = () =>
        run('read', async () => {
            const result = await api.checkStation(address.trim(), gateway.trim() || undefined);
            setCheck(result);
            setStep('plan');
        });
    const connect = () =>
        run('connect', async () => {
            setJob(await api.connectStation(check!.address, gateway.trim()));
            setStep('progress');
        });
    const restore = () =>
        run('restore', async () => {
            setJob(await api.restoreStation(check!.address, 'previous'));
        });

    const t = tr.connect;
    const problem = error && <Note tone="danger">{error}</Note>;

    if (step === 'find')
        return (
            <Sheet
                title={t.findTitle}
                about={t.findHint}
                meta={stepChip(1)}
                icon={guide}
                onClose={onClose}
                footer={
                    <Foot>
                        <Button onClick={onClose}>{t.cancel}</Button>
                        <Button kind="dark" disabled={!address.trim()} onClick={() => setStep('consent')}>
                            {t.next}
                        </Button>
                    </Foot>
                }
            >
                {found === null ? (
                    <WinSection title={t.foundLabel}>
                        <SkeletonRows rows={2} icon label={t.searching} />
                    </WinSection>
                ) : found.length ? (
                    <WinSection title={t.foundLabel}>
                        <div class="k-group" role="radiogroup" aria-label={t.foundLabel}>
                            {found.map((station) => {
                                const on = address === station.address;
                                return (
                                    <button
                                        key={station.address}
                                        type="button"
                                        role="radio"
                                        aria-checked={on}
                                        class="k-row k-row-link"
                                        onClick={() => setAddress(station.address)}
                                    >
                                        <Tile>
                                            <KSpeaker size={16} />
                                        </Tile>
                                        <span class="k-row-main">
                                            <span class="k-row-t">
                                                {station.txt.platform
                                                    ? drawingOf(null, station.txt.platform).title
                                                    : station.name || t.speakerDefault}
                                            </span>
                                            <span class="k-row-s">
                                                <Code>{station.address}</Code> · {station.ssh ? t.sshYes : t.sshNo}
                                            </span>
                                        </span>
                                        <span class="k-set-home-connect-radio" aria-hidden="true">
                                            {on && <KCheck size={14} />}
                                        </span>
                                    </button>
                                );
                            })}
                        </div>
                    </WinSection>
                ) : (
                    <>
                        <Note>
                            {t.noneFound}
                            {whyNone && ` ${whyNone}`}
                        </Note>
                        <AllowFirewall
                            onAllowed={() =>
                                void api
                                    .discoverStations(true)
                                    .then((result) => {
                                        setFound(result.stations);
                                        setWhyNone(result.whyNone ?? null);
                                    })
                                    .catch(() => undefined)
                            }
                        />
                    </>
                )}
                <Field label={t.addressLabel}>
                    {(id) => (
                        <Input
                            id={id}
                            value={address}
                            inputMode="decimal"
                            placeholder={t.addressPlaceholder}
                            onInput={(event) => setAddress(event.currentTarget.value)}
                            onKeyDown={(event) => {
                                if (event.key === 'Enter' && address.trim()) setStep('consent');
                            }}
                        />
                    )}
                </Field>
                <p class="k-sub">
                    {t.lanHint}{' '}
                    <a class="k-link" href={WIKI_ROOT} target="_blank" rel="noreferrer">
                        {t.wikiStep1}
                    </a>
                    {t.lanHintMid}{' '}
                    <a class="k-link" href={WIKI_SSH} target="_blank" rel="noreferrer">
                        {t.wikiStep2}
                    </a>
                    .
                </p>
            </Sheet>
        );

    if (step === 'consent')
        return (
            <Sheet
                title={t.consentTitle}
                meta={
                    <>
                        {stepChip(2)}
                        <Chip>{address.trim()}</Chip>
                    </>
                }
                icon={guide}
                onClose={onClose}
                footer={
                    <Foot>
                        <Button disabled={busy} onClick={() => setStep('find')}>
                            {t.back}
                        </Button>
                        <Button kind="dark" busy={busy} onClick={() => void read()}>
                            {busy ? t.reading : t.read}
                        </Button>
                    </Foot>
                }
            >
                <p class="k-text">{t.consentText}</p>
                <Field label={t.gatewayAddress} note={t.portNote(gatewayPort(gateway, ownPort))}>
                    {(id) => (
                        <Input
                            id={id}
                            value={gateway}
                            placeholder={t.gatewayPlaceholder}
                            onInput={(event) => setGateway(event.currentTarget.value)}
                        />
                    )}
                </Field>
                {problem}
            </Sheet>
        );

    if (step === 'plan' && check) {
        const facts = check.facts;
        const ready = !check.problem && !!facts && !!check.target;
        const neighbours = check.neighbours ?? [];
        const blocked = neighbours.some((neighbour) => neighbour.severity === 'blocks');
        const factChips = facts
            ? [
                  facts.deviceType ? drawingOf(null, facts.deviceType).title : null,
                  facts.softwareVersion ? t.firmware(facts.softwareVersion) : null,
              ].filter((fact): fact is string => !!fact)
            : [];
        return (
            <Sheet
                title={check.problem ? t.planCannot : check.connected ? t.planAlready : t.planTitle}
                icon={guide}
                meta={
                    <>
                        {stepChip(2)}
                        {factChips.map((fact) => (
                            <Chip key={fact}>{fact}</Chip>
                        ))}
                        <Chip>{check.address}</Chip>
                    </>
                }
                onClose={onClose}
                footer={
                    <Foot>
                        <Button disabled={busy} onClick={() => setStep('consent')}>
                            {t.back}
                        </Button>
                        {ready && !check.connected && (
                            <>
                                <Button disabled={busy} onClick={() => setStep('manual')}>
                                    {t.doItMyself}
                                </Button>
                                <Button
                                    kind="dark"
                                    disabled={busy || !gateway.trim()}
                                    busy={doing === 'connect'}
                                    onClick={() => void connect()}
                                >
                                    {doing === 'connect' ? t.connecting : blocked ? t.connectAnyway : t.connect}
                                </Button>
                            </>
                        )}
                    </Foot>
                }
            >
                {!check.problem && (
                    <Neighbours
                        found={neighbours}
                        address={check.address}
                        busy={busy}
                        checking={doing === 'read'}
                        onCheck={() => void read()}
                        onChanged={() => api.checkStation(check.address, gateway.trim() || undefined).then(setCheck)}
                    />
                )}
                {check.problem ? (
                    <>
                        <Note tone="warn">
                            {problemText(check.problem)}{' '}
                            {(check.problem === 'no-ssh' || check.problem === 'auth-failed') && (
                                <a class="k-link" href={WIKI_SSH} target="_blank" rel="noreferrer">
                                    {t.sshWiki}
                                </a>
                            )}
                        </Note>
                        {check.problem === 'auth-failed' && (
                            <RootPassword address={check.address} gateway={gateway.trim() || undefined} onChecked={setCheck} />
                        )}
                        {(check.problem === 'no-route' || check.problem === 'no-connect') && (
                            <AllowFirewall onAllowed={() => void read()} />
                        )}
                    </>
                ) : check.connected ? (
                    <p class="k-text">{t.alreadyOnGateway}</p>
                ) : (
                    facts &&
                    check.target && (
                        <>
                            <WinSection title={t.planCaption} group>
                                <Row
                                    title={t.planVoiceServer}
                                    sub={
                                        <>
                                            <Code>{facts.addresses.url}</Code> → <Code>{check.target.url}</Code>
                                        </>
                                    }
                                />
                                <Row
                                    title={t.planQuic}
                                    sub={
                                        <>
                                            <Code>{facts.addresses.quic || t.emptyWord}</Code>
                                            {t.planQuicAfter}
                                        </>
                                    }
                                />
                                <Row
                                    title={t.planFwTitle}
                                    sub={
                                        <>
                                            {t.planFwBefore} <Code>/data/opt/duowave</Code>
                                            {t.planFwAfter} <Code>/data/opt/duowave/restore.sh</Code>.
                                        </>
                                    }
                                />
                                <Row title={t.planRebootTitle} sub={t.planReboot} />
                            </WinSection>
                            {facts.pointsTo === 'gateway' ? (
                                <Note tone="warn">
                                    {t.otherGatewayBefore} <Code>{facts.addresses.url}</Code>
                                    {t.otherGatewayAfter}
                                </Note>
                            ) : (
                                <Note>{t.voiceGoes(where(facts.pointsTo))}</Note>
                            )}
                            {check.updates === 'on' && (
                                <Note tone="warn">
                                    {t.updatesBefore}{' '}
                                    <a class="k-link" href={WIKI_SSH} target="_blank" rel="noreferrer">
                                        {t.updatesLink}
                                    </a>
                                    .
                                </Note>
                            )}
                            {check.copy?.refused === 'firmware-changed' && <Note tone="warn">{t.firmwareChanged}</Note>}
                            {check.copy?.refused === 'gateway-off' && <Note>{t.gatewayOff}</Note>}
                            {check.dataFreeKb !== undefined && check.dataFreeKb < 2048 && <Note>{t.lowSpace}</Note>}
                        </>
                    )
                )}
                {problem}
            </Sheet>
        );
    }

    if (step === 'manual' && check) {
        const command = `ssh -p 2222 root@${check.address} 'wget -qO- http://${gateway.trim()}/station/connect.sh | sh'`;
        return (
            <Sheet
                title={t.manualTitle}
                about={t.manualAbout}
                icon={guide}
                onClose={onClose}
                footer={
                    <Foot>
                        <Button onClick={() => setStep('plan')}>{t.back}</Button>
                    </Foot>
                }
            >
                <Command text={command} />
                <p class="k-sub">
                    {t.manualBefore} <Code>ssh -p 2222 root@{check.address} sh /data/opt/duowave/restore.sh</Code>
                    {t.manualAfter}
                </p>
            </Sheet>
        );
    }

    // Шаг 3: подключена — первое решение человека, приятное и понятное: кто будет отвечать. Персонаж — это голос и манера.
    if (step === 'who' && job?.device)
        return (
            <Sheet
                title={t.whoTitle}
                about={t.whoHint}
                meta={
                    <>
                        {stepChip(3)}
                        <Chip>{t.pillYandex}</Chip>
                    </>
                }
                onClose={onClose}
                footer={
                    <Foot>
                        <Button kind="dark" onClick={() => setStep('ready')}>
                            {t.next}
                        </Button>
                    </Foot>
                }
            >
                <p class="k-text">{t.connectedNote}</p>
                <CharactersTab />
            </Sheet>
        );

    // Шаг 4: готово — живой голос. Имя и вид колонки — позже, плашкой на главной; пульт на телефоне — по адресу.
    if (step === 'ready' && job?.device) {
        const device = job.device;
        return (
            <Sheet
                title={t.readyTitle}
                meta={stepChip(4)}
                onClose={() => onConnected(device)}
                footer={
                    <Foot>
                        <Button kind="dark" onClick={() => onConnected(device)}>
                            {t.finish}
                        </Button>
                    </Foot>
                }
            >
                {/* The mascot rejoices with the confetti (the effect above): enters `success` with its own move. */}
                <div class="k-set-home-connect-hero">
                    <Mascot mood="success" enter class="k-set-home-connect-mascot" />
                </div>
                <Note icon={<KSpeaker size={18} />}>
                    <span class="k-set-home-connect-stack">
                        <span class="k-sub">{t.sayToSpeaker}</span>
                        <span class="k-h3">{t.sayExample}</span>
                    </span>
                </Note>
                <PhoneLine />
            </Sheet>
        );
    }

    // progress: подключение, а при «не пришла» — откат на том же экране. Закрыть, когда кончилось, — крестиком.
    const restoring = job?.kind === 'restore';
    return (
        <Sheet
            title={restoring ? t.restoringTitle : t.connectingTitle}
            meta={check?.address ? <Chip>{check.address}</Chip> : undefined}
            onClose={onClose}
            dismissable={job?.status !== 'running'}
            footer={
                job?.status === 'done' && !restoring ? (
                    <Foot>
                        <Button kind="dark" onClick={() => (bare && job.device ? onConnected(job.device) : setStep('who'))}>
                            {t.next}
                        </Button>
                    </Foot>
                ) : job?.status === 'timeout' ? (
                    <Foot>
                        <Button disabled={busy} onClick={onClose}>
                            {t.keep}
                        </Button>
                        <Button kind="dark" disabled={busy} busy={doing === 'restore'} onClick={() => void restore()}>
                            {t.restoreBack}
                        </Button>
                    </Foot>
                ) : job?.status === 'running' ? (
                    <Foot>
                        <Button kind="dark" busy>
                            {t.wait}
                        </Button>
                    </Foot>
                ) : undefined
            }
        >
            {!restoring && (
                <div class="k-set-home-connect-hero">
                    {/* The mascot follows the job: thinks while connecting, glad when it came, sad when it did not. */}
                    <Mascot
                        mood={job?.status === 'running' ? 'think' : job?.status === 'done' ? 'success' : job?.status === 'timeout' || job?.status === 'failed' ? 'sad' : 'idle'}
                        class="k-set-home-connect-mascot"
                    />
                </div>
            )}
            {job && <Steps job={job} labels={restoring ? restoreLabels() : stepLabels()} />}
            {job?.status === 'timeout' && (
                <Note tone="warn">
                    {problemText('no-arrival')} {t.timeoutHint(gatewayPort(gateway, ownPort))}
                </Note>
            )}
            {job?.status === 'timeout' && <AllowFirewall />}
            {job?.status === 'failed' && (
                <Note tone="danger">
                    {problemText(job.error)}
                    {job.copy ? t.ourCopy(job.copy) : ''}
                </Note>
            )}
            {job?.status === 'done' && restoring && (
                <p class="k-sub" role="status">
                    {t.restoredOk}
                </p>
            )}
            {problem}
        </Sheet>
    );
}

/** «Вернуть к Яндексу»: прежние адреса голосового сервера и перезагрузка — по подтверждению. DuoWave остаётся. */
export function RestoreSheet(props: { address: string; name: string; onClose: () => void }) {
    return <WayBackSheet {...props} mode="restore" />;
}

/** «Удалить DuoWave с колонки»: uninstall.sh по SSH, проверка, что ничего нашего не осталось, перезагрузка. */
export function UninstallSheet(props: { address: string; name: string; onClose: () => void }) {
    return <WayBackSheet {...props} mode="uninstall" />;
}

function WayBackSheet({
    address,
    name,
    onClose,
    mode,
}: {
    address: string;
    name: string;
    onClose: () => void;
    mode: 'restore' | 'uninstall';
}) {
    const removing = mode === 'uninstall';
    const [job, setJob] = useState<ConnectJob | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        if (!job || job.status !== 'running') return;
        const timer = setInterval(() => {
            api.connectJob(job.id)
                .then(setJob)
                .catch(() => undefined);
        }, 1200);
        return () => clearInterval(timer);
    }, [job?.id, job?.status]);

    const start = async () => {
        setBusy(true);
        setError(null);
        try {
            setJob(await (removing ? api.uninstallStation(address) : api.restoreStation(address)));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    const t = tr.connect;
    return (
        <Sheet
            title={removing ? t.uninstallTitle : t.restoreTitle}
            meta={
                <>
                    <Chip>{name}</Chip>
                    <Chip>{address}</Chip>
                </>
            }
            onClose={onClose}
            dismissable={job?.status !== 'running'}
            footer={
                !job ? (
                    <Foot>
                        <Button disabled={busy} onClick={onClose}>
                            {t.cancel}
                        </Button>
                        <Button kind="dark" busy={busy} onClick={() => void start()}>
                            {busy ? t.starting : removing ? t.uninstall : t.restore}
                        </Button>
                    </Foot>
                ) : job.status === 'running' ? (
                    <Foot>
                        <Button kind="dark" busy>
                            {t.wait}
                        </Button>
                    </Foot>
                ) : undefined
            }
        >
            {!job ? (
                <p class="k-text">{removing ? t.uninstallText : t.restoreText}</p>
            ) : (
                <Steps job={job} labels={removing ? uninstallLabels() : restoreLabels()} />
            )}
            {job?.status === 'failed' && (
                <Note tone="danger">
                    {problemText(job.error)} {t.withoutGateway}{' '}
                    <Code>
                        ssh -p 2222 root@{address} sh /data/opt/duowave/{removing ? 'uninstall.sh' : 'restore.sh'}
                    </Code>
                </Note>
            )}
            {job?.status === 'done' && (
                <p class="k-sub" role="status">
                    {removing ? t.uninstallDone : t.restoreDone}
                </p>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/** Слова о чужом на колонке: имя, чем мешает, как выключить его же способом и как включить обратно. */
interface NeighbourWords {
    name: string;
    why: string;
    off: string;
    cmd: string;
    back: string;
}

/**
 * Что на колонке может помешать DuoWave — до кнопки «Подключить», как и все предупреждения. Каждое — строкой, что
 * раскрывается: метка и имя видны сразу, чем мешает и как выключить — по нажатию. Важное (с ним DuoWave не заработает)
 * помечено «Мешает», чтобы его раскрыли. У мода со своим выключателем — «Выключить»: шлюз выполнит команду самого мода
 * (ничего не удаляя) после «Да», а пульт посмотрит колонку снова. Остальное человек выключает сам.
 */
function Neighbours({
    found,
    address,
    busy,
    checking,
    onCheck,
    onChanged,
}: {
    found: StationNeighbour[];
    address: string;
    /** Мастер занят (читает колонку, подключает): «Проверить снова» ждёт. */
    busy: boolean;
    /** Колонку читают заново по «Проверить снова». */
    checking: boolean;
    onCheck: () => void;
    onChanged: () => Promise<void>;
}) {
    const [asking, setAsking] = useState<string | null>(null);
    const [working, setWorking] = useState<string | null>(null);
    const [failed, setFailed] = useState<{ id: string; text: string } | null>(null);
    if (!found.length) return null;
    const t = tr.connect;
    const known = t.neighbour as Record<string, NeighbourWords | undefined>;
    const blocking = found.some((neighbour) => neighbour.severity === 'blocks');
    const turnOff = async (id: string) => {
        setWorking(id);
        setFailed(null);
        try {
            await api.turnOffStationMod(address, id);
            setAsking(null);
            await onChanged();
        } catch (e) {
            setFailed({ id, text: problemOf(e) });
        } finally {
            setWorking(null);
        }
    };
    return (
        <WinSection title={t.neighboursTitle} aside={found.length}>
            {blocking && <Note tone="warn">{t.neighboursOpen}</Note>}
            <RowGroup>
                {found.map((neighbour) => {
                    const words = known[neighbour.id];
                    const memory = neighbour.id === 'low-memory' ? neighbour.detail : undefined;
                    const blocks = neighbour.severity === 'blocks';
                    // В строке — только имя файла: полный путь внутри.
                    const short = neighbour.detail && !memory ? neighbour.detail.split('/').pop() : undefined;
                    return (
                        <details key={`${neighbour.id} ${neighbour.detail ?? ''}`} class="k-set-home-connect-fold">
                            <summary class="k-row k-row-link">
                                <span class="k-row-main">
                                    <span class="k-row-t">{words?.name ?? neighbour.id}</span>
                                    {short && (
                                        <span class="k-row-s">
                                            <Code>{short}</Code>
                                        </span>
                                    )}
                                    {memory && <span class="k-row-s">{t.megabytes(memory)}</span>}
                                </span>
                                <span class="k-row-value">
                                    <Chip tone={neighbour.off ? 'outline' : blocks ? 'warn' : undefined}>
                                        {neighbour.off ? t.neighboursOff : blocks ? t.neighboursBlocks : t.neighboursWarns}
                                    </Chip>
                                </span>
                                <KChevron size={16} class="k-row-chev" />
                            </summary>
                            <div class="k-set-home-connect-fold-body">
                                {neighbour.detail && !memory && <Code>{neighbour.detail}</Code>}
                                <p class="k-text">{neighbour.off ? t.offNote : memory ? t.freeMemory(memory) : words?.why}</p>
                                {!neighbour.off && words?.off && (
                                    <p class="k-sub">
                                        {words.off}
                                        {words.cmd && (
                                            <>
                                                {' '}
                                                <Code>{words.cmd}</Code>
                                            </>
                                        )}
                                    </p>
                                )}
                                {neighbour.switch && asking !== neighbour.id && (
                                    <div class="k-chips">
                                        <Button size="sm" disabled={working !== null} onClick={() => setAsking(neighbour.id)}>
                                            {t.turnOff}
                                        </Button>
                                    </div>
                                )}
                                {neighbour.switch && asking === neighbour.id && (
                                    <Note>
                                        <div class="k-set-home-connect-stack">
                                            <p class="k-text">{t.turnOffAsk}</p>
                                            <Code>{neighbour.switch}</Code>
                                            {words?.back && (
                                                <p class="k-sub">
                                                    {t.turnBack} <Code>{words.back}</Code>
                                                </p>
                                            )}
                                            <div class="k-chips">
                                                <Button
                                                    size="sm"
                                                    kind="outline"
                                                    disabled={working !== null && working !== neighbour.id}
                                                    busy={working === neighbour.id}
                                                    onClick={() => void turnOff(neighbour.id)}
                                                >
                                                    {working === neighbour.id ? t.turningOff : t.turnOffYes}
                                                </Button>
                                                <Button size="sm" kind="ghost" disabled={working !== null} onClick={() => setAsking(null)}>
                                                    {t.cancel}
                                                </Button>
                                            </div>
                                        </div>
                                    </Note>
                                )}
                                {neighbour.off && words?.back && (
                                    <p class="k-sub">
                                        {t.turnBack} <Code>{words.back}</Code>
                                    </p>
                                )}
                                {failed?.id === neighbour.id && <Note tone="danger">{failed.text}</Note>}
                            </div>
                        </details>
                    );
                })}
            </RowGroup>
            <p class="k-sub">{t.neighboursNote}</p>
            <div class="k-chips">
                <Button size="sm" disabled={busy} busy={checking} onClick={onCheck}>
                    {checking ? t.reading : t.checkAgain}
                </Button>
            </div>
        </WinSection>
    );
}
