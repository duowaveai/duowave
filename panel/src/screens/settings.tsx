// The parts of «Люди и доступ» and of «Вид и язык» (docs/plans/settings-simple.md; the pages are set/access.tsx and
// set/look.tsx): the people of the home and their rights, the keys for scripts and agents, the links of the apps, one's own
// sign-in, the permissions of this computer, the history of changes; the language, the desk's shortcuts, «Пройти первые
// шаги». Each part is seen by whoever has a right to it; the gateway checks every action.

import { useEffect, useState } from 'preact/hooks';

import { AccessCatalog, AgentByVoice, ApiKey, AuditEntry, BusMode, BusOverview, BusJournalLine, HomeNetworksView, Person, Role, SpeechLanguage, api, can, problemOf, sessionStore } from '../api';
import { busChanged, useBusVersion } from '../bus/state';
import { KIND_TITLES, MODE_HINTS, MODE_TITLES, OUTCOME_TITLES, rootWord } from '../bus/words';
import { isBuiltIn, languageInfo, panelLanguages, refreshLanguages, setLanguage, tr, useLanguage, usePendingLanguage } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { KKey, KPlus } from '../kit/icons';
import { Button, ChipButton, Chips, Field, Input, Note, Row, Section, Segments, Select, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { useDeskLayout } from '../shell/widgets';
import { timeAgo } from '../time';
import { ask } from '../ui/confirm';
import { PermissionRows, type Permissions as PermissionsState } from '../ui/permissions';
import { MoreMenu, Sheet, WinSection } from '../ui/sheet';
import { useVoiceAction } from '../voice/phrases';
import { byMode } from '../words';
import { openOnboarding } from './onboarding';
import '../kit/areas/set-access.css';

/** «Пройти первые шаги» again. */
export function FirstStepsRow() {
    return <Row title={tr.onboarding.againTitle} sub={tr.onboarding.againAbout} end={<Button onClick={openOnboarding}>{tr.onboarding.againButton}</Button>} />;
}

// ─── «Оформление» ────────────────────────────────────────────────

/**
 * «Язык»: the panel's language on this device (ru, en and the languages of the gateway's packs,
 * docs/plans/panel-languages.md), and the home's speech language — the speech packs' languages
 * (docs/plans/multilingual-speech.md): DuoWave answers in it when a phrase's language is unclear, and the apps,
 * schedules and notices speak it. Only whoever may change the settings changes the home's. A draft pack is listed like
 * a checked one (owner, 07.12): the status stays in the data.
 */
/** Where a person reports a wrong line of a drafted language: an issue of the public repository, its language named. */
function translationReport(code: string): string {
    const title = `Translation (${languageInfo(code)?.english ?? code}): `;
    return `https://github.com/duowaveai/duowave/issues/new?labels=translation&title=${encodeURIComponent(title)}`;
}

/** `split`: in the quick window «Язык» (owner 19.12) two parts, «Язык пульта» and «Язык речи дома», with no title of
 * the whole repeated under the window's own. */
export function Language({ split = false }: { split?: boolean } = {}) {
    const t = tr.settings;
    const current = useLanguage();
    const mayEdit = can('settings.edit');
    const [household, setHousehold] = useState<string | null | undefined>(undefined);
    const [speech, setSpeech] = useState<SpeechLanguage[]>([]);
    const [problem, setProblem] = useState<string | null>(null);
    const loading = usePendingLanguage();
    // The panel's languages from the gateway's packs: the list is drawn again once they are known.
    const [, setKnown] = useState(0);
    const languages = panelLanguages();
    useEffect(() => {
        let alive = true;
        void refreshLanguages().then(() => alive && setKnown((n) => n + 1));
        api.language().then(
            (answer) => {
                if (!alive) return;
                setHousehold(answer.language);
                setSpeech(answer.speech ?? []);
            },
            () => alive && setHousehold(undefined),
        );
        return () => {
            alive = false;
        };
    }, []);
    const pickSpeech = async (code: string): Promise<void> => {
        setProblem(null);
        if (!mayEdit || !code || household === code) return;
        try {
            const answer = await api.setLanguage(code);
            setHousehold(answer.language);
            if (answer.speech) setSpeech(answer.speech);
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const choices = household && !speech.some((language) => language.code === household) ? [...speech, { code: household, status: 'checked' as const }] : speech;
    const panelPart = (
        <>
            {languages.length > 4 ? (
                <Select aria-label={t.languageLabel} value={loading ?? current} onChange={(event) => void setLanguage((event.currentTarget as HTMLSelectElement).value)}>
                    {languages.map((language) => (
                        <option key={language.code} value={language.code} lang={language.code}>
                            {language.name}
                        </option>
                    ))}
                </Select>
            ) : (
                <Segments<string>
                    role="group"
                    label={t.languageLabel}
                    value={current}
                    items={languages.map((language) => ({ id: language.code, label: <span lang={language.code}>{language.name}</span>, aria: language.name }))}
                    onChange={(code) => void setLanguage(code)}
                />
            )}
            <p class="k-sub" aria-live="polite">
                {loading ? t.languageLoading : t.panelLanguageAbout}
                {!loading && !isBuiltIn(current) && (
                    <>
                        {' '}
                        <a href={translationReport(current)} target="_blank" rel="noreferrer">
                            {t.languageReport}
                        </a>
                    </>
                )}
            </p>
        </>
    );
    const speechSelect = (id?: string) => (
        <Select id={id} aria-label={split ? t.speechLabel : undefined} value={household ?? ''} onChange={(event) => void pickSpeech((event.currentTarget as HTMLSelectElement).value)}>
            {!household && <option value="">{t.speechUnset}</option>}
            {choices.map((language) => (
                <option key={language.code} value={language.code} lang={language.code}>
                    {ownName(language.code)}
                </option>
            ))}
        </Select>
    );
    const speechPart = (
        <>
            {mayEdit ? (
                split ? (
                    speechSelect()
                ) : (
                    <Field label={t.speechLabel}>{speechSelect}</Field>
                )
            ) : (
                household && <p class="k-sub">{t.speechOnlyAdmin(ownName(household))}</p>
            )}
            <p class="k-sub">{t.speechAbout}</p>
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
    if (split)
        return (
            <>
                <Section title={t.languageLabel}>{panelPart}</Section>
                <Section title={t.speechLabel}>{speechPart}</Section>
            </>
        );
    return (
        <Section title={t.languageTitle} aside={t.languageWhere}>
            {panelPart}
            {speechPart}
        </Section>
    );
}

/** A language by its own name: «Türkçe», «हिन्दी»; the panel's list first, then the browser's names. */
export function ownName(code: string): string {
    const known = languageInfo(code)?.name;
    if (known) return known;
    try {
        const name = new Intl.DisplayNames([code], { type: 'language' }).of(code);
        if (name && name !== code) return name.charAt(0).toLocaleUpperCase(code) + name.slice(1);
    } catch {
        // An old browser without language names: the code.
    }
    return code;
}

/**
 * «Стол»: the strip of shortcuts (screens/shortcuts.tsx). Off by default (owner, 16.11), turned on only here. Kept in the
 * desk's layout at the gateway: one for all the person's devices, its own for each role. By voice — «покажи ярлыки» and
 * «спрячь ярлыки», only while the switch is on the screen (docs/plans/voice-creation.md, principle 2).
 */
export function ShortcutsRow() {
    const t = tr.settings;
    const panel = usePanel();
    const [layout, actions] = useDeskLayout(panel.role.role);
    useVoiceAction([t.shortcutsBarOnPhrase], () => actions.shortcutsBar(true));
    useVoiceAction([t.shortcutsBarOffPhrase], () => actions.shortcutsBar(false));
    return <Row title={t.shortcutsBar} sub={t.shortcutsBarAbout} end={<Toggle checked={!!layout.shortcutsBar} label={t.shortcutsBar} onChange={(on) => actions.shortcutsBar(on)} />} />;
}

// ─── «Люди и доступ» ─────────────────────────────────────────────

/** Role names in the panel's language: a function — the dictionary is read at render time. */
const roleTitles = (): Record<Role, string> => ({ admin: tr.settings.roleAdmin, member: tr.settings.roleMember, guest: tr.settings.roleGuest });
const ROLES: Role[] = ['admin', 'member', 'guest'];

/** The letter of a person or a key. */
function Initial({ name }: { name: string }) {
    return <Tile>{name.trim().slice(0, 1).toUpperCase() || '·'}</Tile>;
}

/** What one who speaks aloud may do, by the gateway: as whom they are taken, and what of the agent's work they may ask. */
export function useHouseholdVoice() {
    const [role, setRole] = useState<Role | null>(null);
    const [agent, setAgent] = useState<AgentByVoice>('safe');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const read = () =>
        api.household().then(
            (voice) => {
                setRole(voice.role);
                setAgent(voice.agent ?? 'safe');
            },
            (e) => setError(problemOf(e)),
        );
    useEffect(() => void read(), []);
    const save = (value: { role?: Role; agent?: AgentByVoice }) => {
        setBusy(true);
        setError(null);
        api.setHousehold(value)
            .catch((e) => setError(problemOf(e)))
            .then(read)
            .finally(() => setBusy(false));
    };
    return { role, agent, busy, error, save };
}

type HouseholdVoice = ReturnType<typeof useHouseholdVoice>;

/** «Просьбы голосом»: as whom everyone who speaks aloud is taken. */
export function VoiceRow({ voice }: { voice: HouseholdVoice }) {
    const t = tr.settings;
    return (
        <div class="k-row k-set-home-wrap">
            <span class="k-row-main">
                <span class="k-row-t">{t.householdVoice}</span>
                <span class="k-row-s">{byMode(t.householdVoiceAbout, t.householdVoiceAboutComputer)}</span>
            </span>
            <div class="k-set-home-control">
                <Select
                    aria-label={t.householdVoiceRole}
                    value={voice.role ?? 'member'}
                    disabled={voice.busy}
                    onChange={(event) => voice.save({ role: (event.currentTarget as HTMLSelectElement).value as Role })}
                >
                    <option value="member">{t.householdMember}</option>
                    <option value="guest">{t.householdGuest}</option>
                </Select>
            </div>
        </div>
    );
}

/** «Задачи агенту голосом». */
export function AgentVoiceRow({ voice }: { voice: HouseholdVoice }) {
    const t = tr.settings;
    return (
        <div class="k-row k-set-home-wrap">
            <span class="k-row-main">
                <span class="k-row-t">{t.agentByVoice}</span>
                <span class="k-row-s">{t.agentByVoiceAbout}</span>
            </span>
            <div class="k-set-home-control">
                <Select
                    aria-label={t.agentByVoice}
                    value={voice.agent}
                    disabled={voice.busy}
                    onChange={(event) => voice.save({ agent: (event.currentTarget as HTMLSelectElement).value as AgentByVoice })}
                >
                    <option value="no">{t.agentByVoiceNo}</option>
                    <option value="safe">{t.agentByVoiceSafe}</option>
                    <option value="all">{t.agentByVoiceAll}</option>
                </Select>
            </div>
        </div>
    );
}

/**
 * The people of the home: rows with the name and the role, the rare things behind «⋯» (what may not be done by voice,
 * suspend, remove); a new person in a window of its own.
 */
export function People({ catalog }: { catalog: AccessCatalog | null }) {
    const t = tr.settings;
    const [people, setPeople] = useState<Person[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [open, setOpen] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const [name, setName] = useState('');
    const [password, setPassword] = useState('');
    const [role, setRole] = useState<Role>('member');
    const read = async () => {
        try {
            setPeople(await api.people());
            setError(null);
        } catch (e) {
            setError(problemOf(e));
        }
    };
    useEffect(() => void read(), []);
    const run = async (work: () => Promise<unknown>) => {
        setBusy(true);
        setError(null);
        try {
            await work();
            await read();
            return true;
        } catch (e) {
            setError(problemOf(e));
            return false;
        } finally {
            setBusy(false);
        }
    };
    const add = () =>
        void run(async () => {
            await api.addPerson({ name: name.trim(), role, ...(password ? { password } : {}) });
        }).then((ok) => {
            if (!ok) return;
            setName('');
            setPassword('');
            setAdding(false);
        });
    const toggleDeny = (person: Person, permission: string) => {
        const deny = new Set(person.restrictions.deny ?? []);
        if (deny.has(permission)) deny.delete(permission);
        else deny.add(permission);
        return run(() => api.updatePerson(person.id, { restrictions: { ...person.restrictions, deny: [...deny] } }));
    };
    const remove = async (person: Person) => {
        const yes = await ask({ title: t.removePersonTitle(person.name), text: t.removePersonText, ok: t.removeOk, danger: true });
        if (yes) void run(() => api.removePerson(person.id));
    };
    const signedIn = (person: Person): string =>
        [
            person.canSignIn ? (person.lastLoginAt ? t.signedInAgo(timeAgo(person.lastLoginAt)) : t.neverSignedIn) : t.noSignIn,
            person.restrictions.deny?.length ? t.denials(person.restrictions.deny.length) : '',
        ]
            .join('')
            .replace(/^\s*·\s*/, '');
    return (
        <Section title={t.people} aside={people ? t.peopleCount(people.length) : undefined}>
            {error && !adding && <Note tone="danger">{error}</Note>}
            {!people && !error ? (
                <SkeletonRows rows={2} icon label={tr.ui.loading} />
            ) : (
                <div class="k-group">
                    {people?.map((person) => (
                        <div key={person.id} class="k-set-home-person">
                            <div class="k-row k-set-home-wrap">
                                <Initial name={person.name} />
                                <span class="k-row-main">
                                    <span class="k-row-t">{person.name}</span>
                                    <span class="k-row-s">{signedIn(person)}</span>
                                </span>
                                <div class="k-set-home-control">
                                    <Select
                                        aria-label={t.roleOf(person.name)}
                                        value={person.role}
                                        disabled={busy}
                                        onChange={(event) => void run(() => api.updatePerson(person.id, { role: (event.currentTarget as HTMLSelectElement).value as Role }))}
                                    >
                                        {ROLES.map((value) => (
                                            <option key={value} value={value}>
                                                {roleTitles()[value]}
                                            </option>
                                        ))}
                                    </Select>
                                    <MoreMenu
                                        title={person.name}
                                        items={[
                                            { label: open === person.id ? t.collapse : t.voiceDenied, act: () => setOpen(open === person.id ? null : person.id) },
                                            {
                                                label: person.status === 'active' ? t.suspend : t.restore,
                                                disabled: busy,
                                                act: () => void run(() => api.updatePerson(person.id, { status: person.status === 'active' ? 'disabled' : 'active' })),
                                            },
                                            { label: t.removeAction, danger: true, disabled: busy, act: () => void remove(person) },
                                        ]}
                                    />
                                </div>
                            </div>
                            {open === person.id && (
                                <div class="k-set-home-block">
                                    <span class="k-sub">{t.deniedByVoice}</span>
                                    <Chips label={t.voiceDenied}>
                                        {(catalog?.capabilities ?? []).map((capability) => {
                                            const denied = person.restrictions.deny?.includes(capability.permission) ?? false;
                                            return (
                                                <ChipButton key={capability.id} filter selected={denied} disabled={busy} onClick={() => void toggleDeny(person, capability.permission)}>
                                                    {capability.title}
                                                </ChipButton>
                                            );
                                        })}
                                    </Chips>
                                </div>
                            )}
                        </div>
                    ))}
                    <Row icon={<Tile><KPlus size={16} /></Tile>} title={t.addPerson} onClick={() => setAdding(true)} />
                </div>
            )}
            {adding && (
                <Sheet
                    title={t.newPerson}
                    onClose={() => setAdding(false)}
                    footer={
                        <>
                            <Button onClick={() => setAdding(false)}>{tr.ui.cancel}</Button>
                            <span class="k-win-grow" />
                            <Button kind="dark" busy={busy} disabled={busy || name.trim().length < 2} onClick={add}>
                                {t.addPerson}
                            </Button>
                        </>
                    }
                >
                    <Field label={t.newPersonName}>
                        {(id) => <Input id={id} value={name} placeholder={t.namePlaceholder} data-autofocus onInput={(event) => setName((event.currentTarget as HTMLInputElement).value)} />}
                    </Field>
                    <Field label={t.passwordOptionalLabel} note={byMode(t.noPasswordNote, t.noPasswordNoteComputer)}>
                        {(id) => (
                            <Input id={id} type="password" autocomplete="new-password" value={password} placeholder={t.passwordOptional} onInput={(event) => setPassword((event.currentTarget as HTMLInputElement).value)} />
                        )}
                    </Field>
                    <Field label={t.newPersonRole}>
                        {(id) => (
                            <Select id={id} value={role} onChange={(event) => setRole((event.currentTarget as HTMLSelectElement).value as Role)}>
                                {ROLES.map((value) => (
                                    <option key={value} value={value}>
                                        {roleTitles()[value]}
                                    </option>
                                ))}
                            </Select>
                        )}
                    </Field>
                    {error && <Note tone="danger">{error}</Note>}
                </Sheet>
            )}
        </Section>
    );
}

/** The group of a key's right: see, do, set up — by the right's name. */
function keyGroup(id: string): 'see' | 'do' | 'manage' {
    if (id.endsWith('.view')) return 'see';
    if (['station.say', 'station.mode', 'mcp.use'].includes(id)) return 'do';
    return 'manage';
}

/**
 * Keys for scripts and agents: exactly the rights the admin gave; the secret is shown once. Rows — the name, when it
 * was used, the rights as code; «Отозвать» behind «⋯»; a new key in a window of its own with the rights by meaning.
 */
export function Keys({ catalog }: { catalog: AccessCatalog | null }) {
    const t = tr.settings;
    const [keys, setKeys] = useState<ApiKey[] | null>(null);
    const [creating, setCreating] = useState(false);
    const [busy, setBusy] = useState(false);
    const [name, setName] = useState('');
    const [grants, setGrants] = useState<string[]>(['station.view', 'station.say']);
    const [secret, setSecret] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const read = () =>
        api
            .apiKeys()
            .then(setKeys)
            .catch((e) => setError(problemOf(e)));
    useEffect(() => void read(), []);
    const create = async () => {
        setError(null);
        setBusy(true);
        try {
            const created = await api.createApiKey(name.trim(), grants);
            setSecret(created.secret);
            setName('');
            setCreating(false);
            await read();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const revoke = async (key: ApiKey) => {
        const yes = await ask({ title: t.revokeTitle(key.name), text: t.revokeText, ok: t.revokeOk, danger: true });
        if (!yes) return;
        try {
            await api.revokeApiKey(key.id);
            await read();
        } catch (e) {
            setError(problemOf(e));
        }
    };
    const choices = (catalog?.permissions ?? []).filter((permission) => !['users.manage', 'audit.view'].includes(permission.id));
    const groups: Array<{ id: 'see' | 'do' | 'manage'; title: string }> = [
        { id: 'see', title: t.keyGroupSee },
        { id: 'do', title: t.keyGroupDo },
        { id: 'manage', title: t.keyGroupManage },
    ];
    const live = keys?.filter((key) => !key.revoked);
    return (
        <Section title={t.keys} aside={t.keysFor}>
            {error && !creating && <Note tone="danger">{error}</Note>}
            {secret && (
                <Note tone="warn">
                    <p class="k-h3">{t.copyKeyNow}</p>
                    <p class="k-set-home-secret">{secret}</p>
                    <div>
                        <Button size="sm" onClick={() => setSecret(null)}>
                            {t.copiedKey}
                        </Button>
                    </div>
                </Note>
            )}
            {!keys && !error ? (
                <SkeletonRows rows={1} icon label={tr.ui.loading} />
            ) : (
                <div class="k-group">
                    {live?.map((key) => (
                        <Row
                            key={key.id}
                            icon={
                                <Tile>
                                    <KKey size={16} />
                                </Tile>
                            }
                            title={key.name}
                            sub={
                                <span class="k-set-home-lines">
                                    <span>{key.lastUsedAt ? t.usedAgo(timeAgo(key.lastUsedAt)) : t.neverUsed}</span>
                                    <span class="k-mono">
                                        {key.grants.slice(0, 3).join(' · ')}
                                        {key.grants.length > 3 ? ` · ${t.grantsMore(key.grants.length - 3)}` : ''}
                                    </span>
                                </span>
                            }
                            end={<MoreMenu title={key.name} items={[{ label: t.revokeAction, danger: true, act: () => void revoke(key) }]} />}
                        />
                    ))}
                    <Row icon={<Tile><KPlus size={16} /></Tile>} title={t.createKey} onClick={() => (setError(null), setCreating(true))} />
                </div>
            )}
            {creating && (
                <Sheet
                    title={t.newKey}
                    about={t.keysFor}
                    icon={<KKey size={20} />}
                    onClose={() => setCreating(false)}
                    footer={
                        <>
                            <Button onClick={() => setCreating(false)}>{tr.ui.cancel}</Button>
                            <span class="k-win-grow" />
                            <Button kind="dark" busy={busy} disabled={busy || name.trim().length < 2 || !grants.length} onClick={() => void create()}>
                                {t.createKey}
                            </Button>
                        </>
                    }
                >
                    <Field label={t.keyName}>
                        {(id) => <Input id={id} value={name} placeholder={t.keyPlaceholder} data-autofocus onInput={(event) => setName((event.currentTarget as HTMLInputElement).value)} />}
                    </Field>
                    <WinSection title={t.keyWhatCan} aside={t.keyChosen(grants.length, choices.length)}>
                        {groups.map((group) => {
                            const list = choices.filter((permission) => keyGroup(permission.id) === group.id);
                            if (list.length === 0) return null;
                            return (
                                <WinSection key={group.id} title={group.title} group>
                                    {list.map((permission) => {
                                        const on = grants.includes(permission.id);
                                        return (
                                            <Row
                                                key={permission.id}
                                                title={permission.title}
                                                sub={<span class="k-mono">{permission.id}</span>}
                                                end={
                                                    <Toggle
                                                        checked={on}
                                                        label={permission.title}
                                                        onChange={() => setGrants(on ? grants.filter((grant) => grant !== permission.id) : [...grants, permission.id])}
                                                    />
                                                }
                                            />
                                        );
                                    })}
                                </WinSection>
                            );
                        })}
                    </WinSection>
                    {error && <Note tone="danger">{error}</Note>}
                </Sheet>
            )}
        </Section>
    );
}

/**
 * «Связи приложений» (docs/plans/bus.md, decisions 1 and 4): the home's mode for every app, «Вопросы словами через
 * облако» with a plain warning that apps asking each other in words may give a cloud model what they know, and the
 * bus journal: who wrote to whom and how it ended, without the content. For the home's admin.
 */
export function AppLinks({ cloudAsks = true }: { cloudAsks?: boolean } = {}) {
    const t = tr.bus;
    const version = useBusVersion();
    const [view, setView] = useState<BusOverview | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [journal, setJournal] = useState(false);
    useEffect(() => {
        api.bus()
            .then(setView)
            .catch((e) => setError(problemOf(e)));
    }, [version]);
    const run = async (action: () => Promise<unknown>): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await action();
            busChanged();
            setView(await api.bus());
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const house: BusMode | null = view?.modes.house ?? null;
    const titles = new Map((view?.participants ?? []).map((participant) => [participant.address, participant.title]));
    const modes: BusMode[] = ['rules', 'free', 'isolated'];
    return (
        <Section
            title={cloudAsks ? t.appLinks : undefined}
            label={t.appLinks}
            aside={
                can('journal.view') ? (
                    <Button kind="ghost" size="sm" onClick={() => setJournal(true)}>
                        {t.journalTitle}
                    </Button>
                ) : undefined
            }
        >
            <p class="k-sub">{t.appLinksNote}</p>
            {/* Until the mode is read: grey rows, not «По правилам» by default, so the choice does not jump. */}
            {!view && !error ? (
                <SkeletonRows rows={2} label={t.reading} />
            ) : (
                <div class="k-group">
                    <div class="k-set-home-block">
                        <Segments<BusMode>
                            role="group"
                            label={t.appLinks}
                            value={house ?? 'rules'}
                            items={modes.map((mode) => ({ id: mode, label: MODE_TITLES[mode], disabled: busy || !view }))}
                            onChange={(mode) => void run(() => api.busMode(null, mode))}
                        />
                        {house && <span class="k-sub">{MODE_HINTS[house]}</span>}
                    </div>
                    {cloudAsks && <CloudAsksRow />}
                    {view && view.questions.length > 0 && <Row title={t.waitingYes(view.questions.length)} />}
                </div>
            )}
            {error && <Note tone="danger">{error}</Note>}
            {journal && <BusJournal titles={titles} onClose={() => setJournal(false)} />}
        </Section>
    );
}

/** «Спрашивать через облако»: whether an app's question in words may reach a cloud model. A row of «Приватность». */
export function CloudAsksRow() {
    const t = tr.bus;
    const version = useBusVersion();
    const [on, setOn] = useState<boolean | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        api.bus().then(
            (view) => setOn(view.options.cloudAsks),
            (e) => setError(problemOf(e)),
        );
    }, [version]);
    const save = (next: boolean) => {
        setBusy(true);
        setError(null);
        api.busOptions({ cloudAsks: next })
            .then(() => {
                setOn(next);
                busChanged();
            })
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <Row
            title={t.cloudAsks}
            sub={error ? <span class="k-set-home-warn">{error}</span> : <span class={on ? 'k-set-home-warn' : undefined}>{t.cloudAsksNote}</span>}
            end={<Toggle checked={!!on} label={t.cloudAsks} disabled={busy || on === null} onChange={save} />}
        />
    );
}

function BusJournal({ titles, onClose }: { titles: Map<string, string>; onClose: () => void }) {
    const t = tr.bus;
    const [lines, setLines] = useState<BusJournalLine[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [more, setMore] = useState(true);
    const read = (before?: number): void => {
        api.busJournal(undefined, before, 100)
            .then((answer) => {
                setLines((had) => (before != null ? [...(had ?? []), ...answer.lines] : answer.lines));
                setMore(answer.lines.length === 100);
            })
            .catch((e) => setError(problemOf(e)));
    };
    useEffect(() => read(), []);
    const name = (address: string): string => titles.get(address) ?? address;
    return (
        <Sheet title={t.journalTitle} about={t.journalAbout} onClose={onClose}>
            {error && <Note tone="danger">{error}</Note>}
            {!lines && !error && <SkeletonRows rows={3} label={t.reading} />}
            {lines && lines.length === 0 && <Note>{t.noLetters}</Note>}
            {lines && lines.length > 0 && (
                <div class="k-group">
                    {lines.map((line) => (
                        <Row
                            key={line.seq}
                            title={t.journalLine(name(line.from), KIND_TITLES[line.kind] ?? line.kind, name(line.to), line.handle ?? '')}
                            sub={`${t.journalMeta(timeAgo(line.at), OUTCOME_TITLES[line.outcome] ?? line.outcome, rootWord(line.root), line.ms)}${line.note ? ` · ${line.note}` : ''}`}
                        />
                    ))}
                </div>
            )}
            {lines && more && lines.length > 0 && (
                <div>
                    <Button onClick={() => read(lines[lines.length - 1].seq)}>{t.more}</Button>
                </div>
            )}
        </Sheet>
    );
}

/**
 * «Разрешения этого компьютера» (docs/plans/permissions.md): what the system must allow the DuoWave app, with a button
 * at each row. Only in the app on a computer: a server, a speaker and Docker have none, and there is no part.
 */
export function Permissions({ perms }: { perms: PermissionsState }) {
    const view = perms.view;
    if (!view?.app || view.items.length === 0) return null;
    return (
        <Section title={tr.permissions.sectionTitle}>
            <p class="k-sub">{tr.permissions.sectionAbout}</p>
            <PermissionRows perms={perms} look="onb" pictures="missing" />
        </Section>
    );
}

/**
 * «Сети дома» (docs/plans/self-host.md, decision 6): the networks whose devices count as home besides `.env`'s, and
 * where the hub may be reached. The hub is tied to no private network: it offers the networks of its own adapters
 * (Tailscale, NetBird, ZeroTier, WireGuard, a VPN), and any other is written by hand. The gateway takes a change only
 * from home and refuses a piece of the internet. The warning stands before the buttons it is about.
 */
export function HomeNetworks() {
    const t = tr.settings;
    const [view, setView] = useState<HomeNetworksView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [typed, setTyped] = useState('');
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        let alive = true;
        api.homeNetworks().then(
            (next) => alive && setView(next),
            (e) => alive && setProblem(problemOf(e)),
        );
        return () => {
            alive = false;
        };
    }, []);
    if (!view) {
        return problem ? (
            <Section title={t.homeNetworksTitle}>
                <Note tone="danger">{problem}</Note>
            </Section>
        ) : null;
    }
    const save = (added: string[]) => {
        setBusy(true);
        setProblem(null);
        api.setHomeNetworks(added)
            .then(
                (next) => {
                    setView(next);
                    setTyped('');
                },
                (e) => setProblem(problemOf(e)),
            )
            .finally(() => setBusy(false));
    };
    const named = (network: string) => (network === 'private' ? t.homeNetworksPrivate : network);
    // A private network of this computer whose devices are not home yet: offered once per network.
    const offers = view.reaches.filter(
        (reach, at, all) => !reach.home && !reach.public && reach.kind !== 'lan' && !!reach.network && all.findIndex((other) => other.network === reach.network) === at,
    );

    const port = location.port || (location.protocol === 'https:' ? '443' : '80');
    return (
        <Section title={t.homeNetworksTitle}>
            <p class="k-sub">{t.homeNetworksAbout}</p>
            {view.exposed.length > 0 && <Note tone="warn">{t.homeNetworksPublic(view.exposed.join(', '))}</Note>}
            {view.container && <Note>{t.homeNetworksContainer}</Note>}
            <div class="k-group">
                <Row title={view.base.map(named).join(', ')} sub={t.homeNetworksBase} />
                {view.added.map((network) => (
                    <Row
                        key={network}
                        title={named(network)}
                        end={
                            <Button size="sm" disabled={busy} onClick={() => save(view.added.filter((other) => other !== network))}>
                                {t.homeNetworksRemove}
                            </Button>
                        }
                    />
                ))}
            </div>
            {offers.length > 0 && (
                <>
                    <Note tone="warn">{t.homeNetworksOfferWarn}</Note>
                    <div class="k-group">
                        {offers.map((reach) => (
                            <Row
                                key={reach.network}
                                title={t.homeNetworksOffer(t.homeNetworksKind[reach.kind])}
                                sub={`${reach.network} · ${reach.adapter}`}
                                end={
                                    <Button size="sm" kind="dark" busy={busy} onClick={() => save([...view.added, reach.network!])}>
                                        {t.homeNetworksAdd}
                                    </Button>
                                }
                            />
                        ))}
                    </div>
                </>
            )}
            <form
                onSubmit={(event) => {
                    event.preventDefault();
                    if (typed.trim()) save([...view.added, typed.trim()]);
                }}
            >
                <Field label={t.homeNetworksTyped} note={t.homeNetworksTypedNote} error={problem ?? undefined}>
                    {(id) => <Input id={id} mono value={typed} placeholder="100.64.0.0/10" onInput={(event) => setTyped(event.currentTarget.value)} />}
                </Field>
                <div class="k-set-char-actions">
                    <Button type="submit" busy={busy} disabled={!typed.trim()}>
                        {t.homeNetworksAdd}
                    </Button>
                </div>
            </form>
            {view.reaches.length > 0 && (
                <>
                    <p class="k-sub">{t.homeNetworksReaches}</p>
                    <div class="k-group">
                        {view.reaches.map((reach) => (
                            <Row
                                key={`${reach.adapter}-${reach.address}`}
                                title={reach.address.includes(':') ? reach.address : `${reach.address}:${port}`}
                                sub={`${reach.public ? t.homeNetworksInternet : t.homeNetworksKind[reach.kind]} · ${reach.adapter} · ${reach.home ? t.homeNetworksAtHome : t.homeNetworksOutside}`}
                            />
                        ))}
                    </div>
                </>
            )}
        </Section>
    );
}

/** Who changed what: a window by a button, the list is long and rarely needed. */
export function History() {
    const t = tr.settings;
    const [open, setOpen] = useState(false);
    return (
        <Section group>
            <Row title={t.history} sub={byMode(t.historyAbout, t.historyAboutComputer)} onClick={() => setOpen(true)} />
            {open && <HistorySheet onClose={() => setOpen(false)} />}
        </Section>
    );
}

/** A connector in the history: which (the gateway writes no fields or values there). */
const connectorTitles = (): Record<string, string> => ({
    'home-assistant': 'Home Assistant',
    telegram: 'Telegram',
    livekit: 'LiveKit',
    sip: tr.settings.connectorTelephony,
    weather: tr.settings.connectorWeather,
    news: tr.settings.connectorNews,
});

/** The last hundred changes, the new ones on top. */
function HistorySheet({ onClose }: { onClose: () => void }) {
    const t = tr.settings;
    const [entries, setEntries] = useState<AuditEntry[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        void api
            .audit(100)
            .then(setEntries)
            .catch((e) => setError(problemOf(e)));
    }, []);
    return (
        <Sheet title={t.history} about={t.historySheetAbout} onClose={onClose}>
            {error && <Note tone="danger">{error}</Note>}
            {!entries && !error && <SkeletonRows rows={4} label={t.askingGateway} />}
            {entries?.length === 0 && <Note>{t.nothingChanged}</Note>}
            {!!entries?.length && (
                <div class="k-group">
                    {entries.map((entry) => (
                        <Row
                            key={entry.id}
                            title={`${t.actions[entry.action] ?? entry.action}${
                                entry.action === 'connector.changed' && typeof entry.details.connector === 'string'
                                    ? ` ${connectorTitles()[entry.details.connector] ?? entry.details.connector}`
                                    : ''
                            }`}
                            sub={entry.actor?.name}
                            value={timeAgo(entry.at)}
                        />
                    ))}
                </div>
            )}
        </Sheet>
    );
}

/** One's own sign-in: the password, signing out here and everywhere. */
export function Account({ onSignOut }: { onSignOut: () => void }) {
    const t = tr.settings;
    const [current, setCurrent] = useState('');
    const [next, setNext] = useState('');
    const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
    const session = sessionStore.get();
    const change = async () => {
        try {
            const { token } = await api.changePassword(current, next);
            if (session) sessionStore.set({ ...session, token });
            setCurrent('');
            setNext('');
            setMessage({ ok: true, text: t.passwordChanged });
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        }
    };
    const everywhere = async () => {
        if (!(await ask({ title: t.signOutEverywhereTitle, text: t.signOutEverywhereText, ok: t.signOutEverywhereOk, danger: true }))) return;
        try {
            await api.logoutEverywhere();
        } finally {
            onSignOut();
        }
    };
    const name = session?.name ?? tr.shell.you;
    return (
        <>
            {/* Who is signed in here: the person's row that stood on top of the settings list (decision 39). */}
            <Section group label={t.myAccount}>
                <Row icon={<Initial name={name} />} title={name} sub={session?.role ? (tr.shell.roleWords[session.role] ?? session.role) : undefined} />
            </Section>
            <Section title={t.passwordTitle}>
                <form
                    class="k-group"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (current && next.length >= 8) void change();
                    }}
                >
                    <div class="k-set-home-block">
                        <div class="k-set-home-fields">
                            <Field label={t.currentPassword}>
                                {(id) => <Input id={id} type="password" autocomplete="off" value={current} onInput={(event) => setCurrent((event.currentTarget as HTMLInputElement).value)} />}
                            </Field>
                            <Field label={t.newPassword} note={t.newPasswordPlaceholder}>
                                {(id) => <Input id={id} type="password" autocomplete="new-password" value={next} onInput={(event) => setNext((event.currentTarget as HTMLInputElement).value)} />}
                            </Field>
                        </div>
                        <div>
                            <Button type="submit" disabled={!current || next.length < 8}>
                                {t.changeAction}
                            </Button>
                        </div>
                        {message && (message.ok ? <Done>{message.text}</Done> : <Note tone="danger">{message.text}</Note>)}
                    </div>
                </form>
            </Section>
            <Section title={t.signOutTitle}>
                <p class="k-sub">{t.signOutAbout}</p>
                <div class="k-set-home-actions">
                    <Button onClick={onSignOut}>{t.signOut}</Button>
                    <Button kind="ghost" onClick={() => void everywhere()}>
                        {t.signOutEverywhere}
                    </Button>
                </div>
            </Section>
        </>
    );
}
