// Who listens and who speaks (docs/plans/settings-simple.md): one row on the page, «Компьютер · Облако» with «Изменить»,
// and one window for both, «Слух и голос», with two tabs. A tab holds the models of this computer, the services of the
// cloud that work today, and its fold: every model, an own address, the device it runs on.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { CloudPart, CloudService, CloudSpeechView, PartNow, VariantChipView, api, can, problemOf, talkSpeech } from '../api';
import { centreOf, useHomeDevices } from '../home-devices';
import { tr } from '../i18n';
import { KCheck, KGlobe, KUser, KWarn, KWave } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Chip, Field, Input, Note, Progress, Row, Segments, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { BrandMark } from '../ui/brand';
import { Sheet, WinSection } from '../ui/sheet';
import { VIA } from '../via';
import { CloudSpeechWindow } from './cloud-speech';
import { deviceName } from './device-parts';
import { languageName, localAsrLine, localAsrPercent, useLocalAsr } from './local-asr';
import { HearingModelsWindow, HomeVoiceChoice, HomeVoiceRow, OwnVoiceWindow, VoicePlay, VoicesWindow, listenOf, useModels } from './models';
import { useVariants } from './variants';
import { CharacterVoiceRow, PartProblem, WhereNowRow, useVoiceElsewhere, useVoiceName, useWhere } from './voice-home';
import { KSound } from './voice-icons';
import { ListenButton } from './voice-lab';
import { VoiceProviders } from './voice-providers';
import '../kit/areas/set-voice.css';

type Variants = ReturnType<typeof useVariants>;
type Side = 'here' | 'cloud';

/** `own`: through a speaker's window this computer's own models open at its own gateway (one-interface-devices.md, D7). */
const own = VIA ? { own: true } : {};

/** «Компьютер · Облако»: a refusal of the cloud for want of a key comes back as `asked`, and the window says what to do. */
function useSide(part: CloudPart, variants: Variants) {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    /** Why the cloud was refused: no service has a key yet. */
    const [asked, setAsked] = useState<string | null>(null);
    const pick = async (side: Side): Promise<boolean> => {
        setBusy(true);
        setProblem(null);
        try {
            variants.set(await api.setVariant(part === 'hearing' ? { hearing: side } : { voice: side }));
            setAsked(null);
            return true;
        } catch (error) {
            if (side === 'cloud') setAsked(problemOf(error));
            else setProblem(problemOf(error));
            return false;
        } finally {
            setBusy(false);
        }
    };
    return { busy, problem, setProblem, asked, setAsked, pick };
}

/** Who gives the part now, in one line: the model or the service, and whether it needs the internet. */
function useNow(part: CloudPart, variants: Variants): string {
    const s = tr.setPages.speech;
    const t = tr.setVoice;
    const onSpeaker = usePanel().health?.placement?.role === 'station';
    const loading = !variants.view && !variants.missing;
    const voice = useVoiceName(variants.view, loading);
    const { row } = useWhere('hearing');
    const now = variants.view?.[part];
    if (now) return now.side === 'none' ? s.none : `${now.title}, ${now.side === 'cloud' ? s.online : s.offline}`;
    if (loading) return '';
    if (part === 'voice') return voice.name;
    return row?.by === 'yandex' ? s.yandex : row?.by === 'cloud' ? (row.name ?? t.whereCloud) : row?.by === 'helper' ? (row.name ?? row.helper ?? '') : row?.by === 'here' ? (onSpeaker ? tr.setPages.speech.thisSpeaker : tr.one.thisComputer) : t.whereNone;
}

/**
 * «Кто слушает» of «Разговор», «Голос» of «ДиВи»: who does it now, the two sides, and the window behind «Изменить». A part
 * that is not ready says so right under it. Without the variants (the hub on a speaker) the sides are Yandex and the home for
 * the hearing, and a speaker chooses its voice in the row under it; the rest is in the window.
 */
export function SpeechRow({ part }: { part: CloudPart }) {
    const s = tr.setPages.speech;
    const panel = usePanel();
    const variants = useVariants();
    const view = variants.view;
    const side = useSide(part, variants);
    const now = useNow(part, variants);
    const [local] = useLocalAsr();
    const [open, setOpen] = useState<'window' | 'models' | 'cloud' | 'voices' | null>(null);
    const title = part === 'hearing' ? s.whoHears : s.whoSpeaks;
    const pick = async (next: Side) => {
        if (next === view?.[part].side) return;
        if (!(await side.pick(next)) && next === 'cloud') setOpen('window');
    };
    const fix = (what: NonNullable<PartNow['fix']>) => {
        if (what === 'brain') return panel.go('settings', 'thinking');
        if (what === 'key') return setOpen('cloud');
        if (what === 'voice') return setOpen('voices');
        if (what === 'windows') return void api.openWindowsSecurity().catch(() => undefined);
        if (what === 'retry')
            return void api
                .restartServer(part === 'hearing' ? 'asr' : 'tts')
                .then(variants.reread)
                .catch((error) => side.setProblem(problemOf(error)));
        if (what === 'cloud') return void pick('cloud');
    };
    if (!view && !variants.missing) return <SkeletonRows rows={1} icon label={tr.setVoice.reading} />;
    const here = view?.[part].side;
    return (
        <>
            <div class="k-row k-set-voice-wrap is-seg">
                <Tile>{part === 'hearing' ? <KWave size={16} /> : <KSound size={16} />}</Tile>
                <span class="k-row-main">
                    <span class="k-row-t">{title}</span>
                    <span class="k-row-s">{now}</span>
                </span>
                <span class="k-row-end">
                    {view && (
                        <Segments<Side>
                            role="group"
                            size="sm"
                            label={title}
                            value={here === 'cloud' ? 'cloud' : here === 'here' ? 'here' : ('' as Side)}
                            onChange={(next) => void pick(next)}
                            items={[
                                { id: 'here', label: s.here, disabled: side.busy || !can('models.manage') },
                                { id: 'cloud', label: s.cloud, disabled: side.busy || !can('models.manage') },
                            ]}
                        />
                    )}
                    {part === 'hearing' && !view && <SpeakerEar label={title} onProblem={side.setProblem} />}
                    <Button aria-label={s.changeOf(title)} onClick={() => setOpen('window')}>
                        {tr.setVoice.change}
                    </Button>
                </span>
            </div>
            {part === 'voice' && !view && <HomeVoiceChoice />}
            {view && <PartProblem part={part} now={view[part]} onFix={fix} />}
            {part === 'hearing' && local?.language && local.needs && (
                <Row
                    icon={
                        <Tile>
                            <KWarn size={16} />
                        </Tile>
                    }
                    title={tr.setVoice.languageNeeds(languageName(local.language))}
                    sub={tr.setVoice.languageNeedsSub}
                    onClick={() => setOpen('models')}
                />
            )}
            {side.problem && <Note tone="danger">{side.problem}</Note>}
            {open === 'window' && (
                <SpeechWindow
                    tab={part}
                    variants={variants}
                    asked={side.asked}
                    onClose={() => {
                        side.setAsked(null);
                        setOpen(null);
                    }}
                />
            )}
            {open === 'models' && <HearingModelsWindow {...own} onClose={() => setOpen(null)} />}
            {open === 'voices' && <VoicesWindow {...own} quick={view && !VIA ? { view, onChanged: variants.reread } : undefined} onClose={() => setOpen(null)} />}
            {open === 'cloud' && <CloudSpeechWindow part={part} onClose={() => setOpen(null)} onChanged={variants.reread} />}
        </>
    );
}

/**
 * A hub on a speaker: whether Yandex hears or the home (a Turbo, else a cloud on a key; docs/plans/yandex-ear.md). It is the
 * gateway's choice only while «Алиса + ваш ИИ» answers; an older gateway does not send it, and there are no sides: null.
 */
function useSpeakerEar(onProblem: (text: string | null) => void) {
    const health = usePanel().health;
    const [ear, setEar] = useState<boolean | undefined>(health?.yandexEar);
    const [busy, setBusy] = useState(false);
    useEffect(() => setEar(health?.yandexEar), [health?.yandexEar]);
    if (ear === undefined || health?.panelMode !== 'gateway') return null;
    const pick = async (on: boolean) => {
        if (on === ear) return;
        setBusy(true);
        onProblem(null);
        setEar(on);
        try {
            setEar((await api.setYandexEar(on)).yandexEar);
        } catch (error) {
            setEar(!on);
            onProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return { yandex: ear, disabled: busy || !can('station.mode'), pick };
}

/** The two sides of a speaker's hearing in the row of «Разговор». */
function SpeakerEar({ label, onProblem }: { label: string; onProblem: (text: string | null) => void }) {
    const ear = useSpeakerEar(onProblem);
    if (!ear) return null;
    return (
        <Segments<'yandex' | 'home'>
            role="group"
            size="sm"
            label={label}
            value={ear.yandex ? 'yandex' : 'home'}
            onChange={(next) => void ear.pick(next === 'yandex')}
            items={[
                { id: 'yandex', label: tr.device.recogniseYandex, disabled: ear.disabled },
                { id: 'home', label: tr.device.recogniseHome, disabled: ear.disabled },
            ]}
        />
    );
}

/** The same in the window, with what each side is; without the choice, who hears now. */
function SpeakerHearing({ now, onProblem }: { now: string; onProblem: (text: string | null) => void }) {
    const s = tr.setPages.speech;
    const ear = useSpeakerEar(onProblem);
    return (
        <WinSection title={s.whoHears}>
            <div class="k-group" role={ear ? 'radiogroup' : undefined} aria-label={s.whoHears}>
                {ear ? (
                    <>
                        <Pick checked={ear.yandex} title={tr.device.recogniseYandex} sub={s.yandexSub} disabled={ear.disabled} onPick={() => void ear.pick(true)} />
                        <Pick checked={!ear.yandex} title={tr.device.recogniseHome} sub={ear.yandex ? s.homeSub : now} disabled={ear.disabled} onPick={() => void ear.pick(false)} />
                    </>
                ) : (
                    <Row title={now} />
                )}
            </div>
        </WinSection>
    );
}

/** The window «Слух и голос»: who listens on one tab, who speaks on the other. */
export function SpeechWindow({ tab: first, variants, asked, onClose }: { tab: CloudPart; variants: Variants; asked?: string | null; onClose: () => void }) {
    const s = tr.setPages.speech;
    const [tab, setTab] = useState<CloudPart>(first);
    return (
        <Sheet<CloudPart>
            title={s.window}
            about={s.windowAbout}
            icon={tab === 'hearing' ? <KWave size={20} /> : <KSound size={20} />}
            tabs={[
                { id: 'hearing', label: tr.setVoice.hearing },
                { id: 'voice', label: tr.setVoice.voice },
            ]}
            tab={tab}
            onTab={setTab}
            onClose={onClose}
            footer={<Done onClose={onClose} />}
        >
            {asked && tab === first && <Note tone="warn">{asked}</Note>}
            {tab === 'hearing' ? <HearingTab key="hearing" variants={variants} /> : <VoiceTab key="voice" variants={variants} />}
        </Sheet>
    );
}

/** «Готово» of a settings window: everything in it works at once, the button only closes it. */
export function Done({ onClose }: { onClose: () => void }) {
    return (
        <>
            <span class="k-win-grow" />
            <Button kind="dark" onClick={onClose}>
                {tr.setPages.done}
            </Button>
        </>
    );
}

/** One of several to choose from: the mark, the words, and what else can be done with it (listen, download) on the right. */
function Pick({ checked, title, sub, end, disabled, onPick, children }: { checked: boolean; title: string; sub?: ComponentChildren; end?: ComponentChildren; disabled?: boolean; onPick?: () => void; children?: ComponentChildren }) {
    return (
        <div class={`k-speech-pick${checked ? ' is-on' : ''}`}>
            <div class="k-speech-pick-line">
                <button type="button" role="radio" aria-checked={checked} class="k-speech-pick-main" disabled={disabled || (!onPick && !checked)} onClick={() => !checked && onPick?.()}>
                    <span class={`k-set-voice-mark${checked ? ' is-on' : ''}`}>{checked && <KCheck size={12} />}</span>
                    <span class="k-row-main">
                        <span class="k-row-t">{title}</span>
                        {sub && <span class="k-row-s">{sub}</span>}
                    </span>
                </button>
                {end && <span class="k-row-end">{end}</span>}
            </div>
            {children}
        </div>
    );
}

/** «Слух»: the models for the home's language on this computer, the cloud, and in the fold every model with the rest. */
function HearingTab({ variants }: { variants: Variants }) {
    const s = tr.setPages.speech;
    const t = tr.setVoice;
    const view = variants.view;
    const side = useSide('hearing', variants);
    const now = useNow('hearing', variants);
    const [local] = useLocalAsr();
    const [open, setOpen] = useState<'models' | 'address' | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const mayChange = can('models.manage');
    const hearsHere = !!view && (view.hearing.side === 'here' || view.bridge.on);
    const activate = async (id: string) => {
        setBusy(id);
        side.setProblem(null);
        try {
            if (!hearsHere && !(await side.pick('here'))) return;
            await api.activateAsr(id);
            variants.reread();
        } catch (error) {
            side.setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const bridge = async (on: boolean) => {
        setBusy('bridge');
        try {
            variants.set(await api.setVariant({ bridge: on }));
        } catch (error) {
            side.setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    // A model that is not among the advised ones may be at work: it is said first.
    const other = !!view && view.hearing.side === 'here' && !view.hearings.some((row) => row.serving);
    return (
        <>
            {view && (
                <WinSection title={s.onComputer} aside={s.noInternet}>
                    <div class="k-group" role="radiogroup" aria-label={s.onComputer}>
                        {other && <Pick checked title={view.hearing.title} sub={t.modelServing} />}
                        {view.hearings.map((row) => {
                            const chosen = row.serving && hearsHere;
                            const mine = local && local.model === row.model;
                            const downloading = mine && local.phase === 'downloading';
                            return (
                                <Pick
                                    key={row.id}
                                    checked={chosen}
                                    title={row.title}
                                    sub={t.modelSub(chosen ? t.modelServing : row.better ? t.modelBetter : t.modelFirst, row.sizeMb)}
                                    disabled={!mayChange || busy !== null}
                                    onPick={row.installed ? () => void activate(row.id) : undefined}
                                    end={
                                        row.installed ? (
                                            row.first || row.better ? <Chip tone="ok">{s.advised}</Chip> : undefined
                                        ) : mayChange ? (
                                            <Button size="sm" busy={busy === row.id || !!downloading} aria-label={t.downloadModel(row.title)} onClick={() => void activate(row.id)}>
                                                {t.download}
                                            </Button>
                                        ) : undefined
                                    }
                                >
                                    {mine && local.phase !== 'ready' && local.phase !== 'idle' && (
                                        <div class="k-set-voice-under">
                                            {downloading && <Progress value={localAsrPercent(local)} label={tr.localAsr.progressLabel} />}
                                            <p class={`k-set-voice-note${local.phase === 'failed' ? ' is-error' : ''}`}>{local.phase === 'failed' ? (local.error ?? tr.localAsr.notStarted) : localAsrLine(local)}</p>
                                        </div>
                                    )}
                                </Pick>
                            );
                        })}
                    </div>
                </WinSection>
            )}
            {variants.missing && <SpeakerHearing now={now} onProblem={side.setProblem} />}
            <CloudServices part="hearing" variants={variants} side={side} />
            {side.problem && <Note tone="danger">{side.problem}</Note>}
            <More id="win-hearing" inside={s.moreHearing}>
                <WinSection group>
                    <Row title={view ? t.allHearing : t.hearingModels} sub={s.allHearingSub} onClick={() => setOpen('models')} />
                    {view && (view.bridge.possible || view.bridge.on) && (
                        <Row
                            title={t.bridge}
                            sub={view.bridge.on ? tr.variants.bridgeOn : undefined}
                            end={<Toggle checked={view.bridge.on} label={t.bridge} disabled={!mayChange || busy === 'bridge'} onChange={(on) => void bridge(on)} />}
                        />
                    )}
                    <Row title={tr.cloudSpeech.custom} sub={s.addressSub} onClick={() => setOpen('address')} />
                    <WhereNowRow ability="hearing" onCloud={() => setOpen('address')} />
                </WinSection>
            </More>
            {open === 'models' && <HearingModelsWindow {...own} onClose={() => setOpen(null)} />}
            {open === 'address' && <CloudSpeechWindow part="hearing" start="custom" onClose={() => setOpen(null)} onChanged={variants.reread} />}
        </>
    );
}

/** «Голос»: the voices of the home's language on this computer, each with a sample, the cloud, and the rest in the fold. */
function VoiceTab({ variants }: { variants: Variants }) {
    const s = tr.setPages.speech;
    const t = tr.setVoice;
    const panel = usePanel();
    const view = variants.view;
    const side = useSide('voice', variants);
    const models = useModels({ every: 15_000 });
    const elsewhere = useVoiceElsewhere();
    // The speaker that leans on this hub (the centre is a speaker): its voice is chosen in its window (owner 19.12).
    const centre = centreOf(useHomeDevices().view);
    const speaker = centre?.kind === 'station' ? centre : undefined;
    const { name, cloud } = useVoiceName(view, !view && !variants.missing);
    const [open, setOpen] = useState<'voices' | 'own' | 'address' | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const mayChange = can('models.manage');
    // «Послушать»: a sample when the voice has one, else a phrase in the voice that answers now.
    const phrase = async (): Promise<Blob> => {
        side.setProblem(null);
        try {
            return await talkSpeech(t.samplePhrase);
        } catch (error) {
            side.setProblem(problemOf(error));
            throw error;
        }
    };
    const listen = cloud ? { id: 'phrase:cloud', load: phrase } : listenOf(models, phrase);
    const play = listen && <ListenButton id={listen.id} label={name} load={listen.load} />;
    const speaksHere = view?.voice.side === 'here';
    const choose = async (chip: VariantChipView) => {
        setBusy(chip.voiceId);
        side.setProblem(null);
        try {
            if (!speaksHere && !(await side.pick('here'))) return;
            await api.activateTts(chip.modelId, chip.voiceId, false, true);
            variants.reread();
        } catch (error) {
            side.setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const other = !!view && speaksHere && !view.voices.some((chip) => chip.active);
    return (
        <>
            {view ? (
                <WinSection title={s.onComputer} aside={s.noInternet}>
                    <div class="k-group" role="radiogroup" aria-label={s.onComputer}>
                        {other && <Pick checked title={view.voice.title || name} sub={s.speaksNow} end={play} />}
                        {view.voices.map((chip) => {
                            const chosen = chip.active && speaksHere;
                            return (
                                <Pick
                                    key={chip.voiceId}
                                    checked={chosen}
                                    title={chip.title}
                                    sub={chosen ? s.speaksNow : chip.installed ? undefined : s.voiceDownloads}
                                    disabled={!mayChange || busy !== null}
                                    onPick={() => void choose(chip)}
                                    end={
                                        busy === chip.voiceId ? (
                                            <span class="k-spinner" aria-hidden="true" />
                                        ) : chosen ? (
                                            play
                                        ) : chip.installed ? (
                                            <VoicePlay label={chip.title} voice={{ modelId: chip.modelId, voiceId: chip.voiceId }} />
                                        ) : undefined
                                    }
                                />
                            );
                        })}
                    </div>
                </WinSection>
            ) : (
                <WinSection title={s.now} group>
                    <Row title={name} end={play} />
                    <HomeVoiceChoice />
                </WinSection>
            )}
            <CloudServices part="voice" variants={variants} side={side} />
            {side.problem && <Note tone="danger">{side.problem}</Note>}
            <More id="win-voice" inside={s.moreVoice}>
                <WinSection group>
                    <Row title={s.allVoices} sub={s.allVoicesSub} onClick={() => setOpen('voices')} />
                    <Row icon={<Tile><KUser size={16} /></Tile>} title={tr.voiceLab.ownVoice} sub={tr.voiceHome.ownRowSub} onClick={() => setOpen('own')} />
                    <CharacterVoiceRow />
                    {speaker && <HomeVoiceRow name={deviceName(speaker, false)} onOpen={() => panel.go('settings', 'devices', speaker.id)} />}
                    <Row title={tr.cloudSpeech.custom} sub={s.addressSub} onClick={() => setOpen('address')} />
                    {elsewhere && <WhereNowRow ability="voice" onCloud={() => setOpen('address')} />}
                </WinSection>
                {/* The cloud voices of the apps (ElevenLabs): the home's answers do not take them yet. */}
                <VoiceProviders />
            </More>
            {open === 'voices' && <VoicesWindow {...own} quick={view && !VIA ? { view, onChanged: variants.reread } : undefined} onClose={() => setOpen(null)} />}
            {open === 'own' && <OwnVoiceWindow {...own} onClose={() => setOpen(null)} />}
            {open === 'address' && <CloudSpeechWindow part="voice" start="custom" onClose={() => setOpen(null)} onChanged={variants.reread} />}
        </>
    );
}

/**
 * «В облаке»: the services the gateway takes for this part. One key serves the hearing, the voice and the thinking. The one
 * at work opens its form (model, voice, key); one whose key is known turns on with a press; the rest ask for a key first.
 */
function CloudServices({ part, variants, side }: { part: CloudPart; variants: Variants; side: ReturnType<typeof useSide> }) {
    const s = tr.setPages.speech;
    const [cloud, setCloud] = useState<CloudSpeechView | null>(null);
    const [busy, setBusy] = useState<CloudService | null>(null);
    const [open, setOpen] = useState<{ kind: 'connect' | 'form'; service: CloudService } | null>(null);
    const reread = () =>
        api
            .cloudSpeech()
            .then(setCloud)
            .catch(() => setCloud(null));
    useEffect(() => void reread(), [part]);
    if (!cloud?.active) return null;
    const current = cloud[part];
    const other = cloud[part === 'hearing' ? 'voice' : 'hearing'];
    const mayChange = can('models.manage');
    const services: CloudService[] = [...(part === 'hearing' ? (['openai', 'groq'] as const) : (['openai'] as const)), ...(current.service === 'custom' ? (['custom'] as const) : [])];
    // Without the sides (the hub on a speaker) a service set up is the one at work.
    const inCloud = variants.view ? variants.view[part].side === 'cloud' : true;
    const turnOn = async (service: CloudService) => {
        setBusy(service);
        side.setProblem(null);
        try {
            if (current.service !== service) setCloud(await api.setCloudSpeech({ part, service }));
            if (variants.view) await side.pick('cloud');
        } catch (error) {
            side.setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const row = (service: CloudService) => {
        const mine = current.service === service;
        const works = mine && current.ready && inCloud;
        const known = (mine && current.ready) || (other.service === service && service !== 'custom' && other.keySet);
        return (
            <Row
                key={service}
                icon={<Tile round>{service === 'custom' ? <KGlobe size={16} /> : <BrandMark id={service === 'groq' ? 'groq' : 'openai'} size={16} />}</Tile>}
                title={tr.cloudSpeech[service]}
                sub={works ? s.works(current.model ?? '') : service === 'groq' ? s.hearingOnly : service === 'custom' ? current.url : s.keyShared}
                end={
                    !mayChange ? undefined : works ? (
                        <Button size="sm" onClick={() => setOpen({ kind: 'form', service })}>
                            {part === 'voice' ? s.chooseVoice : s.setUp}
                        </Button>
                    ) : known ? (
                        <Button size="sm" busy={busy === service} disabled={busy !== null} onClick={() => void turnOn(service)}>
                            {s.turnOn}
                        </Button>
                    ) : (
                        <Button size="sm" disabled={busy !== null} onClick={() => setOpen({ kind: service === 'custom' ? 'form' : 'connect', service })}>
                            {s.connect}
                        </Button>
                    )
                }
            />
        );
    };
    const changed = () => {
        void reread();
        variants.reread();
    };
    return (
        <WinSection title={s.inCloud} aside={s.oneKey} group>
            {services.map(row)}
            {open?.kind === 'form' && <CloudSpeechWindow part={part} start={open.service} onClose={() => setOpen(null)} onChanged={changed} />}
            {open?.kind === 'connect' && (
                <ConnectService
                    part={part}
                    service={open.service}
                    before={cloud}
                    onClose={() => setOpen(null)}
                    onDone={async () => {
                        setOpen(null);
                        if (variants.view) await side.pick('cloud');
                        changed();
                    }}
                />
            )}
        </WinSection>
    );
}

/** «Подключить OpenAI»: the key, and what leaves the home, before the button. The service answers the key at once. */
function ConnectService({ part, service, before, onClose, onDone }: { part: CloudPart; service: CloudService; before: CloudSpeechView; onClose: () => void; onDone: () => Promise<void> }) {
    const s = tr.setPages.speech;
    const c = tr.cloudSpeech;
    const name = c[service];
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    /** The choice that was there comes back: a service without a working key must not take the place of one that works. */
    const back = () => {
        const { service: was, model, voice, url, fromEnv } = before[part];
        if (!fromEnv) return api.setCloudSpeech({ part, service: was, model, voice, url }).catch(() => undefined);
        return Promise.resolve(undefined);
    };
    const connect = async () => {
        setBusy(true);
        setProblem(null);
        try {
            const fresh = await api.setCloudSpeech({ part, service, key: key.trim() || undefined });
            const refused = fresh[part].keySet ? (await api.checkCloudSpeech(part)).problem : s.needKey(name);
            if (refused) {
                await back();
                setProblem(refused);
                return;
            }
            await onDone();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const page = service === 'groq' ? 'https://console.groq.com/keys' : 'https://platform.openai.com/api-keys';
    return (
        <Sheet
            title={s.connectTitle(name)}
            about={service === 'groq' ? s.connectAboutGroq : s.connectAbout}
            icon={<BrandMark id={service === 'groq' ? 'groq' : 'openai'} size={20} />}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="ghost" onClick={onClose}>
                        {tr.setPages.cancel}
                    </Button>
                    <Button kind="dark" busy={busy} disabled={busy} onClick={() => void connect()}>
                        {s.connect}
                    </Button>
                </>
            }
        >
            <form
                class="k-set-voice-form"
                onSubmit={(event) => {
                    event.preventDefault();
                    if (!busy) void connect();
                }}
            >
                <Field
                    label={c.keyOf(name)}
                    note={
                        <>
                            {s.keyThere(name)}{' '}
                            <a class="k-link" href={page} target="_blank" rel="noopener noreferrer">
                                {c.whereKey}
                            </a>
                        </>
                    }
                    error={problem}
                >
                    {(id) => <Input id={id} type="password" autocomplete="off" placeholder={c.keyOf(name)} value={key} onInput={(event) => setKey((event.target as HTMLInputElement).value)} />}
                </Field>
            </form>
            <Note tone="warn">{part === 'hearing' ? s.leavesHearing(name) : s.leavesVoice(name)}</Note>
        </Sheet>
    );
}

