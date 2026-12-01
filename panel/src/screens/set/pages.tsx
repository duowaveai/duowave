// The list of the settings (docs/plans/one-interface.md, «The map»): one list, each thing in one place. No caption over
// the first five, then «Агент», «Дом», «Система».

import type { FunctionComponent } from 'preact';

import { can } from '../../api';
import { tr } from '../../i18n';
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
    KUpdates,
    type KIcon,
} from '../../kit/icons';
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
import { UpdatesSetPage } from './updates';
import { VoiceHearingPage } from './voice';

export type SetPageId =
    | 'overview'
    | 'model'
    | 'voice'
    | 'character'
    | 'memory'
    | 'agent'
    | 'connections'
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
    /** Items of the address that are pages of their own: on a phone their «‹» leads back to this page. */
    deeper?: string[];
}

export const SET_PAGES: SetPageDef[] = [
    { id: 'overview', icon: KOverview, Page: OverviewPage, shown: () => true },
    { id: 'model', icon: KModel, Page: ModelPage, shown: () => can('station.view'), deeper: ['spend'] },
    { id: 'voice', icon: KMic, Page: VoiceHearingPage, shown: () => can('station.view') },
    { id: 'character', icon: KCharacter, Page: CharacterSetPage, shown: () => can('station.view'), deeper: ['all'] },
    { id: 'memory', icon: KMemory, Page: MemoryPage, shown: () => can('memory.view') },
    { id: 'agent', icon: KAgent, group: 'agent', Page: AgentPage, shown: () => can('connectors.view') },
    { id: 'connections', icon: KPlug, group: 'agent', Page: ConnectionsPage, shown: () => can('connectors.view') },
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
