// The lists of the windows «Кто распознаёт речь» and «Голос ДиВи» (docs/plans/hub-and-devices.md, stage 5; boards `AHear`,
// `AVoice`): the models or the voices of each computer, the services of a cloud, Yandex or the speaker itself. The mark
// stands at the one who does it now, one for all the lists, and a press takes the model and the work together.

import { useEffect, useState } from 'preact/hooks';

import { AsrCard, CloudPart, CloudService, CloudServiceView, CloudSpeechView, TtsCard, api, can, problemOf } from '../api';
import { pairOf, type DeviceWord } from '../device-word';
import { readHelpers } from '../helpers';
import { useHome } from '../home-devices';
import { formatNumber, tr } from '../i18n';
import { KCloud, KComputer, KGlobe, KPlus, KSpeaker } from '../kit/icons';
import { Button, Chip, ChipButton, Chips, Note, Progress, Row, SkeletonRows, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { DuoWaveMark } from '../ui/duowave';
import { WinSection } from '../ui/sheet';
import { sentence } from '../voice/talk-key';
import { cloudVoice, servicesShown } from './cloud-services';
import { CloudSpeechWindow } from './cloud-speech';
import { DeviceIcon } from './device-parts';
import { phraseAt } from './far-models';
import { FarNote, HearingModelsWindow, NoteLines, PendingVoice, VoicesWindow, useModels, type Models } from './models';
import { Where } from './set/where';
import { ConnectService, Pick, ServiceMark, SpeechGroup } from './speech-parts';
import { type Coming, comingOf, fallenOf, firstSentence, haltedOf, hearingRows, plainTitle, standsOf, voiceRows, workingOf } from './speech-rows';
import { SELF, type Doer, type Who, calledIn, comesBack, giveTo, placeOf, toldOf } from './speech-who';
import { ListenButton } from './voice-lab';

/** A choice changes the model and who does the work: only the owner may do both. */
const mayChoose = (): boolean => can('models.manage') && can('connectors.manage');

/** «Скачивает GigaAM v4 CTC, 64%. Пока работает прежняя модель». `former`: something works meanwhile. */
export function comingSaid(coming: Coming, part: CloudPart, former: boolean): string {
    const p = tr.device.page;
    return [coming.starts ? p.starts(coming.title) : p.downloads(coming.title, coming.percent), former && (part === 'hearing' ? p.stillOld : p.stillOldVoice)].filter(Boolean).join('. ');
}

/** The names behind «Ещё модели»: a few, for what is there to be guessed. */
const namesOf = (cards: Array<{ title: string }>): string =>
    cards
        .slice(0, 4)
        .map((card) => plainTitle(card.title))
        .join(', ');

/** Something else works until it comes: the former model or voice of the same computer. */
export const formerWorks = (view: Models['view'], part: CloudPart, coming: Coming): boolean => {
    const works = view && workingOf(view, part);
    return !!works && works.id !== coming.id;
};

/**
 * What a row of a computer's list says under the name, and whether it can be pressed. `works`: it has the mark. A press on
 * another one shows at once that the change goes on.
 */
function useRowState(m: Models, part: CloudPart, who: Who, doer: Doer) {
    const view = m.view!;
    const coming = comingOf(view, part);
    const waits = m.far?.waits[part];
    const asleep = m.far?.state === 'away';
    const back = asleep && !waits && comesBack(who, doer, part);
    return {
        of: (card: AsrCard | TtsCard, works: boolean, here: boolean) => {
            const waiting = waits?.model === card.id ? waits : undefined;
            const moves = coming?.id === card.id ? coming : undefined;
            const pressed = here && !works && !!m.busy[card.id];
            const said = waiting ? (waiting.why ?? pairOf(tr.setPages.speech.waits, doer.word)) : moves ? comingSaid(moves, part, formerWorks(view, part, moves)) : pressed ? tr.setPages.speech.switches : undefined;
            // What sleeps with its work takes it back by itself: there is nothing to choose.
            return { waiting: !!waiting, moves, going: !!moves || pressed, said, free: !waiting && !moves && !(back && card.active) };
        },
        asleep,
        back,
    };
}

/** What went wrong with a row, and what is being done while it is busy. */
function RowNote({ m, id }: { m: Models; id: string }) {
    const note = m.notes[id];
    const shown = { warning: note?.warning, error: note?.error, notice: m.busy[id] ? note?.notice : undefined };
    if (!shown.warning && !shown.error && !shown.notice) return null;
    return (
        <div class="k-set-voice-under">
            <NoteLines note={shown} />
        </div>
    );
}

function DownloadLine({ coming }: { coming?: Coming }) {
    if (coming?.percent === undefined) return null;
    return (
        <div class="k-set-voice-under">
            <Progress value={coming.percent} label={tr.device.page.downloads(coming.title)} />
        </div>
    );
}

/** What was chosen did not start, and why. `onRetry`: where its server can be started again from here. */
export function NotStarted({ why, busy, onRetry }: { why: string; busy?: boolean; onRetry?: () => void }) {
    return (
        <div class="k-set-voice-under">
            <p class="k-set-voice-note is-error" role="alert">
                {sentence(why)}
            </p>
            {onRetry && (
                <Chips>
                    <Button size="sm" busy={busy} onClick={onRetry}>
                        {tr.models.retry}
                    </Button>
                </Chips>
            )}
        </div>
    );
}

function HearingRows({ m, who, doer, may }: { m: Models; who: Who; doer: Doer; may: boolean }) {
    const s = tr.setPages.speech;
    const view = m.view!;
    const local = view.localAsr;
    const state = useRowState(m, 'hearing', who, doer);
    const [all, setAll] = useState(false);
    const needed = view.asr.find((card) => card.model === local?.needs)?.id;
    const { rows, more } = hearingRows(view, m.far?.waits.hearing?.model ?? needed);
    const does = who.doer?.id === doer.id;
    // The catalog advises several, the best first: one of them has the word.
    const advised = view.asr.find((card) => card.recommended)?.id;
    const row = (card: AsrCard) => {
        const here = card.local?.installed ?? true;
        const { waiting, moves, going, said, free } = state.of(card, does && card.active, here);
        const failed = card.pending && !card.active && local?.phase === 'failed';
        const choose = () => void m.activateAsr(card.id, card.id);
        return (
            <Pick
                key={card.id}
                checked={does && card.active}
                going={going}
                title={plainTitle(card.title)}
                sub={said ?? (card.pending && !card.active && !local ? tr.models.afterServerRestart : firstSentence(card.description))}
                disabled={!may || m.busy[card.id]}
                onPick={here && free ? choose : undefined}
                end={
                    waiting ? (
                        may && <CallOff onClick={() => void m.callOff('hearing')} />
                    ) : !here && !moves ? (
                        may && (
                            <Button size="sm" busy={m.busy[card.id]} aria-label={tr.setVoice.downloadModel(card.title)} onClick={choose}>
                                {s.downloadSize(tr.ui.sizeMb(Math.round((card.local?.size ?? 0) / 1_000_000)))}
                            </Button>
                        )
                    ) : card.id === advised ? (
                        <Chip tone="ok">{s.advised}</Chip>
                    ) : undefined
                }
            >
                <DownloadLine coming={moves} />
                {failed && <NotStarted why={local?.error ?? tr.localAsr.notStarted} busy={m.busy['asr-server']} onRetry={may && !m.isFar ? () => void m.restart(card.id, 'asr') : undefined} />}
                <RowNote m={m} id={card.id} />
            </Pick>
        );
    };
    return (
        <>
            {rows.map(row)}
            {more.length > 0 && <Row title={s.moreModels} sub={namesOf(more)} onClick={() => setAll(true)} />}
            {all && <HearingModelsWindow {...listsOf(m, who, doer, 'hearing')} onClose={() => setAll(false)} />}
        </>
    );
}

/**
 * The voices of a computer. A voice whose file is here is chosen with the press, and its server starts after it: until it
 * speaks, its row says what goes on or what went wrong (`standsOf`), and the mark comes when it does.
 */
function VoiceRows({ m, who, doer, may }: { m: Models; who: Who; doer: Doer; may: boolean }) {
    const s = tr.setPages.speech;
    const view = m.view!;
    const state = useRowState(m, 'voice', who, doer);
    const [all, setAll] = useState(false);
    const { rows, more } = voiceRows(view, m.speaker?.cardId, m.far?.waits.voice?.model);
    const place = placeOf(who, doer, 'voice');
    // Of a computer that sleeps only what is chosen there is known.
    const stands = state.asleep ? (place.does ? 'speaks' : 'spare') : standsOf(view, place);
    const fell = fallenOf(view);
    const halted = haltedOf(view);
    // Which one was seen on its way in this window: its row says when it is there.
    const comes = comingOf(view, 'voice')?.id;
    const [came, setCame] = useState<string | undefined>();
    useEffect(() => {
        if (!comes) return;
        setCame(comes);
        // It is over: another one may speak for the home now.
        return () => void readHelpers(true);
    }, [comes]);
    /** What the row of the chosen voice says while no answer in it is heard yet, or once it is. */
    const saidOf = (card: TtsCard): string | undefined => {
        if (stands === 'silent') return s.voiceSilent;
        if (stands === 'switches') return came === card.id ? s.switches : who.now?.why && sentence(who.now.why);
        return stands === 'speaks' && came === card.id ? s.voiceReady : undefined;
    };
    const row = (card: TtsCard) => {
        const speaks = card.active && stands === 'speaks';
        const { waiting, moves, going, said, free } = state.of(card, speaks, card.installed);
        const fallen = card.active && stands === 'fell';
        const stuck = halted?.modelId === card.id ? halted : undefined;
        // Silero's voices are people: the one that speaks stands for its model, the others under it.
        const several = card.active && card.voices.length > 1;
        const spoken = several && card.engine === 'silero' ? workingOf(view, 'voice', tr.dashboard.sileroNames)?.title : undefined;
        const title = plainTitle(card.title);
        const kind = card.group === 'character' ? s.characterVoice : card.group === 'own' ? s.ownVoice : undefined;
        const fetches = !card.installed && (card.downloadable || !!card.needs);
        return (
            <Pick
                key={card.id}
                checked={speaks}
                going={going || (card.active && stands === 'switches' && came === card.id)}
                title={spoken ?? title}
                sub={said ?? (card.active ? saidOf(card) : undefined) ?? (spoken ? title : (kind ?? firstSentence(card.description)))}
                disabled={!may || m.busy[card.id]}
                onPick={card.installed && free && !fallen ? () => void m.activateTts(card.id, card.id) : undefined}
                end={
                    waiting ? (
                        may && <CallOff onClick={() => void m.callOff('voice')} />
                    ) : moves?.waits ? (
                        may && <CallOff onClick={() => void m.cancelPending(card.title).then(m.refreshView)} />
                    ) : moves || fallen || (stuck && fetches) ? undefined : fetches ? (
                        may && (
                            <Button size="sm" busy={m.busy[card.id]} aria-label={tr.setVoice.downloadModel(card.title)} onClick={() => void m.activateTts(card.id, card.id, undefined, true)}>
                                {card.size ? s.downloadSize(card.size) : tr.models.download}
                            </Button>
                        )
                    ) : card.installed && !state.asleep ? (
                        <Listen m={m} card={card} title={spoken ?? title} voiceId={several ? (view.ttsActive.voiceId ?? undefined) : undefined} />
                    ) : undefined
                }
            >
                <DownloadLine coming={moves} />
                {several && (
                    <div class="k-set-voice-under">
                        <Chips label={title}>
                            {card.voices.map((voice) => (
                                <ChipButton key={voice.id} selected={stands !== 'spare' && view.ttsActive.voiceId === voice.id} disabled={!may} onClick={() => void m.activateTts(card.id, card.id, voice.id)}>
                                    {tr.dashboard.sileroNames[voice.name] ?? voice.name}
                                </ChipButton>
                            ))}
                        </Chips>
                    </div>
                )}
                {moves?.why && (
                    <div class="k-set-voice-under">
                        <p class="k-set-voice-note">{s.voiceAgain(sentence(moves.why))}</p>
                    </div>
                )}
                {fallen && <NotStarted why={fell?.why ?? tr.models.serverNotStarted} busy={m.busy['tts-server']} onRetry={may && !m.isFar ? () => void m.restart(card.id, 'tts') : undefined} />}
                {stuck && <PendingVoice m={m} pending={stuck} title={stuck.title ?? title} row />}
                <RowNote m={m} id={card.id} />
            </Pick>
        );
    };
    return (
        <>
            {rows.map(row)}
            {more.length > 0 && <Row title={s.moreVoices} sub={namesOf(more)} onClick={() => setAll(true)} />}
            {all && <VoicesWindow {...listsOf(m, who, doer, 'voice')} onClose={() => setAll(false)} />}
        </>
    );
}

/** What waits for a computer, or is on its way there, is not wanted any more. */
function CallOff({ onClick }: { onClick: () => void }) {
    return (
        <Button size="sm" kind="ghost" onClick={onClick}>
            {tr.models.cancelUpper}
        </Button>
    );
}

/** «Послушать»: a voice's own sample when it has one, else a phrase said in it by the computer it is on. */
function Listen({ m, card, title, voiceId }: { m: Models; card: TtsCard; title: string; voiceId?: string }) {
    const sample = m.sampleOf(card.id);
    const load = (): Promise<Blob> => {
        if (card.own && card.own.samples > 0) return m.api.sampleAudio(card.own.id, 1);
        return sample ? api.media(sample) : phraseAt(m.at, tr.setVoice.samplePhrase, { modelId: card.id, voiceId });
    };
    const at = typeof m.at === 'object' ? m.at.far : m.at;
    return <ListenButton size="sm" marked id={`speech:${at}:${card.id}:${voiceId ?? ''}`} label={title} load={load} onProblem={(error) => m.say(card.id, error ? { error } : {})} />;
}

/** The window with all of a computer's models or voices, opened from its list: a choice there takes the work too. */
const listsOf = (m: Models, who: Who, doer: Doer, part: CloudPart) => ({ at: m.at, word: doer.word, name: who.several ? doer.name : undefined, take: true, taken: () => takenBy(part, who, doer) });

/**
 * The work follows the choice. A computer led by the hub was given it with the choice itself, and only the news is read;
 * the hub's own and, with an older hub, this computer take the model first, then the work.
 */
const takenBy = (part: CloudPart, who: Who, doer: Doer): Promise<void> => (typeof doer.at === 'object' && doer.at ? readHelpers(true) : giveTo(part, doer.id, who.onSpeaker));

/** One computer of the home: what it recognizes the speech with, or speaks with. */
export function ComputerGroup({ part, who, doer }: { part: CloudPart; who: Who; doer: Doer }) {
    const s = tr.setPages.speech;
    const { at, word } = doer;
    const m = useModels({ at: at ?? 'hub', on: !!at, take: true, taken: () => takenBy(part, who, doer) });
    const may = mayChoose();
    if (m.absent) return null;
    const name = calledIn(who, doer);
    const asleep = m.far?.state === 'away';
    const lists = !!m.view && (!m.far || m.far.state === 'up' || asleep);
    // A voice that stopped on its way says so in its row; one the lists do not have, under them.
    const halted = part === 'voice' && m.view ? haltedOf(m.view) : undefined;
    const stuck = halted && !m.view?.tts.some((card) => card.id === halted.modelId) ? halted : undefined;
    // Without its lists only what it said of itself is known, and the work can still be given to it.
    const told = !at || (m.far && !lists && !asleep);
    const under = (
        <>
            {!at && <Note>{pairOf(s.olderHub, word)}</Note>}
            {!lists && <FarNote m={m} word={word} lists={false} />}
            {!m.view && m.loadError && <Note tone="danger">{m.loadError}</Note>}
            {asleep && lists && !m.far?.waits[part] && comesBack(who, doer, part) && <p class="k-set-voice-note">{pairOf(s.comesBack, word)}</p>}
            {stuck && <PendingVoice m={m} pending={stuck} title={stuck.title ?? stuck.modelId} />}
        </>
    );
    return (
        <SpeechGroup
            icon={doer.device ? <DeviceIcon device={doer.device} mine={doer.mine} size={16} /> : <KComputer size={16} />}
            title={part === 'hearing' ? s.heardBy(name) : s.saidBy(name)}
            aside={s.noInternet}
            where={asleep && lists ? <Where at="all" asleep={word} /> : undefined}
            under={under}
        >
            {told || (asleep && !lists) ? (
                <Told part={part} who={who} doer={doer} may={may && !asleep} />
            ) : lists ? (
                part === 'hearing' ? (
                    <HearingRows m={m} who={who} doer={doer} may={may} />
                ) : (
                    <VoiceRows m={m} who={who} doer={doer} may={may} />
                )
            ) : (
                !m.loadError && <SkeletonRows rows={3} label={tr.models.readingCatalog} />
            )}
            {m.needs.dialog}
        </SpeechGroup>
    );
}

/** The model or the voice a computer named among what it can do; pressed, it takes the work with that one. */
function Told({ part, who, doer, may }: { part: CloudPart; who: Who; doer: Doer; may: boolean }) {
    const p = tr.device.page;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const told = toldOf(doer.helper, part);
    // It can do it, and does not say with what: a computer of an older version.
    const ready = !!doer.helper?.abilities.some((entry) => entry.id === part && entry.ready);
    const does = who.doer?.id === doer.id;
    const give = async () => {
        setBusy(true);
        setProblem(null);
        try {
            await giveTo(part, doer.id, who.onSpeaker);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const s = tr.setPages.speech;
    const unnamed = ready ? pairOf(part === 'hearing' ? s.modelThere : s.voiceThere, doer.word) : part === 'hearing' ? p.hearingNone : p.voiceNone;
    return (
        <Pick checked={does} going={busy} title={told?.title ?? unnamed} sub={busy ? s.switches : told?.model} disabled={busy || !may} onPick={(told || ready) && !does ? () => void give() : undefined}>
            {problem && (
                <div class="k-set-voice-under">
                    <p class="k-set-voice-note is-error" role="alert">
                        {problem}
                    </p>
                </div>
            )}
        </Pick>
    );
}

/** No computer in the home does it, and none could: how to have one. */
export function NoComputer({ part }: { part: CloudPart }) {
    const s = tr.setPages.speech;
    const panel = usePanel();
    if (!can('connectors.manage')) return null;
    return (
        <WinSection group>
            <Row
                icon={
                    <Tile>
                        <KPlus size={16} />
                    </Tile>
                }
                title={s.noComputer}
                sub={part === 'hearing' ? s.noComputerHearing : s.noComputerVoice}
                onClick={() => panel.go('settings', 'devices', 'add')}
            />
        </WinSection>
    );
}

/** What a service is worth a look for, before it is connected: recognizes only, words at once, what an hour costs. */
function aboutService(service: CloudServiceView, part: CloudPart): string {
    const s = tr.setPages.speech;
    const given = service[part];
    const price = given?.hour ? s.hourCosts(formatNumber(given.hour, { style: 'currency', currency: 'USD', minimumFractionDigits: 2 })) : '';
    const about = [!service.voice && s.hearingOnly, given?.live && s.wordsAtOnce, price].filter(Boolean).join('. ') || (service.keySet ? s.keyHere : s.keyShared);
    // Its key is known, so the press turns it on at once: what a person is to know stands here. Else it is said with the key.
    return service.keySet && service.note ? `${about}. ${service.note}` : about;
}

/**
 * The services that take this part, as the hub names them (cloud-services.ts). One key serves the hearing, the voice and,
 * for most, the thinking. The one at work opens its form (model, voice, key); one whose key is known turns on with a press;
 * the rest ask for a key first. A few stand at hand, the others behind «Ещё сервисы».
 * DuoWave by subscription (docs/plans/cloud-subscription.md, stage 2) stands first while the plan holds the part: no key,
 * and its row says before the press where the sound goes. Closed by its budget or its plan, it says why and leads to the
 * subscription. `onChanged`: the part may be done by another one now.
 */
export function CloudGroup({ part, who, onProblem, onChanged }: { part: CloudPart; who: Who; onProblem: (text: string | null) => void; onChanged: () => void }) {
    const s = tr.setPages.speech;
    const c = tr.cloudSpeech;
    const panel = usePanel();
    const [cloud, setCloud] = useState<CloudSpeechView | null>(null);
    const [busy, setBusy] = useState<CloudService | null>(null);
    const [open, setOpen] = useState<{ form: CloudService } | { connect: CloudServiceView } | null>(null);
    const [all, setAll] = useState(false);
    const reread = () =>
        api
            .cloudSpeech()
            .then(setCloud)
            .catch(() => setCloud(null));
    useEffect(() => void reread(), [part, panel.version]);
    if (!cloud?.active) return null;
    const current = cloud[part];
    const may = mayChoose();
    const { first, more } = servicesShown(cloud, part);
    const given = cloud.duowave?.[part];
    // A hub before 0.47 on a speaker names no cloud among those who do it: set up and nobody else there, it is the one.
    const inCloud = who.now?.by === 'cloud' || (who.onSpeaker && (!who.now || who.now.by === 'none'));
    const turnOn = async (service: CloudService) => {
        setBusy(service);
        onProblem(null);
        try {
            if (current.service !== service) setCloud(await api.setCloudSpeech({ part, service }));
            await giveTo(part, 'cloud', who.onSpeaker);
            onChanged();
        } catch (error) {
            onProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    /** What it works with: the voice's name for the voice, the model for the hearing. */
    const worksWith = (service: CloudServiceView) => (part === 'voice' ? cloudVoice(cloud) : (current.model ?? service.hearing?.models[0] ?? ''));
    const buttons = (id: CloudService, works: boolean, known: boolean, connect: () => void) =>
        !may ? undefined : works ? (
            <Button size="sm" onClick={() => setOpen({ form: id })}>
                {part === 'voice' ? s.chooseVoice : s.setUp}
            </Button>
        ) : known ? (
            <Button size="sm" busy={busy === id} disabled={busy !== null} onClick={() => void turnOn(id)}>
                {s.turnOn}
            </Button>
        ) : (
            <Button size="sm" disabled={busy !== null} onClick={connect}>
                {s.connect}
            </Button>
        );
    const row = (service: CloudServiceView) => {
        const works = current.service === service.id && current.ready && inCloud;
        return (
            <Row
                key={service.id}
                icon={
                    <Tile round>
                        <ServiceMark service={service} size={16} />
                    </Tile>
                }
                title={service.title}
                sub={works ? (current.problem ?? s.works(worksWith(service))) : aboutService(service, part)}
                end={buttons(service.id, works, service.keySet, () => setOpen({ connect: service }))}
            />
        );
    };
    // An own address stands here only while it is the choice; it is added in the fold.
    const own = () => {
        const works = current.ready && inCloud;
        return (
            <Row
                key="custom"
                icon={
                    <Tile round>
                        <KGlobe size={16} />
                    </Tile>
                }
                title={c.custom}
                sub={works ? s.works(current.model ?? '') : current.url}
                end={buttons('custom', works, current.ready, () => setOpen({ form: 'custom' }))}
            />
        );
    };
    // DuoWave's part: no key and no address. While it is the choice and the plan lost it, the row stays and says why.
    const duowave = () => {
        const mine = current.service === 'duowave';
        const works = mine && current.ready && inCloud;
        const closed = given?.problem ?? (mine ? current.problem : undefined);
        const goes = part === 'hearing' ? c.duowaveHearingGoes : c.duowaveVoiceGoes;
        return (
            <Row
                key="duowave"
                icon={
                    <Tile round>
                        <DuoWaveMark size={18} />
                    </Tile>
                }
                title={c.duowave}
                sub={works ? s.works(part === 'voice' ? cloudVoice(cloud) : '') : (closed ?? `${c.duowaveAbout} ${goes}`)}
                end={
                    !may ? undefined : works ? (
                        <Button size="sm" onClick={() => setOpen({ form: 'duowave' })}>
                            {part === 'voice' ? s.chooseVoice : s.setUp}
                        </Button>
                    ) : closed ? (
                        <Button size="sm" onClick={() => panel.go('settings', 'thinking')}>
                            {c.duowaveAccount}
                        </Button>
                    ) : (
                        <Button size="sm" busy={busy === 'duowave'} disabled={busy !== null} onClick={() => void turnOn('duowave')}>
                            {s.turnOn}
                        </Button>
                    )
                }
            />
        );
    };
    const changed = () => {
        void reread();
        onChanged();
    };
    return (
        <SpeechGroup icon={<KCloud size={16} />} title={part === 'hearing' ? s.heardByCloud : s.saidByCloud} aside={part === 'hearing' ? s.soundLeaves : s.textLeaves}>
            {(given?.offered || current.service === 'duowave') && duowave()}
            {current.service === 'custom' && own()}
            {(all ? [...first, ...more] : first).map(row)}
            {!all && more.length > 0 && <Row title={s.moreServices} sub={more.map((service) => service.title).join(', ')} onClick={() => setAll(true)} />}
            {open && 'form' in open && <CloudSpeechWindow part={part} start={open.form} onClose={() => setOpen(null)} onChanged={changed} />}
            {open && 'connect' in open && (
                <ConnectService
                    part={part}
                    service={open.connect}
                    before={cloud}
                    onClose={() => setOpen(null)}
                    onDone={async () => {
                        setOpen(null);
                        try {
                            await giveTo(part, 'cloud', who.onSpeaker);
                        } catch (error) {
                            onProblem(problemOf(error));
                        }
                        changed();
                    }}
                />
            )}
        </SpeechGroup>
    );
}

/**
 * What a speaker has of its own: Yandex recognizes the words it hears, and Alice's voice speaks. Yandex can be left the
 * hearing only while «Алиса + ваш ИИ» answers, and it hears the speaker alone: who recognizes the rest is said under it.
 */
export function SpeakerGroup({ part, who, onProblem, onChanged }: { part: CloudPart; who: Who; onProblem: (text: string | null) => void; onChanged: () => void }) {
    const s = tr.setPages.speech;
    const health = usePanel().health;
    const { view: devices } = useHome();
    const [busy, setBusy] = useState(false);
    /** «Ваш ИИ» is a home without Yandex: taking its voice back is explained before the press that does it. */
    const [warned, setWarned] = useState(false);
    const hearing = part === 'hearing';
    const on = who.now?.by === 'yandex';
    if (!who.onSpeaker && !devices?.devices.some((device) => device.kind === 'station')) return null;
    if (hearing && !on && (health?.panelMode !== 'gateway' || health.yandexEar === undefined)) return null;
    const guarded = !hearing && health?.panelMode === 'own' && !warned;
    const pick = async () => {
        if (guarded) return setWarned(true);
        setBusy(true);
        onProblem(null);
        try {
            // Alice speaks only where Yandex is: the note said so before the second press.
            if (!hearing && health?.panelMode === 'own') await api.setMode('gateway');
            await giveTo(part, 'yandex', who.onSpeaker);
            onChanged();
        } catch (error) {
            onProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    // Who recognizes what the speaker does not hear: the first computer that can now.
    const rest = hearing && on ? who.computers.find((doer) => doer.id === SELF || (doer.helper?.state === 'up' && !doer.helper.without.includes(part))) : undefined;
    const word: DeviceWord | undefined = who.computers[0]?.word;
    return (
        <SpeechGroup
            icon={<KSpeaker size={16} />}
            title={hearing ? s.heardByYandex : s.saidBySpeaker}
            aside={hearing ? s.soundToYandex : word && pairOf(s.speakerAlone, word)}
            under={
                <>
                    {rest && <p class="k-set-voice-note">{s.yandexOnlySpeaker(rest.name)}</p>}
                    {!on && warned && <Note tone="warn">{tr.models.guardVoice}</Note>}
                </>
            }
        >
            <Pick checked={on} going={busy} title={hearing ? s.yandex : tr.setVoice.aliceVoice} sub={busy ? s.switches : hearing ? s.yandexSub : s.aliceSub} disabled={busy || !mayChoose()} onPick={() => void pick()} />
        </SpeechGroup>
    );
}
