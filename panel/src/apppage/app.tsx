// The page of an app, a widget, a theme and an agent (docs/plans/app-windows.md, «The page»). Before the install it says
// what the app is, what it asks and what it downloads; the press fills the button; after it the same page is the app's
// own: where it is shown, what to say to it, and folded at the end everything rare. Nothing jumps from one to another.

import { useState } from 'preact/hooks';

import { type PackageView, api } from '../api';
import { formatList, language, tr } from '../i18n';
import { KComputer, KDownload, KGlobe, KHome, KMic, KPower, KShieldCheck, KSpeaker, KTrash, KUser, KWidget, KWindow, KKey, KCode, KInfo, KPalette, KSliders, KWarn, type KIcon } from '../kit/icons';
import { Button, RowGroup } from '../kit/parts';
import { useHomeDevices } from '../home-devices';
import { placeDevice } from '../home-model';
import { UpdateHub, whyNot } from '../magicplace/newer';
import { BIG_MB, downloadMb, laterMb } from '../magicplace/plan';
import { canManage, isBlocked, isInstalled, onStationOnly, placeOf, usePackageActions } from '../screens/catalog';
import { keepsSchedule } from '../screens/plugins';
import { usePanel } from '../shell/context';
import { useMenuApps, usePlaces } from '../shell/menu-apps';
import { appPageOf } from '../shell/sections';
import { useWidgets } from '../shell/widgets';
import { SaveBar } from '../ui/sheet';
import { saveLabel } from '../via';
import { byMode } from '../words';
import { placeOfEntry } from '../magicplace/filters';
import { systemVerbs } from '../magicplace/verbs';
import { AgentCall, AgentNeeds, useAgentProgram, type AgentProgram } from './agent';
import { AboutFold, AccessFold, LinksFold, ScheduleFold, SettingsFold, SettingsPart, VersionsFold, capital, useSettingsForm, type SettingsForm } from './folds';
import { type PageModel } from './model';
import { ActRow, Beside, Call, Facts, Folds, Line, Part, Phrases, Picture, Table, type Fact } from './parts';
import { PlacesPart } from './places';
import { Asks, Blocked, Frame, News, RemovalNote, Warnings, besideRun, callingWord, sayIt, sizeWords, type Main } from './shared';
import { waitsFor } from './stage';
import { inOneLine, saidPhrases, splitText } from './text';
import { useThemeOf } from './theme';

const placeIcon = (page: PageModel): KIcon => {
    const place = page.entry ? placeOfEntry(page.entry) : page.view?.place;
    if (place === 'network') return KGlobe;
    if (place === 'station' || onStationOnly(page.entry?.runs ?? page.view?.runs)) return KSpeaker;
    return place === 'computer' || page.kind === 'app' ? KComputer : KHome;
};

/** What decides, in three or four words: where it works, how it is used, what it downloads, whose it is. */
function factsOf(page: PageModel, agent: AgentProgram): Fact[] {
    const t = tr.appPage;
    const { entry } = page;
    if (!entry || page.kind === 'theme') return [];
    const faces = entry.faces ?? [];
    const load = downloadMb(entry);
    const facts: Array<Fact & { rank: number }> = [];
    const add = (rank: number, icon: KIcon, name: string, value: string): void => void facts.push({ rank, icon, name, value });
    if (page.kind === 'agent') {
        add(1, KComputer, t.factWorks, tr.catalog.kindApp);
        add(2, KCode, t.factNeeds, t.factProgram(agent.name));
        add(3, KKey, t.factSignIn, t.factYours);
    } else {
        add(2, placeIcon(page), t.factWorks, placeOf(page.kind, entry.runtime, entry.runs, entry.place));
        if (faces.includes('skill')) add(3, KMic, t.factListens, t.factVoice);
        if (faces.includes('window')) add(4, KWindow, t.factOpens, t.factWindow);
        if (faces.includes('widget')) add(5, KWidget, t.factWidget, t.factDesk);
        if (load >= BIG_MB) add(1, KDownload, t.factLoads, sizeWords(load));
    }
    if (entry.author?.name && entry.author.name !== 'DuoWave') add(6, KUser, t.factAuthor, entry.author.name);
    else if (!entry.own) add(7, KShieldCheck, t.factCatalog, 'DuoWave');
    const chosen = [...facts].sort((a, b) => a.rank - b.rank).slice(0, 4);
    const shown = facts.filter((fact) => chosen.includes(fact));
    return shown.length > 1 ? shown : [];
}

/**
 * How to use what brings no phrases of its own: AirPlay is chosen on a phone, the VPN is called through the home's
 * model. By the ids of the catalog's packages; when manifests say it themselves, taken from there.
 */
const USAGE: Record<string, (place: { station: string | null; word: string | null }) => string> = {
    'p-4db294c19645': ({ station }) => (station ? tr.appPage.readyAirplay(station) : tr.appPage.readyAirplayAny),
    'p-2a4594f148e9': ({ word }) => sayIt(word, tr.wizard.vpnPhrase),
};

/** What to do with what has just come, in one sentence. */
function useDoneWords(page: PageModel, phrases: string[], theme: boolean, agent: AgentProgram): string {
    const t = tr.appPage;
    const panel = usePanel();
    const places = usePlaces();
    const widgets = useWidgets(panel.role.role, panel.health).some((widget) => widget.plugin === `package.${page.id}`);
    if (page.run?.what === 'update') return page.entry?.version ? t.readyVersion(page.entry.version) : t.readyApp;
    if (page.run?.steps.some((step) => step.rightsLater)) return t.readyRightsLater;
    if (page.kind === 'agent') return agent.ready ? t.readyAgent : agent.waits ? t.agentOneLeft : t.needsProgram(agent.name);
    if (theme) return t.readyTheme;
    // It is in, and does not work yet: what is left to fill in stands right below.
    const left = waitsFor(page.view);
    if (left.length > 0) return t.waitsTitle(waitNames(page.view, left));
    const word = callingWord(page);
    const usage = Object.prototype.hasOwnProperty.call(USAGE, page.id) ? USAGE[page.id] : null;
    if (usage) {
        const station = panel.health?.placement?.name ?? (panel.role.role === 'helper' ? panel.role.station?.name : null) ?? null;
        return usage({ station, word });
    }
    if (phrases[0]) return sayIt(word, phrases[0]);
    if (!page.station && places.side.includes(page.id) && appPageOf(page.id)) return t.readyPage;
    return !page.station && widgets ? t.readyWidget : t.readyApp;
}

/** The settings an app waits for, on top of its page: it does not work without them, or the service refused them. */
function WaitsCall({ form, keys, refused }: { form: SettingsForm; keys: string[]; refused: boolean }) {
    const t = tr.appPage;
    const names = form.fields.filter((field) => keys.includes(field.key)).map((field) => field.title);
    if (names.length === 0) return null;
    return (
        <Call title={refused ? t.refusedTitle(names.join(', ')) : t.waitsTitle(names.join(', '))} text={refused ? t.refusedText : t.waitsText}>
            <div class="k-ap-call-form">
                <SettingsPart form={form} keys={(key) => keys.includes(key)} />
            </div>
            <div class="k-ap-call-end">
                <Button kind="dark" busy={form.busy} disabled={!form.dirty || form.busy} onClick={() => void form.save()}>
                    {saveLabel()}
                </Button>
                {form.said && !form.said.ok && (
                    <span class="k-ap-small" role="alert">
                        {form.said.text}
                    </span>
                )}
            </div>
        </Call>
    );
}

/** What else belongs with the app: on, switched off, or not here with its own button. */
function Pairs({ page }: { page: PageModel }) {
    const t = tr.appPage;
    const panel = usePanel();
    const actions = usePackageActions(page.changed, page.station);
    const pairs = (page.entry?.companions ?? []).flatMap((pair) => {
        const other = page.all.find((item) => item.id === pair.id);
        return other ? [{ pair, other }] : [];
    });
    if (pairs.length === 0) return null;
    return (
        <Part title={t.pairs}>
            <RowGroup>
                {pairs.map(({ pair, other }) => {
                    const here = isInstalled(other);
                    const blocked = isBlocked(other) && !here;
                    const state = here ? (other.asleep ? t.asleep : other.on === false ? t.pairOff : t.pairOn) : blocked ? (whyNot(other) ?? t.pairNone) : page.here ? t.pairNone : t.pairWill;
                    const note = actions.notes[other.id];
                    const image = other.preview?.image;
                    return (
                        <Line
                            key={other.id}
                            picture={<Picture id={other.id} title={other.title} image={image ? page.api.mediaPath(image) : null} kind={other.kind} size={36} />}
                            title={other.title}
                            sub={
                                <>
                                    {inOneLine([capital(pair.why ?? ''), state], language())}
                                    {note?.error && <span role="alert"> {note.error}</span>}
                                </>
                            }
                            end={
                                page.here && !here && !blocked && canManage(other.kind) ? (
                                    <Button size="sm" kind="outline" onClick={() => panel.go('magicplace', 'store', other.id)}>
                                        {tr.magicplace.open}
                                    </Button>
                                ) : undefined
                            }
                        />
                    );
                })}
            </RowGroup>
        </Part>
    );
}

export function PackagePage({ page, onClose, onRemoved }: { page: PageModel; onClose: () => void; onRemoved?: () => void }) {
    const t = tr.appPage;
    const panel = usePanel();
    const { entry, view, first, runs } = page;
    /** Its own window, its settings and history are of this hub; the page of another home's centre only puts it in. */
    const local = !page.station;
    // The app keeps its settings on a page of its own (`contributes.panel.menu.settings`).
    const kept = useMenuApps().get(page.id);
    const admin = page.admin && local;
    const form = useSettingsForm(admin && runs ? view : null, page.changed);
    const agent = useAgentProgram(page);
    const theme = useThemeOf(page);
    const actions = usePackageActions(page.changed, page.station);
    const [confirming, setConfirming] = useState(false);
    const { view: home } = useHomeDevices();

    const stage = page.stage === 'have' && agent.waits ? 'waits' : page.stage;
    const waitKeys = waitsFor(view);
    /** Filled in, and the service said no. */
    const refused = waitKeys.length > 0 && !view?.waits?.length;
    const phrases = saidPhrases(view?.contributes?.phrases ?? entry?.phrases ?? []);
    const done = useDoneWords(page, phrases, page.kind === 'theme', agent);
    const { line, text } = splitText(view?.description || entry?.description);
    const origin = view?.origin ?? (view?.source === 'catalog' ? 'catalog' : view ? 'user' : null);
    const built = origin === 'system' || origin === 'bundled';
    const permissions = view && page.stage !== 'update' ? view.permissions : (entry?.permissions ?? view?.permissions ?? []);
    const section = local ? appPageOf(page.id) : null;
    const open: Main | null =
        section && view?.enabled !== false && page.here
            ? {
                  label: tr.magicplace.open,
                  act: () => {
                      onClose();
                      panel.go(section.id);
                  },
              }
            : null;
    const canSwitch = page.manage && runs && page.here && (view?.canDisable ?? true);
    const update: Main | null = entry?.state === 'update' && page.manage ? { label: tr.magicplace.update, kind: 'accent', act: page.update } : null;
    const main = ((): Main | null => {
        if (stage === 'before') {
            if (!page.manage) return null;
            const label = page.kind === 'theme' ? t.wear : tr.magicplace.install;
            return { label, busy: page.busy === 'install', disabled: !entry, act: () => void page.install() };
        }
        if (stage === 'failed') return page.manage ? { label: t.retry, act: page.retry } : null;
        if (stage === 'broken') return update ?? (admin ? { label: t.retry, busy: page.busy === 'reload', act: () => void page.act('reload', () => api.reloadPackage(page.id)) } : null);
        if (stage === 'off') return canSwitch ? { label: tr.magicplace.switchOn, busy: page.busy === 'on', act: () => void page.switchOn() } : null;
        if (stage === 'update') return update ?? open;
        if (page.kind === 'theme' && page.here && !theme.worn && theme.wear) return { label: t.wear, act: theme.wear };
        return stage === 'have' || stage === 'done' ? open : null;
    })();
    const quiet = (what: Main | null) =>
        what && what !== main ? (
            <Button kind="outline" onClick={what.act}>
                {what.label}
            </Button>
        ) : null;
    const extra = ((): preact.ComponentChildren => {
        if (stage === 'update') return quiet(open);
        // The former version stands and works, whatever became of the new one.
        if (stage === 'failed') return page.run?.what === 'update' ? quiet(open) : null;
        if (stage === 'off') return quiet(update);
        if (stage !== 'waits') return null;
        return (
            <>
                {quiet(open)}
                {quiet(update)}
            </>
        );
    })();

    const beside = ((): preact.ComponentChildren => {
        // An agent whose program is not here yet: only its card came in, the page says what is left.
        const going = besideRun(page, done, page.kind === 'agent' && !agent.ready ? t.agentAdded : t.ready);
        if (going) return going;
        if (stage === 'before') {
            if (!page.manage) return <Beside>{tr.catalog.onlyAdmin}</Beside>;
            if (page.kind === 'agent') return <Beside>{t.needsProgram(agent.name)}</Beside>;
            if (page.kind === 'theme') return <Beside>{t.themeBack}</Beside>;
            return <Asks page={page} permissions={permissions} />;
        }
        if (stage === 'broken')
            return (
                <Beside tone="danger" title={t.notStarted}>
                    {view?.problem ?? view?.lastError?.message}
                </Beside>
            );
        if (stage === 'waits') return <Beside tone="warn">{page.kind === 'agent' ? t.agentWaits(agent.name) : refused ? t.refused : t.waits(waitNames(view, waitKeys))}</Beside>;
        if (stage === 'off') return <Beside tone="off">{view?.offFor ? t.offForOther(view.offFor) : phrases.length > 0 ? byMode(t.offSpeaker, t.offComputer) : t.offNow}</Beside>;
        if (stage === 'update') return <Beside>{view?.version ? t.updateFrom(view.version, entry?.version ?? '') : t.updateTo(entry?.version ?? '')}</Beside>;
        if (stage !== 'have') return null;
        if (entry?.asleep) return <Beside tone="warn">{t.asleep}</Beside>;
        if (page.misplaced) return <Beside tone="off">{t.onlyComputer}</Beside>;
        if (page.kind === 'agent') return <Beside tone={agent.ready ? 'ok' : undefined}>{agent.ready ? t.agentReady : t.agentAdded}</Beside>;
        if (page.kind === 'theme') return <Beside tone={theme.worn ? 'ok' : undefined}>{theme.worn ? t.wornNow : t.installed}</Beside>;
        return <Beside tone="ok">{t.works}</Beside>;
    })();

    const remove = async () => {
        setConfirming(true);
        const gone = await actions.remove(page.id, page.title, page.kind);
        setConfirming(false);
        if (!gone) return;
        page.settled();
        (onRemoved ?? (entry ? undefined : onClose))?.();
    };
    const forkable = admin && page.here && (origin === 'bundled' || origin === 'catalog') && (page.kind === 'plugin' || page.kind === 'theme');
    const editable = admin && page.here && !!view && (view.editable ?? origin === 'user') && (page.kind === 'plugin' || page.kind === 'theme');
    const toWorkshop = (id: string) => {
        onClose();
        panel.go('skills', 'workshop', id);
    };
    const menu = [
        ...(admin && runs && view?.enabled ? [{ label: tr.plugins.reload, disabled: !!page.busy, act: () => void page.act('reload', () => api.reloadPackage(page.id)) }] : []),
        ...(editable ? [{ label: tr.plugins.openWorkshop, act: () => toWorkshop(page.id) }] : []),
        ...(forkable ? [{ label: tr.plugins.fork, disabled: !!page.busy, act: () => void page.act('fork', async () => toWorkshop((await api.forkPackage(page.id)).id)) }] : []),
    ];

    const placesNow = local && runs && page.here && !!view?.enabled;
    const places = placesNow ? <PlacesPart page={page} grow={stage === 'done' && page.run?.what === 'install'} onAll={() => (onClose(), panel.go('settings', 'menu'))} /> : null;
    const missing = !page.here && entry && stage !== 'blocked' ? placeDevice(placeOfEntry(entry), home).missing : undefined;
    const removable = page.manage && page.here && page.stage !== 'run' && (view ? (view.removable ?? origin !== 'bundled') && origin !== 'system' : true);
    const turnOff = canSwitch && view?.enabled !== false && page.stage !== 'run';
    const card = agent.card;
    const verbs = card?.system ? systemVerbs(card.system) : [];
    const otherDirty = form.dirty && (stage !== 'waits' || changedApart(form, waitKeys));
    const sayTitle = language() !== 'ru' && phrases.some((phrase) => /[а-яё]/i.test(phrase)) ? tr.plugins.sayTitleRussian : byMode(t.sayTitle, t.sayTitleOwn);

    return (
        <Frame
            page={page}
            line={line}
            main={main}
            extra={extra}
            beside={beside}
            menu={menu}
            onClose={onClose}
            footer={otherDirty || (form.busy && stage !== 'waits') ? <SaveBar dirty={form.dirty} busy={form.busy} saveLabel={saveLabel()} onRevert={form.revert} onSave={() => void form.save()} /> : undefined}
        >
            {stage === 'blocked' && <Blocked page={page} text={entry?.state === 'needsSignature' ? t.blockedSign : undefined} />}
            {page.kind === 'agent' && agent.waits && <AgentCall page={page} agent={agent} />}
            {waitKeys.length > 0 && view?.enabled && <WaitsCall form={form} keys={waitKeys} refused={refused} />}
            <News page={page} />
            {(first || page.more.length > 0) && stage !== 'blocked' && (
                <Warnings page={page} permissions={first ? permissions : page.more}>
                    {missing && <Line warn icon={KWarn} title={capital(missing === 'computer' ? tr.devices.needsComputer : tr.devices.needsStation)} />}
                </Warnings>
            )}
            {stage !== 'broken' && places}
            {first && <Facts facts={factsOf(page, agent)} />}
            {first && entry && laterMb(entry) >= BIG_MB && (
                <RowGroup>
                    <Line icon={KDownload} title={t.loadsLater(sizeWords(laterMb(entry)))} sub={formatList((entry.downloads ?? []).filter((one) => one.when === 'first-use').map((one) => one.title))} />
                </RowGroup>
            )}
            {page.kind === 'agent' && !page.here && (
                <RowGroup>
                    <AgentNeeds agent={agent} />
                </RowGroup>
            )}
            {runs && <Phrases title={sayTitle} phrases={phrases} />}
            {text && <p class="k-ap-text">{text}</p>}
            <Pairs page={page} />
            {stage === 'broken' && places}
            {view?.turbo && (
                <RowGroup>
                    <Line warn icon={KWarn} title={tr.plugins.turboRefused(view.turbo)} />
                </RowGroup>
            )}
            {entry?.waits && (
                <RowGroup>
                    <Line icon={KInfo} title={tr.apps.waitsGateway(entry.waits)} end={!page.station && <UpdateHub needs={entry.waits} kind="outline" />} />
                </RowGroup>
            )}
            <Folds>
                {admin && page.here && <SettingsFold page={page} form={form} skip={waitKeys} />}
                {(runs || permissions.length > 0) && <AccessFold page={page} permissions={permissions} />}
                {admin && view && runs && keepsSchedule(view) && <ScheduleFold page={page} />}
                {admin && view && origin !== 'system' && page.stage !== 'run' && <VersionsFold page={page} />}
                {admin && view?.enabled && runs && <LinksFold page={page} />}
                <AboutFold page={page} title={page.kind === 'theme' ? t.aboutTheme : page.kind === 'agent' ? t.aboutAgent : t.aboutApp}>
                    {card && (
                        <Table
                            rows={[
                                { name: t.rowSignIn, value: card.signin.hint ?? tr.magicplace.agentSignin(page.title) },
                                card.model.via === 'duowave' && { name: t.rowModel, value: tr.magicplace.agentViaDuowave },
                                verbs.length > 0 && { name: t.rowGives, value: verbs.join(', ') },
                                card.terms && {
                                    name: t.rowTerms,
                                    value: (
                                        <a class="k-link" href={card.terms} target="_blank" rel="noopener noreferrer">
                                            {tr.magicplace.agentTerms(page.title)}
                                        </a>
                                    ),
                                },
                            ]}
                        />
                    )}
                </AboutFold>
            </Folds>
            {kept?.settings && page.here && local && (
                <RowGroup>
                    <Line icon={KSliders} title={t.ownSettings} onClick={() => (onClose(), panel.go(kept.page, kept.settings))} />
                </RowGroup>
            )}
            {page.kind === 'theme' && page.here && local && (
                <RowGroup>
                    <Line icon={KPalette} title={t.themesAll} sub={t.themesAllSub} onClick={() => (onClose(), panel.go('settings', 'look'))} />
                </RowGroup>
            )}
            {page.kind === 'agent' && page.here && local && (
                <RowGroup>
                    <Line icon={KCode} title={t.agentSettings} sub={agent.harness?.ready.path ?? undefined} onClick={() => (onClose(), panel.go('settings', 'connections', `tool:${page.id}`))} />
                </RowGroup>
            )}
            {(turnOff || removable) && (
                <RowGroup>
                    {turnOff && <ActRow icon={KPower} title={t.turnOff} disabled={!!page.busy} onClick={() => void page.switchOff()} />}
                    {removable && <ActRow icon={KTrash} title={t.remove} danger disabled={!!page.busy || confirming || !!actions.busy[page.id]} onClick={() => void remove()} />}
                </RowGroup>
            )}
            <RemovalNote actions={actions} id={page.id} />
            {built && page.here && <p class="k-ap-foot">{t.builtIn}</p>}
            {page.here && runs && !page.manage && <p class="k-ap-foot">{tr.plugins.adminOnly}</p>}
        </Frame>
    );
}

/** «Ссылка на календарь»: the names of the fields an app waits for. */
const waitNames = (view: PackageView | null, keys: string[]): string =>
    formatList((view?.settings ?? []).filter((field) => keys.includes(field.key)).map((field) => field.title)) || tr.appPage.settings;

/** Something besides the fields the app waits for is changed: the foot of the page offers to keep it. */
const changedApart = (form: SettingsForm, keys: string[]): boolean =>
    form.fields.some((field) => !keys.includes(field.key) && JSON.stringify(form.values[field.key]) !== JSON.stringify(field.value ?? field.default ?? null));
