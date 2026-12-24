// What an app asks for, told apart by what it means to a person (docs/plans/app-windows.md): every site of an app is
// one «Интернет», every app it turns to is one «Другие приложения». No DOM and no words here, so it is tested by itself
// (right-kinds.test.ts); the words and the icons are in rights.ts.

import { mcpAddressOf } from './mcp-address.ts';

export type RightKind =
    | 'voice'
    | 'cloud'
    | 'hearing'
    | 'brain'
    | 'net'
    | 'notify'
    | 'schedule'
    | 'smart'
    | 'content'
    | 'home'
    | 'memory'
    | 'publish'
    | 'chat'
    | 'player'
    | 'screen'
    | 'state'
    | 'midi'
    | 'mic'
    | 'word'
    | 'route'
    | 'folders'
    | 'folder'
    | 'projects'
    | 'apps'
    | 'mcp'
    | 'other';

/** Known addresses of the bus. A right of any step (`see`, `listen`, `call`, `edit`) towards one is the same line. */
const KNOWN: Record<string, RightKind> = {
    'system/voice': 'voice',
    'system/voice/cloud': 'cloud',
    'system/hearing': 'hearing',
    'system/brain': 'brain',
    'system/notify': 'notify',
    'system/schedule': 'schedule',
    'system/smart-home': 'smart',
    'system/content': 'content',
    'system/home': 'home',
    'system/memory': 'memory',
    'system/publish': 'publish',
    'system/chat': 'chat',
    'system/player': 'player',
    'system/device': 'state',
    'system/mic': 'mic',
    'system/activator': 'word',
    'system/network': 'route',
    'device/screen': 'screen',
    'device/midi': 'midi',
};

/** Rights that reach far: they stand on the app's page itself, not only in the folded «Доступ». */
const HARD: ReadonlySet<RightKind> = new Set(['cloud', 'chat', 'folders', 'mic', 'route']);
/** Something leaves the home by itself. */
const OUT: ReadonlySet<RightKind> = new Set(['cloud', 'net']);

export const isHard = (kind: RightKind): boolean => HARD.has(kind);
export const goesOut = (kind: RightKind): boolean => OUT.has(kind);

export interface RightSpot {
    kind: RightKind;
    /** The step towards it: `see`, `listen`, `call`, `edit`; empty for a site. */
    level: string;
    /** What it is about: a site, a folder's address, an app's id, a connection's id. Empty when the kind says it all. */
    what: string;
}

/** One right, as it is written in a manifest: what it is and what it is about. */
export function rightSpot(name: string): RightSpot {
    if (name.startsWith('net:')) return { kind: 'net', level: '', what: name.slice(4) };
    const bus = /^(see|listen|call|edit):(.+)$/.exec(name);
    if (!bus) return { kind: 'other', level: '', what: name };
    const [, level, pattern] = bus;
    const mcp = mcpAddressOf(name);
    if (mcp) return { kind: 'mcp', level, what: mcp.server };
    const base = pattern.replace(/\/\*$/, '');
    const known = KNOWN[base];
    if (known) return { kind: known, level, what: '' };
    if (base === 'files' || base === 'files/home') return { kind: 'folders', level, what: '' };
    if (base === 'files/project' || base.startsWith('files/project/')) return { kind: 'projects', level, what: '' };
    if (base.startsWith('files/')) return { kind: 'folder', level, what: base };
    if (base === 'app' || base.startsWith('app/')) return { kind: 'apps', level, what: base === 'app' ? '*' : base.slice(4) };
    return { kind: 'other', level, what: pattern };
}

export interface RightGroup {
    kind: RightKind;
    /** The sites, the folder, the apps or the connection it is about; for the rest, nothing. */
    what: string[];
    /** It may change what is there, not only read. */
    edits: boolean;
    /** The rights of the manifest behind this line. */
    raw: string[];
}

/** A folder and a connection are a line each; everything else of one kind is one line. */
const keyOf = (spot: RightSpot): string => (spot.kind === 'folder' || spot.kind === 'mcp' || spot.kind === 'other' ? `${spot.kind} ${spot.what}` : spot.kind);

/** The rights of an app as lines for a person: those that reach far first, the rest as the app names them. */
export function groupRights(names: readonly string[]): RightGroup[] {
    const groups = new Map<string, RightGroup>();
    for (const name of names) {
        const spot = rightSpot(name);
        const key = keyOf(spot);
        const group = groups.get(key) ?? { kind: spot.kind, what: [], edits: false, raw: [] };
        if (spot.what && !group.what.includes(spot.what)) group.what.push(spot.what);
        if (spot.level === 'edit') group.edits = true;
        if (!group.raw.includes(name)) group.raw.push(name);
        groups.set(key, group);
    }
    const all = [...groups.values()];
    return [...all.filter((group) => isHard(group.kind)), ...all.filter((group) => !isHard(group.kind))];
}

/** The rights a new version asks for that the installed one does not have. */
export function newRights(had: readonly string[], wants: readonly string[]): string[] {
    return wants.filter((name) => !had.includes(name));
}

/** A site for a person: `*.googlevideo.com` is «googlevideo.com», `www.youtube.com` is «youtube.com». */
export function siteName(host: string): string {
    return host.replace(/^\*\./, '').replace(/^www\./, '');
}
