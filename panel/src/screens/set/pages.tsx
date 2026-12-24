// The list of the settings (docs/plans/simpler-hub.md, stage 5): six groups, «ДиВи», «Разговор», «Возможности»,
// «Агент», «Дом», «Приложение», and «Тонкие настройки» at the bottom when they are on. «Диктовка», «Заметки встреч» and
// «Управление экраном» show only in the DuoWave app on this computer; each page starts with its switch.

import type { FunctionComponent } from 'preact';

import { can } from '../../api';
import { tr } from '../../i18n';
import { dictationShown } from '../../voice/dictation';
import { meetingsShown } from '../../voice/meetings';
import { touchShown } from '../../voice/touch';
import {
    KAgent,
    KCharacter,
    KClock,
    KCode,
    KDevices,
    KGlobe,
    KMemory,
    KMenu,
    KMic,
    KModel,
    KPalette,
    KPeople,
    KPlug,
    KShield,
    KSparkle,
    KUpdates,
    type KIcon,
} from '../../kit/icons';
import { DictationSetPage, KDictation } from '../dictation';
import { KMeetings, MeetingsSetPage } from '../meetings';
import { KScreenOrb } from '../../kit/screen-orb';
import { TouchSetPage } from '../touch';
import { AccessSetPage } from './access';
import { AgentPage } from './agent';
import { CharacterSetPage } from './character';
import { DeveloperPage } from './developer';
import { LanguageSetPage, LookSetPage } from './look';
import { JournalSetPage } from './journal';
import { MemoryPage } from './memory';
import { MenuSetPage } from './menu';
import { ModelPage } from './model';
import { PrivacyPage } from './privacy';
import { SensePage } from './sense';
import { TimePage } from './time';
import { UpdatesSetPage } from './updates';
import { VoiceHearingPage } from './voice';

export type SetPageId =
    | 'persona'
    | 'thinking'
    | 'memory'
    | 'time'
    | 'talk'
    | 'dictation'
    | 'meetings'
    | 'touch'
    | 'agent'
    | 'connections'
    | 'devices'
    | 'access'
    | 'menu'
    | 'look'
    | 'language'
    | 'privacy'
    | 'updates'
    | 'journal'
    | 'developer'
    | 'sense';

/** The groups in the order of the list. */
export const SET_GROUPS = ['divi', 'talk', 'features', 'agent', 'home', 'app', 'fine'] as const;
export type SetGroup = (typeof SET_GROUPS)[number];

export interface SetPageDef {
    id: SetPageId;
    icon: KIcon;
    group: SetGroup;
    Page: FunctionComponent;
    /** Who sees the page; nobody else gets a row for it. */
    shown: () => boolean;
    /** A row that leads elsewhere, not a page: «Подключения» opens «Мои», «Устройства» opens «Дом». */
    link?: 'mine' | 'home';
    /** A page with no row of its own: reached from a row of another page («Чутьё» on «Агент»). */
    unlisted?: boolean;
    /** Items of the address that are pages of their own: on a phone their «‹» leads back to this page. `any`: every
     * item is (a meeting by its id). */
    deeper?: string[] | 'any';
}

/** Whether an item of the address is a page of its own inside `page`. */
export const isDeeper = (page: SetPageDef, item: string): boolean => page.deeper === 'any' || !!page.deeper?.includes(item);

/**
 * The settings (docs/plans/simpler-hub.md, decisions 15–17): 14 pages in six groups and two link rows; «Тонкие
 * настройки» add the group `fine`. Former ids lead here through shell/links.ts: `model` → `thinking`, `character` →
 * `persona`, `voice` → `talk` (its voice is on `persona`), `overview` and `devices` → «Дом», `connections` → «Мои».
 */
export const SET_PAGES: SetPageDef[] = [
    { id: 'persona', icon: KCharacter, group: 'divi', Page: CharacterSetPage, shown: () => can('station.view'), deeper: ['all'] },
    { id: 'thinking', icon: KModel, group: 'divi', Page: ModelPage, shown: () => can('station.view'), deeper: ['spend'] },
    { id: 'memory', icon: KMemory, group: 'divi', Page: MemoryPage, shown: () => can('memory.view') },
    // The home's clock: quiet hours, the time zone, what is done by the clock (owner, 22.12).
    { id: 'time', icon: KClock, group: 'divi', Page: TimePage, shown: () => can('journal.view') || can('station.view') },
    { id: 'talk', icon: KMic, group: 'talk', Page: VoiceHearingPage, shown: () => can('station.view') },
    { id: 'dictation', icon: KDictation, group: 'features', Page: DictationSetPage, shown: dictationShown },
    { id: 'meetings', icon: KMeetings, group: 'features', Page: MeetingsSetPage, shown: meetingsShown, deeper: 'any' },
    { id: 'touch', icon: KScreenOrb, group: 'features', Page: TouchSetPage, shown: touchShown },
    { id: 'agent', icon: KAgent, group: 'agent', Page: AgentPage, shown: () => can('connectors.view') },
    { id: 'connections', icon: KPlug, group: 'agent', Page: NoPage, shown: () => can('connectors.view'), link: 'mine' },
    // «Чутьё»: what the night's «Чутьё учится» found and what is in use (docs/plans/agent-first-decisions.md, stage 7).
    { id: 'sense', icon: KSparkle, group: 'agent', Page: SensePage, shown: () => can('journal.view'), unlisted: true },
    { id: 'devices', icon: KDevices, group: 'home', Page: NoPage, shown: () => true, link: 'home' },
    { id: 'access', icon: KPeople, group: 'home', Page: AccessSetPage, shown: () => true },
    // Which apps stand at the left and at the bottom (docs/plans/app-places.md): for whoever has apps at all.
    { id: 'menu', icon: KMenu, group: 'home', Page: MenuSetPage, shown: () => can('station.view') },
    { id: 'look', icon: KPalette, group: 'app', Page: LookSetPage, shown: () => true },
    { id: 'language', icon: KGlobe, group: 'app', Page: LanguageSetPage, shown: () => true },
    { id: 'privacy', icon: KShield, group: 'app', Page: PrivacyPage, shown: () => can('connectors.view'), deeper: ['away', 'egress'] },
    { id: 'updates', icon: KUpdates, group: 'app', Page: UpdatesSetPage, shown: () => can('station.view') },
    { id: 'journal', icon: KClock, group: 'fine', Page: JournalSetPage, shown: () => can('journal.view') },
    { id: 'developer', icon: KCode, group: 'fine', Page: DeveloperPage, shown: () => true, deeper: ['kit'] },
];

/** A link row has no page: the frame never draws it. */
function NoPage() {
    return null;
}

export const isSetPage = (id: string | undefined): id is SetPageId => !!id && SET_PAGES.some((page) => page.id === id);

const GROUP_TITLES: Record<SetGroup, () => string> = {
    divi: () => tr.hub.groupDivi,
    talk: () => tr.hub.groupTalk,
    features: () => tr.hub.groupFeatures,
    agent: () => tr.hub.groupAgent,
    home: () => tr.hub.groupHome,
    app: () => tr.hub.groupApp,
    fine: () => tr.hub.groupFine,
};

export const groupTitle = (group: SetGroup): string => GROUP_TITLES[group]();
