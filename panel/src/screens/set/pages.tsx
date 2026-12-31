// The list of the settings (docs/plans/hub-and-devices.md, «The list and the pages»): what is shared by all devices, a row
// for each device of the home with its own page, then «Возможности» of this computer, the look, the updates and the way out
// to «Подключения». What people change is in sight on a page, the rest is in its «Дополнительно»
// (docs/plans/settings-simple.md). Pages with no row of their own («Диктовка», «Журнал», «Для разработчиков») belong to one
// of these: their «‹» leads back to it.

import type { FunctionComponent } from 'preact';

import { can } from '../../api';
import { dictationShown } from '../../voice/dictation';
import { featuresShown } from '../../voice/features';
import { meetingsShown } from '../../voice/meetings';
import { touchShown } from '../../voice/touch';
import {
    KAgent,
    KApps,
    KBulb,
    KCharacter,
    KClock,
    KCode,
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
import { DeviceSetPage } from './device';
import { FeaturesPage } from './features';
import { JournalSetPage } from './journal';
import { LookSetPage } from './look';
import { MemoryPage } from './memory';
import { MenuSetPage } from './menu';
import { ModelPage } from './model';
import { PrivacyPage } from './privacy';
import { SensePage } from './sense';
import { UpdatesSetPage } from './updates';
import { TalkPage } from './voice';

export type SetPageId =
    | 'persona'
    | 'thinking'
    | 'memory'
    | 'talk'
    | 'agent'
    | 'access'
    | 'privacy'
    | 'devices'
    | 'features'
    | 'look'
    | 'updates'
    | 'connections'
    // Pages inside one of these.
    | 'dictation'
    | 'meetings'
    | 'touch'
    | 'journal'
    | 'sense'
    | 'menu'
    | 'developer';

/** The parts of the list in their order: shared by all devices, the devices, the rest. */
export const SET_GROUPS = ['shared', 'devices', 'rest'] as const;
export type SetGroup = (typeof SET_GROUPS)[number];

export interface SetPageDef {
    id: SetPageId;
    icon: KIcon;
    group: SetGroup;
    Page: FunctionComponent;
    /** Who sees the page; nobody else gets a row for it. */
    shown: () => boolean;
    /** A row that leads elsewhere, not a page: «Подключения» opens «Мои». */
    link?: 'mine';
    /** The page this one belongs to: it has no row of its own, and its «‹» leads there. */
    parent?: SetPageId;
    /** Items of the address that are pages of their own: their «‹» leads back to this page. `any`: every item is (a
     * meeting by its id). */
    deeper?: string[] | 'any';
}

/** Whether an item of the address is a page of its own inside `page`. */
export const isDeeper = (page: SetPageDef, item: string): boolean => page.deeper === 'any' || !!page.deeper?.includes(item);

/**
 * The settings: the rows of the list and the pages inside. Former ids lead here through shell/links.ts: `model` →
 * `thinking`, `character` and `time` → `persona`, `voice` → `talk`, `app` → `look`, `overview` → «Дом», `connections` →
 * «Мои».
 */
export const SET_PAGES: SetPageDef[] = [
    // The character, the voice and the day with its quiet hours; what is done by the clock is a page inside it.
    { id: 'persona', icon: KCharacter, group: 'shared', Page: CharacterSetPage, shown: () => can('station.view') || can('journal.view'), deeper: ['all', 'schedule'] },
    { id: 'thinking', icon: KModel, group: 'shared', Page: ModelPage, shown: () => can('station.view'), deeper: ['spend'] },
    { id: 'memory', icon: KMemory, group: 'shared', Page: MemoryPage, shown: () => can('memory.view'), deeper: ['house', 'wishes', 'night'] },
    { id: 'talk', icon: KMic, group: 'shared', Page: TalkPage, shown: () => can('station.view') },
    { id: 'agent', icon: KAgent, group: 'shared', Page: AgentPage, shown: () => can('connectors.view'), deeper: ['skills'] },
    { id: 'access', icon: KPeople, group: 'shared', Page: AccessSetPage, shown: () => true, deeper: ['outside', 'permissions', 'networks', 'keys', 'links', 'me'] },
    { id: 'privacy', icon: KShield, group: 'shared', Page: PrivacyPage, shown: () => can('connectors.view') || can('journal.view'), deeper: ['egress'] },
    // One page for every device, `devices/<id>`: the list draws a row for each (device-rows.tsx).
    { id: 'devices', icon: KApps, group: 'devices', Page: DeviceSetPage, shown: () => true },
    // What this computer does beside the talk (the owner, 31.12: a page of its own again, with what each looks like).
    { id: 'features', icon: KSparkle, group: 'rest', Page: FeaturesPage, shown: featuresShown },
    { id: 'look', icon: KPalette, group: 'rest', Page: LookSetPage, shown: () => true },
    { id: 'updates', icon: KUpdates, group: 'rest', Page: UpdatesSetPage, shown: () => true },
    { id: 'connections', icon: KPlug, group: 'rest', Page: NoPage, shown: () => can('connectors.view'), link: 'mine' },
    { id: 'dictation', icon: KDictation, group: 'rest', Page: DictationSetPage, shown: dictationShown, parent: 'features' },
    { id: 'meetings', icon: KMeetings, group: 'rest', Page: MeetingsSetPage, shown: meetingsShown, parent: 'features', deeper: 'any' },
    { id: 'touch', icon: KScreenOrb, group: 'rest', Page: TouchSetPage, shown: touchShown, parent: 'features' },
    { id: 'journal', icon: KClock, group: 'shared', Page: JournalSetPage, shown: () => can('journal.view'), parent: 'privacy' },
    // «Чутьё»: what the night's «Чутьё учится» found and what is in use (docs/plans/agent-first-decisions.md, stage 7).
    { id: 'sense', icon: KBulb, group: 'shared', Page: SensePage, shown: () => can('journal.view'), parent: 'thinking' },
    // Which apps stand at the left and at the bottom (docs/plans/app-places.md): for whoever has apps at all.
    { id: 'menu', icon: KMenu, group: 'rest', Page: MenuSetPage, shown: () => can('station.view'), parent: 'look' },
    { id: 'developer', icon: KCode, group: 'rest', Page: DeveloperPage, shown: () => true, parent: 'look', deeper: ['kit'] },
];

/** A link row has no page: the frame never draws it. */
function NoPage() {
    return null;
}

export const isSetPage = (id: string | undefined): id is SetPageId => !!id && SET_PAGES.some((page) => page.id === id);
