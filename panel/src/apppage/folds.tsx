// What stands folded at the end of an app's page (docs/plans/app-windows.md): its settings, what it may do, its schedule,
// its versions, its links with other apps, and «О приложении» with everything nobody needs before the press. Nothing is
// lost here of the former window with its tabs.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { type MidiView, type PackageAuthor, type PackageView, type PluginFilesView, api, problemOf } from '../api';
import { rightLines, rightNames } from '../bus/rights';
import { LinksBlock } from '../bus/links-block';
import { formatNumber, tr } from '../i18n';
import { KClock, KHistory, KInfo, KPlug, KShield, KSliders, KText, KUser } from '../kit/icons';
import { RowGroup, Toggle } from '../kit/parts';
import { languageName } from '../screens/local-asr';
import { onStationOnly, placeOf } from '../screens/catalog';
import { HistoryCard } from '../screens/history';
import { SaidLine, ScheduleBlock } from '../screens/plugins';
import { useFineMode } from '../shell/dev';
import { usePanel } from '../shell/context';
import { timeAgo } from '../time';
import { SettingsFields, type SettingFieldSpec } from '../ui/settings-fields';
import { useMicHold } from '../voice/phrases';
import { Codes, Fold, Line, Table } from './parts';
import type { PageModel } from './model';

// ─── The settings ────────────────────────────────────────────

export interface SettingsForm {
    fields: SettingFieldSpec[];
    values: Record<string, unknown>;
    set: (next: Record<string, unknown>) => void;
    dirty: boolean;
    busy: boolean;
    said: { ok: boolean; text: string } | null;
    save: () => Promise<void>;
    revert: () => void;
    onPrivate: (open: boolean) => void;
}

const valuesOf = (fields: SettingFieldSpec[]): Record<string, unknown> => Object.fromEntries(fields.map((field) => [field.key, field.value ?? field.default ?? null]));

/**
 * The settings of an app's manifest as one form for the whole page: what the app waits for stands on top of the page,
 * the rest is folded, and «Сохранить» keeps both (the foot of the page, only while something is changed).
 */
export function useSettingsForm(view: PackageView | null, onSaved: () => void): SettingsForm {
    const fields: SettingFieldSpec[] = view?.settings ?? [];
    const stands = JSON.stringify(valuesOf(fields));
    const [values, setValues] = useState<Record<string, unknown>>(() => valuesOf(fields));
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
    // A field of something private is open: the panel's microphone is off, a key is not said aloud.
    const [open, setOpen] = useState(false);
    useMicHold(open);
    useEffect(() => setValues(valuesOf(fields)), [view?.id, stands]);
    return {
        fields,
        values,
        set: (next) => {
            setSaid(null);
            setValues(next);
        },
        dirty: fields.length > 0 && JSON.stringify(values) !== stands,
        busy,
        said,
        save: async () => {
            if (!view) return;
            setBusy(true);
            setSaid(null);
            try {
                await api.setPackageSettings(view.id, values);
                setSaid({ ok: true, text: tr.plugins.saved });
            } catch (e) {
                setSaid({ ok: false, text: problemOf(e) });
            } finally {
                setBusy(false);
                onSaved();
            }
        },
        revert: () => setValues(valuesOf(fields)),
        onPrivate: setOpen,
    };
}

/** Some of the fields: those the app waits for on top of the page, or all the others in the fold. */
export function SettingsPart({ form, keys }: { form: SettingsForm; keys: (key: string) => boolean }) {
    return <SettingsFields fields={form.fields.filter((field) => keys(field.key))} values={form.values} busy={form.busy} onChange={form.set} onPrivate={form.onPrivate} />;
}

export function SettingsFold({ page, form, skip }: { page: PageModel; form: SettingsForm; skip: string[] }) {
    if (!form.fields.some((field) => !skip.includes(field.key))) return null;
    return (
        <Fold folds={page.folds} id="settings" icon={KSliders} title={tr.appPage.settings} sub={tr.appPage.settingsSub}>
            <SettingsPart form={form} keys={(key) => !skip.includes(key)} />
            <SaidLine said={form.said} />
        </Fold>
    );
}

// ─── What it may do ──────────────────────────────────────────

const mb = (bytes: number): string => formatNumber(bytes / (1024 * 1024), { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/** The pictures and files an app keeps: how many and how much room they take. On the speaker all apps share one room. */
function FilesLine({ id }: { id: string }) {
    const panel = usePanel();
    const [view, setView] = useState<PluginFilesView | null>(null);
    const [allBytes, setAllBytes] = useState<number | null>(null);
    useEffect(() => {
        api.packageFiles(id)
            .then((answer) => {
                setView(answer);
                if (answer.onStation)
                    api.pluginFilesSummary()
                        .then((summary) => setAllBytes(summary.bytes))
                        .catch(() => setAllBytes(null));
            })
            .catch(() => setView(null));
    }, [id, panel.version]);
    if (!view || view.files.length === 0) return null;
    return (
        <Line
            title={tr.plugins.filesLine(view.files.length, mb(view.bytes), view.onStation ? null : mb(view.limitBytes))}
            sub={view.onStation ? tr.plugins.filesStation(mb(view.limitBytes), allBytes != null ? mb(allBytes) : null) : undefined}
        />
    );
}

/** The MIDI keyboard of an app (docs/plans/midi.md): whether it listens now, and where. */
function MidiLine({ id }: { id: string }) {
    const panel = usePanel();
    const t = tr.plugins;
    const [view, setView] = useState<MidiView | null>(null);
    useEffect(() => {
        api.midi()
            .then(setView)
            .catch(() => setView(null));
    }, [id, panel.version]);
    if (!view) return null;
    const listening = view.listeners.filter((listener) => listener.package === id);
    const where = (zone: string): string => (zone === 'local' ? t.zoneLocal : zone === 'home' ? t.zoneHome : t.zoneAway);
    return (
        <Line
            title="MIDI"
            sub={
                !view.available
                    ? t.midiUnavailable(view.why ?? t.midiNone)
                    : listening.length > 0
                      ? t.midiListening([...new Set(listening.flatMap((listener) => listener.devices))].join(', '), [...new Set(listening.map((listener) => where(listener.zone)))].join(', '))
                      : view.devices.length > 0
                        ? t.midiIdle(view.devices.map((device) => device.name).join(', '))
                        : t.midiNotConnected
            }
        />
    );
}

/** What an app may do, a name and a sentence each; how the manifest writes it stands under them, for who wants it. */
export function AccessFold({ page, permissions }: { page: PageModel; permissions: readonly string[] }) {
    const t = tr.appPage;
    const nameOf = (id: string): string | undefined => page.all.find((item) => item.id === id)?.title ?? page.packages.find((item) => item.id === id)?.title;
    const lines = rightLines(permissions, nameOf);
    const midi = page.here && permissions.includes('listen:device/midi');
    /** Everyone has their own in it (docs/plugins/AUTHORING.md, `personal`): not a right it asks for, but what it is told. */
    const personal = page.entry?.personal || page.view?.personal;
    return (
        <Fold folds={page.folds} id="access" icon={KShield} title={t.access} sub={lines.length > 0 ? capital(rightNames(permissions)) : personal ? t.knowsWho : t.accessNone}>
            {(lines.length > 0 || personal) && (
                <RowGroup>
                    {lines.map((line) => (
                        <Line key={line.raw[0]} icon={line.icon} title={line.title} sub={line.note} warn={line.hard} />
                    ))}
                    {personal && <Line icon={KUser} title={t.knowsWho} sub={t.knowsWhoAbout} />}
                    {midi && !page.station && <MidiLine id={page.id} />}
                </RowGroup>
            )}
            {page.here && page.runs && !page.station && <FilesLine id={page.id} />}
            <Codes title={tr.rights.raw} codes={permissions} />
        </Fold>
    );
}

/** The first letter large: a list of names begins a line. */
export const capital = (text: string): string => text.charAt(0).toLocaleUpperCase() + text.slice(1);

// ─── The rest ────────────────────────────────────────────────

export function ScheduleFold({ page }: { page: PageModel }) {
    return (
        <Fold folds={page.folds} id="schedule" icon={KClock} title={tr.appPage.schedule}>
            <ScheduleBlock id={page.id} admin={page.admin} title="" />
        </Fold>
    );
}

export function VersionsFold({ page }: { page: PageModel }) {
    const version = page.view?.version;
    /** A former version stands on the disk beside this one. */
    const former = (page.view?.versions.length ?? 0) > 1;
    return (
        <Fold folds={page.folds} id="versions" icon={KHistory} title={tr.appPage.versions} sub={version ? (former ? tr.appPage.versionsSub(version) : tr.appPage.versionNow(version)) : undefined}>
            <TextsLine page={page} />
            <HistoryCard id={page.id} mode="installed" onChanged={page.changed} />
        </Fold>
    );
}

/** The texts an app works from, when they come apart from it: the version here, and whether they update by themselves. */
function TextsLine({ page }: { page: PageModel }) {
    const t = tr.appPage;
    const texts = page.view?.content;
    if (!texts) return null;
    return (
        <RowGroup>
            <Line
                icon={KText}
                title={t.texts}
                sub={texts.version ? t.textsSub(texts.version) : t.textsNone}
                end={
                    <Toggle
                        checked={texts.auto}
                        label={t.texts}
                        disabled={!page.manage || (page.busy !== null && page.busy !== 'texts')}
                        busy={page.busy === 'texts'}
                        onChange={(auto) => void page.act('texts', () => page.api.setPackageTexts(page.id, auto))}
                    />
                }
            />
        </RowGroup>
    );
}

export function LinksFold({ page }: { page: PageModel }) {
    return (
        <Fold folds={page.folds} id="links" icon={KPlug} title={tr.appPage.links} sub={tr.appPage.linksSub}>
            <LinksBlock id={page.id} />
        </Fold>
    );
}

/** DuoWave's own page: the author of what DuoWave's catalog brings without a name of its own. */
const DUOWAVE: PackageAuthor = { name: 'DuoWave', url: 'https://duowave.ai' };

/** Who made it: its manifest's name; DuoWave for what DuoWave's catalog brings; not known for an own source. */
export function authorOf(page: Pick<PageModel, 'entry' | 'view'>): PackageAuthor | null {
    const { entry, view } = page;
    const named = view?.author ?? entry?.author;
    if (named?.name) return named;
    return entry?.own || view?.origin === 'user' ? null : DUOWAVE;
}

const linkOf = (author: PackageAuthor | null): ComponentChildren =>
    author?.url?.startsWith('https://') ? (
        <a class="k-link" href={author.url} target="_blank" rel="noopener noreferrer">
            {author.url.replace(/^https:\/\/(www\.)?/, '').replace(/\/$/, '')}
        </a>
    ) : undefined;

/** «О приложении»: a table, and for whoever keeps the fine settings on, the words of its code. */
export function AboutFold({ page, title, built, children }: { page: PageModel; title: string; /** It came with the hub and is not a package. */ built?: boolean; children?: ComponentChildren }) {
    const t = tr.appPage;
    const fine = useFineMode();
    const { entry, view } = page;
    const version = view?.version ?? entry?.version ?? null;
    const author = authorOf(page);
    const origin = view?.origin;
    const own = entry?.own;
    const languages = (entry?.languages ?? []).map(languageName);
    const runtime = view?.runtime ?? entry?.runtime;
    const runs = view?.runs ?? entry?.runs;
    const ownCode = (runtime === 'node' || runtime === 'process') && !onStationOnly(runs);
    const gives = view?.contributes;
    const used = view?.memory ? mb(view.memory.allocated) : null;
    const limit = view?.budget?.memoryMb ?? entry?.memoryMb ?? null;
    return (
        <Fold
            folds={page.folds}
            id="about"
            icon={KInfo}
            title={title}
            sub={version && author ? t.aboutSub(version, author.name) : version ? t.aboutSubVersion(version) : author ? t.aboutSubAuthor(author.name) : undefined}
        >
            <Table
                rows={[
                    version && { name: t.rowVersion, value: version },
                    { name: t.rowAuthor, value: author?.name ?? tr.catalog.authorUnknown, sub: linkOf(author) },
                    {
                        name: t.rowSource,
                        value: own ? (entry?.source ?? tr.catalog.pillOwnSource) : built || origin === 'system' || origin === 'bundled' ? t.sourceBuilt : origin === 'user' ? t.sourceYours : (entry?.source ?? t.sourceCatalog),
                    },
                    page.runs && entry && !origin?.match(/system|bundled|user/) && { name: t.rowSign, value: entry.signed ? t.signYes : t.signNo },
                    (view?.license ?? entry?.license) && { name: t.rowLicense, value: view?.license ?? entry?.license },
                    languages.length > 0 && { name: t.rowLanguages, value: languages.length > 3 ? tr.rights.andMore(languages.slice(0, 2).join(', '), languages.length - 2) : languages.join(', ') },
                    page.runs && { name: t.rowPlace, value: placeOf(page.kind, runtime, runs, view?.place ?? entry?.place), sub: view?.runsAt === 'home' ? t.runsAtComputer : view?.runsAt === 'here' ? t.runsAtSpeaker : ownCode ? t.ownCode : undefined },
                    page.runs &&
                        !!limit && {
                            name: t.rowMemory,
                            value: used
                                ? t.rowMemoryNow(used, formatNumber(limit))
                                : (view?.place ?? entry?.place) === 'station'
                                  ? t.rowMemoryStation(formatNumber(limit))
                                  : t.rowMemoryUp(formatNumber(limit)),
                        },
                    entry?.sizeMb ? { name: t.rowDisk, value: t.factMb(formatNumber(entry.sizeMb)) } : null,
                    !!view?.calls && { name: t.rowCalls, value: t.timesCount(view.calls), sub: view.lastCallAt ? t.lastTime(timeAgo(view.lastCallAt)) : undefined },
                    !!view?.errors && { name: t.rowErrors, value: formatNumber(view.errors) },
                    view?.lastError && { name: t.rowError, value: timeAgo(view.lastError.at), sub: view.lastError.message },
                    fine && { name: t.rowId, value: page.id },
                ]}
            />
            {children}
            {fine && gives && <Codes title={`${tr.plugins.toolsTitle}. ${tr.plugins.toolsAbout}`} codes={gives.tools} />}
            {gives && gives.media.length > 0 && <Table rows={[{ name: tr.plugins.sourcesTitle, value: gives.media.join(', ') }]} />}
            {fine && gives && <Codes title={tr.plugins.eventsTitle} codes={gives.events} />}
        </Fold>
    );
}
