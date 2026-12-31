// «Живой разговор» (docs/plans/audio-providers.md, stage 4; docs/plans/phone-live-voice.md): in a call a live model of a
// service hears the person and answers with its own voice, while DuoWave thinks. The choice is the home's, for the hub's
// computer and every phone, and stands beside who recognizes the speech. A second computer's calls go by its own gateway:
// there it has a choice of its own, in the fold of «Разговор». Where the sound goes and what it costs is said above the
// choice, before anything is pressed. It is a trial and off by itself.

import { useEffect, useState } from 'preact/hooks';

import { type CloudService, type CloudServiceView, type CloudSpeechView, can, problemOf } from '../api';
import { useHome } from '../home-devices';
import { formatNumber, tr } from '../i18n';
import { KCall } from '../kit/icons';
import { Button, Note, Row, Tile } from '../kit/parts';
import { Sheet, WinSection } from '../ui/sheet';
import { servicesOf, voiceTitle } from './cloud-services';
import { CloudSpeechWindow, gatewayOf } from './cloud-speech';
import { Where } from './set/where';
import { useSpeechNews } from './speech-news';
import { ConnectService, Done, Pick } from './speech-parts';
import '../kit/areas/set-voice.css';

/**
 * The choice as its gateway keeps it. `own`: a second computer's; `asked`: false while there is none to read. `view`:
 * null, the gateway has no live talk or this sign-in may not see it.
 */
export function useLiveTalk(own = false, asked = true) {
    const news = useSpeechNews();
    const [view, setView] = useState<CloudSpeechView | null>(null);
    const reread = () =>
        gatewayOf(own)
            .cloudSpeech()
            .then((fresh) => setView(fresh.active && fresh.live ? fresh : null))
            .catch(() => setView(null));
    useEffect(() => {
        if (asked) void reread();
        else setView(null);
    }, [own, asked, news]);
    return { view, own, on: !!view?.live && view.live.service !== 'off', set: setView, reread };
}

export type LiveTalk = ReturnType<typeof useLiveTalk>;

/** Whose model it is, and the voice it speaks with. */
function chosenOf(view: CloudSpeechView): { service?: CloudServiceView; voice: string } {
    const service = servicesOf(view, 'live').find((one) => one.id === view.live?.service);
    return { service, voice: voiceTitle(view.live?.voice ?? service?.live?.voice ?? '') };
}

/** Who hears and who answers in a call while the live talk is on: said beside «Голос», which is for everything else. */
export function inLiveCall({ view, on }: LiveTalk): string | undefined {
    if (!on || !view?.live?.ready) return undefined;
    const { service, voice } = chosenOf(view);
    return service && tr.cloudSpeech.homeLiveBy(service.title, voice);
}

export function LiveTalkRow({ live }: { live: LiveTalk }) {
    const t = tr.cloudSpeech;
    const [open, setOpen] = useState(false);
    const now = live.view?.live;
    if (!live.view || !now) return null;
    const { service, voice } = chosenOf(live.view);
    const name = service?.title ?? now.service;
    const [off, by] = live.own ? [t.liveSub, t.liveBy] : [t.homeLiveSub, t.homeLiveBy];
    return (
        <>
            <Row
                icon={
                    live.own ? undefined : (
                        <Tile>
                            <KCall size={16} />
                        </Tile>
                    )
                }
                title={t.liveTitle}
                sub={!live.on ? off : now.ready ? (now.problem ?? by(name, voice)) : tr.setPages.speech.needKey(name)}
                end={
                    <Button size={live.own ? undefined : 'sm'} aria-label={tr.setPages.speech.changeOf(t.liveTitle)} onClick={() => setOpen(true)}>
                        {can('models.manage') ? tr.setVoice.change : tr.common.open}
                    </Button>
                }
            />
            {open && <LiveTalkWindow live={live} view={live.view} onClose={() => setOpen(false)} />}
        </>
    );
}

function LiveTalkWindow({ live, view, onClose }: { live: LiveTalk; view: CloudSpeechView; onClose: () => void }) {
    const t = tr.cloudSpeech;
    const s = tr.setPages.speech;
    const { own } = live;
    const { view: devices, mine } = useHome();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [open, setOpen] = useState<'form' | CloudServiceView | null>(null);
    const may = can('models.manage');
    const now = view.live;
    const { voice } = chosenOf(view);
    const has = (kind: 'station' | 'phone') => !!devices?.devices.some((device) => device.kind === kind);
    const pick = async (service: CloudService) => {
        setBusy(true);
        setProblem(null);
        try {
            live.set(await gatewayOf(own).setCloudSpeech({ part: 'live', service }));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const costs = ({ live: part }: CloudServiceView) => (part?.hour ? t.liveHour(formatNumber(part.hour, { style: 'currency', currency: 'USD', minimumFractionDigits: 2 })) : '');
    // The same service speaks the usual answers: its voice is chosen there, once for both.
    const shared = (service: CloudServiceView) => view.voice.service === service.id && view.voice.ready;
    const speaks = (service: CloudServiceView) => (shared(service) ? t.liveSameVoice(voice) : t.liveVoice(voice));
    return (
        <Sheet
            title={t.liveTitle}
            about={t.liveAbout}
            meta={own ? mine && <Where at={mine} /> : <Where at="all" />}
            icon={<KCall size={20} />}
            onClose={onClose}
            footer={<Done onClose={onClose} />}
        >
            <p class="k-set-voice-note">{own ? t.liveHow : t.homeLiveHow}</p>
            {own ? <p class="k-set-voice-note">{t.liveOnlyHere}</p> : has('station') && <p class="k-set-voice-note">{t.homeLiveSpeaker}</p>}
            <Note tone="warn">{t.liveGoes}</Note>
            <WinSection title={t.liveWho}>
                <div class="k-group" role="radiogroup" aria-label={t.liveWho}>
                    <Pick checked={now?.service === 'off'} title={t.liveOff} sub={t.liveOffSub} disabled={!may || busy} onPick={() => void pick('off')} />
                    {servicesOf(view, 'live').map((service) => {
                        const chosen = now?.service === service.id;
                        return (
                            <Pick
                                key={service.id}
                                checked={chosen}
                                title={service.title}
                                sub={[chosen && now.problem, chosen && now.ready && speaks(service), costs(service), !chosen && service.keySet && service.note].filter(Boolean).join(' ')}
                                disabled={!may || busy}
                                onPick={service.keySet ? () => void pick(service.id) : undefined}
                                end={
                                    !may ? undefined : !service.keySet ? (
                                        <Button size="sm" disabled={busy} onClick={() => setOpen(service)}>
                                            {s.connect}
                                        </Button>
                                    ) : chosen ? (
                                        <Button size="sm" onClick={() => setOpen('form')}>
                                            {shared(service) ? s.setUp : s.chooseVoice}
                                        </Button>
                                    ) : undefined
                                }
                            />
                        );
                    })}
                </div>
            </WinSection>
            {problem && <Note tone="danger">{problem}</Note>}
            <WinSection title={t.liveKnow}>
                {!own && has('phone') && <p class="k-set-voice-note">{t.homeLivePhone}</p>}
                <p class="k-set-voice-note">{t.liveOwn}</p>
                <p class="k-set-voice-note">{t.liveEnds}</p>
                <p class="k-set-voice-note">{t.liveBreaks}</p>
            </WinSection>
            {open === 'form' && <CloudSpeechWindow part="live" own={own} onClose={() => setOpen(null)} onChanged={() => void live.reread()} />}
            {open && open !== 'form' && (
                <ConnectService
                    part="live"
                    service={open}
                    before={view}
                    own={own}
                    onClose={() => setOpen(null)}
                    onDone={async () => {
                        setOpen(null);
                        await live.reread();
                    }}
                />
            )}
        </Sheet>
    );
}
