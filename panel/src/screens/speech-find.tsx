// The search and the filters of the windows «Кто распознаёт речь» and «Голос ДиВи» (docs/plans/phone-live-voice.md,
// section 2). While something is asked for, what is found stands in place of the usual groups, under whoever has it. A press
// there does the same as in the groups: it takes the model or the voice, and the work with it, for all devices.

import { useEffect, useRef, useState } from 'preact/hooks';

import type { ChoiceGroup, ChoiceItem, CloudPart, CloudServiceView, CloudSpeechView, SpeechChoices, SpeechPress } from '../api';
import { api, choiceSpeech, isTight, problemOf, speechNeeds } from '../api';
import { BRANDS } from '../brand-icons';
import { type DeviceWord, pairOf } from '../device-word';
import { tr } from '../i18n';
import { KCloud, KComputer, KSpeaker } from '../kit/icons';
import { Button, Chip, ChipButton, Chips, Empty, Progress, Row, SearchField, Select } from '../kit/parts';
import { ask } from '../ui/confirm';
import { DuoWaveMark } from '../ui/duowave';
import { WinSection } from '../ui/sheet';
import { sentence } from '../voice/talk-key';
import { DeviceIcon } from './device-parts';
import { languageName } from './local-asr';
import { useModels } from './models';
import { type Filters, NO_FILTERS, found, narrows, offered, worthSearch } from './speech-find-model';
import { NotStarted, comingSaid, formerWorks } from './speech-groups';
import { useSpeechNews } from './speech-news';
import { ConnectService, Pick, ServiceMark, SpeechGroup } from './speech-parts';
import { type Stands, comingOf, fallenOf, firstSentence, isChosen, standsOf } from './speech-rows';
import { type Doer, type Who, calledIn, giveTo, placeOf } from './speech-who';
import { ListenButton } from './voice-lab';
import '../kit/areas/set-voice.css';

/** In one group, and of each while there are several. */
const PAGE = 40;
const OF_EACH = 5;
/** So long a pressed voice waits for the word of its computer. After it the common list is believed. */
const UNHEARD_MS = 5_000;

const doerOf = (who: Who, group: ChoiceGroup): Doer | undefined => who.computers.find((doer) => doer.id === group.id);

/** A computer is called as over its usual group; the hub's own title for it is for the phones. */
function called(list: SpeechChoices, who: Who): SpeechChoices {
    const title = (group: ChoiceGroup): string => {
        const doer = doerOf(who, group);
        return doer ? calledIn(who, doer) : group.title;
    };
    return { ...list, groups: list.groups.map((group) => ({ ...group, title: title(group) })) };
}

const headOf = (group: ChoiceGroup): string => (group.kind === 'computer' ? sentence(group.title) : group.title);

/** The common list, and what is asked of it. `list`: null while it is read, and with a hub that has none (before 0.47). */
export function useFind(part: CloudPart, who: Who) {
    const news = useSpeechNews();
    const [list, setList] = useState<SpeechChoices | null>(null);
    const [filters, setFilters] = useState<Filters>(NO_FILTERS);
    /** Only the last answer counts: a press's own is newer than a read begun before it. */
    const turn = useRef(0);
    const reread = async () => {
        const mine = ++turn.current;
        const fresh = await api.speechChoices(part).catch(() => null);
        if (mine === turn.current) setList(fresh);
    };
    useEffect(() => void reread(), [part, news]);
    return {
        list: list && called(list, who),
        filters,
        /** What is found stands in place of the groups. */
        on: !!list && narrows(filters),
        change: (asked: Partial<Filters>) => setFilters((was) => ({ ...was, ...asked })),
        clear: () => setFilters(NO_FILTERS),
        take: (fresh: SpeechChoices) => {
            turn.current++;
            setList(fresh);
        },
        reread,
    };
}

export type Find = ReturnType<typeof useFind>;

/** What a press needs first is asked here, and the press goes again with the answer. null: the person said no. */
async function pressed(press: SpeechPress): Promise<SpeechChoices | null> {
    const s = tr.setPages.speech;
    try {
        return await api.chooseSpeech(press);
    } catch (error) {
        const needs = speechNeeds(error);
        if (needs?.title && !press.install) {
            const size = needs.mb ? s.downloadSize(tr.ui.sizeMb(needs.mb)) : tr.models.download;
            return (await ask({ title: s.downloadFirst(needs.title), ok: size })) ? pressed({ ...press, install: true }) : null;
        }
        if (isTight(error) && !press.anyway) return (await ask({ title: problemOf(error), ok: tr.ui.enableAnyway })) ? pressed({ ...press, anyway: true }) : null;
        throw error;
    }
}

/** The field and the filters that divide this list. Short lists need none. */
export function FindBar({ find }: { find: Find }) {
    const s = tr.setPages.speech;
    const { list, filters, change } = find;
    if (!list || !worthSearch(list)) return null;
    const { groups, languages, ...kinds } = offered(list);
    const flip = (name: 'home' | 'here' | 'atOnce') => change({ [name]: !filters[name] });
    const sex = (name: 'female' | 'male') => change({ sex: filters.sex === name ? undefined : name });
    const chip = (key: string, title: string, selected: boolean | undefined, press: () => void) => (
        <ChipButton key={key} filter selected={selected} onClick={press}>
            {title}
        </ChipButton>
    );
    return (
        <div class="k-speech-find">
            <div class="k-set-voice-filters">
                <SearchField value={filters.words} onInput={(words) => change({ words })} placeholder={list.part === 'hearing' ? s.findModel : s.findVoice} />
                {languages.length > 1 && (
                    <Select aria-label={tr.models.language} value={filters.language ?? ''} onChange={(event) => change({ language: (event.target as HTMLSelectElement).value || undefined })}>
                        <option value="">{tr.models.allLanguages}</option>
                        {languages.map((code) => (
                            <option key={code} value={code}>
                                {languageName(code)}
                            </option>
                        ))}
                    </Select>
                )}
            </div>
            <Chips label={s.filters}>
                {groups.map((group) => chip(group.id, headOf(group), filters.group === group.id, () => change({ group: filters.group === group.id ? undefined : group.id })))}
                {kinds.female && chip('female', s.female, filters.sex === 'female', () => sex('female'))}
                {kinds.male && chip('male', s.male, filters.sex === 'male', () => sex('male'))}
                {kinds.home && chip('home', s.noInternet, filters.home, () => flip('home'))}
                {kinds.here && chip('here', s.noDownload, filters.here, () => flip('here'))}
                {kinds.atOnce && chip('atOnce', s.wordsAtOnce, filters.atOnce, () => flip('atOnce'))}
            </Chips>
        </div>
    );
}

const sexOf = (item: ChoiceItem): string => (item.sex ? tr.setPages.speech[item.sex].toLocaleLowerCase() : '');
const languagesOf = (item: ChoiceItem): string[] => (item.languages ?? []).map(languageName);

/** What a row says under the name: whose voice it is, a woman's or a man's, its languages, what is said of it. */
function aboutItem(item: ChoiceItem, word: DeviceWord, languages: boolean): string {
    const s = tr.setPages.speech;
    const p = tr.device.page;
    if (item.state === 'waits') return pairOf(s.waits, word);
    if (item.state === 'loading') return item.percent === undefined ? p.starts(item.title) : p.downloads(item.title, item.percent);
    const whose = item.own === 'character' ? s.characterVoice : item.own === 'own' ? s.ownVoice : item.model;
    const about = item.about && firstSentence(item.about);
    // «Спокойный мужской голос» says it already.
    const sex = about?.toLocaleLowerCase().includes(sexOf(item)) ? '' : sexOf(item);
    const facts = [whose, sex, ...(languages ? languagesOf(item) : [])].filter(Boolean).join(', ');
    return [sentence(facts), about].filter(Boolean).join('. ');
}

function GroupIcon({ group, doer }: { group: ChoiceGroup; doer?: Doer }) {
    if (doer?.device) return <DeviceIcon device={doer.device} mine={doer.mine} size={16} />;
    if (group.kind === 'computer') return <KComputer size={16} />;
    if (group.kind === 'yandex') return <KSpeaker size={16} />;
    if (group.id === 'duowave') return <DuoWaveMark size={16} />;
    return group.id in BRANDS ? <ServiceMark service={group} size={16} /> : <KCloud size={16} />;
}

/**
 * How far the voice is that was pressed here, else the one the common list names: the list names the chosen one whether it
 * speaks yet or not. So its computer is asked, and its row says the same as in the groups (`VoiceRows`).
 */
function useVoice(list: SpeechChoices, who: Who) {
    const [taken, setTaken] = useState<string | null>(null);
    const named = list.now?.id;
    const told = list.part === 'voice' ? list.items.find((one) => one.id === (taken ?? named)) : undefined;
    const doer = told && who.computers.find((one) => one.id === told.group);
    const m = useModels({ at: doer?.at ?? 'hub', on: !!doer?.at });
    // What was read before the press knows nothing of it.
    const view = told && doer?.at && m.view && m.far?.state !== 'away' && isChosen(m.view, told) ? m.view : null;
    // How a voice comes down, and what refused it, the list says itself. Of the chosen one its computer says more.
    const item = told?.state === 'ready' && !told.why ? told : view && told?.state !== 'download' ? told : undefined;
    const heard = view && doer ? standsOf(view, placeOf(who, doer, 'voice')) : 'spare';
    const stands: Stands = heard !== 'spare' ? heard : taken && (taken !== named || doer?.at) ? 'switches' : 'speaks';
    useEffect(() => {
        if (!taken || heard !== 'spare') return;
        const timer = setTimeout(() => setTaken(null), UNHEARD_MS);
        return () => clearTimeout(timer);
    }, [taken, heard]);
    const coming = view && comingOf(view, 'voice');
    const fell = view && fallenOf(view);
    return {
        take: (id: string) => {
            setTaken(id);
            m.refreshView();
        },
        id: item?.id,
        stands,
        said: view && coming ? comingSaid(coming, 'voice', formerWorks(view, 'voice', coming)) : undefined,
        percent: coming?.percent,
        why: fell?.why ?? tr.models.serverNotStarted,
        retrying: m.busy['tts-server'],
        retry: fell && !m.isFar ? () => void m.restart(fell.id, 'tts') : undefined,
    };
}

/** What is found, in place of the groups. `onChanged`: somebody else may do the part now. */
export function Found({ find, who, onChanged }: { find: Find; who: Who; onChanged: () => void }) {
    const s = tr.setPages.speech;
    const { filters, change, clear, take } = find;
    const list = find.list!;
    const [limit, setLimit] = useState(PAGE);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<{ id: string; text: string } | null>(null);
    const [connect, setConnect] = useState<{ service: CloudServiceView; before: CloudSpeechView } | null>(null);
    const voice = useVoice(list, who);
    const asked = JSON.stringify(filters);
    useEffect(() => setLimit(PAGE), [asked]);
    const groups = found(list, filters, (item) => [sexOf(item), ...languagesOf(item)]);
    const alone = groups.length === 1;
    const several = offered(list).languages.length > 1;
    const doing = async (id: string, work: () => Promise<void>) => {
        setBusy(id);
        setProblem(null);
        try {
            await work();
        } catch (error) {
            setProblem({ id, text: problemOf(error) });
        } finally {
            setBusy(null);
        }
    };
    const press = (item: ChoiceItem, install = false) =>
        void doing(item.id, async () => {
            const fresh = await pressed({ part: list.part, id: item.id, install });
            if (!fresh) return;
            take(fresh);
            voice.take(item.id);
            onChanged();
        });
    const toConnect = (group: ChoiceGroup) =>
        void doing(group.id, async () => {
            const before = await api.cloudSpeech();
            const service = before.services?.find((one) => one.id === group.id);
            if (service) setConnect({ service, before });
        });
    /** What this press was refused with, else `why` it did not come the last time. */
    const wrong = (id: string, why?: string) => {
        const now = problem?.id === id;
        const text = now ? problem.text : busy !== id && why;
        return (
            text && (
                <div class="k-set-voice-under">
                    <p class="k-set-voice-note is-error" role={now ? 'alert' : undefined}>
                        {text}
                    </p>
                </div>
            )
        );
    };
    const row = (told: ChoiceItem, group: ChoiceGroup) => {
        const stands = told.id === voice.id ? voice.stands : undefined;
        // How far the chosen one is its computer says, in full and sooner than the list.
        const item: ChoiceItem = stands ? { ...told, state: 'ready', why: undefined } : told;
        const chosen = stands ? stands === 'speaks' : item.id === list.now?.id;
        const free = list.may && !busy && (item.state === 'ready' || item.state === 'download');
        const word = doerOf(who, group)?.word ?? 'computer';
        const comes = stands === 'comes' || stands === 'switches';
        const switches = stands === 'switches' || (busy === item.id && item.state === 'ready');
        const said = switches ? s.switches : stands === 'comes' ? voice.said : stands === 'silent' ? s.voiceSilent : undefined;
        const percent = stands === 'comes' ? voice.percent : item.state === 'loading' ? item.percent : undefined;
        return (
            <Pick
                key={item.id}
                checked={chosen}
                going={switches || comes || item.state === 'loading'}
                title={item.title}
                sub={said ?? aboutItem(item, word, several)}
                disabled={!list.may || busy === item.id}
                onPick={free && item.state === 'ready' && !comes && stands !== 'fell' ? () => press(item) : undefined}
                end={
                    item.state === 'download' ? (
                        list.may && (
                            <Button size="sm" busy={busy === item.id} disabled={!!busy} aria-label={tr.setVoice.downloadModel(item.title)} onClick={() => press(item, true)}>
                                {item.mb ? s.downloadSize(tr.ui.sizeMb(item.mb)) : tr.models.download}
                            </Button>
                        )
                    ) : item.listen ? (
                        <ListenButton size="sm" marked id={`find:${item.id}`} label={item.title} load={() => choiceSpeech(item.id)} onProblem={(text) => setProblem(text ? { id: item.id, text } : null)} />
                    ) : item.advised && !chosen ? (
                        <Chip tone="ok">{s.advised}</Chip>
                    ) : undefined
                }
            >
                {percent !== undefined && (
                    <div class="k-set-voice-under">
                        <Progress value={percent} label={tr.device.page.downloads(item.title)} />
                    </div>
                )}
                {stands === 'fell' && <NotStarted why={voice.why} busy={voice.retrying} onRetry={list.may ? voice.retry : undefined} />}
                {wrong(item.id, item.why)}
            </Pick>
        );
    };
    /** Only its name was found, and it stands over the row: with no key yet, or with what stops it. */
    const nameAlone = (group: ChoiceGroup) => (
        <>
            <Row
                title={group.state === 'key' ? s.keyShared : (group.why ?? group.title)}
                end={
                    group.state === 'key' && list.may ? (
                        <Button size="sm" busy={busy === group.id} disabled={!!busy} onClick={() => toConnect(group)}>
                            {s.connect}
                        </Button>
                    ) : undefined
                }
            />
            {wrong(group.id)}
        </>
    );
    const leaves = list.part === 'hearing' ? s.soundLeaves : s.textLeaves;
    return (
        <>
            {groups.length === 0 && <Empty title={s.nothingFound} action={<Button onClick={clear}>{s.clear}</Button>} />}
            <div class="k-speech-groups" role="radiogroup" aria-label={list.part === 'hearing' ? s.whoHears : s.voiceWindow}>
                {groups.map(({ group, items }) => {
                    const count = alone ? limit : OF_EACH;
                    const rest = items.length - count;
                    return (
                        <SpeechGroup key={group.id} icon={<GroupIcon group={group} doer={doerOf(who, group)} />} title={headOf(group)} aside={group.kind === 'computer' ? s.noInternet : leaves}>
                            {items.length === 0 ? nameAlone(group) : items.slice(0, count).map((item) => row(item, group))}
                            {rest > 0 && <Row title={s.moreFound(rest)} onClick={() => (alone ? setLimit(limit + PAGE) : change({ group: group.id }))} />}
                        </SpeechGroup>
                    );
                })}
            </div>
            {connect && (
                <ConnectService
                    part={list.part}
                    service={connect.service}
                    before={connect.before}
                    onClose={() => setConnect(null)}
                    onDone={async () => {
                        const id = connect.service.id;
                        setConnect(null);
                        await doing(id, () => giveTo(list.part, 'cloud', who.onSpeaker));
                        void find.reread();
                        onChanged();
                    }}
                />
            )}
        </>
    );
}

/**
 * «Пусть OpenAI и распознаёт речь»: whoever does this part can do the other one too, and one press gives it that. Nothing
 * to offer while the same one does both already.
 */
export function AlsoRow({ find, onChanged }: { find: Find; onChanged: () => void }) {
    const s = tr.setPages.speech;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const { list, take } = find;
    const id = list?.now?.id;
    const group = list?.groups.find((one) => one.id === list.now?.group);
    if (!list?.may || list.together || !id || !group?.both || group.state !== 'ready') return null;
    const hears = list.part === 'voice';
    const press = async () => {
        setBusy(true);
        setProblem(null);
        try {
            const fresh = await pressed({ part: list.part, id, both: true });
            if (!fresh) return;
            take(fresh);
            onChanged();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <WinSection group>
            <Row
                title={hears ? s.alsoHears(group.title) : s.alsoSpeaks(group.title)}
                sub={problem ?? (group.kind === 'cloud' ? (hears ? s.leavesHearing(group.title) : s.leavesVoice(group.title)) : s.noInternet)}
                end={
                    <Button size="sm" busy={busy} disabled={busy} onClick={() => void press()}>
                        {s.turnOn}
                    </Button>
                }
            />
        </WinSection>
    );
}
