// «Что Мак делает для всех устройств» (docs/plans/hub-and-devices.md, rules 3 and 4; boards `AMac`, `BMac`, `PhMac`): a row
// for each shared work a computer can do, hearing, the voice, thinking without a cloud and the agent's works. A row says
// with what the computer does it, and who does it instead when it is someone else; beside it the button that changes the
// model or the voice, from any device (stage 5; boards `PhMacGo`, `PhMacZ`), and the switch. For a Турбо the switch tells
// the hub not to take the work from it. The hub's own computer has nobody to tell: its switch gives the work to a cloud.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { api, can, problemOf } from '../api';
import type { Ability, CloudPart, HelperView, HelpersView, HomeDevice, HomeDevices, ModelsView, WhereRow } from '../api';
import { pairOf, type DeviceWord } from '../device-word';
import { centreOf, nameInside, useHome } from '../home-devices';
import { ABILITY_ICONS, byHub, giverNow, useHelpers } from '../helpers';
import { formatList, tr } from '../i18n';
import { Button, Note, Progress, Row, Section, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { sentence } from '../voice/talk-key';
import { ownAgentLine, useOwnAgent } from './agent-connect';
import { DevSub, helperOfDevice } from './device-parts';
import { OwnAnswerModels, useOwnAnswer } from './device-this';
import { useHelpersChange } from './helpers';
import { FarNote, HearingModelsWindow, type Models, VoicesWindow, useModels } from './models';
import { modelName } from './model-name';
import { Where } from './set/where';
import { comingSaid, formerWorks } from './speech-groups';
import { comingOf, fallenOf, plainTitle, workingOf } from './speech-rows';
import { SELF, giveTo, toldOf } from './speech-who';
import { SpeechWindow } from './speech-window';
import { useVariants } from './variants';

/** The works of the block, in their order; the rest of what a computer can do is «Ещё берёт» in the fold. */
export const WORKS = ['hearing', 'voice', 'model', 'works'] as const;
type Work = (typeof WORKS)[number];

/** Who does a work for all devices now, as a name inside a sentence; nothing when nobody does. */
function doerOf(row: WhereRow | undefined, view: HelpersView | null | undefined, devices: HomeDevices | undefined): string | undefined {
    if (!row || row.by === 'none') return undefined;
    if (row.by === 'cloud') return tr.helpers.whereCloud(row.name ?? '');
    if (row.by === 'yandex') return tr.helpers.whereYandex;
    const centre = byHub(row, view) ? centreOf(devices) : undefined;
    return centre ? nameInside(centre) : row.name;
}

/** Who thinks now: a cloud by its own name, «сейчас думает OpenAI». */
const thinkerOf = (row: WhereRow | undefined, view: HelpersView | null | undefined, devices: HomeDevices | undefined): string | undefined =>
    row?.by === 'cloud' && row.name ? row.name : doerOf(row, view, devices);

/** What a work's row says when another device or a cloud does it, or nobody. */
function awayWords(ability: Work, view: HelpersView | null | undefined, devices: HomeDevices | undefined): string | undefined {
    const row = giverNow(view, ability);
    if (!row) return undefined;
    const who = doerOf(row, view, devices);
    return who ? tr.device.page.nowBy(who) : tr.device.page.nobody;
}

/** A work's words, and the bar under them while a model or a voice comes down. */
interface Said {
    text?: string;
    progress?: number;
}

/**
 * What a computer recognizes the speech with, or speaks with, by its own lists. What is on its way stands first, then what
 * was chosen for it while it slept, or why it did not take that.
 */
function saidOf(m: Models, part: CloudPart, word: DeviceWord): Said {
    const p = tr.device.page;
    if (!m.view) return {};
    const works = workingOf(m.view, part, tr.dashboard.sileroNames);
    const coming = comingOf(m.view, part);
    if (coming) return { text: comingSaid(coming, part, formerWorks(m.view, part, coming)), progress: coming.percent };
    const fell = part === 'voice' ? fallenOf(m.view) : null;
    if (fell && works) return { text: p.notTurnedOn(works.title, sentence(fell.why ?? tr.models.serverNotStarted)) };
    const waits = m.far?.waits[part];
    if (waits) {
        const title = plainTitle(waits.title);
        return { text: waits.why ? p.notTurnedOn(title, waits.why) : pairOf(part === 'hearing' ? p.waitsModel : p.waitsVoice, word)(title) };
    }
    return { text: works ? (part === 'hearing' ? p.modelOf(works.title) : p.voiceOf(works.title, works.model)) : undefined };
}

/** A work's row: on a narrow screen its button goes under the words, the switch stays at the right (board `PhMac`). */
function WorkRow({ work, sub, progress, button, end }: { work: Work; sub?: string; progress?: number; button?: ComponentChildren; end?: ComponentChildren }) {
    const Icon = ABILITY_ICONS[work];
    return (
        <div class="k-row k-work">
            <Tile>
                <Icon size={16} />
            </Tile>
            <span class="k-row-main">
                <span class="k-row-t">{tr.device.page[work]}</span>
                {sub && <span class="k-row-s">{sub}</span>}
                {progress !== undefined && <Progress value={progress} label={sub ?? tr.device.page[work]} />}
            </span>
            {button && <span class="k-work-act">{button}</span>}
            {end && <span class="k-row-end">{end}</span>}
        </div>
    );
}

const act = (label: string, onClick: () => void) => (
    <Button size="sm" onClick={onClick}>
        {label}
    </Button>
);

/**
 * The block's heading: with one device nothing is shared, so it only says what the computer does. `asleep`: what is changed
 * here works once it wakes up.
 */
function WorksSection({ word, asleep, children }: { word: DeviceWord; asleep?: boolean; children: ComponentChildren }) {
    const { several } = useHome();
    const p = tr.device.page;
    return (
        <Section title={pairOf(several ? p.doesAll : p.doesAlone, word)} where={<Where at="all" asleep={asleep ? word : undefined} />} group>
            {children}
        </Section>
    );
}

/**
 * What a Турбо does for all devices. `mine`: the panel is open on it. `models`: its models and voices, read at its own
 * gateway here and through the hub from any other device; they change the same way. `helper`: its record at the hub; the
 * switches are the hub's.
 */
export function TurboWorks({ helper, mine, word, models }: { helper: HelperView; mine: boolean; word: DeviceWord; models: Models }) {
    const panel = usePanel();
    const { view: devices } = useHome();
    const { view } = useHelpers();
    const change = useHelpersChange();
    const p = tr.device.page;
    const [open, setOpen] = useState<Work | null>(null);
    const answer = useOwnAnswer(mine && can('station.view'));
    const may = can('models.manage');
    const reach = models.far?.state;
    const leads = may && !!models.view && (mine || reach === 'up' || reach === 'away');
    const settable = can('connectors.manage') && !helper.builtin;
    const flip = (ability: Ability, on: boolean): void =>
        void change.run(() => api.updateHelper(helper.id, { without: on ? helper.without.filter((entry) => entry !== ability) : [...helper.without, ability] }));
    const row = (work: Work) => {
        const declared = helper.abilities.find((entry) => entry.id === work);
        const taken = helper.enabled && !helper.without.includes(work);
        const does = giverNow(view, work)?.helper === helper.id;
        const speech = work === 'hearing' || work === 'voice';
        const lists = speech ? saidOf(models, work, word) : {};
        const told = speech ? toldOf(helper, work) : undefined;
        // Its lists say it best; the record at the hub names what it works with while they are not read.
        const has = {
            hearing: lists.text ?? (told && p.modelOf(told.title)),
            voice: lists.text ?? (told && p.voiceOf(told.title, told.model)),
            model: answer ? p.modelOf(modelName(answer)) : undefined,
            works: declared?.ready ? pairOf(mine ? p.agentHere : p.agentFar, word) : undefined,
        }[work];
        const thinks = giverNow(view, 'model');
        const none = {
            hearing: p.hearingNone,
            voice: p.voiceNone,
            model: p.modelNone(thinkerOf(thinks, view, devices)),
            works: p.worksNone,
        }[work];
        const words = !declared && !has ? none : [has ?? (declared && !declared.ready ? p.notReady : undefined), !does && awayWords(work, view, devices)].filter(Boolean).join('. ');
        const label = {
            hearing: has ? p.changeModel : p.chooseModel,
            voice: has ? p.changeVoice : p.chooseVoice,
            model: has ? p.changeModel : p.chooseModel,
            works: null,
        }[work];
        // Which model answers without a cloud is chosen among those of all devices on «Мышление»; this computer's own here.
        const offered = speech ? leads : may && (mine || !!declared);
        return (
            <WorkRow
                key={work}
                work={work}
                sub={words || undefined}
                progress={lists.progress}
                button={offered && label && act(label, () => (work === 'model' && !mine ? panel.openItem('settings', 'thinking', null, {}) : setOpen(work)))}
                end={
                    settable && declared ? (
                        <Toggle checked={taken} label={`${p[work]}: ${helper.name}`} disabled={change.busy || !helper.enabled} onChange={(on) => flip(work, on)} />
                    ) : undefined
                }
            />
        );
    };
    const lists = { at: models.at, word, name: mine ? undefined : helper.name, onClose: () => setOpen(null) };
    return (
        <>
            <WorksSection word={word} asleep={reach === 'away' && !!models.view}>
                {WORKS.map(row)}
            </WorksSection>
            {reach && reach !== 'up' && reach !== 'away' && <FarNote m={models} word={word} lists={false} />}
            {change.error && <Note tone="danger">{change.error}</Note>}
            {open === 'hearing' && <HearingModelsWindow {...lists} />}
            {open === 'voice' && <VoicesWindow {...lists} />}
            {open === 'model' && (
                <DevSub title={tr.device.modelsForAnswers} onClose={() => setOpen(null)}>
                    <OwnAnswerModels />
                </DevSub>
            )}
        </>
    );
}

/**
 * What the hub's own computer does. `first`: the row that says it is the hub, with several devices. Its switches: hearing
 * and the voice go to a cloud and back, the agent's machine turns on and off; which model thinks is chosen on «Мышление».
 */
export function HubWorks({ mine, word, first }: { mine: boolean; word: DeviceWord; first?: ComponentChildren }) {
    const panel = usePanel();
    const { view: devices } = useHome();
    const { view } = useHelpers();
    const p = tr.device.page;
    const models = useModels({ every: 15_000, on: can('station.view') });
    const variants = useVariants(can('station.view'));
    const agent = useOwnAgent();
    const [open, setOpen] = useState<CloudPart | null>(null);
    /** No service has a key yet: the window where one is connected, with the gateway's words. */
    const [asked, setAsked] = useState<{ part: CloudPart; why?: string } | null>(null);
    const [busy, setBusy] = useState<Work | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const may = can('models.manage');
    const run = async (work: Work, job: () => Promise<void>, refused?: (why: string) => void): Promise<void> => {
        setBusy(work);
        setProblem(null);
        try {
            await job();
        } catch (e) {
            if (refused) refused(problemOf(e));
            else setProblem(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const speech = (part: CloudPart) => {
        const side = variants.view?.[part].side;
        const chosen = view?.chosen?.[part];
        const { text: has, progress } = saidOf(models, part, word);
        const giver = giverNow(view, part);
        const away = !giver || byHub(giver, view) ? undefined : awayWords(part, view, devices);
        const none = part === 'hearing' ? p.hearingNone : p.voiceNone;
        const label = part === 'hearing' ? (has ? p.changeModel : p.chooseModel) : has ? p.changeVoice : p.chooseVoice;
        const flip = (on: boolean) => {
            // DuoWave's cloud by subscription: where the sound goes is said in the window, before the press.
            if (!on && variants.view?.duowave?.[part]) return setAsked({ part });
            const give = async () => {
                await giveTo(part, on ? SELF : 'cloud', false);
                variants.reread();
            };
            void run(part, give, on ? undefined : (why) => setAsked({ part, why }));
        };
        return (
            <WorkRow
                key={part}
                work={part}
                sub={[models.view && !has ? none : has, away].filter(Boolean).join('. ') || undefined}
                progress={progress}
                button={may && models.view && act(label, () => setOpen(part))}
                end={
                    may && can('connectors.manage') && variants.view ? (
                        <Toggle checked={side === 'here' && (!chosen || chosen === SELF)} label={p[part]} busy={busy === part} onChange={flip} />
                    ) : undefined
                }
            />
        );
    };
    const thinks = giverNow(view, 'model');
    const thinksHere = byHub(thinks, view);
    // Who gives the thinking is this computer itself: the model's name is in the hub's word on its three parts.
    const ownModel = variants.view?.thinking.side === 'here' ? variants.view.thinking.title : undefined;
    const brains = (variants.view?.localBrains.length ?? 0) > 0;
    const doer = thinkerOf(thinks, view, devices);
    const status = agent.status;
    const works = status?.supported ? (status.on && status.phase === 'running' ? pairOf(mine ? p.agentHere : p.agentFar, word) : ownAgentLine(status)) : (status?.whyNot ?? p.worksNone);
    // Before its first start the machine needs a step or two of a person: they are on «Агент».
    const setup = !!status?.setup?.length;
    return (
        <>
            <WorksSection word={word}>
                {first}
                {speech('hearing')}
                {speech('voice')}
                <WorkRow
                    work="model"
                    sub={thinksHere ? ownModel && p.modelOf(ownModel) : brains && doer ? p.modelNow(doer) : p.modelNone(doer)}
                    button={may && act(thinksHere ? p.changeModel : p.chooseModel, () => panel.openItem('settings', 'thinking', null, {}))}
                />
                {status && (
                    <WorkRow
                        work="works"
                        sub={works}
                        button={setup && act(tr.common.open, () => panel.openItem('settings', 'agent', null, {}))}
                        end={
                            status.supported && !setup ? (
                                <Toggle checked={status.on} label={p.works} busy={busy === 'works'} onChange={(on) => void run('works', async () => agent.set(await (on ? api.ownAgentOn() : api.ownAgentOff())))} />
                            ) : undefined
                        }
                    />
                )}
            </WorksSection>
            {problem && <Note tone="danger">{problem}</Note>}
            {open === 'hearing' && <HearingModelsWindow onClose={() => setOpen(null)} />}
            {open === 'voice' && <VoicesWindow onClose={() => setOpen(null)} />}
            {asked && <SpeechWindow part={asked.part} asked={asked.why} onClose={() => setAsked(null)} />}
        </>
    );
}

/** What a device does, as whole phrases for the line under its name: what the hub takes from it, or does itself. */
export function worksSaid(device: HomeDevice, helper: HelperView | undefined, view: HelpersView | null | undefined): string[] {
    const p = tr.device.page;
    const hub = device.roles.includes('centre');
    const said = { hearing: p.verbHearing, voice: p.verbVoice, model: p.verbModel, works: p.verbWorks };
    return WORKS.filter((work) => {
        if (hub) return byHub(giverNow(view, work), view);
        return !!helper?.enabled && !helper.without.includes(work) && helper.abilities.some((entry) => entry.id === work && entry.ready);
    }).map((work) => said[work]);
}

/** One line about what a device does for the others: under its name on its page and in the list of «Дом». */
export function doesLine(device: HomeDevice, view: HelpersView | null | undefined, several: boolean): string | undefined {
    const p = tr.device.page;
    if (device.relay) return `${tr.where.lines.relay}.`;
    const hub = device.roles.includes('centre');
    if (device.kind === 'station') return hub && several ? p.speakerLeadHub : p.speakerLead;
    const helper = helperOfDevice(device, view);
    if (device.kind === 'phone' && !device.roles.includes('turbo')) return p.phoneLead;
    const said = worksSaid(device, helper, view);
    if (!hub) return helper ? (said.length ? p.helps(formatList(said)) : p.helpsNothing) : undefined;
    const lead = [...(several ? [p.verbKeeps] : []), ...said];
    return lead.length ? `${sentence(formatList(lead))}.` : undefined;
}

/** «Кто помогает этой колонке»: who recognizes and who speaks for a speaker, each row to the page where it is chosen. */
export function HelpedBy() {
    const panel = usePanel();
    const { view: devices } = useHome();
    const { view } = useHelpers();
    const p = tr.device.page;
    const row = (work: 'hearing' | 'voice', page: 'talk' | 'persona') => {
        const Icon = ABILITY_ICONS[work];
        const now = giverNow(view, work);
        const helper = now?.by === 'helper' ? view?.helpers.find((entry) => entry.id === now.helper) : undefined;
        const title = toldOf(helper, work)?.title;
        const who = doerOf(now, view, devices);
        return (
            <Row
                key={work}
                icon={
                    <Tile>
                        <Icon size={16} />
                    </Tile>
                }
                title={p[work]}
                sub={!who ? now && p.nobody : title ? (work === 'hearing' ? p.byModel(who, title) : p.byVoice(who, title)) : who}
                to={tr.one.pages[page].title}
                onClick={() => panel.openItem('settings', page, null, {})}
            />
        );
    };
    return (
        <Section title={p.speakerHelpers} where={<Where at="all" />} group>
            {row('hearing', 'talk')}
            {row('voice', 'persona')}
        </Section>
    );
}
