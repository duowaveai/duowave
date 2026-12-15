// The list of the settings (docs/plans/one-interface.md, «The map»): one list, each thing in one place. No caption over
// the first ones, then «Агент», «Дом», «Система». «Диктовка» (docs/plans/dictation.md, Д6) follows «Голос и слух», and
// «Встречи» (docs/plans/hearing-core-and-apps.md, stage 3) follows it, both only in the DuoWave app on this computer;
// «Управление экраном» (docs/plans/touch.md) after them, on a Mac with the DuoWave app; its page has its own switch.

import type { FunctionComponent } from 'preact';

import { can } from '../../api';
import { tr } from '../../i18n';
import { dictationShown } from '../../voice/dictation';
import { meetingsShown } from '../../voice/meetings';
import { touchShown } from '../../voice/touch';
import {
    KAgent,
    KCharacter,
    KCode,
    KDevices,
    KMemory,
    KMic,
    KModel,
    KOverview,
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
import { KTouch, TouchSetPage } from '../touch';
import { AccessSetPage } from './access';
import { AgentPage } from './agent';
import { CharacterSetPage } from './character';
import { ConnectionsPage } from './connections';
import { DeveloperPage } from './developer';
import { DevicesSetPage } from './devices';
import { LookSetPage } from './look';
import { MemoryPage } from './memory';
import { ModelPage } from './model';
import { OverviewPage } from './overview';
import { PrivacyPage } from './privacy';
import { SensePage } from './sense';
import { UpdatesSetPage } from './updates';
import { VoiceHearingPage } from './voice';

export type SetPageId =
    | 'overview'
    | 'model'
    | 'voice'
    | 'dictation'
    | 'meetings'
    | 'touch'
    | 'character'
    | 'memory'
    | 'agent'
    | 'connections'
    | 'sense'
    | 'devices'
    | 'access'
    | 'look'
    | 'privacy'
    | 'updates'
    | 'developer';

export interface SetPageDef {
    id: SetPageId;
    icon: KIcon;
    group?: 'agent' | 'home' | 'system';
    Page: FunctionComponent;
    /** Who sees the page; nobody else gets a row for it. */
    shown: () => boolean;
    /** Items of the address that are pages of their own: on a phone their «‹» leads back to this page. `any`: every
     * item is (a meeting by its id). */
    deeper?: string[] | 'any';
}

/** Whether an item of the address is a page of its own inside `page`. */
export const isDeeper = (page: SetPageDef, item: string): boolean => page.deeper === 'any' || !!page.deeper?.includes(item);

export const SET_PAGES: SetPageDef[] = [
    { id: 'overview', icon: KOverview, Page: OverviewPage, shown: () => true },
    { id: 'model', icon: KModel, Page: ModelPage, shown: () => can('station.view'), deeper: ['spend'] },
    { id: 'voice', icon: KMic, Page: VoiceHearingPage, shown: () => can('station.view') },
    { id: 'dictation', icon: KDictation, Page: DictationSetPage, shown: dictationShown },
    { id: 'meetings', icon: KMeetings, Page: MeetingsSetPage, shown: meetingsShown, deeper: 'any' },
    { id: 'touch', icon: KTouch, Page: TouchSetPage, shown: touchShown },
    { id: 'character', icon: KCharacter, Page: CharacterSetPage, shown: () => can('station.view'), deeper: ['all'] },
    { id: 'memory', icon: KMemory, Page: MemoryPage, shown: () => can('memory.view') },
    { id: 'agent', icon: KAgent, group: 'agent', Page: AgentPage, shown: () => can('connectors.view') },
    { id: 'connections', icon: KPlug, group: 'agent', Page: ConnectionsPage, shown: () => can('connectors.view') },
    // «Чутьё»: what the night's «Чутьё учится» found and what is in use (docs/plans/agent-first-decisions.md, stage 7).
    { id: 'sense', icon: KSparkle, group: 'agent', Page: SensePage, shown: () => can('journal.view') },
    { id: 'devices', icon: KDevices, group: 'home', Page: DevicesSetPage, shown: () => true },
    { id: 'access', icon: KPeople, group: 'home', Page: AccessSetPage, shown: () => true },
    { id: 'look', icon: KPalette, group: 'system', Page: LookSetPage, shown: () => true },
    { id: 'privacy', icon: KShield, group: 'system', Page: PrivacyPage, shown: () => can('connectors.view') || can('journal.view'), deeper: ['away', 'egress', 'history'] },
    { id: 'updates', icon: KUpdates, group: 'system', Page: UpdatesSetPage, shown: () => can('station.view') },
    { id: 'developer', icon: KCode, group: 'system', Page: DeveloperPage, shown: () => true, deeper: ['kit'] },
];

export const isSetPage = (id: string | undefined): id is SetPageId => !!id && SET_PAGES.some((page) => page.id === id);

export const groupTitle = (group: SetPageDef['group']): string | undefined =>
    group === 'agent' ? tr.one.groupAgent : group === 'home' ? tr.one.groupHome : group === 'system' ? tr.one.groupSystem : undefined;
