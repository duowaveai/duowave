// The list of the settings (docs/plans/settings-simple.md): nine pages in one list, «ДиВи» first, and two rows that lead
// out, «Устройства» and «Подключения». What people change is in sight on a page, the rest is in its «Дополнительно».
// Pages with no row of their own («Диктовка», «Журнал», «Для разработчиков») belong to one of the nine: their «‹» leads
// back to it.

import type { FunctionComponent } from 'preact';

import { can } from '../../api';
import { dictationShown } from '../../voice/dictation';
import { meetingsShown } from '../../voice/meetings';
import { touchShown } from '../../voice/touch';
import {
    KAgent,
    KBulb,
    KCharacter,
    KClock,
    KCode,
    KDevices,
    KMemory,
    KMenu,
    KMic,
    KModel,
    KPeople,
    KPlug,
    KShield,
    KSparkle,
    KWindow,
    type KIcon,
} from '../../kit/icons';
import { DictationSetPage, KDictation } from '../dictation';
import { KMeetings, MeetingsSetPage } from '../meetings';
import { KScreenOrb } from '../../kit/screen-orb';
import { TouchSetPage } from '../touch';
import { AccessSetPage } from './access';
import { AgentPage } from './agent';
import { AppSetPage } from './app';
import { CharacterSetPage } from './character';
import { DeveloperPage } from './developer';
import { FeaturesPage } from './features';
import { JournalSetPage } from './journal';
import { MemoryPage } from './memory';
import { MenuSetPage } from './menu';
import { ModelPage } from './model';
import { PrivacyPage } from './privacy';
import { SensePage } from './sense';
import { TalkPage } from './voice';

export type SetPageId =
    | 'persona'
    | 'thinking'
    | 'memory'
    | 'talk'
    | 'agent'
    | 'features'
    | 'access'
    | 'privacy'
    | 'app'
    | 'devices'
    | 'connections'
    // Pages inside one of the nine.
    | 'dictation'
    | 'meetings'
    | 'touch'
    | 'journal'
    | 'sense'
    | 'menu'
    | 'developer';

/** The parts of the list in their order: DiVi with what it does, the rest of the app, the rows that lead out. */
export const SET_GROUPS = ['divi', 'app', 'away'] as const;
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
    /** The page this one belongs to: it has no row of its own, and its «‹» leads there. */
    parent?: SetPageId;
    /** Items of the address that are pages of their own: their «‹» leads back to this page. `any`: every item is (a
     * meeting by its id). */
    deeper?: string[] | 'any';
}

/** Whether an item of the address is a page of its own inside `page`. */
export const isDeeper = (page: SetPageDef, item: string): boolean => page.deeper === 'any' || !!page.deeper?.includes(item);

/** Whether this home has anything on «Возможности»: the three features are the app's, on a computer. */
export const featuresShown = (): boolean => dictationShown() || meetingsShown() || touchShown();

/**
 * The settings: nine pages, two link rows and the pages inside. Former ids lead here through shell/links.ts: `time` →
 * `persona`; `look`, `language` and `updates` → `app`; `model` → `thinking`, `character` → `persona`, `voice` → `talk`,
 * `overview` and `devices` → «Дом», `connections` → «Мои».
 */
export const SET_PAGES: SetPageDef[] = [
    // The character, the voice and the day with its quiet hours; what is done by the clock is a page inside it.
    { id: 'persona', icon: KCharacter, group: 'divi', Page: CharacterSetPage, shown: () => can('station.view') || can('journal.view'), deeper: ['all', 'schedule'] },
    { id: 'thinking', icon: KModel, group: 'divi', Page: ModelPage, shown: () => can('station.view'), deeper: ['spend'] },
    { id: 'memory', icon: KMemory, group: 'divi', Page: MemoryPage, shown: () => can('memory.view'), deeper: ['house', 'wishes', 'night'] },
    { id: 'talk', icon: KMic, group: 'divi', Page: TalkPage, shown: () => can('station.view') },
    { id: 'agent', icon: KAgent, group: 'divi', Page: AgentPage, shown: () => can('connectors.view'), deeper: ['skills'] },
    { id: 'features', icon: KSparkle, group: 'app', Page: FeaturesPage, shown: featuresShown },
    { id: 'access', icon: KPeople, group: 'app', Page: AccessSetPage, shown: () => true, deeper: ['outside', 'permissions', 'networks', 'keys', 'links', 'me'] },
    { id: 'privacy', icon: KShield, group: 'app', Page: PrivacyPage, shown: () => can('connectors.view') || can('journal.view'), deeper: ['egress'] },
    { id: 'app', icon: KWindow, group: 'app', Page: AppSetPage, shown: () => true },
    { id: 'devices', icon: KDevices, group: 'away', Page: NoPage, shown: () => true, link: 'home' },
    { id: 'connections', icon: KPlug, group: 'away', Page: NoPage, shown: () => can('connectors.view'), link: 'mine' },
    { id: 'dictation', icon: KDictation, group: 'app', Page: DictationSetPage, shown: dictationShown, parent: 'features' },
    { id: 'meetings', icon: KMeetings, group: 'app', Page: MeetingsSetPage, shown: meetingsShown, parent: 'features', deeper: 'any' },
    { id: 'touch', icon: KScreenOrb, group: 'app', Page: TouchSetPage, shown: touchShown, parent: 'features' },
    { id: 'journal', icon: KClock, group: 'app', Page: JournalSetPage, shown: () => can('journal.view'), parent: 'privacy' },
    // «Чутьё»: what the night's «Чутьё учится» found and what is in use (docs/plans/agent-first-decisions.md, stage 7).
    { id: 'sense', icon: KBulb, group: 'divi', Page: SensePage, shown: () => can('journal.view'), parent: 'thinking' },
    // Which apps stand at the left and at the bottom (docs/plans/app-places.md): for whoever has apps at all.
    { id: 'menu', icon: KMenu, group: 'app', Page: MenuSetPage, shown: () => can('station.view'), parent: 'app' },
    { id: 'developer', icon: KCode, group: 'app', Page: DeveloperPage, shown: () => true, parent: 'app', deeper: ['kit'] },
];

/** A link row has no page: the frame never draws it. */
function NoPage() {
    return null;
}

export const isSetPage = (id: string | undefined): id is SetPageId => !!id && SET_PAGES.some((page) => page.id === id);
