// What stands beside the scheme of the home (docs/plans/home-scheme.md): «Кто что делает» while nothing is pressed, the
// card of a device, of several of a kind, of a service, of Yandex or of the home's relay, the way of the last phrase and
// «Что будет, если Мак уснёт». A card tells what goes where and leads to the page where the thing is changed.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { api, can, type HomeDevice, type RequestView } from '../api';
import { pairOf } from '../device-word';
import { ABILITY_ICONS } from '../helpers';
import { deviceTitle } from '../home-devices';
import { formatList, tr } from '../i18n';
import { lower } from '../i18n/format';
import { KAllDevices, KBackIcon, KCall, KCharacter, KChat, KChevronDown, KComputer, KGlobe, KHome, KLink, KMemory, KMic, KPhone, KPlay, KPlus, KSliders, KSpeaker, KText, type KIcon } from '../kit/icons';
import { Button, Chip, Row, State, Tile } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { openCube } from '../shell/cube';
import { clock, since } from '../time';
import { offerOf, useHomeUpdates } from '../updates';
import { sentence } from '../voice/talk-key';
import { CharAvatar } from './characters';
import { DeviceChips, DevState, DevStateButton, helperOfDevice, openDevice, troubleTitle } from './device-parts';
import { ADD, addable, versionOf } from './devices';
import { type Circle, type Doers, type Fall, type Focus, type PhraseStep, type Scheme, awake, circleOf, doerOfStep, earsOf, hasWay, onlyInCalls, outside, sleeps } from './scheme-model';
import {
    CirclePicture,
    DevicePicture,
    type Example,
    type PhraseWay,
    type SchemeData,
    WORKS,
    type Work,
    deviceOf,
    devicesOf,
    nameOf,
    saidOf,
    speakerOf,
    whoAnswers,
    wordFor,
    worksOf,
} from './scheme-parts';
import { lookName } from './stations';
import { feltMs, seconds } from './trip';
import { useSpeakerWord } from './voice-home';
import { useWake } from './wake';
import { workLine } from './who-does';

interface PanelProps {
    scheme: Scheme;
    focus: Focus;
    data: SchemeData;
    example?: Example;
    way: PhraseWay | null;
    onLook: (focus: Focus) => void;
    onStep: (at: number) => void;
    onPlay: (request: RequestView) => void;
    onBack: () => void;
}

export function SchemePanel(props: PanelProps) {
    const { scheme, focus, example, way } = props;
    const circle = focus.at === 'circle' ? scheme.circles.find((one) => one.key === focus.key) : undefined;
    return (
        <div class="k-sch-panel" aria-live="polite">
            {circle ? <CircleCard key={circle.key} {...props} circle={circle} /> : focus.at === 'step' && way ? <WayCard {...props} way={way} /> : example ? <SleepCard {...props} example={example} /> : <AllCard {...props} />}
        </div>
    );
}

// ─── Parts of a card ─────────────────────────────────────────────

type Sign = KIcon | (typeof ABILITY_ICONS)[Work];

const tile = (Icon: Sign) => (
    <Tile>
        <Icon size={16} />
    </Tile>
);

function Back({ onBack }: { onBack: () => void }) {
    return (
        <button type="button" class="k-sch-back" onClick={onBack}>
            <KBackIcon size={16} />
            {tr.scheme.whole}
        </button>
    );
}

/** Whose card it is: its picture, its name, its marks or a word on how it is. */
function Head({ picture, title, children }: { picture: ComponentChildren; title: string; children?: ComponentChildren }) {
    return (
        <div class="k-sch-head">
            <span class="k-sch-head-pic" aria-hidden="true">
                {picture}
            </span>
            <span class="k-sch-head-main">
                <h3>{title}</h3>
                {children && <span class="k-sch-head-sub">{children}</span>}
            </span>
        </div>
    );
}

/** Small facts under the rows: a grey name and its value. */
function Facts({ facts }: { facts: Array<[string, ComponentChildren] | null | false | undefined> }) {
    const known = facts.filter((fact): fact is [string, ComponentChildren] => !!fact);
    if (known.length === 0) return null;
    return (
        <dl class="k-sch-facts">
            {known.map(([name, value]) => (
                <div key={name}>
                    <dt>{name}</dt>
                    <dd>{value}</dd>
                </div>
            ))}
        </dl>
    );
}

/** A shared work by its name: of a device at home, or of a service. */
const workTitle = (work: Work): string => (work === 'model' ? tr.hub.thinks : tr.device.page[work]);

/** The name of who does a work, from the model's doers: a device, a service, Yandex. */
function doerName(data: SchemeData, doer: Doers[Work]): string | undefined {
    const device = deviceOf(data, doer.devices[0]);
    return device ? deviceTitle(device) : doer.services[0] ? doer.services[0].title || tr.hub.cloud : doer.yandex ? tr.setMain.whereYandex : undefined;
}

// ─── «Кто что делает» ────────────────────────────────────────────

/** What goes where for a work, in one sentence. */
function howWords(work: Work, data: SchemeData, scheme: Scheme): string {
    const t = tr.scheme.how;
    const { devices, services, yandex } = data.doers[work];
    const device = deviceOf(data, devices[0]);
    if (work === 'works') {
        if (device) return device.id === data.home.centre ? t.works.hub : pairOf(t.works.device, wordFor(data, device));
        return services.length ? tr.device.page.nowBy(services[0].title) : tr.device.page.nobody;
    }
    if (device && services.length) return t.model.both;
    if (services.length) {
        const ears = data.doers.hearing;
        const soundStays = ears.devices.length > 0 && !ears.yandex && ears.services.length === 0 && !data.live;
        return work === 'model' && soundStays ? t.model.cloudOnly : t[work].cloud;
    }
    if (!device) return yandex ? t[work].yandex : tr.device.page.nobody;
    if (device.id !== data.home.centre) return pairOf(t[work].device, wordFor(data, device));
    // A speaker gives the hub the sound, unless it is the hub itself.
    const bySpeaker = earsOf(scheme, data.home, data.mine).some((ear) => ear !== scheme.hub && scheme.circles.find((circle) => circle.key === ear)?.of === 'station');
    return work !== 'model' && bySpeaker ? t[work].speaker : t[work].hub;
}

/** The speakers with who answers at each, when the rooms have different characters. */
function talkersOf(data: SchemeData): Array<{ place: string; who: string }> {
    const talkers = data.home.devices.flatMap((device) => {
        const who = whoAnswers(data, device);
        return who ? [{ place: deviceTitle(device), who: who.title }] : [];
    });
    return new Set(talkers.map((entry) => entry.who)).size > 1 ? talkers : [];
}

/** The button that leads to a work's page; who may not change it there only reads. */
const changeWord = (work: Work): string => (work === 'works' ? tr.scheme.agentSettings : !can('models.manage') ? tr.helpers.whereOpen : work === 'voice' ? tr.device.page.changeVoice : tr.device.page.changeModel);

function AllCard({ scheme, focus, data, onLook, onPlay }: PanelProps) {
    const panel = usePanel();
    const s = tr.scheme;
    const open = focus.at === 'work' ? focus.work : null;
    const toggle = (work: Exclude<typeof open, null>): void => onLook(open === work ? { at: 'all' } : { at: 'work', work });
    const talkers = talkersOf(data);
    // The words come only to those who may read the journal; for the rest the way has its times alone.
    const last = [...(panel.recent ?? []), panel.trip].filter(hasWay).sort((a, b) => b.startedAt.localeCompare(a.startedAt))[0];
    return (
        <>
            <h3>{tr.hub.whoDoes}</h3>
            <p class="k-sch-lead">{s.lead}</p>
            <div class="k-group">
                {data.rows.map((row) => (
                    <WorkRow key={row.work} icon={ABILITY_ICONS[row.work]} title={row.title} sub={row.trouble ?? (workLine(row) || '…')} open={open === row.work} onToggle={() => toggle(row.work)}>
                        <p>{howWords(row.work, data, scheme)}</p>
                        {data.live && (row.work === 'hearing' || row.work === 'voice') && (
                            <p>
                                {data.live.words}. {tr.cloudSpeech.liveGoes}
                            </p>
                        )}
                        <Button size="sm" onClick={() => panel.go('settings', row.page)}>
                            {changeWord(row.work)}
                        </Button>
                    </WorkRow>
                ))}
                {talkers.length > 0 && (
                    <WorkRow icon={KChat} title={s.talks} sub={s.talksSub} open={open === 'talk'} onToggle={() => toggle('talk')}>
                        {talkers.map(({ place, who }) => (
                            <p key={place}>{s.talksAt(place, who)}</p>
                        ))}
                        <p>{s.talksWhere}</p>
                        <Button size="sm" onClick={() => panel.go('settings', 'persona')}>
                            {s.characters}
                        </Button>
                    </WorkRow>
                )}
            </div>
            {last && (
                <button type="button" class="k-sch-play" onClick={() => onPlay(last)}>
                    <span class="k-sch-play-sign" aria-hidden="true">
                        <KPlay size={16} />
                    </span>
                    <span class="k-row-main">
                        <span class="k-row-t">{s.showWay}</span>
                        <span class="k-row-s">{last.text?.trim() ? s.said(tr.trip.quoted(last.text.trim()), since(last.startedAt)) : when(last.startedAt)}</span>
                    </span>
                </button>
            )}
        </>
    );
}

/** A row that opens one sentence under itself and lights its way on the picture. */
function WorkRow({ icon, title, sub, open, onToggle, children }: { icon: Sign; title: string; sub: ComponentChildren; open: boolean; onToggle: () => void; children: ComponentChildren }) {
    return (
        <div class={`k-sch-work${open ? ' is-open' : ''}`}>
            <button type="button" class="k-row k-row-link" aria-expanded={open} onClick={onToggle}>
                {tile(icon)}
                <span class="k-row-main">
                    <span class="k-row-t">{title}</span>
                    <span class="k-row-s">{sub}</span>
                </span>
                <KChevronDown size={16} class="k-row-chev" />
            </button>
            {open && <div class="k-sch-how">{children}</div>}
        </div>
    );
}

// ─── The card of a circle ────────────────────────────────────────

type CardProps = PanelProps & { circle: Circle };

function CircleCard(props: CardProps) {
    const { circle, data, onBack } = props;
    const devices = devicesOf(data, circle);
    return (
        <>
            <Back onBack={onBack} />
            {circle.kind === 'service' ? (
                <ServiceCard {...props} />
            ) : circle.kind === 'connections' ? (
                <ConnectionsCard {...props} />
            ) : circle.kind === 'yandex' ? (
                <YandexCard {...props} />
            ) : circle.kind === 'relay' ? (
                <RelayCard {...props} />
            ) : devices.length > 1 ? (
                <GroupCard {...props} devices={devices} />
            ) : (
                devices[0] && <DeviceCard {...props} device={devices[0]} />
            )}
        </>
    );
}

function DeviceCard({ device, circle, data, onLook }: CardProps & { device: HomeDevice }) {
    const panel = usePanel();
    const s = tr.scheme;
    const p = tr.device.page;
    const updates = useHomeUpdates();
    const word = wordFor(data, device);
    const hub = device.id === data.home.centre;
    const mine = device.id === data.mine;
    const speaker = device.kind === 'station';
    const computer = device.kind === 'computer';
    const helper = helperOfDevice(device, data.view);
    const troubled = sleeps(device);
    const waking = useWake(helper?.id, troubled && computer);
    const plugged = usePluggedAt(computer && awake(device) ? (hub ? '' : helper?.id) : undefined);
    const works = worksOf(data, device.id);
    const version = versionOf(device, data.view, panel.health);
    const offered = offerOf(updates?.devices.find((row) => row.id === device.id));
    const { station, drawing } = speakerOf(data, device);
    const sign = <CirclePicture circle={circle} data={data} r={27} />;
    return (
        <>
            <Head picture={sign} title={deviceTitle(device)}>
                <DeviceChips device={device} mine={mine} />
            </Head>
            {troubled && (
                <DevState
                    title={troubleTitle(device)}
                    text={waking.state === 'slept' ? tr.device.notWoke : waking.state === 'woke' ? tr.device.woke : undefined}
                    action={
                        waking.may && (
                            <DevStateButton busy={waking.state === 'waking'} onClick={() => void waking.wake()}>
                                {waking.state === 'waking' ? tr.device.waking : tr.device.wake}
                            </DevStateButton>
                        )
                    }
                />
            )}
            <div class="k-group">
                {hub && <Row icon={tile(KMemory)} title={p.keeps} sub={speaker ? p.speakerKeeps : pairOf(mine ? p.keepsHere : p.keepsFar, word)} />}
                {works.map((work) => {
                    const row = data.rows.find((entry) => entry.work === work);
                    return <Row key={work} icon={tile(ABILITY_ICONS[work])} title={p[work]} sub={row?.trouble ?? row?.sub} />;
                })}
                {computer && !hub && works.length === 0 && <Row icon={tile(KAllDevices)} title={troubled ? s.wakes : s.helpsLater} sub={troubled ? undefined : s.helpsLaterSub} />}
                {speaker && <SpeakerRows device={device} data={data} hub={hub} />}
                {device.kind === 'phone' && <Row icon={tile(KPhone)} title={tr.where.lines.farPhone} sub={outside(device) ? (device.outside === 'relay' ? s.linkRelay : s.linkPrivate) : undefined} />}
            </div>
            <Facts
                facts={[
                    !hub && awake(device) && [p.link, outside(device) ? s.online : s.atHome],
                    plugged.length > 0 && [pairOf(mine ? p.plugged : p.pluggedFar, word), plugged.join(', ')],
                    speaker && [s.look, lookName(station?.look, drawing)],
                    !!version && [tr.device.speakerVersion, offered ? `${version} → ${offered}` : version],
                ]}
            />
            <div class="k-sch-acts">
                <Button kind="dark" wide onClick={() => openDevice(panel, device.id)}>
                    {s.open[device.kind === 'server' ? 'server' : word]}
                </Button>
                {computer && !troubled && (hub || works.length > 0) && (
                    <Button wide onClick={() => onLook({ at: 'sleep', device: device.id })}>
                        {pairOf(s.whatIfSleeps, word)}
                    </Button>
                )}
                {hub && can('stations.manage') && (
                    <Button wide onClick={() => openDevice(panel, device.id, 'where')}>
                        {p.otherHub}
                    </Button>
                )}
            </div>
        </>
    );
}

/** What a speaker does: hears after its word, who answers there, and what it does without its hub. */
function SpeakerRows({ device, data, hub }: { device: HomeDevice; data: SchemeData; hub: boolean }) {
    const s = tr.scheme;
    const word = useSpeakerWord();
    const who = whoAnswers(data, device);
    return (
        <>
            <Row icon={tile(KMic)} title={s.hears} sub={s.afterWord(word)} />
            {who && <Row icon={who.character ? <CharAvatar character={who.character} title={who.title} src={who.character.avatar} color={who.character.color} /> : tile(KCharacter)} title={who.title} sub={s.roomCharacter} />}
            {!hub && <Row icon={tile(KSpeaker)} title={s.alone} sub={device.copy ? s.aloneCopy : s.aloneAlice} />}
        </>
    );
}

/** What is plugged into a computer of the home, by name; `place`: its id among the Турбо, empty for the hub's own. */
function usePluggedAt(place: string | undefined): string[] {
    const [names, setNames] = useState<string[]>([]);
    usePoll({
        on: place !== undefined,
        deps: [place],
        every: 60_000,
        read: (signal) =>
            api.homePlugged(signal).then(
                (view) => {
                    if (signal.aborted) return;
                    const things = view.kinds.flatMap((kind) => kind.places.filter((entry) => entry.place === place && entry.state === 'ready').flatMap((entry) => entry.instances.map((thing) => thing.title).filter((title) => title && title !== kind.title)));
                    setNames([...new Set(things)].slice(0, 4));
                },
                () => undefined,
            ),
    });
    return names;
}

/** Several devices of a kind in one circle: each with its own picture; a press opens its page. */
function GroupCard({ circle, devices, data, onLook }: CardProps & { devices: HomeDevice[] }) {
    const panel = usePanel();
    const s = tr.scheme;
    const may = addable();
    const of = circle.of;
    const one = (device: HomeDevice): string | undefined => {
        const said = saidOf({ ...circle, kind: 'device', devices: [device.id] }, data).text;
        const who = device.kind === 'station' && !sleeps(device) ? whoAnswers(data, device) : null;
        const { drawing } = speakerOf(data, device);
        // A model nobody here knows has only the code of its firmware for a name.
        return who ? (drawing.drawn ? s.modelAnswers(drawing.title, who.title) : s.answers(who.title)) : said;
    };
    // One of them does something for the home: the others' sleep changes nothing.
    const busy = devices.filter((device) => device.kind === 'computer' && !sleeps(device) && worksOf(data, device.id).length > 0);
    const add = of === 'station' ? may.station && ([tr.device.addSpeaker, 'station'] as const) : of === 'computer' ? may.computer && ([s.addComputer, 'computer'] as const) : of === 'phone' && !circle.out && may.phone && ([s.addPhone, 'phone'] as const);
    return (
        <>
            <Head picture={<CirclePicture circle={circle} data={data} r={29} />} title={nameOf(circle, data)}>
                {circle.out ? s.away : of === 'station' ? s.speakersDo : of === 'computer' ? s.computersDo : of === 'phone' ? tr.where.lines.farPhone : undefined}
            </Head>
            <div class="k-group">
                {devices.map((device) => (
                    <Row
                        key={device.id}
                        icon={
                            <span class="k-sch-row-pic">
                                <DevicePicture device={device} data={data} r={22} />
                            </span>
                        }
                        title={deviceTitle(device)}
                        sub={one(device)}
                        onClick={() => openDevice(panel, device.id)}
                    />
                ))}
            </div>
            <Facts facts={[of === 'station' && devices.some((device) => device.id !== data.home.centre && !device.copy) && [s.ifHubAway, s.answersAlice]]} />
            <div class="k-sch-acts">
                {busy.length === 1 && (
                    <Button wide onClick={() => onLook({ at: 'sleep', device: busy[0].id })}>
                        {pairOf(s.whatIfSleeps, wordFor(data, busy[0]))}
                    </Button>
                )}
                {add && (
                    <Button wide icon={<KPlus size={16} />} onClick={() => panel.openItem('settings', 'devices', ADD, { kind: add[1] })}>
                        {add[0]}
                    </Button>
                )}
            </div>
        </>
    );
}

/** The page of the settings where a work is chosen. */
const PAGE: Record<Work, string> = { hearing: 'talk', model: 'thinking', voice: 'persona', works: 'agent' };

/** What a service does for the home at any time: calls apart. */
const always = (circle: Circle): Work[] => (circle.does ?? []).filter((work) => work !== 'live');

function ServiceCard({ circle, data }: CardProps) {
    const panel = usePanel();
    const s = tr.scheme;
    const does = always(circle);
    const calls = circle.does?.includes('live') ? data.live : undefined;
    const waits = onlyInCalls(circle.does);
    const thinks = does.includes('model');
    const hears = does.includes('hearing');
    const ears = data.doers.hearing;
    const soundStays = !hears && ears.devices.length > 0 && !ears.yandex && ears.services.length === 0 && !data.live;
    const models = data.rows.find((row) => row.work === 'model');
    // Two services share the thinking: here stands what this one does.
    const own = data.doers.model.services.length > 1 ? formatList(circle.service?.models ?? []) : undefined;
    return (
        <>
            <Head picture={<CirclePicture circle={circle} data={data} r={29} />} title={nameOf(circle, data)}>
                <State tone={waits ? 'off' : 'ok'}>{waits ? s.stateNotNeeded : s.stateWorks}</State>
            </Head>
            <div class="k-group">
                {thinks && <Row icon={tile(ABILITY_ICONS.model)} title={s.thinks} sub={own || (models?.trouble ?? models?.sub)} />}
                {does
                    .filter((work) => work !== 'model')
                    .map((work) => (
                        <Row key={work} icon={tile(ABILITY_ICONS[work])} title={workTitle(work)} />
                    ))}
                {hears && <Row icon={tile(ABILITY_ICONS.voice)} title={s.soundLeaves} sub={s.soundVoice} />}
                {(thinks || does.includes('voice')) && <Row icon={tile(KText)} title={s.textLeaves} sub={thinks ? s.textQuestion : s.textAnswer} />}
                {soundStays && <Row icon={tile(KHome)} title={s.soundStays} sub={s.soundStaysSub} />}
                {calls && <Row icon={tile(KCall)} title={calls.words} sub={tr.cloudSpeech.liveGoes} />}
            </div>
            <div class="k-sch-acts">
                {does.slice(0, 1).map((work) => (
                    <Button key={work} kind="dark" wide onClick={() => panel.go('settings', PAGE[work])}>
                        {changeWord(work)}
                    </Button>
                ))}
                {waits && (
                    <Button kind="dark" wide onClick={() => panel.go('settings', PAGE.hearing)}>
                        {tr.cloudSpeech.liveWho}
                    </Button>
                )}
                <Button wide onClick={() => panel.go('settings', 'privacy', 'away')}>
                    {tr.devices.awayTitle}
                </Button>
            </div>
        </>
    );
}

/** Names of what is connected that fit the card; the rest is a number. */
const MOST = 8;

function ConnectionsCard({ circle, data }: CardProps) {
    const s = tr.scheme;
    const names = data.connected.names ?? [];
    return (
        <>
            <Head picture={<CirclePicture circle={circle} data={data} r={29} />} title={nameOf(circle, data)}>
                <State tone="ok">{names.length > 1 ? s.stateAllWork : s.stateWorks}</State>
            </Head>
            <div class="k-sch-names">
                {names.slice(0, MOST).map((name) => (
                    <Chip key={name}>{name}</Chip>
                ))}
                {names.length > MOST && <span>{s.more(names.length - MOST)}</span>}
            </div>
            <div class="k-group">
                <Row icon={tile(KGlobe)} title={s.requestsLeave} sub={s.requestsSub} />
            </div>
            <div class="k-sch-acts">
                <Button kind="dark" wide onClick={() => openCube('mine')}>
                    {s.openConnections}
                </Button>
            </div>
        </>
    );
}

function YandexCard({ circle, data, onLook }: CardProps) {
    const s = tr.scheme;
    const works = WORKS.filter((work) => data.doers[work].yandex);
    const { home } = data;
    /** Speakers that hear for a hub and have no copy of the home: without the hub they are the usual Alice. */
    const ears = home.devices.some((device) => device.kind === 'station' && device.id !== home.centre && !device.copy);
    const instead = home.devices.filter((device) => device.kind === 'computer' && !sleeps(device) && device.id !== home.centre && data.falls(device.id).some((fall) => fall.by === 'yandex' || fall.by === 'alice'));
    const hears = works.includes('hearing');
    return (
        <>
            <Head picture={<CirclePicture circle={circle} data={data} r={29} />} title={nameOf(circle, data)}>
                <State tone={works.length ? 'ok' : 'off'}>{works.length ? s.stateWorks : s.stateNotNeeded}</State>
            </Head>
            <div class="k-group">
                {works.map((work) => (
                    <Row key={work} icon={tile(ABILITY_ICONS[work])} title={workTitle(work)} />
                ))}
                {hears && <Row icon={tile(KGlobe)} title={s.soundLeaves} sub={s.soundVoice} />}
                {!hears && works.length > 0 && <Row icon={tile(KGlobe)} title={s.textLeaves} sub={s.textAnswer} />}
                {ears && <Row icon={tile(KSpeaker)} title={s.yandexHub} sub={s.yandexHubSub} />}
                {instead.slice(0, 1).map((device) => (
                    <Row key={device.id} icon={tile(KComputer)} title={pairOf(s.yandexInstead, wordFor(data, device))} sub={s.yandexInsteadSub} />
                ))}
            </div>
            {instead.length > 0 && (
                <div class="k-sch-acts">
                    <Button wide onClick={() => onLook({ at: 'sleep', device: instead[0].id })}>
                        {s.showIt}
                    </Button>
                </div>
            )}
        </>
    );
}

/** The home's own way in from outside. */
function RelayCard({ circle, data }: CardProps) {
    const panel = usePanel();
    const s = tr.scheme;
    const relay = devicesOf(data, circle)[0];
    const through = data.home.devices.filter((device) => device.outside === 'relay' && awake(device)).map(deviceTitle);
    if (!relay) return null;
    return (
        <>
            <Head picture={<CirclePicture circle={circle} data={data} r={25} />} title={nameOf(circle, data)}>
                <Chip>{s.chipServer}</Chip>
            </Head>
            {!awake(relay) && <DevState title={troubleTitle(relay)} />}
            <div class="k-group">
                <Row icon={tile(KLink)} title={s.relayJoins} sub={through.length ? s.relayNow(through.join(', ')) : undefined} />
                <Row icon={tile(KMemory)} title={s.relayKeeps} sub={s.relayKeepsSub} />
            </div>
            <div class="k-sch-acts">
                <Button kind="dark" wide onClick={() => openDevice(panel, relay.id)}>
                    {s.openRelay}
                </Button>
            </div>
        </>
    );
}

// ─── The way of the last phrase ──────────────────────────────────

/** «Сегодня в 14:20», «Вчера 14:20», «12.11, 14:20». */
const when = (iso: string): string => (new Date(iso).toDateString() === new Date().toDateString() ? sentence(tr.core.todayAt(clock(iso))) : sentence(since(iso)));

interface StepWords {
    title: string;
    sub?: string;
}

function stepWords(step: PhraseStep, { request, steps }: PhraseWay, data: SchemeData, scheme: Scheme): StepWords {
    const s = tr.scheme;
    const ear = deviceOf(data, step.ear ?? circleOf(scheme, scheme.hub)?.devices[0]);
    const of = (words: { speaker: (name: string) => string; other: (name: string) => string }, device: HomeDevice | undefined, name: string): string => (device?.kind === 'station' ? words.speaker : words.other)(name);
    const quoted = (text: string | undefined): string | undefined => (text?.trim() ? tr.trip.quoted(text.trim()) : undefined);
    const typed = request.kind === 'text';
    if (step.kind === 'heard') return { title: typed || !ear ? s.heard.typed : of(s.heard, ear, deviceTitle(ear)), sub: quoted(request.text) };
    // Words typed for a speaker are answered aloud.
    const aloud = !typed || steps.some((one) => one.kind === 'voice');
    if (step.kind === 'said') return { title: !aloud || !ear ? s.answered.typed : of(s.answered, ear, deviceTitle(ear)), sub: quoted(request.answer) };
    if (step.kind === 'tool') return { title: (step.app ? s.appHelped : s.helped)(step.what ?? tr.trip.toolDefault), sub: step.outside ? s.gone.request : undefined };
    const doer = doerOfStep(step, data.doers, data.home, data.known);
    const device = deviceOf(data, doer.devices[0]);
    const name = doerName(data, doer) ?? tr.setHome.chipHub;
    const home = !!device && !doer.yandex;
    const words = step.kind === 'recognize' ? s.recognized : step.kind === 'think' ? s.thought : s.voiced;
    return { title: sentence(of(words, device, name)), sub: home ? s.gone.nothing : step.kind === 'recognize' ? s.gone.sound : s.gone.text };
}

function WayCard({ scheme, focus, data, way, onStep, onPlay, onBack }: PanelProps & { way: PhraseWay }) {
    const s = tr.scheme;
    const at = focus.at === 'step' ? focus.step : 0;
    const felt = feltMs(way.request);
    return (
        <>
            <Back onBack={onBack} />
            <h3>{s.way}</h3>
            <p class="k-sch-lead">{[`${when(way.request.startedAt)}.`, felt !== undefined && s.began(seconds(felt))].filter(Boolean).join(' ')}</p>
            <ol class="k-group k-sch-steps">
                {way.steps.map((step, index) => {
                    const { title, sub } = stepWords(step, way, data, scheme);
                    return (
                        <li key={index} class={index === at ? 'is-now' : index < at ? 'is-past' : undefined}>
                            <button type="button" class="k-row k-row-link" aria-current={index === at ? 'step' : undefined} onClick={() => onStep(index)}>
                                <span class="k-sch-num" aria-hidden="true">
                                    {index + 1}
                                </span>
                                <span class="k-row-main">
                                    <span class="k-row-t">{title}</span>
                                    {sub && <span class="k-row-s">{sub}</span>}
                                </span>
                                {step.ms !== undefined && step.kind !== 'heard' && step.kind !== 'said' && <span class="k-row-value">{seconds(step.ms)}</span>}
                            </button>
                        </li>
                    );
                })}
            </ol>
            <div class="k-sch-acts">
                <Button wide icon={<KPlay size={16} />} onClick={() => onPlay(way.request)}>
                    {s.wayAgain}
                </Button>
            </div>
        </>
    );
}

// ─── «Что будет, если Мак уснёт» ─────────────────────────────────

/** Who takes a work over and what begins to leave the home, a row each. */
function fallRow(fall: Fall, data: SchemeData): StepWords {
    const t = tr.scheme.sleep;
    const device = deviceOf(data, fall.device);
    const cloud = lower(tr.hub.cloud);
    const yandex = tr.setMain.whereYandex;
    switch (fall.work) {
        case 'hearing':
            if (device) return { title: t.hearing(deviceTitle(device)), sub: t.nothingOut };
            if (fall.by === 'cloud' || fall.by === 'yandex') return { title: t.hearing(fall.by === 'cloud' ? cloud : yandex), sub: t.soundOut };
            return { title: t.hearingNone, sub: t.hearingNoneSub };
        case 'model':
            if (device) return { title: t.model(deviceTitle(device)), sub: t.nothingOut };
            if (fall.by === 'backup') return { title: t.model(fall.title ?? cloud), sub: fall.outside ? t.textOut : t.nothingOut };
            return fall.by === 'alice' ? { title: t.alice, sub: t.aliceSub } : { title: t.modelNone, sub: t.modelNoneSub };
        case 'voice':
            if (device) return { title: t.voice(deviceTitle(device)), sub: t.nothingOut };
            if (fall.by === 'cloud') return { title: t.voice(cloud), sub: t.textOut };
            if (fall.by === 'yandex') return { title: t.voiceAlice, sub: t.textOut };
            return { title: fall.by === 'text' ? t.voiceText : t.voiceNone };
        default:
            return device ? { title: t.works(deviceTitle(device)) } : { title: t.worksWait, sub: t.worksWaitSub };
    }
}

function SleepCard({ data, example, onLook, onBack }: PanelProps & { example: Example }) {
    const panel = usePanel();
    const t = tr.scheme.sleep;
    const device = deviceOf(data, example.asleep);
    if (!device) return null;
    const word = wordFor(data, device);
    const hub = device.id === data.home.centre;
    const { model } = data.doers;
    const same = !hub && !model.devices.includes(device.id) ? doerName(data, model) : undefined;
    const speakers = data.home.devices.filter((entry) => entry.kind === 'station' && entry.id !== device.id && awake(entry));
    return (
        <>
            <Back onBack={onBack} />
            <h3>{pairOf(tr.device.page.ifSleeps, word)}</h3>
            <p class="k-sch-lead">{hub ? pairOf(t.hub, word) : t.lead}</p>
            <div class="k-group">
                {hub ? (
                    <>
                        {speakers.some((entry) => entry.copy) && <Row icon={tile(KSpeaker)} title={t.speakersCopy} />}
                        {speakers.some((entry) => !entry.copy) && <Row icon={tile(KSpeaker)} title={t.speakersAlice} sub={t.speakersAliceSub} />}
                        {data.home.devices.some((entry) => entry.kind === 'phone') && <Row icon={tile(KPhone)} title={t.phones} sub={t.phonesSub} />}
                        <Row icon={tile(KMemory)} title={t.kept} sub={pairOf(t.keptSub, word)} />
                    </>
                ) : (
                    <>
                        {example.falls.map((fall) => (
                            <Row key={fall.work} icon={tile(ABILITY_ICONS[fall.work])} {...fallRow(fall, data)} />
                        ))}
                        {same && <Row icon={tile(ABILITY_ICONS.model)} title={t.modelSame(same)} sub={t.modelSameSub} />}
                    </>
                )}
            </div>
            <div class="k-sch-acts">
                <Button kind="dark" wide onClick={() => onLook({ at: 'all' })}>
                    {t.back}
                </Button>
                {!hub && can('connectors.manage') && (
                    <Button wide icon={<KSliders size={16} />} onClick={() => openDevice(panel, device.id, 'fall')}>
                        {pairOf(t.pick, word)}
                    </Button>
                )}
            </div>
        </>
    );
}
