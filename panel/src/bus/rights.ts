// Права приложения словами: один словарь на каталог, страницу приложения, мастерскую и лист «Разрешить всё»
// (docs/plans/app-windows.md; docs/plans/bus.md, «Один способ»). Что право значит — в right-kinds.ts, здесь слова и
// значки: короткое имя («Голос»), одно предложение («Говорит через колонку»). Читаются при обращении: язык и режим
// меняются без перезагрузки.

import { folderTitle } from '../folders/title';
import { tr } from '../i18n';
import { lower } from '../i18n/format';
import {
    KBell,
    KBulb,
    KChat,
    KClock,
    KCloud,
    KComputer,
    KCube,
    KDevices,
    KExternal,
    KFolder,
    KGlobe,
    KHome,
    KMemory,
    KMic,
    KMusic,
    KPlay,
    KPlug,
    KShield,
    KSparkle,
    KSpeaker,
    KWarn,
    KWave,
    type KIcon,
} from '../kit/icons';
import { byMode } from '../words';
import { mcpRightWords } from './mcp-titles';
import { goesOut, groupRights, isHard, siteName, type RightGroup, type RightKind } from './right-kinds';

const ICONS: Record<RightKind, KIcon> = {
    voice: KSpeaker,
    cloud: KCloud,
    hearing: KWave,
    brain: KSparkle,
    net: KGlobe,
    notify: KBell,
    schedule: KClock,
    smart: KBulb,
    content: KMusic,
    home: KHome,
    memory: KMemory,
    publish: KExternal,
    chat: KChat,
    player: KPlay,
    screen: KComputer,
    state: KDevices,
    midi: KMusic,
    mic: KMic,
    word: KWave,
    route: KShield,
    folders: KFolder,
    folder: KFolder,
    projects: KFolder,
    apps: KCube,
    mcp: KPlug,
    other: KWarn,
};

export interface RightLine {
    kind: RightKind;
    /** «Голос», «Интернет», «Папка «Фото»». */
    title: string;
    /** One sentence: what it gives the app. */
    note: string;
    icon: KIcon;
    /** Something leaves the home. */
    out: boolean;
    /** It reaches far and stands on the app's page itself. */
    hard: boolean;
    /** As it is written in the manifest. */
    raw: string[];
}

/** The names of the apps a right turns to: the page knows them from the catalog and the installed list. */
export type AppTitle = (id: string) => string | undefined;

function netNote(hosts: string[]): string {
    const t = tr.rights;
    const names = [...new Set(hosts.map(siteName))];
    if (names.length === 1) return t.netOne(names[0]);
    if (names.length <= 3) return t.netFew(names.join(', '));
    return t.netMany(names.slice(0, 2).join(', '), names.length - 2);
}

/** The words of one line; `name` is a right of it, for a connection's title. */
function wordsOf(group: RightGroup, name: string, appTitle?: AppTitle): { title: string; note: string; out?: boolean } {
    const t = tr.rights;
    switch (group.kind) {
        case 'voice':
            return { title: t.voice, note: byMode(t.voiceStation, t.voiceComputer) };
        case 'cloud':
            return { title: t.cloud, note: t.cloudNote };
        case 'hearing':
            return { title: t.hearing, note: t.hearingNote };
        case 'brain':
            return { title: t.brain, note: t.brainNote };
        case 'net':
            return { title: t.net, note: netNote(group.what) };
        case 'notify':
            return { title: t.notify, note: t.notifyNote };
        case 'schedule':
            return { title: t.schedule, note: t.scheduleNote };
        case 'smart':
            return { title: t.smart, note: t.smartNote };
        case 'content':
            return { title: t.content, note: t.contentNote };
        case 'home':
            return { title: t.home, note: t.homeNote };
        case 'memory':
            return { title: t.memory, note: t.memoryNote };
        case 'publish':
            return { title: t.publish, note: t.publishNote };
        case 'chat':
            return { title: t.chat, note: t.chatNote };
        case 'player':
            return { title: t.player, note: t.playerNote };
        case 'screen':
            return { title: t.screen, note: t.screenNote };
        case 'state':
            return { title: t.state, note: t.stateNote };
        case 'midi':
            return { title: t.midi, note: t.midiNote };
        case 'mic':
            return { title: t.mic, note: byMode(t.micStation, t.micComputer) };
        case 'word':
            return { title: t.word, note: byMode(t.wordStation, t.wordComputer) };
        case 'route':
            return { title: t.route, note: t.routeNote };
        case 'folders':
            return { title: t.folders, note: group.edits ? t.foldersEdit : t.foldersRead };
        case 'folder':
            return { title: t.folder(folderTitle(group.what[0] ?? '')), note: group.edits ? t.folderEdit : t.folderRead };
        case 'projects':
            return { title: t.projects, note: group.edits ? t.projectsEdit : t.projectsRead };
        case 'apps': {
            const titles = group.what.map((id) => appTitle?.(id));
            const known = titles.filter((title): title is string => !!title);
            return { title: t.apps, note: known.length && known.length === titles.length ? t.appsNamed(known.join(', ')) : t.appsNote };
        }
        case 'mcp': {
            // A home's MCP connection (docs/plans/widgets-apps.md, §7): its title, amber when it is reached over the internet.
            const mcp = mcpRightWords(name);
            return { title: t.mcp(mcp?.name ?? group.what[0] ?? ''), note: t.mcpNote, out: mcp?.out };
        }
        case 'other':
            return { title: t.other, note: group.what[0] ?? name };
    }
}

/** What an app asks for, line by line: every site is one line, what reaches far stands first. */
export function rightLines(names: readonly string[], appTitle?: AppTitle): RightLine[] {
    return groupRights(names).map((group) => {
        const words = wordsOf(group, group.raw[0], appTitle);
        return { kind: group.kind, title: words.title, note: words.note, icon: ICONS[group.kind], out: words.out ?? goesOut(group.kind), hard: isHard(group.kind), raw: group.raw };
    });
}

/** Право — для людей: что оно даёт, пояснение и уходит ли что-то из дома. */
export function rightWords(name: string): RightLine {
    return rightLines([name])[0];
}

/** Право одной строкой: «Умный дом», «Папка «Фото»». */
export function rightTitle(name: string): string {
    return rightWords(name).title;
}

/** How many names stand in one line before «и ещё N». */
const NAMED = 3;

/** «голос, интернет и ещё 2»: the names of the lines inside a sentence. */
export function rightNames(names: readonly string[]): string {
    const lines = rightLines(names).map((line) => lower(line.title));
    // One name behind «и ещё» says less than the name itself.
    const shown = lines.length > NAMED + 1 ? lines.slice(0, NAMED) : lines;
    const more = lines.length - shown.length;
    return more ? tr.rights.andMore(shown.join(', '), more) : shown.join(', ');
}
