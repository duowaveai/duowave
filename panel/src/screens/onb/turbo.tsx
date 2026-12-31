// Первые шаги → «Что даёт этот компьютер» (docs/plans/home-setup-flow.md, этап 3; холст «Онбординг», доска
// TurboGives): компьютер только что вошёл в дом по коду и сразу помогает колонке-центру. Здесь — что он даёт (слух,
// голос, модель, сообщения: те же переключатели, что у Турбо на столе), «Не давать компьютеру спать» (в приложении) и
// связь с колонкой: достаёт ли она до компьютера, а на Windows — «Разрешить в брандмауэре». Дальше — стол дома.

import { useEffect, useState } from 'preact/hooks';

import { HelperPart, StationGatewayView, api, can, problemOf } from '../../api';
import { answerJoin, useHomeJoins } from '../../home-join';
import { readHomeDevices } from '../../home-devices';
import { tr } from '../../i18n';
import { KComputer, KExternal } from '../../kit/icons';
import { Button, Note, State } from '../../kit/parts';
import { clock } from '../../time';
import { PasswordSheet, useWindowOnly } from '../../ui/first-password';
import { askAtOnce } from '../../ui/permissions';
import { Sheet } from '../../ui/sheet';
import { Step, Steps } from '../../ui/steps';
import { Switch } from '../../ui/switch';
import { AllowFirewall } from '../connect';
import { KeepAwake, parts } from '../helper-pc';
import { NetworkAccess } from './net-access';
import { notePick } from './record';

export function TurboStep({ station, name, onDone }: { station: string; name: string; onDone: () => void }) {
    const t = tr.onboarding;
    const [view, setView] = useState<StationGatewayView | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const read = async (): Promise<void> => {
        const placement = await api.placement(station).catch(() => null);
        if (placement?.station) setView(placement.station);
    };
    // Связь колонки с компьютером видна не сразу: колонка смотрит на него раз в несколько секунд.
    useEffect(() => {
        void read();
        const timer = window.setInterval(() => void read(), 5000);
        return () => window.clearInterval(timer);
    }, [station]);
    const helping = view?.record?.placement === 'stationServer';
    const home = view?.live.health?.placement?.homeServer;
    const without: HelperPart[] = home?.without ?? [];
    const mayManage = can('stations.manage');
    const run = (what: string, job: () => Promise<StationGatewayView | unknown>): void => {
        setBusy(what);
        setError(null);
        void job()
            .then(() => read())
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(null));
    };
    const link = !helping ? t.turboHelpOff : home?.state === 'up' ? t.turboLinkUp : home?.state === 'down' ? t.turboLinkDown : t.turboLinkWait;
    return (
        <div class="onb-split">
            <section class="onb-col" style={{ maxWidth: '540px', gap: '16px' }}>
                <h1 class="h2">{t.turboTitle(name)}</h1>
                <p class="lead" style={{ fontSize: '15px', lineHeight: 1.55 }}>
                    {t.turboAbout}
                </p>
                <div class="card card-tight" style={{ padding: '6px 18px' }}>
                    {parts().map((part) => {
                        const on = helping && !without.includes(part.id);
                        return (
                            <label key={part.id} class="w-toggle" style={{ padding: '10px 0' }}>
                                <span class="flex-1 min-w-0 flex flex-col">
                                    <span class="w-strong">{part.title}</span>
                                    <span class="w-cap">{tr.desk.otherwise(part.without)}</span>
                                </span>
                                <Switch
                                    on={on}
                                    label={tr.desk.giveToStation(part.title.toLowerCase())}
                                    disabled={!mayManage || busy !== null || !helping}
                                    onChange={(next) =>
                                        run(part.id, () => api.setHelperParts(next ? without.filter((id) => id !== part.id) : [...without, part.id], station))
                                    }
                                />
                            </label>
                        );
                    })}
                    <KeepAwake />
                </div>
            </section>

            <section class="card onb-col" style={{ maxWidth: '480px', gap: '14px', padding: '24px' }}>
                <h2 class="h3">{t.turboLink(name)}</h2>
                <p class="small" role="status" style={{ margin: 0 }}>
                    {link}
                </p>
                {!helping && mayManage && (
                    <button type="button" class="dw-btn dw-btn-light" disabled={busy !== null} onClick={() => run('help', () => api.setStationHelper(true, station))}>
                        {t.turboHelpOn}
                    </button>
                )}
                {/* What keeps this computer off the home network: the system's own refusal, on Windows the firewall. */}
                <NetworkAccess onAllowed={() => void read()} otherwise={<AllowFirewall onAllowed={() => void read()} />} />
                {error && (
                    <p class="small" role="alert" style={{ margin: 0, color: 'var(--bad)' }}>
                        {error}
                    </p>
                )}
                <div class="onb-row-between">
                    <span />
                    <button type="button" class="dw-btn dw-btn-lg dw-btn-accent" onClick={onDone}>
                        {t.turboToDesk}
                    </button>
                </div>
            </section>
        </div>
    );
}

/** Where DuoWave for a computer is downloaded. */
const INSTALL_URL = 'https://duowave.ai/download';

/**
 * «Добавить Турбо» of «Готово» (docs/plans/onboarding-simple.md): a window over the onboarding with
 * the steps of «Добавить устройство» → «Компьютер». DuoWave goes on the other computer, which asks to join the home
 * with a code of 6 digits; the code shows here and the person lets it in. The home password comes first while there is
 * none: with it the hub listens to the home network.
 */
export function TurboWindow({ onClose }: { onClose: () => void }) {
    const t = tr.onbHub.more;
    const home = tr.setHome;
    const { windowOnly, reread } = useWindowOnly();
    const requests = useHomeJoins().filter((request) => request.kind === 'turbo');
    const [joined, setJoined] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const request = requests[0];
    // The other computer finds this one in the home network: a Mac is asked about it here, as for a speaker.
    useEffect(() => {
        if (windowOnly === false) void askAtOnce('localNetwork');
    }, [windowOnly]);
    const answer = async (id: string, allow: boolean): Promise<void> => {
        setBusy(id);
        setError(null);
        try {
            await answerJoin(id, allow);
            if (allow) {
                setJoined(request?.name ?? '');
                notePick({ what: 'turbo', picked: 'joined' });
            }
            void readHomeDevices();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    if (windowOnly === null) return null;
    if (windowOnly)
        return <PasswordSheet title={t.turboOpen} icon={<KComputer size={20} />} next={t.turboNext} onDone={reread} onClose={onClose} />;
    return (
        <Sheet
            title={t.turboOpen}
            about={t.turboLead}
            icon={<KComputer size={20} />}
            onClose={onClose}
            footer={
                joined !== null ? (
                    <Button kind="dark" onClick={onClose}>
                        {t.done}
                    </Button>
                ) : undefined
            }
        >
            {joined === null && <NetworkAccess />}
            <Steps title={home.stepsComputer}>
                <Step
                    mark={1}
                    state={request || joined !== null ? 'done' : 'now'}
                    title={home.stepInstall}
                    end={
                        <Button size="sm" href={INSTALL_URL} target="_blank" icon={<KExternal size={16} />}>
                            {home.stepInstallButton}
                        </Button>
                    }
                />
                <Step
                    mark={2}
                    state={joined !== null ? 'done' : request ? 'now' : 'next'}
                    title={request ? home.stepCodeFrom(request.name) : tr.onbSteps.done.turboPick(tr.onbSteps.hi.joinAsk)}
                    sub={request ? undefined : joined !== null ? undefined : t.turboWait}
                    top={!!request}
                    end={
                        request ? (
                            <div class="om-actions">
                                <Button kind="dark" busy={busy === request.id} disabled={busy !== null} onClick={() => void answer(request.id, true)}>
                                    {tr.devices.joinAllow}
                                </Button>
                                <Button kind="ghost" disabled={busy !== null} onClick={() => void answer(request.id, false)}>
                                    {tr.devices.joinDeny}
                                </Button>
                            </div>
                        ) : joined === null ? (
                            <span class="k-spinner" aria-hidden="true" />
                        ) : undefined
                    }
                >
                    {request?.code && (
                        <>
                            <div class="k-set-home-code" role="img" aria-label={`${tr.devices.joinCodeLabel}: ${request.code.split('').join(' ')}`}>
                                {request.code
                                    .replace(/\D/g, '')
                                    .split('')
                                    .map((digit, at) => (
                                        <span key={at} aria-hidden="true">
                                            {digit}
                                        </span>
                                    ))}
                            </div>
                            <span class="k-set-home-step-s">{home.stepCodeUntil(clock(request.expiresAt))}</span>
                        </>
                    )}
                    {error && <Note tone="danger">{error}</Note>}
                </Step>
                {joined !== null && <Step mark={3} state="done" title={<State tone="ok">{t.turboJoined(joined)}</State>} />}
            </Steps>
        </Sheet>
    );
}
