// The settings of the former shell (a Turbo's own panel, a speaker's panel through this computer: answer 2 of
// docs/plans/one-interface.md) and the parts of the settings pages the one interface shares with it
// (docs/plans/one-interface.md, stage 8). The former shell keeps its list of pages and their addresses; its pages are
// the rebuilt ones: «Устройства», «Люди и доступ», «Оформление», «Обновления и копии», «История разговоров», «Для
// разработчиков».

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, type CatalogView, type ThinkingSettingsView, type ThinkingStats } from '../api';
import { formatNumber, tr } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { Button, Note, Row, Section, TextArea, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { setDevMode, setHiddenDevOptions, useDevMode, useHiddenDevOptions } from '../shell/dev';
import { WatchWidget } from './desk-widgets';
import { Updates } from './house';
import { VIA, VIA_LINK } from '../via';
import { useHomeStationName } from '../station-name';
import { JournalScreen } from './journal';
import { seconds } from './trip';
import { tokensShort } from './works';
import type { SettingsTab } from './mind';
import { AccessSections, LookSections } from './settings';
import { AppVoiceCard, TalkKeyChoice } from './voice-input';
import { useAppVoice } from '../voice/app-voice';


/** The links of the dashboard and the screens «в Мозг», «в Голос», «в Распознавание»: to their new places. */
export const settingsPlace = (place: SettingsTab): [string, string] => {
    switch (place) {
        case 'routes':
            return ['skills', 'routes'];
        case 'recognition':
            return ['settings', 'hearing'];
        case 'character':
            return ['character', 'page'];
        default:
            return ['character', place];
    }
};

/**
 * The computer's own ear where the computer is a Turbo of a speaker hub (27.11, the trial of main): «Микрофон» is the
 * hub-computer's page, so a Turbo had no key to change, no «слышит ли себя» and no switch of the strip. Shown while the
 * app has an ear.
 */
export function ComputerEar() {
    const voice = useAppVoice();
    if (!voice?.port) return null;
    return (
        <>
            <Section title={tr.voiceInput.appCardTitle}>
                <AppVoiceCard />
            </Section>
            <Section title={tr.voiceInput.keyTitle}>
                <TalkKeyChoice />
            </Section>
        </>
    );
}

/** «Люди и доступ» of the former settings: the same parts as the page of the one interface. */
export function AccessPage() {
    return <AccessSections />;
}

/** «Оформление» of the former settings: the language, the theme, the desk and «Пройти первые шаги». */
export function LookPage() {
    return <LookSections />;
}

/**
 * «Обновления и копии». In a Turbo's panel the speaker comes first (owner 17.11): its gateway is updated by this
 * computer, and its new version is here; below — this computer's own version, under its own name, so «Новых версий
 * нет» does not argue with it. In the home's window on a computer (`?via=`) the same: the speaker's gateway on top, the
 * computer below (owner 20.11: it gives the speaker only its own version, and a computer that lags must be seen where
 * the speaker asks for a new one).
 */
export function UpdatesPage() {
    const panel = usePanel();
    const homeName = useHomeStationName();
    // The speaker is updated by this computer; a hub over the link (a computer or a server) updates itself.
    const turbo = panel.role.role === 'helper' && !!panel.role.station && can('station.view');
    const name = panel.role.station?.name ?? homeName;
    return (
        <>
            {turbo && (
                <Section title={name ? tr.core.tabStation(name) : tr.core.tabStationNoName}>
                    <p class="k-sub">{tr.places.stationUpdatesLead}</p>
                    <WatchWidget />
                </Section>
            )}
            <Updates title={turbo ? tr.core.tabThisComputer : VIA && !VIA_LINK && name ? tr.core.tabStation(name) : undefined} />
            {VIA && <Updates own title={tr.core.tabThisComputer} />}
        </>
    );
}

export function HistoryPage() {
    const panel = usePanel();
    return <JournalScreen debug={panel.debug} catalog={panel.catalog} live={panel.feed.requests} stations={panel.stations} />;
}

/**
 * «Для разработчиков»: the switch of the third layer. It adds no dock cells and no list of shortcuts: the technical rows
 * appear in their own places (docs/plans/menu-scheme.md). Eight taps on «Для разработчиков» open the hidden options.
 */
export function DevPage() {
    const dev = useDevMode();
    const hidden = useHiddenDevOptions();
    return (
        <>
            <Section group>
                <Row title={tr.places.showDev} sub={tr.places.showDevAbout} end={<Toggle checked={dev} label={tr.places.devLayer} onChange={setDevMode} />} />
            </Section>
            {hidden && <HiddenDevOptions />}
            {hidden && <ThinkingOptions />}
        </>
    );
}

/**
 * The developer's hidden options (eight taps on «Для разработчиков»). «Показывать скрытые пакеты» is the gateway's
 * setting packages.show_hidden: packages the feeds keep hidden (`unlisted`) show in the catalog, among the characters
 * and by voice, from the main catalog, the stores and own sources. The admin changes it.
 */
function HiddenDevOptions() {
    const t = tr.places;
    const [view, setView] = useState<CatalogView | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        api.packagesCatalog()
            .then((next) => alive && setView(next))
            .catch((error) => alive && setProblem(problemOf(error)));
        return () => {
            alive = false;
        };
    }, []);
    const toggle = async (on: boolean) => {
        setBusy(true);
        setProblem(null);
        try {
            setView(await api.setShowHiddenPackages(on));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const shown = view?.packages.filter((entry) => entry.unlisted) ?? [];
    return (
        <Section title={t.hiddenTitle}>
            <div class="k-group">
                <Row
                    title={t.showHiddenPackages}
                    sub={t.showHiddenPackagesAbout}
                    end={<Toggle checked={!!view?.showHidden} label={t.showHiddenPackages} disabled={!view || busy || !can('settings.edit')} onChange={(on) => void toggle(on)} />}
                />
            </div>
            {view?.showHidden && <p class="k-sub">{shown.length ? t.hiddenPackagesNow(shown.map((entry) => entry.title).join(', ')) : t.hiddenPackagesNone}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
            <div>
                <Button onClick={() => setHiddenDevOptions(false)}>{t.hiddenClose}</Button>
            </div>
        </Section>
    );
}

/** A share as words: «62 %»; none — a dash. */
const percent = (share: number | undefined): string => (share === undefined ? '—' : formatNumber(share, { style: 'percent', maximumFractionDigits: 0 }));

/**
 * «Мышление» among the hidden options (docs/plans/thinking.md, D5 and «Everything is a setting»): its setting `thinking`
 * as JSON and the numbers of the turns next to it. The setting is seen and changed by whoever may change the gateway's
 * settings, the numbers by whoever has the right to the journal. What is saved works from the next phrase; «Как было
 * по умолчанию» takes the setting away.
 */
function ThinkingOptions() {
    const t = tr.places;
    const editable = can('settings.edit');
    const numbers = can('journal.view');
    const [text, setText] = useState<string | null>(null);
    const [mark, setMark] = useState<string | undefined>(undefined);
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const [stats, setStats] = useState<ThinkingStats | null>(null);
    const [statsProblem, setStatsProblem] = useState<string | null>(null);
    const show = (view: ThinkingSettingsView) => {
        setText(JSON.stringify(view.settings, null, 2));
        setMark(view.mark);
    };
    useEffect(() => {
        let alive = true;
        if (editable) {
            api.thinkingSettings()
                .then((view) => alive && show(view))
                .catch((error) => alive && setNote({ ok: false, text: problemOf(error) }));
        }
        if (numbers) {
            api.thinkingStats()
                .then((next) => alive && setStats(next))
                .catch((error) => alive && setStatsProblem(problemOf(error)));
        }
        return () => {
            alive = false;
        };
    }, []);
    // The gateway's answer is the setting as it works now: the field shows it whole, with the defaults.
    const apply = async (settings: Record<string, unknown>, done: string) => {
        setBusy(true);
        setNote(null);
        try {
            show(await api.setThinkingSettings(settings));
            setNote({ ok: true, text: done });
        } catch (error) {
            setNote({ ok: false, text: problemOf(error) });
        } finally {
            setBusy(false);
        }
    };
    const save = () => {
        let parsed: unknown;
        try {
            parsed = JSON.parse(text ?? '');
        } catch (error) {
            setNote({ ok: false, text: t.thinkingNotJson(error instanceof Error ? error.message : String(error)) });
            return;
        }
        // The setting is an object: `null` the gateway would take as «default», a list as a setting of defaults only.
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
            setNote({ ok: false, text: t.thinkingNotObject });
            return;
        }
        void apply(parsed as Record<string, unknown>, t.thinkingSaved);
    };
    if (!editable && !numbers) return null;
    const rows: Array<[string, string]> = stats
        ? [
              [t.thinkingTurns, formatNumber(stats.turns)],
              [t.thinkingFirstWord, stats.firstWordMs === undefined ? '—' : seconds(stats.firstWordMs)],
              [t.thinkingRounds, stats.rounds === undefined ? '—' : formatNumber(stats.rounds)],
              [t.thinkingCardTokens, stats.cardTokens === undefined ? '—' : tokensShort(stats.cardTokens)],
              [t.thinkingCache, percent(stats.cacheShare)],
              [t.thinkingShadowHit, percent(stats.hitRate)],
              [t.thinkingCut, percent(stats.cutShare)],
              [t.thinkingRepeated, percent(stats.repeatedShare)],
          ]
        : [];
    return (
        <>
            {editable && (
                <Section title={t.thinkingTitle} aside={mark}>
                    <p class="k-sub">{t.thinkingAbout}</p>
                    {text !== null ? (
                        <TextArea
                            class="k-set-home-code-field"
                            rows={Math.min(18, Math.max(6, text.split('\n').length))}
                            spellcheck={false}
                            autocapitalize="off"
                            autocomplete="off"
                            aria-label={t.thinkingField}
                            value={text}
                            onInput={(event) => setText((event.currentTarget as HTMLTextAreaElement).value)}
                        />
                    ) : (
                        !note && <p class="k-sub">{tr.common.loading}</p>
                    )}
                    <div class="k-set-home-actions">
                        <Button kind="dark" busy={busy} disabled={busy || text === null} onClick={save}>
                            {t.thinkingSave}
                        </Button>
                        <Button disabled={busy || text === null} onClick={() => void apply({}, t.thinkingReset)}>
                            {t.thinkingDefaults}
                        </Button>
                    </div>
                    {note && (note.ok ? <Done>{note.text}</Done> : <Note tone="danger">{note.text}</Note>)}
                </Section>
            )}
            {numbers && (
                <Section title={t.thinkingNumbers}>
                    {statsProblem ? (
                        <Note tone="danger">{statsProblem}</Note>
                    ) : !stats ? (
                        <p class="k-sub">{tr.common.loading}</p>
                    ) : (
                        <div class="k-group">
                            {rows.map(([label, value]) => (
                                <Row key={label} title={label} value={<span class="k-set-home-num">{value}</span>} />
                            ))}
                        </div>
                    )}
                </Section>
            )}
        </>
    );
}

