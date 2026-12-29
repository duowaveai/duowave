// Проверки пульта без браузера. Чистая логика экранов — её модули без DOM: рисовать ли фон темы во фрейме пульта
// колонки (shell/backdrop-around.ts), уходят ли вопросы из дома за моделью на компьютере (screens/onb/brain-home.ts),
// помогает ли компьютер кому-то (shell/role.ts). Раскладка, которую без браузера не отрисовать, — по тексту исходников:
// у каждой вкладки «Настроек» есть страница, пароль другого устройства не помечен паролем входа сюда, и то, что нашла
// репетиция проверки руками блока «Дом». node ≥ 23.6 запускает файл как есть:
//
//     node panel/scripts/panel-check.ts        (или pnpm --filter panel check)

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runInNewContext } from 'node:vm';

import ts from 'typescript';

import { phoneFiles, SAMPLES as PHONE_SAMPLES, written } from './phone-cards.ts';
import type { BrainView, MeetingLine, ProviderView, RequestStep } from '../src/api.ts';
import { type CharacterLook, type LookFile, type LookMood, fileFor, hasMoods, moodOf, placeFor } from '../src/face/look.ts';
import { pendingOf } from '../src/screens/onb/trip.ts';
import { paintedAround } from '../src/shell/backdrop-around.ts';
import { cloudVoicesShown } from '../src/screens/onb/cloud-voices.ts';
import { deskKeyOf, deskOfDraft, landingsOf, repairedLayout } from '../src/shell/desk-repair.ts';
import { kindOfParts, orderByKind, readingOrder, type WidgetKind } from '../src/shell/desk-order.ts';
import { PINNED, agentNameOf, pinDeskOf, pinnedIdOf, pinnedIdsOf, pinnedKey, withoutKey } from '../src/shell/pinned-model.ts';
import { mcpAddressOf } from '../src/bus/mcp-address.ts';
import { INLINE_BYTES, PART_FAMILIES, PARTS, PLACE_TABLE, PLACES, cardBytes, fitsInline, placeOf, partsOf } from '../src/cards/places.ts';
import { helpsSomeone, homeWindowKey, roleOf } from '../src/shell/role.ts';
import { chosenDevice, dotOf, placeDevice, thisDeviceOf, viewsOf } from '../src/home-model.ts';
import { endedStillShown } from '../src/shell/plaque-model.ts';
import { RESERVED } from '../src/shell/addresses.ts';
import { hashOf, lastPlace, parsePlace, rememberPlace } from '../src/shell/links.ts';
import { waitPage, waitShownOn } from '../src/voice/waiting-model.ts';
import { speakerTurn } from '../src/voice/pill-model.ts';
import type { WorkView } from '../src/api.ts';
import type { PlacementHealth } from '../src/api.ts';
import { awayBackup, awayBehind } from '../src/screens/onb/brain-home.ts';
import { looksForLocal, pathOf, workingOf } from '../src/screens/brain-paths.ts';
import { NO_BACKUP, backupIdle, backupOf, backupShown, blankBackups, pickValue } from '../src/screens/brain-backup.ts';
import { fallLine, fallOf, turboOf } from '../src/screens/turbo-model.ts';
import { hubAddress } from '../src/screens/onb/hub-address.ts';
import type { HelperView, HelpersView, HomeDevice, HomeDevices } from '../src/api.ts';
import { type Cells, type GridItem, SIZES, cellOrder, convert, firstFree, fits, flowed, resized, rightOf, settle } from '../src/screens/desk-cells.ts';
import { stationOfferOf, stationUpdatePressable, stationUpdateStep } from '../src/station-update.ts';
import type { StationUpdatePlan } from '../src/api.ts';
import { bannerOffer, notOlder } from '../src/update-offer.ts';
import { branchOf, partShown, resumeAt, stepNamed, stepsOf, waitsForLanguage } from '../src/screens/onb/steps.ts';
import { connectedApart, offWeb, ownAgentEvery, ownAgentInFirstSteps, ownAgentMoving, ownAgentPercent, ownAgentPlace, ownAgentShown } from '../src/screens/own-agent-model.ts';
import type { AgentLinkView, ListedAgent, OwnAgentStatus } from '../src/api.ts';
import type { Path } from '../src/screens/brain-paths.ts';
import { inviteCode } from '../src/invite-code.ts';
import { blockedOf, sameFeed } from '../src/magicplace/pending-feed.ts';
import { calledBy } from '../src/magicplace/called.ts';
import { namedLanguages, offeredIn } from '../src/magicplace/speaks.ts';
import { LONG_MS, doingOfTool, nextMove, wordOfDoing } from '../src/chat/doing.ts';
import { cellAt, cellName, cellsPlace, clock as markClock, isTime, keyOf, noRoom, numbered, standing, type Draft, type MarkOfResult, type MarkPlace } from '../src/marks/model.ts';
import { repeats, workLookOf, workPlacesOf, type WorkCardView } from '../src/chat/work.ts';
import { floatsOf, glassPaletteFromAnchors } from '../src/shell/theme-colors.ts';
import { answerOf, answerable, answersOf, cardOfWork, cardRows } from '../src/cards/answers-model.ts';
import type { ClientCardView, ClientNowView } from '../src/api.ts';
import type { CatalogSource } from '../src/api.ts';
import { tripOfHome } from '../src/screens/trip-of-home.ts';
import type { RequestView, TimerView } from '../src/api.ts';
import {
    ASK_FOR_MS,
    DONE_FOR_MS,
    DONE_FRESH_MS,
    HOVER_HOLD_MS,
    WING,
    askedAloud,
    askedOf,
    cardButtons,
    countWidth,
    islandTop,
    keyWidth,
    lineBox,
    lineFit,
    readMs,
    rowKeys,
    shoulderOf,
    splitAnswer,
    stripShown,
    thinkPlace,
    timerClock,
    timerCount,
} from '../src/voice/pill-model.ts';
import type { StripInput } from '../src/voice/pill-model.ts';
import { ISLAND_SPRINGS, SpringValue, settlingTime, springProgress } from '../src/voice/spring.ts';
import * as dictation from '../src/voice/dictation-model.ts';
import { freeDictationKey, keysClash } from '../src/voice/key-clash.ts';
import { SPARE_TALK_KEY, isLone, keyFromName, keyName, loneKey, lonePress, othersHeld, usualTalkKey } from '../src/voice/talk-key-model.ts';
import { SERIES, apartOf, contrastOf, dataColors } from '../src/shell/data-colors.ts';
import * as meetings from '../src/voice/meetings-model.ts';
import type { PillState, TryState } from '../src/voice/dictation-model.ts';
import type { DictationEvent } from '../src/api.ts';
import * as voiceActions from '../src/voice/actions.ts';
import { switchProjects } from '../src/screens/desk-switch-model.ts';
import { WINDOW_TILE, asToolResult, refusal, toolRoute, windowContributions, windowOfManifest } from '../src/mcp-view/app-window-model.ts';
import type { PanelPart } from '../src/api.ts';
import { appPlaceOf, noteAppWord, onAppWord } from '../src/plugins/words.ts';
import * as chatLines from '../src/chat/lines.ts';
import * as chatTask from '../src/chat/task.ts';
import * as chatPath from '../src/chat/path.ts';
import * as chatStory from '../src/chat/story.ts';
import type { CourseEvent, ResultView, PathStage, PathStep, RunPath, TaskRow, TaskRun, TaskState, TaskStep } from '../src/api.ts';
import * as reveal from '../src/chat/reveal.ts';
import { doneAnswer, shownOf, withPhrase } from '../src/chat/joined.ts';
import { isAmount, parseInline, parseMarkdown, pathAt, plainOf, safeHref, type Block, type Inline } from '../src/chat/markdown.ts';
import { thresholdAbout, thresholdMove, thresholdName, thresholdNumber } from '../src/screens/set/sense-words.ts';
import senseRu from '../src/i18n/locales/ru/sense.ts';
import senseEn from '../src/i18n/locales/en/sense.ts';
import voiceRu from '../src/i18n/locales/ru/voice.ts';
import voiceEn from '../src/i18n/locales/en/voice.ts';
import setAgentRu from '../src/i18n/locales/ru/setAgent.ts';
import type { ChatLineView } from '../src/api.ts';
import { merged } from '../src/i18n/merge.ts';
import { LANGUAGES } from '../src/i18n/languages.ts';
import { draftGroups } from '../src/screens/workshop-groups.ts';

type Run = () => void | Promise<void>;
const checks: Array<[string, Run]> = [];
const check = (name: string, run: Run): void => void checks.push([name, run]);
function expect(condition: unknown, message: string): asserts condition {
    if (!condition) throw new Error(message);
}

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = (path: string): string => readFileSync(join(ROOT, path), 'utf8');

/** Every .ts and .tsx file under `folder`. */
function sources(folder: string): string[] {
    return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
        const path = join(folder, entry.name);
        if (entry.isDirectory()) return sources(path);
        return /\.tsx?$/.test(entry.name) ? [path] : [];
    });
}

// ─── What the browser loads by itself ───────────────────────────────────────────────────────────────────────────────

/** The attributes and properties by which the browser loads an address, or goes to it, by itself. */
const LOADS = new Set(['src', 'srcSet', 'srcset', 'href', 'poster', 'data', 'action', 'formAction']);

/** What `node` gives the browser to load: the value of such an attribute or property, an address it is sent to. */
function givenToLoad(node: ts.Node): ts.Node[] {
    if (ts.isJsxAttribute(node)) return LOADS.has(node.name.getText()) && node.initializer ? [node.initializer] : [];
    if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
        const to = node.left.getText();
        return (to.includes('.') && LOADS.has(to.split('.').pop() ?? '')) || /(^|\.)location$/.test(to) ? [node.right] : [];
    }
    if (ts.isNewExpression(node)) return node.expression.getText() === 'EventSource' ? [...(node.arguments ?? [])] : [];
    if (!ts.isCallExpression(node)) return [];
    const called = node.expression.getText();
    if (/(^|\.)location\.(assign|replace)$/.test(called) || /(^|\.)open$/.test(called)) return node.arguments.slice(0, 1);
    return called.endsWith('.setAttribute') && LOADS.has(node.arguments[0]?.getText().slice(1, -1) ?? '') ? node.arguments.slice(1, 2) : [];
}

// 23.12, the phones' session: in the apps for phones the hub takes every request of the panel's page as the person's
// own, so the apps answer what the web view loads by itself (a picture, a frame, a link) only outside `/api/`: a page an
// agent made stands in a frame there and could ask the hub too. The panel asks its API by its script, with the sign-in.
check('no address of the API is given to the browser to load', () => {
    const wrong: string[] = [];
    let places = 0;
    for (const path of sources(join(ROOT, 'src'))) {
        const text = readFileSync(path, 'utf8');
        const file = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true, path.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
        const named = new Map<string, string>();
        const names = (node: ts.Node): void => {
            if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer) named.set(node.name.text, node.initializer.getText());
            ts.forEachChild(node, names);
        };
        names(file);
        const visit = (node: ts.Node): void => {
            for (const given of givenToLoad(node)) {
                places += 1;
                const own = given.getText();
                const inner = ts.isJsxExpression(given) ? given.expression : given;
                const meant = inner && ts.isIdentifier(inner) ? (named.get(inner.text) ?? '') : '';
                if (own.includes('/api/') || (meant.includes('/api/') && !/\bawait\b|fetch/i.test(meant))) {
                    wrong.push(`${relative(ROOT, path)}:${file.getLineAndCharacterOfPosition(node.getStart()).line + 1}`);
                }
            }
            ts.forEachChild(node, visit);
        };
        visit(file);
    }
    expect(places > 100, `the places are found: ${places}`);
    expect(wrong.length === 0, `an address of the API is loaded: ${wrong.join(' | ')}`);
});

// The apps on the phones put their «+» over the desk alone, by these marks of the page (docs/plans/phone-tasks/README.md,
// «The apps read the page»): a change of one is told to them first.
check('the marks the phones\' apps read are on the page', () => {
    const marks: Array<[string, string]> = [
        ['src/kit/frame.tsx', 'data-dock="bottom"'],
        ['src/screens/call-panel.tsx', 'class="k-talk-panel"'],
        ['src/ui/sheet.tsx', 'role="dialog" aria-modal="true"'],
        ['src/ui/sheet.tsx', 'role="alertdialog" aria-modal="true"'],
        ['src/ui/sheet.tsx', 'role="menu"'],
        ['src/media/viewer.tsx', 'role="dialog" aria-modal="true"'],
        ['src/shell/links.ts', "case 'desk':"],
        ['src/shell/links.ts', "if (!tab || tab === 'desk') return ['desk',"],
    ];
    const gone = marks.filter(([file, mark]) => !source(file).includes(mark)).map(([file, mark]) => `${file}: ${mark}`);
    expect(gone.length === 0, `the phones look for what is gone: ${gone.join(' | ')}`);
});

// ─── A file given to the person (ui/give-file.ts) ───────────────────────────────────────────────────────────────────

type Given = { giveFile: (of: string, read: () => Promise<File>) => Promise<string | null> };

/** `giveFile` on a device of the check's own. `share`: the system's window, none in a browser or an app without one. */
function giver({ app = false, phone = true, share }: { app?: boolean; phone?: boolean; share?: () => Promise<void> }) {
    const { outputText } = ts.transpileModule(source('src/ui/give-file.ts'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } });
    const done: string[] = [];
    const tr = { common: { fileReady: 'press again', appSavesNothing: 'update the app' }, share: { menuFailed: (why: string) => `no window: ${why}` } };
    const parts: Record<string, unknown> = { '../chat/state': { onPhone: () => phone }, '../i18n': { tr }, '../phone-app': { inPhoneApp: () => app } };
    const link = { href: '', download: '', remove: () => undefined, click: () => void done.push(`downloaded ${link.download}`) };
    const shared = async ({ files }: { files: File[] }) => {
        await share?.();
        done.push(`shared ${files[0].name}`);
    };
    const exports = {} as Given;
    runInNewContext(outputText, {
        exports,
        require: (name: string) => parts[name],
        document: { createElement: () => link, body: { appendChild: () => undefined } },
        window: { setTimeout: () => 0 },
        URL: { createObjectURL: () => 'blob:here' },
        navigator: share ? { canShare: () => true, share: shared } : {},
    });
    const give = (name: string): Promise<string | null> =>
        exports.giveFile(name, () => {
            done.push(`read ${name}`);
            return Promise.resolve(new File(['x'], name));
        });
    return { give, told: () => done.splice(0).join(', ') };
}

// 24.12, the phones' session: «Сохранить» did nothing in the app on Android, and on an iPhone when the file was longer on
// its way than a press lasts. An app's web view downloads nothing: there a file goes by the system's window alone.
check('a file goes by the phone\'s own window, and in the app never by a download', async () => {
    const works = () => Promise.resolve();
    const fails = (name: string) => () => Promise.reject(new DOMException('why', name));
    const cases: Array<[string, Parameters<typeof giver>[0], string | null, string]> = [
        ['a computer', { phone: false, share: works }, null, 'read a.zip, downloaded a.zip'],
        ['a phone\'s browser', { share: works }, null, 'read a.zip, shared a.zip'],
        ['a phone\'s browser with no such window', {}, null, 'read a.zip, downloaded a.zip'],
        ['a phone\'s browser, too late for the press', { share: fails('NotAllowedError') }, null, 'read a.zip, downloaded a.zip'],
        ['the app', { app: true, share: works }, null, 'read a.zip, shared a.zip'],
        ['the app on a tablet', { app: true, phone: false, share: works }, null, 'read a.zip, shared a.zip'],
        ['the app, its window closed', { app: true, share: fails('AbortError') }, null, 'read a.zip'],
        ['the app, its window broken', { app: true, share: fails('DataError') }, 'no window: why', 'read a.zip'],
        ['the app before it had a window', { app: true }, 'update the app', 'read a.zip'],
    ];
    for (const [where, device, said, told] of cases) {
        const one = giver(device);
        const words = await one.give('a.zip');
        expect(words === said, `${where}: said ${JSON.stringify(words)}`);
        const went = one.told();
        expect(went === told, `${where}: ${went}`);
    }
});

check('a file that came too late for its press goes by the next one, unread again', async () => {
    let late = true;
    const { give, told } = giver({ app: true, share: () => (late ? Promise.reject(new DOMException('', 'NotAllowedError')) : Promise.resolve()) });
    expect((await give('a.zip')) === 'press again' && told() === 'read a.zip', 'the first press');
    late = false;
    expect((await give('a.zip')) === null && told() === 'shared a.zip', 'the second one gives what was read');
    expect((await give('a.zip')) === null && told() === 'read a.zip, shared a.zip', 'and forgets it');
    late = true;
    await give('a.zip');
    late = false;
    told();
    expect((await give('b.zip')) === null && told() === 'read b.zip, shared b.zip', 'another file is read');
    await give('a.zip');
    expect(told() === 'read a.zip, shared a.zip', 'the late one is not kept behind it');
});

check('nothing but these two has the browser download a file', () => {
    const own = ['src/ui/give-file.ts', 'src/media/original.tsx'];
    const found: string[] = [];
    for (const path of sources(join(ROOT, 'src'))) {
        const text = readFileSync(path, 'utf8');
        if (!text.includes('download')) continue;
        const file = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true, path.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
        const visit = (node: ts.Node): void => {
            const attribute = ts.isJsxAttribute(node) && node.name.getText() === 'download' && node.parent.parent.tagName.getText() === 'a';
            const property = ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken && node.left.getText().endsWith('.download');
            if (attribute || property) found.push(relative(ROOT, path));
            ts.forEachChild(node, visit);
        };
        visit(file);
    }
    expect(found.sort().join() === own.sort().join(), `a file is given by ui/give-file.ts, or an app's web view gives nothing: ${found.join(' | ')}`);
});

// ─── What stands in the brackets of `told?.( )` ─────────────────────────────────────────────────────────────────────

/** What is worked out the moment `node` is: calls, `new`, `await`, assignments, not those of a function inside it. */
function worksOut(node: ts.Node): string[] {
    if (ts.isFunctionLike(node)) return [];
    const changes =
        (ts.isBinaryExpression(node) && node.operatorToken.kind >= ts.SyntaxKind.FirstAssignment && node.operatorToken.kind <= ts.SyntaxKind.LastAssignment) ||
        ((ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) && (node.operator === ts.SyntaxKind.PlusPlusToken || node.operator === ts.SyntaxKind.MinusMinusToken));
    const mine = changes || ts.isCallExpression(node) || ts.isNewExpression(node) || ts.isAwaitExpression(node) ? [node.getText()] : [];
    const within: string[] = [];
    ts.forEachChild(node, (child) => void within.push(...worksOut(child)));
    return [...mine, ...within];
}

// 23.12, the owner's third check of the tasks: words typed in a chat were lost. The line said `onSent?.(sendLine(…))`,
// and where nobody had asked to be told, `sendLine` was never called: JavaScript works out what stands in the brackets
// of `told?.( )` only when there is somebody to tell. So it is worked out on a line of its own, before.
check('what is told to whoever may listen is worked out before it is told', () => {
    const wrong: string[] = [];
    for (const path of sources(join(ROOT, 'src'))) {
        const text = readFileSync(path, 'utf8');
        if (!text.includes('?.(')) continue;
        const file = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true, path.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
        const visit = (node: ts.Node): void => {
            if (ts.isCallExpression(node) && node.questionDotToken) {
                const found = node.arguments.flatMap(worksOut);
                if (found.length > 0) wrong.push(`${relative(ROOT, path)}:${file.getLineAndCharacterOfPosition(node.getStart()).line + 1} ${found[0].slice(0, 50)}`);
            }
            ts.forEachChild(node, visit);
        };
        visit(file);
    }
    expect(wrong.length === 0, `inside ?.( ): ${wrong.join(' | ')}`);
});

// ─── The addresses an app may not take (shell/addresses.ts, docs/plans/app-places.md) ────────────────────────────────

/** The names the panel itself answers to: its places, and the former names that lead to one. */
function ownNames(): Set<string> {
    const names = new Set<string>();
    const walk = (path: string, look: (node: ts.Node) => void): void => {
        const file = ts.createSourceFile(path, source(path), ts.ScriptTarget.Latest, true, path.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
        const visit = (node: ts.Node): void => (look(node), ts.forEachChild(node, visit));
        visit(file);
    };
    const idOf = (item: ts.Node): string | undefined => {
        if (!ts.isObjectLiteralExpression(item)) return undefined;
        const id = item.properties.find((one) => one.name?.getText() === 'id');
        return id && ts.isPropertyAssignment(id) && ts.isStringLiteral(id.initializer) ? id.initializer.text : undefined;
    };
    walk('src/builtin.tsx', (node) => {
        if (!ts.isPropertyAssignment(node) || node.name.getText() !== 'sections' || !ts.isArrayLiteralExpression(node.initializer)) return;
        for (const item of node.initializer.elements) names.add(idOf(item) ?? `? ${item.getText().slice(0, 40)}`);
    });
    walk('src/shell/links.ts', (node) => {
        if (ts.isSwitchStatement(node) && node.expression.getText() === 'section') {
            for (const clause of node.caseBlock.clauses) if (ts.isCaseClause(clause) && ts.isStringLiteral(clause.expression)) names.add(clause.expression.text);
        }
        if (ts.isVariableDeclaration(node) && node.name.getText() === 'SECTION_ALIASES' && node.initializer && ts.isObjectLiteralExpression(node.initializer)) {
            for (const one of node.initializer.properties) names.add(one.name!.getText());
        }
    });
    return names;
}

// An app named its page `chat`, and the first of two pages of one name wins: it would have taken the chat's address.
check('every name the panel answers to is kept from the apps', () => {
    const own = ownNames();
    expect(own.has('chat') && own.has('projects') && own.has('brain'), `the names were not found: ${[...own].join(' ')}`);
    const missing = [...own].filter((name) => !RESERVED.has(name));
    expect(missing.length === 0, `not in RESERVED: ${missing.join(', ')}`);
    // The cube and the first steps open by an address without being a place.
    const stale = [...RESERVED].filter((name) => !own.has(name) && name !== 'cube' && name !== 'onboarding');
    expect(stale.length === 0, `in RESERVED and nowhere else: ${stale.join(', ')}`);
});

// ─── The theme's backdrop in a page of the computer inside the station's panel (`?own=`) ─────────────────────────────

// 27.11, the owner: the orbit moved for the station's questions and not for the computer's ear. It follows any ear of
// the home now; a hub's half of a Турбо's question is folded into the ear's trip; another station keeps its own scene.
check('the_orbit_follows_any_ear_of_the_home_and_folds_a_hub_s_half_into_the_ear_s_trip', () => {
    const request = (id: string, device: string, status: RequestView['status'], extra: Partial<RequestView> = {}): RequestView =>
        ({ id, device, status, kind: 'voice', mode: 'own', startedAt: '2026-11-27T12:00:00Z', steps: [], ...extra }) as RequestView;
    const feed = [
        request('hub-7', 'computer', 'active'),
        request('ear-1', 'computer', 'active', { thoughtIn: 'hub-7' }),
        request('bedroom-3', 'bedroom', 'active'),
        request('kitchen-2', 'kitchen', 'answered'),
    ];
    const home = tripOfHome(feed, { onComputer: false, station: 'kitchen', stations: ['kitchen', 'bedroom'] });
    expect(home.trip?.id === 'ear-1', `the computer's ear's trip: ${home.trip?.id}`);
    expect(!home.ofHome.some((entry) => entry.id === 'hub-7'), "the hub's half is folded");
    expect(!home.ofHome.some((entry) => entry.id === 'bedroom-3'), "another station's question is its own scene's");
    const ended = tripOfHome([request('ear-1', 'computer', 'answered'), request('kitchen-2', 'kitchen', 'answered')], {
        onComputer: false,
        station: 'kitchen',
        stations: ['kitchen'],
    });
    expect(ended.trip?.id === 'ear-1', 'nothing going: the last ended, whichever ear');
    const station = tripOfHome([request('kitchen-4', 'kitchen', 'active')], { onComputer: false, station: 'kitchen', stations: ['kitchen'] });
    expect(station.trip?.id === 'kitchen-4', "the station's own question, as before");
    // A hub that lists a computer among its devices: the computer's ear is still the home's, never another station.
    const listed = tripOfHome([request('ear-5', 'computer', 'active')], {
        onComputer: false,
        station: 'kitchen',
        stations: ['kitchen', 'computer'],
    });
    expect(listed.trip?.id === 'ear-5', "the computer's ear even where the hub lists a computer");
});

check('a_frame_skips_the_backdrop_only_when_the_page_around_paints_the_same', () => {
    const around = { backdrop: 'on', themeId: 'stars', theme: 'dark' };
    expect(paintedAround(around, 'stars', 'dark'), 'the same theme and mode around: a second layer of scenes in the frame');
    // «Примерить тему» in the workshop's frame: the station's panel does not know the draft and stands in Minimal.
    expect(!paintedAround({ themeId: 'minimal', theme: 'dark' }, 'preview-stars', 'dark'), 'a try-on is painted nowhere');
    expect(!paintedAround(around, 'preview-stars', 'dark'), 'another theme around is not this backdrop');
    expect(!paintedAround(around, 'stars', 'light'), 'another mode around is another backdrop');
    expect(!paintedAround({ themeId: 'stars', theme: 'dark' }, 'stars', 'dark'), 'the page around paints no backdrop');
    expect(!paintedAround(null, 'stars', 'dark'), 'a page of its own (no page around) draws its backdrop');
});

// ─── «Кто думает» of the first steps: do questions leave home behind the model on this computer ─────────────────────

const row = (id: string, title: string, cloud: boolean): ProviderView => ({
    id,
    preset: id,
    kind: 'openai',
    title,
    baseUrl: cloud ? null : 'http://127.0.0.1:11434/v1',
    options: {},
    key: { set: cloud },
    needsKey: cloud,
    editableUrl: !cloud,
    models: [],
    check: null,
    cloud,
    local: !cloud,
    firstWordDefaultS: 10,
});

function brain(choice: Partial<BrainView['choice']>, envCloud = true): Pick<BrainView, 'choice' | 'providers' | 'env'> {
    return {
        providers: [row('ollama', 'Ollama', false), row('lmstudio', 'LM Studio', false), row('claude', 'Claude', true)],
        choice: { fast: null, smart: null, effort: 'medium', ...choice },
        env: { provider: 'openai', title: 'OpenAI', models: { fast: 'gpt-fast', smart: 'gpt-smart' }, usable: true, cloud: envCloud },
    };
}

const LOCAL = { provider: 'ollama', model: 'llama3' };

check('the_gateways_cloud_backup_behind_a_model_on_this_computer_is_named', () => {
    // Default 6 of block 1: the model on this computer became the main one, the gateway set a cloud backup itself.
    const auto = brain({ fast: LOCAL, backup: { provider: 'claude', model: 'claude-haiku-5-5' }, backupBy: 'gateway' });
    const behind = awayBehind(auto);
    expect(behind?.backup && behind.title === 'Claude' && behind.model === 'claude-haiku-5-5', 'the cloud backup is not named');
    expect(awayBackup(auto)?.title === 'Claude', 'the path card does not see the cloud backup');
    // One a person chose earlier is a cloud all the same.
    const chosen = brain({ fast: LOCAL, backup: { provider: 'claude', model: 'claude-haiku-5-5' } });
    expect(awayBehind(chosen)?.backup, 'a person’s cloud backup is not named');
});

check('questions_stay_home_without_a_cloud_behind', () => {
    expect(awayBehind(brain({ fast: LOCAL })) === null, 'nothing behind: the questions stay home');
    // «Без запасной»: the gateway remembers the no and sets none.
    expect(awayBehind(brain({ fast: LOCAL, backup: null, backupBy: 'declined' })) === null, 'declined: home');
    expect(awayBehind(brain({ fast: LOCAL, backup: { provider: 'lmstudio', model: 'qwen' } })) === null, 'a backup at home');
    expect(awayBehind(brain({ fast: LOCAL, backup: { provider: 'gone', model: 'x' } })) === null, 'a removed row answers nobody');
});

check('the_env_model_as_the_backup_is_away_only_in_the_cloud', () => {
    expect(awayBehind(brain({ fast: LOCAL, backup: { provider: 'env', model: 'gpt-fast' } }, true))?.title === 'OpenAI', 'cloud .env');
    expect(awayBehind(brain({ fast: LOCAL, backup: { provider: 'env', model: 'gpt-fast' } }, false)) === null, '.env at home');
});

check('a_cloud_smart_model_takes_the_hard_questions_out_and_is_no_backup', () => {
    const view = brain({ fast: LOCAL, smart: { provider: 'claude', model: 'claude-sonnet-5' } });
    const behind = awayBehind(view);
    expect(behind && !behind.backup && behind.model === 'claude-sonnet-5', 'a cloud smart model is not named');
    // «Без запасной» would not keep these in: the step offers it for a backup only.
    expect(awayBackup(view) === null, 'a smart model counted as the backup');
    // Both in the cloud: the words name the smart one, and the cloud backup is still there to be dropped.
    const both = brain({ ...view.choice, backup: { provider: 'claude', model: 'claude-haiku-5-5' } });
    expect(!awayBehind(both)?.backup && awayBackup(both)?.model === 'claude-haiku-5-5', 'both in the cloud: the backup is lost');
});

check('opening_the_panel_never_looks_for_ollama_in_a_home_that_has_a_model', () => {
    // 25.12: the home answered by its own service at a local address, Ollama ran on the same Mac. The desk's showcase
    // opened, found Ollama and made it the home's model.
    const at = (provider: ProviderView, pressed: Path | null = null) => {
        const seen = brain({ fast: { provider: provider.id, model: 'my-model' } });
        const view = { ...seen, providers: [...seen.providers, provider] };
        const path = pathOf(provider);
        return { path, works: workingOf(path, view, null)?.id, looks: looksForLocal({ path, view, pressed, searched: false }) };
    };
    const checked = { at: '2026-12-25T10:00:00Z', ok: true, model: 'my-model' };
    const own = { ...row('p-own', 'Own', false), preset: 'custom-openai', check: checked };
    const turbo = { ...row('helper:h1', 'Turbo', false), preset: 'helper', check: checked };
    for (const provider of [own, turbo]) {
        const { path, works, looks } = at(provider);
        expect(!looks, `${provider.title}: the panel looks for another one by itself`);
        expect(path === 'local' && works === provider.id, `${provider.title}: the home's model is not seen as working`);
    }
    // Asleep for now, it is still the home's model.
    const asleep = { ...turbo, check: { ...checked, ok: false } };
    expect(!at(asleep).looks, 'a model that is asleep is changed for another');
    // The press on «Модель на компьютере» looks, in a new home and in one with a cloud model.
    const cloud = brain({ fast: { provider: 'claude', model: 'claude-haiku-5-5' } });
    for (const view of [brain({}), cloud]) {
        expect(looksForLocal({ path: 'local', view, pressed: 'local', searched: false }), 'a press looks');
        expect(!looksForLocal({ path: 'local', view, pressed: 'local', searched: true }), 'once');
    }
    // A Turbo's model that does not answer is not what «Модель на компьютере» stands for: the press still looks here.
    expect(workingOf('local', { ...cloud, providers: [...cloud.providers, turbo] }, null) === undefined, 'a spare Turbo is not taken');
});

// ─── Places on screen ────────────────────────────────────────────────────────────────────────────────────────────────

check('the_look_page_holds_the_language_the_desk_and_the_first_steps', () => {
    // The look once showed the themes alone: the language, «Лента ярлыков», «Пройти первые шаги» had no place. They are on
    // «Приложение» (docs/plans/settings-simple.md), the rare ones in its fold.
    const app = source('src/screens/set/app.tsx');
    for (const part of ['<ModePictures />', '<Backgrounds />', 'openLanguage', '<UpdatesPage />', '<ThemeRows />', '<ShortcutsRow />', '<FirstStepsRow />'])
        expect(app.includes(part), `«Приложение» has no ${part}`);
    expect(app.indexOf('<More ') > app.indexOf('<UpdatesPage />') && app.indexOf('<More ') < app.indexOf('<ThemeRows />'), 'the themes are in «Дополнительно»');
});

check('only_the_panels_own_sign_in_marks_a_field_as_this_sites_password', () => {
    const marked = sources(join(ROOT, 'src'))
        .filter((file) => readFileSync(file, 'utf8').includes('current-password'))
        .map((file) => relative(ROOT, file).split('\\').join('/'));
    // The speaker's panel password in «Помогать колонке» is another device's: a password manager must not offer this
    // computer's own there, nor save the speaker's in its place.
    const others = marked.filter((file) => file !== 'src/screens/auth.tsx');
    expect(others.length === 0, `fields marked current-password outside the sign-in: ${others.join(', ')}`);
    expect(marked.includes('src/screens/auth.tsx'), 'the sign-in no longer marks its password field');
});

// ─── What the rehearsal of the hand check found (block «Дом», 16.11) ────────────────────────────────────────────────

/** A function's text in a source file: from its line to the first closing brace at the line's start. */
function textOf(path: string, name: string): string {
    const found = new RegExp(`\\n(export )?(async )?function ${name}\\([^]*?\\n\\}`).exec(source(path))?.[0];
    expect(found, `${name} is not found in ${path}`);
    return found;
}

check('this_computer_stays_on_the_helpers_page_whatever_the_station_answers', () => {
    // In the station's window a 0.13.0 station answers the list with 404 and one away with an error: the page stopped
    // before «Этот компьютер», and «Подключить шлюз» was on no page of the window. Now «Устройства» (DevicesPage) keep
    // the row to this computer's own window whether the home is older, away or still read (one-interface-devices.md,
    // D7: the window «Этот компьютер» opens even before the home's list is read).
    const page = textOf('src/screens/devices.tsx', 'DevicesPage');
    expect(/if \(older \|\| !view\)[^]*?<ThisComputerRow \/>/.test(page), 'an older or silent station: «Устройства» show no «Этот компьютер»');
    expect(/openDevice\(THIS\)/.test(textOf('src/screens/devices.tsx', 'ThisComputerRow')), 'the row leads to the computer’s own window');
    expect(/id === THIS\) return <ThisWindow/.test(source('src/screens/device-window.tsx')), 'the window of this computer waits for the home’s list');
    // Its «Открыть пульт компьютера ↗» led from the station's window to the computer's /panel, which sends a helper
    // straight back to that window.
    const card = textOf('src/screens/desk-widgets.tsx', 'HelperCardWidget');
    expect(/!VIA/.test(card), 'the old computer card links the station window to itself');
});

check('the_brain_page_reads_again_on_the_gateways_news', () => {
    // The backup the gateway sets itself right after a choice showed up to 15 s later: «Мозг» read on a timer only.
    const tab = textOf('src/screens/brain.tsx', 'BrainTab');
    expect(/usePoll\(\{[^}]*version: panel\.version/.test(tab), '«Мозг» does not read on panel.version');
});

check('the_helpers_read_again_on_their_news_even_right_after_a_change', () => {
    // «Проверить сейчас» answered «не на связи», `helpers.up` came 0.7 s later and the read it asked for was skipped
    // as «read just now».
    const live = /useLive\([^]*?setVersion\(/.exec(source('src/app.tsx'))?.[0] ?? '';
    expect(live.includes('noteHelpersNews(name)'), 'the live channel does not mark the helpers stale before setVersion');
    const note = textOf('src/helpers.ts', 'noteHelpersNews');
    for (const name of ['helpers.up', 'helpers.down', 'helpers.changed']) {
        expect(note.includes(`'${name}'`), `${name} is not news of the helpers`);
    }
});

check('keep_awake_shows_only_while_this_computer_helps_someone', () => {
    // «Помогаю — <колонка> · работает сама» stood above «Не давать компьютеру спать» (its words are about a speaker
    // that leans on the computer).
    expect(!helpsSomeone([], 0), 'a lone computer helps nobody');
    expect(!helpsSomeone([{ placement: 'station' }], 0), 'a speaker that works alone leans on nobody');
    expect(helpsSomeone([{ placement: 'station' }, { placement: 'stationServer' }], 0), 'a speaker it helps');
    expect(helpsSomeone([], 1), 'a gateway connected by a key');
    // The window «Этот компьютер» of a second computer (one-interface-devices.md, D7) is a Turbo's: it helps its home by
    // being there, so the switch stands there, read and set at the computer's own gateway past the pass.
    expect(/useKeepAwake\(true\)/.test(textOf('src/screens/device-this.tsx', 'ThisWindow')), '«Этот компьютер» reads keep-awake at the hub');
});

// ─── The Turbo of a computer centre over the link (stage 7 of home-setup-flow) ───────────────────────────────────────

check('a_turbo_of_a_centre_over_the_link_is_a_helper_whose_window_goes_there_while_the_link_is_up', () => {
    const health = (placement: Partial<PlacementHealth>) =>
        ({ status: 'ok', placement: { role: 'pc', placement: 'pc', peerApi: 2, ...placement } }) as Parameters<typeof roleOf>[0];
    const centre = { key: 'link:0123456789ab', name: 'Дача', online: true };
    const role = roleOf(health({ centre }));
    expect(role.role === 'helper' && role.centre?.key === centre.key && !role.station, 'a helper with the centre, no speaker');
    expect(homeWindowKey(role) === centre.key, 'its window goes to the centre');
    // The link down: still the home's Turbo, but its window waits — no copies there; its own desk stays meanwhile.
    const away = roleOf(health({ centre: { ...centre, online: false } }));
    expect(away.role === 'helper' && homeWindowKey(away) === undefined, 'no window to an absent centre');
    // A speaker with its own gateway placed here comes first; a computer alone stays a gateway with no window.
    const speaker = { key: 'h:kitchen', device: 'd1', placement: 'station' as const, address: '192.168.1.30', reachable: false };
    expect(homeWindowKey(roleOf(health({ centre, station: speaker, stations: [speaker] }), 'd1')) === 'h:kitchen', 'the speaker first');
    const alone = roleOf(health({}));
    expect(alone.role === 'gateway' && homeWindowKey(alone) === undefined, 'a lone computer');
    // The window stays while the computer keeps that centre: the check of the app reads `placement.centre` too.
    expect(/placement\.centre\?\.key === VIA/.test(source('src/app.tsx')), 'the window of the centre leaves on its own');
});

// ─── «Где я»: device tabs in the top bar (owner's decision 16.11, point 2) ───────────────────────────────────────────

check('the_home_bar_knows_which_device_this_is_and_each_device_has_its_own_tabs', () => {
    const kitchen: HomeDevice = { id: 'station:d1', kind: 'station', name: 'Кухня', roles: ['centre'], hears: true, state: 'online', copy: false, itself: true, gatewayId: 'g-st', device: 'd1' };
    const bedroom: HomeDevice = { id: 'station:d2', kind: 'station', name: 'Спальня', roles: [], hears: true, state: 'reconnecting', copy: false, device: 'd2' };
    const mac: HomeDevice = { id: 'turbo:mac', kind: 'computer', name: 'Кабинет', roles: ['turbo'], hears: true, state: 'asleep', copy: false, gatewayId: 'g-mac', order: 1 };
    const server: HomeDevice = { id: 'turbo:srv', kind: 'server', name: 'Сервер', roles: ['turbo'], hears: false, state: 'offline', copy: false, order: 2 };
    const home: HomeDevices = { home: { name: 'Дом' }, centre: kitchen.id, devices: [kitchen, bedroom, mac, server] };
    // In the computer's window the home's panel comes through the pass: «this» is the computer, by its gateway's id,
    // never the centre that answered; before its own /health is read — none.
    expect(thisDeviceOf(home, 'g-mac', true)?.id === 'turbo:mac', 'the computer finds itself');
    expect(thisDeviceOf(home, null, true) === undefined, 'nothing until its own id is read');
    // Opened at the centre itself (the app's window on a computer that is the centre): the one that answered; in a
    // phone's browser no device is «this».
    expect(thisDeviceOf(home, 'g-st', false, true)?.id === kitchen.id && thisDeviceOf(home, undefined, false, true)?.id === kitchen.id, 'the centre');
    expect(thisDeviceOf(home, 'g-st', false, false) === undefined, 'a phone is none of them');
    // The app's window on the Турбо computer itself (local, no pass): the list comes from the centre, its row first and
    // «itself» — the computer is still found by its own gateway's id, not the centre.
    expect(thisDeviceOf(home, 'g-mac', false, true)?.id === 'turbo:mac', 'the Турбо finds itself in its own window');
    // The tabs of a device page by its roles (the canvas 17.11).
    expect(viewsOf(kitchen, false).join() === 'overview,room,device', 'a centre speaker');
    expect(viewsOf(bedroom, false).join() === 'overview,room', 'a speaker that only hears');
    expect(viewsOf(mac, true).join() === 'overview,computer,homes,device', 'this computer');
    expect(viewsOf(mac, false).join() === 'overview,device', 'another computer: its own things are read at it');
    expect(viewsOf(server, false).join() === 'overview,device', 'a server');
    // The dots: online green, reconnecting yellow, asleep and offline grey.
    expect(dotOf(kitchen) === 'ok' && dotOf(bedroom) === 'warn' && dotOf(mac) === 'off' && dotOf(server) === 'off', 'the dots');
});

check('a_package_names_the_device_of_the_home_it_will_run_on', () => {
    const kitchen: HomeDevice = { id: 'station:d1', kind: 'station', name: 'Кухня', roles: ['centre'], hears: true, state: 'online', copy: false };
    const mac: HomeDevice = { id: 'turbo:mac', kind: 'computer', name: 'Кабинет', roles: ['turbo'], hears: true, state: 'asleep', copy: false };
    const both: HomeDevices = { home: { name: 'Дом' }, centre: kitchen.id, devices: [kitchen, mac] };
    expect(placeDevice('gateway', both).device?.id === kitchen.id, 'a plugin runs at the centre');
    expect(placeDevice('computer', both).device?.id === mac.id, 'an app for a computer runs on the Турбо');
    expect(placeDevice('station', both).device?.id === kitchen.id, 'an app for a speaker runs on the centre speaker');
    expect(placeDevice('network', both).network === true, 'a service out there');
    const alone: HomeDevices = { ...both, devices: [kitchen] };
    expect(placeDevice('computer', alone).missing === 'computer', 'no computer: so said');
    const pc: HomeDevice = { ...mac, id: 'gateway:g', roles: ['centre', 'turbo'] };
    const mic: HomeDevices = { home: { name: 'Дом' }, centre: pc.id, devices: [pc] };
    expect(placeDevice('computer', mic).device?.id === pc.id && placeDevice('station', mic).missing === 'station', 'a computer alone');
});

check('no_device_tabs_and_no_frame_by_role_remain', () => {
    const files = sources(join(ROOT, 'src')).map((path) => [relative(ROOT, path), readFileSync(path, 'utf8')] as const);
    for (const [path, text] of files) {
        expect(!/\bDeviceTabs\b|\bwhereAmI\b|\bapplyRole\b/.test(text), `${path}: the device tabs are gone (one panel)`);
    }
    expect(!/data-role='helper'/.test(source('src/ui/desk.css')), 'no dark frame for the Турбо panel');
});

// ─── «Если Турбо уснёт»: what stands in for its hearing and voice (owner's decision 16.11, point 3) ────────────────

check('when_the_turbo_sleeps_the_gateways_own_chain_stands_in', () => {
    const base = { station: true, mode: 'gateway' as const, away: 'any' as const, cloudEar: false, cloudVoice: false };
    // A speaker in «Алиса + ваш ИИ» without clouds: Yandex hears, Alice speaks, the mode stays.
    expect(fallOf('hearing', base).by === 'yandex' && !fallOf('hearing', base).modeFalls, 'Yandex hears in «Алиса + ваш ИИ»');
    // Clouds on keys that the regulator lets out stand in first; kept in («Только дома») they do not.
    const clouds = { ...base, cloudEar: true, cloudVoice: true };
    expect(fallOf('voice', clouds).by === 'cloud', 'the cloud voice on a key');
    expect(fallOf('hearing', { ...clouds, away: 'home' }).by === 'yandex', '«Только дома» keeps the cloud in');
    // «Ваш ИИ» holds only with both clouds; else the gateway falls back to «Алиса + ваш ИИ» itself.
    expect(fallOf('hearing', { ...base, mode: 'own' }).modeFalls, '«Ваш ИИ» falls without clouds');
    expect(!fallOf('voice', { ...clouds, mode: 'own' }).modeFalls, '«Ваш ИИ» holds on both clouds');
    expect(fallOf('voice', { ...base, mode: 'own', cloudEar: true }).modeFalls, 'one cloud is not enough');
    // A computer has no Yandex: nobody hears; in «Микрофон» the answer is shown as text.
    expect(fallOf('hearing', { ...base, station: false }).by === 'none', 'nobody hears on a computer without clouds');
    expect(fallOf('voice', { ...base, station: false, computer: true }).by === 'text', '«Микрофон» shows the answer as text');
});

check('the_scene_shows_the_turbo_that_works_and_the_built_in_one_on_a_lone_computer', () => {
    const helper = (id: string, more: Partial<HelperView> = {}): HelperView => ({
        id, name: id, kind: 'home', enabled: true, without: [], state: 'up', allowed: true,
        abilities: [{ id: 'model', ready: true }, { id: 'hearing', ready: true }, { id: 'voice', ready: true }], ...more,
    });
    const row = (ability: 'model' | 'hearing' | 'voice', by: 'helper' | 'here' | 'yandex', id?: string) => ({ ability, by, helper: id, first: true });
    // Two Турбо: the scene shows the one giving now, not merely the first listed.
    const two: HelpersView = { helpers: [helper('a', { state: 'down' }), helper('b')], now: [row('model', 'helper', 'b'), row('hearing', 'helper', 'b')], away: 'any' };
    const shown = turboOf(two);
    expect(shown?.helper.id === 'b' && shown.up && !shown.builtin && shown.gives.join() === 'model,hearing', 'the giving Турбо');
    // None gives now (all asleep): the first enabled, shown asleep.
    const asleep = turboOf({ ...two, now: [row('hearing', 'yandex')] });
    expect(asleep?.helper.id === 'a' && !asleep.up, 'the first one, asleep');
    // A lone computer: its built-in Турбо, while it gives hearing, the model or the voice; nothing else — no Турбо.
    const own: HelpersView = { helpers: [helper('self', { builtin: true, state: 'self' })], now: [row('model', 'helper', 'self')], away: 'home' };
    expect(turboOf(own)?.builtin === true, 'the built-in Турбо');
    expect(turboOf({ ...own, now: [row('model', 'here')] }) === undefined, 'no Турбо when it gives nothing');
    // The line under the scene: only for a Турбо online; the backup thinks, Yandex hears, Alice speaks.
    const input = { station: true, mode: 'gateway' as const, away: 'any' as const, cloudEar: false, cloudVoice: false, backup: true };
    const line = fallLine({ ...shown!, gives: ['model', 'hearing', 'voice'] }, input);
    expect(line?.items.map((item) => `${item.ability}:${item.by}`).join() === 'model:backup,hearing:yandex,voice:yandex', 'the line names each stand-in');
    expect(fallLine(asleep, input) === null && fallLine(turboOf(own), input) === null, 'no line for a sleeping or built-in Турбо');
    expect(fallLine({ ...shown!, gives: ['model'] }, { ...input, backup: false })?.items[0].by === 'alice', 'no backup: Alice thinks on a speaker');
});

// ─── «Запасная»: «пусть выберет шлюз» and «не нужна» are two answers (owner's decision 18) ──────────────────────────

check('the_backup_tells_let_the_gateway_choose_from_not_needed', () => {
    const choice = (more: Partial<BrainView['choice']>): BrainView['choice'] => ({ fast: null, smart: null, effort: 'medium', ...more });
    const pick = { provider: 'claude', model: 'claude-haiku-5-5' };
    // Nothing chosen, nothing declined: the gateway may choose — the list stands on «пусть выберет шлюз», sent as 'auto'.
    expect(backupShown(choice({ autoBackup: true })) === '', 'not chosen reads as «пусть выберет шлюз»');
    expect(backupOf('', true) === 'auto', '«пусть выберет шлюз» hands the choice back to the gateway');
    // «не нужна» is its own answer: shown as such, sent as null (the gateway remembers the refusal).
    expect(backupShown(choice({ autoBackup: true, backupBy: 'declined' })) === NO_BACKUP, 'a refusal reads as «не нужна»');
    expect(backupOf(NO_BACKUP, true) === null, '«не нужна» is a refusal');
    // The gateway's own pick stands on «пусть выберет шлюз», which names the model: picking that item chooses anew,
    // picking the model in its provider's group makes it the person's.
    const gateways = choice({ autoBackup: true, backup: pick, backupBy: 'gateway' });
    expect(backupShown(gateways) === '', 'the gateway’s own pick reads as «пусть выберет шлюз»');
    expect(blankBackups(gateways)[0].model === pick.model, '«пусть выберет шлюз» names the model it chose');
    // A person's model is that model.
    expect(backupShown(choice({ autoBackup: true, backup: pick })) === pickValue(pick), 'a person’s model');
    const back = backupOf(pickValue(pick), true);
    expect(back !== null && back !== 'auto' && back.provider === pick.provider && back.model === pick.model, 'the model back');
    // Which word goes with which value: the empty item hands the choice to the gateway, NO_BACKUP refuses.
    const blanks = blankBackups(choice({ autoBackup: true }));
    expect(
        blanks.length === 2 && blanks[0].value === '' && blanks[0].word === 'optGatewayChooses' && blanks[1].value === NO_BACKUP,
        '«пусть выберет шлюз» is the empty item',
    );
    expect(blanks[1].word === 'optNotNeeded' && !blanks[0].model, '«не нужна» is NO_BACKUP, and nothing chosen names no model');
    for (const blank of blanks) {
        const sent = backupOf(blank.value, true);
        expect(blank.word === 'optGatewayChooses' ? sent === 'auto' : sent === null, `${blank.word} sends what it says`);
    }
    // A gateway without the block (0.13.0, 0.14.0 — the station's window) knows only «не нужна»: never 'auto'.
    const older = blankBackups(choice({ backupBy: 'declined' }));
    expect(older.length === 1 && older[0].word === 'optNotNeeded' && older[0].value === '', 'one «не нужна» there');
    expect(backupShown(choice({ backupBy: 'declined' })) === '' && backupOf('', false) === null, 'and it sends null');
    expect(backupShown(choice({ backup: pick })) === pickValue(pick), 'its backup is a model as before');
    // «Пусть выберет шлюз» beside a cloud main model sets nothing: the page says so (no line beside a helper's model,
    // a model chosen, «не нужна», or a gateway without the block).
    expect(backupIdle(choice({ autoBackup: true }), false), 'a cloud main model: «Сейчас запасной нет…»');
    expect(!backupIdle(choice({ autoBackup: true }), true), 'a helper’s main model: the gateway sets one');
    expect(!backupIdle(choice({ autoBackup: true, backup: pick, backupBy: 'gateway' }), false), 'one is set');
    expect(!backupIdle(choice({ autoBackup: true, backupBy: 'declined' }), false), '«не нужна» says it itself');
    expect(!backupIdle(choice({}), false), 'a gateway without the block');
    const brain = source('src/screens/brain.tsx');
    expect(/blankBackups\(choice\)\.map/.test(brain), '«Запасная» takes its items without a model from blankBackups');
    expect(/backupIdle\(/.test(brain) && /tr\.brain\.backupGatewayIdle/.test(brain), 'the idle line is on the page');
});

check('a_widget_landed_under_its_package_main_goes_to_the_tile_the_desk_draws', () => {
    // Item 47: «На стол» by voice and by its button put `package.<id>.main`; the app's card on the desk is `.card.main`.
    const layout = { v: 1 as const, hidden: [], added: ['package.neon-snake.tile', 'package.btc.main'], places: { 'package.btc.main': { x: 10, y: 20 } }, order: [], fresh: { 'package.btc.main': 1 } };
    const widgets = [{ key: 'package.neon-snake.tile' }, { key: 'package.btc.card.main' }];
    const fixed = repairedLayout(layout, widgets);
    expect(fixed !== null, 'repaired');
    expect(fixed.added.join() === 'package.neon-snake.tile,package.btc.card.main', `added: ${fixed.added.join()}`);
    expect(fixed.places['package.btc.card.main']?.x === 10 && !fixed.places['package.btc.main'], 'its place goes with it');
    expect(fixed.fresh?.['package.btc.card.main'] === 1, 'still «новый»');
    expect(repairedLayout(fixed, widgets) === null, 'nothing more to repair');
    // Its real tile placed already (from «Добавить виджет»): the stray key is left, the real one not doubled.
    const both = { ...layout, added: ['package.btc.main', 'package.btc.card.main'] };
    expect(repairedLayout(both, widgets) === null, 'the real tile is already there');
    // A package whose tile really is `main` is left as it is.
    expect(repairedLayout(layout, [{ key: 'package.btc.main' }]) === null, 'a real main stays');
});

// Group Б of the owner's bug list of 19.11 (widgets jumped when one was put on the desk or taken off, one hid under
// another) and the owner's asks of 20.12: the desk is a grid of cells now (docs/plans/desk-widgets.md, stage 2), and
// nothing moves by itself. screens/desk-cells.test.ts tests the same functions with `node --test`.
check('a_widget_put_on_the_grid_or_taken_off_moves_no_other', () => {
    const items: GridItem[] = [
        { key: 'core.hub', size: 'large', sizes: ['large'] },
        { key: 'btc', size: 'wide', sizes: SIZES },
        { key: 'notes', size: 'small', sizes: SIZES },
    ];
    const first = settle(items, {}, 12).cells;
    expect(first['core.hub'].col === 0 && first['core.hub'].row === 0, `the hub first: ${JSON.stringify(first['core.hub'])}`);
    // A new one: the others stay where they were.
    const next = settle([...items, { key: 'snake', size: 'small', sizes: ['small', 'wide', 'large'] }], first, 12);
    expect(Object.keys(next.moved).join() === 'snake', `only the new one is written: ${Object.keys(next.moved).join()}`);
    // One taken off: a hole, and no one moves into it.
    const { btc: _gone, ...rest } = next.cells;
    const after = settle(items.filter((item) => item.key !== 'btc'), rest, 12);
    expect(Object.keys(after.moved).length === 0, 'the hole stays');
});

check('the_dashed_tile_s_cells_are_where_the_made_widget_lands', () => {
    // The owner's ask 4 of 20.12: «+» jumped, and a widget being made showed in one place and landed in another.
    const kept: Cells = { 'core.hub': { col: 0, row: 0, size: 'large' }, a: { col: 4, row: 0, size: 'small' } };
    const spot = firstFree(kept, 'wide', 12);
    const landed = settle([{ key: 'made', size: 'wide', sizes: SIZES, want: spot }], kept, 12).cells.made;
    expect(landed.col === spot.col && landed.row === spot.row, `lands in the tile's cells: ${JSON.stringify(landed)}`);
    const grid = source('src/screens/desk-grid.tsx');
    expect(/draftSpots\.set\(desk/.test(grid) && /isFresh\(layout, widget\.key\) \? landing/.test(grid), 'the grid keeps the tile\'s cells for the landing');
    expect(/class="desk-grid-tools"/.test(grid) && /onClick=\{onAdd\}/.test(grid), '«+» stands in the top line');
});

check('a_widget_written_over_another_goes_to_free_cells', () => {
    // Two windows wrote the desk at once: the earlier in reading order stays, the other goes to the nearest free cells.
    const { cells, moved } = settle(
        [
            { key: 'a', size: 'wide', sizes: SIZES },
            { key: 'b', size: 'small', sizes: SIZES },
        ],
        { a: { col: 0, row: 0, size: 'wide' }, b: { col: 2, row: 0, size: 'small' } },
        12,
    );
    expect(!moved.a && !!moved.b && fits({ a: cells.a }, cells.b, 12), `apart: ${JSON.stringify(cells)}`);
});

check('an_old_desk_is_put_on_the_grid_in_its_reading_order', () => {
    const cells = convert(
        [
            { key: 'right', place: { x: 340, y: -260, h: 180 }, sizes: SIZES, size: 'small' },
            { key: 'core.hub', sizes: ['large'], size: 'large', first: true },
            { key: 'left', place: { x: -640, y: -250, w: 420, h: 420 }, sizes: SIZES, size: 'small' },
        ],
        12,
    );
    expect(cells['core.hub'].col === 0 && cells['core.hub'].row === 0, 'the hub at the top left');
    expect(cellOrder(cells).join() === 'core.hub,right,left', `in the reading order of the old places: ${cellOrder(cells).join()}`);
    expect(cells.left.size === 'large' && cells.right.size === 'wide', `sizes from how they were drawn: ${JSON.stringify(cells)}`);
    const store = source('src/shell/widgets.ts');
    expect(/cells\?: Record<string, DeskCell>/.test(store) && /grid\?: 1/.test(store) && /v: 1;/.test(store), 'still v: 1, with the new fields');
    expect(/grid \? \{ kind: 'grid' \}/.test(store), 'one desk.change with why grid');
});

check('a_narrow_window_shows_the_order_and_a_size_takes_only_free_cells', () => {
    const cells: Cells = { 'core.hub': { col: 0, row: 0, size: 'large' }, a: { col: 10, row: 0, size: 'small' } };
    expect(rightOf(cells) === 12, 'the layout is 12 columns wide');
    const shown = flowed(cells, 6);
    expect(shown.a.col === 4 && shown.a.row === 0, `in reading order in 6 columns: ${JSON.stringify(shown.a)}`);
    expect(resized(cells, 'core.hub', 'wide', 12)?.size === 'wide' && resized(cells, 'a', 'wide', 12) === null, 'a size only where it fits');
});

check('a_widget_put_on_the_desk_by_voice_past_the_fitting_lands_on_the_desk', () => {
    // Check 19.11: «да» to «Готово. На стол или примерить?» installed the app on the gateway, which said «На столе.», but
    // the desk is the panel's — no tile sat there.
    const widgets = [{ key: 'package.hiphop.card.main' }, { key: 'package.btc.card.main' }, { key: 'core.memory' }];
    const layout = { added: ['package.btc.card.main'], hidden: [] as string[] };
    const keys = landingsOf(['hiphop', 'btc'], layout, widgets);
    expect(keys.join() === 'package.hiphop.card.main', `lands the one not there: ${keys.join()}`);
    // Taken off the desk by the person: it stays off.
    expect(landingsOf(['hiphop'], { added: [], hidden: ['package.hiphop.card.main'] }, widgets).length === 0, 'taken off — not back');
    // Landed by the fitting under `main` (repairedLayout moves it): not landed twice.
    expect(landingsOf(['hiphop'], { added: ['package.hiphop.main'], hidden: [] }, widgets).length === 0, 'landed already under main');
    // The app's part not loaded yet: wait for the tile, no key the desk does not know.
    expect(landingsOf(['fresh'], { added: [], hidden: [] }, widgets).length === 0, 'no tile yet — nothing');
    const desk = source('src/screens/desk.tsx');
    expect(/landingsOf\(drafts\.installed/.test(desk) && /actions\.land\(key\)/.test(desk), 'the desk lands them');
});

check('a_card_s_kind_is_known_by_its_parts', () => {
    expect(kindOfParts(['big', 'cap']) === 'number', 'big: a number');
    expect(kindOfParts(['series', 'big']) === 'number', 'big wins over a chart');
    expect(kindOfParts(['series']) === 'chart' && kindOfParts(['line', 'cap']) === 'chart' && kindOfParts(['bars']) === 'chart', 'series, line, bars: a chart');
    expect(kindOfParts(['rows']) === 'list' && kindOfParts(['items']) === 'list' && kindOfParts(['feed', 'cap']) === 'list', 'rows, items, feed: a list');
    expect(kindOfParts(['picture']) === 'other' && kindOfParts([]) === 'other', 'anything else: other');
});

check('rearrange_sorts_by_kind_and_keeps_the_person_s_order_within_each', () => {
    const kinds: Record<string, WidgetKind> = { a: 'list', b: 'number', c: 'other', d: 'chart', e: 'number', f: 'list' };
    const sorted = orderByKind(['a', 'b', 'c', 'd', 'e', 'f'], (key) => kinds[key]);
    expect(sorted.join() === 'b,e,d,a,f,c', `numbers, charts, lists, others: ${sorted.join()}`);
    // The person's order: top to bottom, left to right within 24 points.
    const read = readingOrder([
        { key: 'right', x: 20, y: 0 },
        { key: 'left', x: -660, y: 20 },
        { key: 'lower', x: -320, y: 30 },
        { key: 'bottom', x: -660, y: 300 },
    ]);
    expect(read.join() === 'left,right,lower,bottom', `reading order: ${read.join()}`);
});

check('a_widget_made_in_a_project_lands_on_that_project_s_desk', () => {
    expect(deskKeyOf('gateway', 't-1') === 'project:t-1' && deskKeyOf('gateway') === 'gateway' && deskKeyOf('helper', 't-1') === 'helper', 'desk keys');
    const drafts = [
        { id: 'cafe', project: 't-1' },
        { id: 'btc', project: null },
    ];
    expect(deskOfDraft(drafts[0], 'gateway') === 'project:t-1' && deskOfDraft(drafts[1], 'gateway') === 'gateway', 'a project draft goes to its desk');
    expect(deskOfDraft(drafts[0], 'helper') === 'helper', 'the helper has no project desks');
    const widgets = [{ key: 'package.cafe.card.main' }, { key: 'package.btc.card.main' }];
    const of = (desk: string) => drafts.filter((draft) => deskOfDraft(draft, 'gateway') === desk).map((draft) => draft.id);
    const empty = { added: [] as string[], hidden: [] as string[] };
    expect(landingsOf(of('project:t-1'), empty, widgets).join() === 'package.cafe.card.main', 'the project desk lands only its own');
    expect(landingsOf(of('gateway'), empty, widgets).join() === 'package.btc.card.main', 'the personal desk never lands a project draft');
    const desk = source('src/screens/desk.tsx');
    expect(/useDeskDrafts\(desk, role\)/.test(desk), 'the desk reads only its own drafts');
});

// ─── Stage 4 of docs/plans/widgets-apps.md: MCP connections for apps, who sees a widget, agents' cards on the desk ─────

check('an_agent_s_card_is_pinned_under_pinned_dot_its_id_on_the_desk_of_the_chat', () => {
    expect(pinnedKey('c-1a2b') === 'pinned.c-1a2b' && PINNED === 'pinned.', 'the key of a pinned card');
    expect(pinnedIdOf('pinned.c-1a2b') === 'c-1a2b', 'its id back from the key');
    for (const key of ['pinned.', 'pinned.a.b', 'pinned.a/b', 'package.cafe.card.main', 'core.works', 'pinnedc-1'])
        expect(pinnedIdOf(key) === null, `not a pinned card: ${key}`);
    const layout = { v: 1 as const, hidden: ['core.news'], added: ['package.cafe.card.main', 'pinned.c-1', 'pinned.c-2', 'pinned.c-1', 'pinned.'], places: {}, order: [] };
    expect(pinnedIdsOf(layout).join() === 'c-1,c-2', `the pinned cards of a desk, each once: ${pinnedIdsOf(layout).join()}`);
    // In a project's chat on that project's desk, else on the person's own (the hub's).
    expect(pinDeskOf('t-1') === 'project:t-1', "a project chat's card goes on the project's desk");
    expect(pinDeskOf() === 'gateway' && pinDeskOf(null) === 'gateway' && pinDeskOf('') === 'gateway', 'the main chat pins on the person\'s desk');
    // The agent's line: its work system's title, else its id in words.
    expect(agentNameOf('claude-code', new Map()) === 'Claude Code' && agentNameOf('bb', new Map()) === 'bb', 'the id in words');
    expect(agentNameOf('hermes', new Map([['hermes', 'Агент']])) === 'Агент', 'the title the panel knows');
    expect(agentNameOf('agent-9d9a74338f5c', new Map()) === 'Agent', 'a random tail is not a name');
});

check('a_pinned_card_taken_off_or_gone_leaves_nothing_in_the_layout', () => {
    const key = 'pinned.c-1';
    const layout = {
        v: 1 as const,
        hidden: [],
        added: ['package.cafe.card.main', key],
        places: { [key]: { x: 10, y: 20 }, 'package.cafe.card.main': { x: 0, y: 0 } },
        order: [key, 'package.cafe.card.main'],
        fresh: { [key]: Date.now() },
    };
    const after = withoutKey(layout, key);
    expect(!after.added.includes(key) && !after.hidden.includes(key) && !after.order.includes(key), 'not put, not hidden, not ordered');
    expect(!(key in after.places) && after.places['package.cafe.card.main'] !== undefined, 'its place is free, the others keep theirs');
    expect(after.fresh === undefined, 'no «новый» mark left');
    expect(withoutKey(after, key) === after, 'a layout without it is the same layout: no write');
    const desk = source('src/screens/desk.tsx');
    expect(/usePinnedWidgets\(desk, layout, layoutActions\)/.test(desk), 'the desk draws the pinned cards of its layout');
    const pinned = source('src/screens/pinned-card.tsx');
    expect(/actions\.forget\(key\)/.test(pinned) && /api\.removeDeskCard\(id\)/.test(pinned), '«Убрать со стола» takes it off and deletes it');
    expect(/status === 404 \? \{ state: 'gone' \}/.test(pinned) && /status === 403 \? \{ state: 'refused' \}/.test(pinned), '404 frees the place, 403 draws nothing');
    expect(/name === 'desk\.card'/.test(pinned) && /notePinnedCard\(name, subject\)/.test(source('src/app.tsx')), 'the live `desk.card` reads it again');
    const chat = source('src/screens/chat.tsx');
    expect(/pinToDesk\(/.test(chat) && !/PinToDesk/.test(chat), '«Поставить на стол» of an agent\'s card is in its work\'s «⋯»');
});

// ─── A work in the chat: one card (the stage's hand check of 11.12, findings 6, 8, 9 and 15) ───────────────────────────

/** Whether the kit draws anything of a card's parts: in the checks, whether it holds any part the kit knows. */
const drawnParts = (parts: Parameters<typeof partsOf>[0]): boolean => partsOf(parts).length > 0;

/** A work's line in the chat with the hub's card of it, as the gateway sends them. */
function workLine(card: Partial<ClientCardView> & Pick<ClientCardView, 'state' | 'card'>, line: Partial<WorkCardView> = {}): WorkCardView {
    const item: ClientCardView = { id: 'work:w1', from: { kind: 'work', id: 'w1', system: 'claude-code' }, title: 'Билеты в Казань', updatedAt: 0, ...card };
    return { kind: 'work', work: 'w1', title: 'Билеты в Казань', then: 'working', folded: false, card: item, ...line };
}

const answer = (text: string, given: string) => ({ text, tap: 'answer', with: { answer: given } });
/** The hub's answers of an app made and ready (`question_parts`, `Kind::Ready`). */
const READY = { cap: 'Виджет «Погода» готов.', buttons: [answer('На стол', 'yes'), answer('Примерить', 'fit'), answer('Не сейчас', 'no')] };
const DRAFT = { id: 'd1', stage: 'ready', face: 'widget', nonce: 1, fields: [] };

check('a_message_in_the_chat_has_one_more_and_a_going_work_one_round_stop', () => {
    // docs/plans/chat-look.md, D3 (the owner, 11.12): one «⋯» per message at its meta; «Весь ответ» stays away, since
    // «Открыть работу» is in that «⋯»; the hub's stop of a going work is the round one at the row's end.
    const done = workLookOf(
        workLine({ state: 'done', card: { rows: [{ text: 'Нашёл три рейса.' }], buttons: [{ text: 'Открыть в Claude Code', tap: 'open' }, { text: 'Весь ответ', tap: 'panel' }] } }),
        'Готово: Билеты в Казань.',
        drawnParts,
    );
    expect(done.body?.texts.join() === 'Нашёл три рейса.' && done.head.stop === null, 'a done work: its words, no stop');
    expect(done.head.verbs.map((verb) => verb.text).join('|') === 'Открыть в Claude Code', 'no «Весь ответ»: «⋯» opens the work');
    const chat = source('src/screens/chat.tsx');
    expect(!/function WorkMore|k-chat-card-foot|moreCard|moreWork/.test(chat), 'no «⋯» of a work or of a card apart from the message\'s');
    expect((chat.match(/<MoreMenu /g) ?? []).length === 1, 'one menu of «⋯» in the chat');
    expect(!/k-link-button/.test(chat), 'no «Весь ответ» under the card');
    const going = workLookOf(workLine({ state: 'going', card: { cap: 'Ищу рейсы', buttons: [{ text: 'Остановить', tap: 'stop' }] } }), '', drawnParts);
    expect(going.body === null && going.head.verbs.length === 0 && typeof going.head.stop === 'object' && going.head.stop?.tap === 'stop', 'a going work: its stop is the round one, not a word');
    const bare = workLookOf(workLine({ state: 'queued', card: {} }), '', drawnParts);
    expect(bare.head.stop === 'work', 'a going work with no stop from the hub is stopped as a work');
});

check('a_work_in_the_chat_has_one_row_where_it_was_handed', () => {
    // Finding 8 and D2: one row whatever the work does, with the hub's words as sent; once per work, on its first line.
    const handed = workLookOf(
        workLine({ state: 'going', card: { cap: 'Ищу рейсы', progress: { value: 0.5 }, buttons: [{ text: 'Ответить быстро', tap: 'fast' }, { text: 'Отменить', tap: 'cancel' }] } }),
        'Передаю Claude Code.',
        drawnParts,
    );
    const followed = workLookOf(
        workLine({ state: 'going', card: { cap: 'Ищу рейсы', progress: { value: 0.5 }, buttons: [{ text: 'Остановить', tap: 'stop' }] } }),
        'Передаю Claude Code.',
        drawnParts,
    );
    expect(JSON.stringify({ ...handed.head, verbs: [], stop: null }) === JSON.stringify({ ...followed.head, verbs: [], stop: null }), 'the same row: the title, the step, its mark, the bar');
    expect(handed.head.title === 'Билеты в Казань' && 'step' in handed.head.says && handed.head.says.step === 'Ищу рейсы' && handed.head.tone === 'run' && handed.head.progress === 0.5, 'the hub\'s step with the going mark');
    expect(handed.head.verbs.map((verb) => verb.text).join('|') === 'Ответить быстро', 'a hand-over: «Ответить быстро» as a word, «Отменить» as the stop');
    expect(typeof handed.head.stop === 'object' && handed.head.stop?.tap === 'cancel', 'under a fresh hand-over the round stop takes it back (`cancel`)');
    expect(followed.head.verbs.length === 0 && typeof followed.head.stop === 'object' && followed.head.stop?.tap === 'stop', 'a follow-up: the round stop is its «Остановить»');
    expect(handed.body === null && followed.body === null && JSON.stringify(handed.more) === JSON.stringify(followed.more), 'nothing under either row, the same «⋯»');
    // An earlier line of the work, when no line here carries its card: the row says what the work was then, no verbs.
    const then = (state: string, title = 'Билеты в Казань') => workLookOf(workLine({ state: 'done', card: {} }, { folded: true, then: state, title }), '', drawnParts);
    for (const [state, said, tone] of [['done', 'done', 'ok'], ['failed', 'failed', 'danger'], ['stopped', 'stopped', 'off'], ['working', 'handed', 'off'], ['ready', 'old', 'off']] as const) {
        const look = then(state);
        expect('state' in look.head.says && look.head.says.state === said && look.head.tone === tone, `an earlier line of a work ${state}: «${said}»`);
        expect(look.head.title === 'Билеты в Казань' && look.head.verbs.length === 0 && look.head.stop === null && look.body === null && !look.more.pin && !look.more.fix, `an earlier line of a work ${state}: the row alone`);
    }
    const gone = then('done', '');
    expect('state' in gone.head.says && gone.head.says.state === 'gone' && gone.head.title === '', 'no work any more');
    // R3 of 11.12: the line of a work's question, folded, says the work asked then — it went while it asked, and its
    // line read «передано», so the history showed nothing of the person being waited on. While the question waits,
    // the whole card on its latest line says so and holds the hub's answers.
    const asked = workLookOf(workLine({ state: 'done', card: {} }, { folded: true, then: 'working', asked: true }), '', drawnParts);
    expect('state' in asked.head.says && asked.head.says.state === 'asked' && asked.body === null, 'an earlier question line: «asked you»');
    const waits = workLookOf(
        workLine({ state: 'asking', card: { cap: 'Какой вариант взять?', choice: { options: [{ id: '0', text: 'Паста' }, { id: '1', text: 'Карри' }], tap: 'answer' } } }, { asked: true }),
        'Агент спрашивает: Какой вариант взять?',
        drawnParts,
    );
    expect(waits.head.waits && 'state' in waits.head.says && waits.head.says.state === 'asking' && !!waits.body?.question, 'the question waiting: «waiting for you», its answers under the head');
    expect(/case 'asked':\s*return t\.foldedAsked/.test(source('src/screens/chat.tsx')), 'the chat names it in its own words');
    // The row stands on the work's first line here and says the work as the latest line that carries it does.
    const line = (id: number, card: WorkCardView) => ({ id, card });
    const places = workPlacesOf([
        line(1, workLine({ state: 'going', card: {} }, { folded: true, then: 'working' })),
        { id: 2 },
        line(3, workLine({ state: 'done', card: { rows: [{ text: 'Нашёл три рейса.' }] } })),
    ] as Parameters<typeof workPlacesOf>[0]);
    const place = places.get('w1');
    expect(place?.first === 1 && place.live?.card?.state === 'done', 'the row on the hand-over line, the state of the latest line');
    expect(workPlacesOf([line(5, workLine({ state: 'done', card: {} }, { folded: true, then: 'done' }))] as Parameters<typeof workPlacesOf>[0]).get('w1')?.live === null, 'no line here carries the card: the row says what the work was then');
    // What the line says is not said again under it: a stopped work says «Остановлено» once.
    const stopped = workLookOf(workLine({ state: 'stopped', card: { rows: [{ text: 'Остановлено.' }] } }), 'Остановлено: Билеты в Казань.', drawnParts);
    expect(stopped.body === null && 'state' in stopped.head.says && stopped.head.says.state === 'stopped', 'a stopped work: its state in the row, no «Остановлено.» under it');
    const summary = 'Нашёл три рейса, самый дешёвый — утренний.';
    expect(workLookOf(workLine({ state: 'done', card: { rows: [{ text: summary }] } }), summary, drawnParts).body === null, 'a done work\'s words the line said are not said again');
    expect(repeats('Нашёл три рей', [summary]) && !repeats('Нашёл два рейса', [summary]), 'a word cut short is the word; another word is not');
    const chat = source('src/screens/chat.tsx');
    expect(/works: workPlacesOf\(lines\)/.test(chat) && /workLookOf\(rowCard, words, drawable\)/.test(chat) && /workLookOf\(work, words, drawable\)/.test(chat), 'the chat draws the row and what a line holds from chat/work.ts');
    expect(!/workRowOnly|foldedWords|<Button[^>]*verb\.tap/.test(chat), 'no row chosen by its buttons\' names; the hub\'s words on a row are chips');
});

check('an_agent_s_card_stands_inside_when_small_and_under_when_big', () => {
    // D1: as the cards of skills and apps — a number or up to three rows inside the answer, a list, a window, a thing
    // of the workshop under it at its width; never inside a row inside the bubble.
    const chat = source('src/screens/chat.tsx');
    const shownCard = /\nfunction ShownCard\([^]*?\n\}\n/.exec(chat)?.[0] ?? '';
    expect(/function shownUnder[^]*?fitsInline\(shown\.parts as CardData\)/.test(chat), 'small or big by the inline rule of the cards (cards/places.ts)');
    expect(/density="inline"/.test(shownCard) && /<CardView /.test(shownCard), 'a small card at the inline size, a big one at its own');
    expect(/place="under"/.test(chat) && /class="k-chat-under"/.test(chat), 'what is big stands under the answer');
    expect(fitsInline({ big: '9,0', cap: 'IMDb' }) && !fitsInline({ items: Array.from({ length: 6 }, (_, at) => ({ title: `Кадр ${at}` })) }), 'a number fits inside, six things do not');
});

check('what_floats_takes_the_tint_of_the_page_in_every_glass_theme', () => {
    // D4 and the owner's word of 11.12: every theme, built in or made by voice or in the workshop, keeps one tint.
    // shell/themes.ts is read as text here: it reaches the scenes of the cards, which node does not load.
    const themes = source('src/shell/themes.ts');
    expect(/\.\.\.\(picked && theme\.material === 'glass' \? floatsOf\(picked\[mode\]\.bg\) : \{\}\)/.test(themes), '«Стекло»: what floats takes the tint of the background picked');
    expect(/\.\.\.floatsOf\(PLAIN\.light\.bg\)/.test(themes) && /\.\.\.floatsOf\(PLAIN\.dark\.bg\)/.test(themes) && !/'(float|menu)-bg': 'rgba\(/.test(themes), '«Стекло» writes no float colour of its own');
    const minimal = { 'chip-bg': '#262422' };
    for (const anchors of [{ bg: '#14201A', text: '#EEF5F0', accent: '#7FE0A8' }, { bg: '#EAF3EE', text: '#14201A', accent: '#1E8A55' }]) {
        const palette = glassPaletteFromAnchors(anchors, minimal);
        const floats = floatsOf(anchors.bg);
        expect(palette['float-bg'] === floats['float-bg'] && palette['menu-bg'] === floats['menu-bg'], `a theme of three colours on glass (${anchors.bg}): the same rule`);
    }
    expect(floatsOf('#161617')['menu-bg'] !== floatsOf('#16141B')['menu-bg'], 'another page, another tint');
    const glass = source('src/ui/glass-material.css');
    expect(!/--(glass|float|strong)-bg: rgba\(/.test(glass), 'the fallbacks with no blur mix from the page, not a colour of their own');
    const chatCss = source('src/kit/areas/chat.css');
    expect(!/#[0-9a-fA-F]{3,6}\b|rgba\(/.test(chatCss.replace(/linear-gradient\([^)]*\)/g, '')), 'the chat writes no colour: the theme\'s tokens only');
});

check('a_question_s_answers_are_the_hub_s_as_sent_in_every_place', () => {
    // Finding 9: one source of a question's answers — the hub's card (`question_parts` with `later_of`).
    const ready = answersOf(READY);
    expect(ready.buttons.map((button) => button.text).join('|') === 'На стол|Примерить|Не сейчас', 'an app ready: the answers as sent, «Не сейчас» too');
    expect(ready.buttons.map(answerOf).join('|') === 'yes|fit|no', 'each answer as sent');
    const gate = (later: boolean) => ({
        cap: 'Отправить письмо?',
        rows: [{ text: 'Итого', value: '1 письмо' }],
        buttons: [answer('Разрешить', 'yes'), answer('Отклонить', 'no'), ...(later ? [answer('Не сейчас', 'later')] : [])],
    });
    expect(answersOf(gate(true)).buttons.map((button) => button.text).join('|') === 'Разрешить|Отклонить|Не сейчас', 'a gate that can wait: «Не сейчас»');
    expect(answersOf(gate(false)).buttons.map((button) => button.text).join('|') === 'Разрешить|Отклонить', 'a gate put off: no «Не сейчас», none added');
    const choice = answersOf({ cap: 'Можно?', choice: { options: [{ id: '0', text: 'Да' }, { id: '1', text: 'Всегда можно' }, { id: '2', text: 'Нет' }], tap: 'answer' } });
    expect(choice.buttons.length === 0 && choice.choice?.options.map((option) => option.text).join('|') === 'Да|Всегда можно|Нет', 'a choice: its own options, no gate\'s buttons');
    expect(!answerable(answersOf({ cap: 'Куда?', empty: 'На этот вопрос отвечают голосом.' })), 'a question answered by voice has no buttons');
    // In the chat the question stands in its line's answer with those answers; the row has no verbs of its own then.
    const asking = workLookOf(workLine({ state: 'asking', card: READY }, { draft: DRAFT }), 'Виджет «Погода» готов.', drawnParts);
    expect(asking.body?.question && asking.head.verbs.length === 0 && asking.body.ask === null && asking.head.waits, 'the question under the head, its words said once');
    const now: ClientNowView = { protocol: 1, sections: [{ id: 'asking', title: '', cards: [workLine({ state: 'asking', card: READY }).card!] }] };
    expect(cardOfWork(now, 'w1')?.id === 'work:w1' && cardOfWork(now, 'w2') === null && cardOfWork(null, 'w1') === null, 'a place with the work reads its card from the feed');
    for (const file of ['src/screens/chat.tsx', 'src/screens/now.tsx', 'src/screens/work.tsx', 'src/screens/project-card.tsx'])
        expect(/<Answers\b/.test(source(file)), `${file} draws the hub's answers`);
    expect(!/tr\.ask\.sheet\.(allow|decline|later)|workAnswer/.test(source('src/screens/project-card.tsx')), 'the board names no answer of its own');
    expect(!/function answersOf|laterOf|AnswerButtons|ReplyControls/.test(source('src/screens/works.tsx')), '«Работы» keeps no copy of the answers');
    const workCard = /\nfunction WorkHolds\([^]*?\n\}\n/.exec(source('src/screens/chat.tsx'))?.[0] ?? '';
    expect(workCard && !/answerOf\(button\) === 'no'|toDesk/.test(source('src/cards/answers.tsx') + workCard), 'no answer dropped or renamed');
});

check('a_work_with_an_agent_s_card_has_one_desk_action', () => {
    // Finding 9: the card's own «Поставить на стол» went into the work's «⋯», as a result card's is.
    const shown = { title: 'Курс', parts: { big: '92,4' } };
    const done = workLookOf(workLine({ state: 'done', card: {}, shown }), 'Курс на сегодня.', drawnParts);
    expect(done.body?.shown && done.more.pin, 'the agent\'s card in the answer, «Поставить на стол» in «⋯»');
    const made = workLookOf(workLine({ state: 'asking', card: READY, shown }, { draft: DRAFT }), 'Виджет «Погода» готов.', drawnParts);
    expect(!made.more.pin && answersOf(READY).buttons.filter((button) => answerOf(button) === 'yes').length === 1, 'a work that made an app: one «Поставить на стол», the hub\'s');
    const replied = workLookOf(workLine({ state: 'done', card: {}, shown: { ...shown, replied: 'Спасибо' } }), '', drawnParts);
    expect(!replied.more.pin, 'a card replied to is folded, not pinned');
    const card = /\nfunction ShownCard\([^]*?\n\}\n/.exec(source('src/screens/chat.tsx'))?.[0] ?? '';
    expect(card && !/pinToDesk|PinToDesk|KPin/.test(card), 'the card itself carries no button');
});

check('a_thing_only_tried_is_not_called_taken_off_the_desk', () => {
    // «Применить тему или пока примерить?» → «Примерить»: the thing never was on the desk (docs/plans/task-threads-fixes.md).
    const at = (end: ClientCardView['end']) => workLookOf(workLine({ state: 'done', end, card: {} }, { draft: DRAFT, placed: 'draft' }), '', drawnParts);
    const says = (end: ClientCardView['end']) => {
        const { head, body } = at(end);
        return `${'state' in head.says ? head.says.state : ''}/${body?.puts}`;
    };
    expect(says('fitting') === 'fitting/first' && says('parked') === 'parked/first', 'one tried or kept says so and is put there for the first time');
    expect(says('desk') === 'offDesk/again' && says(undefined) === 'offDesk/again', 'one that stood there was taken off and is put back');
    const ask = /\nfunction TaskAsk\([^]*?\n\}\n/.exec(source('src/screens/chat.tsx'))?.[0] ?? '';
    expect(/puts: null/.test(ask), 'a task\'s page asks nothing about it: the thing is on its shelf');
});

check('a_work_given_back_by_a_quick_answer_says_no_stop', () => {
    // Finding 15: «Ответить быстро» ends the work `stopped` with `end: "handback"`: its look is the question answered on.
    const back = workLookOf(workLine({ state: 'stopped', end: 'handback', card: { rows: [{ text: 'Остановлено.' }] } }), 'Передаю Claude Code.', drawnParts);
    expect('state' in back.head.says && back.head.says.state === 'handback' && back.head.tone === null, 'a quick answer, with no mark of a stop');
    expect(back.body === null, 'no stop words under it');
    const cancelled = workLookOf(workLine({ state: 'stopped', card: { rows: [{ text: 'Остановлено.' }] } }), 'Передаю Claude Code.', drawnParts);
    expect('state' in cancelled.head.says && cancelled.head.says.state === 'stopped', '«Отменить» stays «Остановлено»');
    const going = workLookOf(workLine({ state: 'going', end: 'handback', card: {} }), '', drawnParts);
    expect('state' in going.head.says && going.head.says.state === 'going', 'only an ended work says how it ended');
    const words = (file: string) => /endHandback: '([^']+)'/.exec(source(file))?.[1] ?? '';
    const [ru, en] = [words('src/i18n/locales/ru/router.ts'), words('src/i18n/locales/en/router.ts')];
    expect(ru === 'быстрый ответ' && en === 'quick answer', 'the quick answer in both languages');
    expect(![ru, en].some((said) => /останов|стоп|stop/i.test(said)), 'its words say no stop');
    expect(/case 'handback':\s*return ended\.endHandback/.test(source('src/screens/chat.tsx')) && /case 'handback':\s*return tr\.router\.endHandback/.test(source('src/screens/works.tsx')), 'the chat and «Работы» say it so');
});

check('an_app_s_right_to_call_a_home_mcp_connection_names_the_connection', () => {
    expect(JSON.stringify(mcpAddressOf('call:mcp/notion')) === '{"server":"notion"}', 'all of its tools');
    expect(JSON.stringify(mcpAddressOf('call:mcp/notion/search')) === '{"server":"notion","tool":"search"}', 'one tool');
    expect(JSON.stringify(mcpAddressOf('mcp/notion/*')) === '{"server":"notion"}', 'a bus address with a star: all tools');
    for (const right of ['call:system/brain', 'call:app/notes', 'net:mcp.example.com', 'call:mcp/', 'call:mcp/*', 'call:mcp/a/b/c', 'call:mcpx/notion'])
        expect(mcpAddressOf(right) === null, `not a connection: ${right}`);
    // Worded wherever rights are shown or asked: the bus's words, the catalog's and the share sheet's, «Связи».
    expect(/mcpRightWords\(name\)/.test(source('src/bus/rights.ts')), 'the one dictionary of rights');
    expect(/mcpPatternTitle\(pattern\)/.test(source('src/bus/links-block.tsx')), '«Связи»');
    // The switch «Приложениям можно» beside «Агенту можно», through the same call.
    const mcp = source('src/screens/mcp.tsx');
    expect(/\['agents', t\.agentsAllowed/.test(mcp) && /\['apps', t\.appsAllowed, t\.appsAllowedSub/.test(mcp), 'the switch per connection');
});

check('an_app_card_refused_to_this_person_draws_nothing', () => {
    const card = source('src/cards/card.tsx');
    expect(/e\.status === 403\) setRefused\(true\)/.test(card) && /if \(refused\) return null;/.test(card), 'a 403 hides the card, no error line');
    expect(/useWidgetRefused\(refused\)/.test(card) && /\|\| refused;/.test(source('src/ui/widget.tsx')), 'and its frame');
});

// ─── Hand check 19.11: the header follows the device page, «Ждёт вас» always opens what waits, the plaque's «Готово» ──

check('the_home_bar_lights_the_device_whose_page_is_open_and_else_this_one', () => {
    const ids = ['hall', 'mac'];
    const at = (section: string, tab?: string, item?: string) => ({ section, tab, item });
    expect(chosenDevice(at('home', 'devices', 'hall'), ids, 'mac') === 'hall', 'the page of «Гостиная» open: it is lit, not this Mac');
    expect(chosenDevice(at('home', 'devices', 'mac'), ids, 'mac') === 'mac', 'back to the Mac: the Mac');
    expect(chosenDevice(at('home', 'devices'), ids, 'mac') === 'mac', 'the list of devices: this device');
    expect(chosenDevice(at('home'), ids, 'mac') === 'mac', 'elsewhere: this device');
    expect(chosenDevice(at('home', 'devices', 'gone'), ids, 'mac') === 'mac', 'a device not in the home: this device');
    expect(chosenDevice(at('skills', 'devices', 'hall'), ids, undefined) === undefined, 'another section with the same tab is not the page');
    // The home bar went with the former shell (one-interface-devices.md, D7): a second computer's mark opens its window.
    expect(/openDevice\(THIS\)/.test(textOf('src/shell/device-mark.tsx', 'DeviceMark')), 'the mark of this computer opens its window');
});

check('a_work_waiting_is_shown_on_the_strip_only_when_the_strip_can_and_else_its_page_opens', () => {
    const work = (fields: Partial<WorkView>) => ({ kind: 'app', target: 'btc', result: { line: 'Bitcoin rate: готово.' }, ...fields }) as WorkView;
    expect(waitShownOn(work({ question: { text: '', until: 0, kind: 'ready' } })) === 'strip', '«Готово» with its draft: the strip');
    expect(waitShownOn(work({ question: { text: '', until: 0, kind: 'unfinished' } })) === 'page', '«Доделать?» has its own buttons: the page');
    expect(waitShownOn(work({ question: { text: '', until: 0, kind: 'apply' } })) === 'page', '«Применить?»: the page');
    expect(waitShownOn(work({ result: undefined, question: { text: '', until: 0, kind: 'ready' } })) === 'page', 'no line to show: the page');
    expect(waitShownOn(work({ target: undefined, question: { text: '', until: 0, kind: 'ready' } })) === 'page', 'no draft: the page');
    expect(waitShownOn(work({ kind: 'tool', target: undefined, question: { text: '', until: 0, kind: 'more' } })) === 'strip', 'a tool’s result: the strip');
    expect(waitPage({ id: '7', target: 'btc' }, true)?.section === 'works' && waitPage({ id: '7', target: 'btc' }, true)?.tab === '7', 'the admin: the work in «Работы»');
    expect(waitPage({ id: '7', target: 'btc' }, false)?.item === 'btc', 'no «Работы»: the draft in the workshop');
    expect(waitPage({ id: '7' }, false) === null, 'nothing to open without either');
    const pill = source('src/voice/waiting.tsx');
    expect(/await reload\(\)/.test(pill), 'a press reads the list afresh: the number and what is behind it are one');
    expect(/panel\.go\(page\.section/.test(pill), 'what the strip cannot show opens its page');
});

check('the_plaque_drops_a_done_job_once_its_thing_is_decided', () => {
    // The gateway’s clock is 1000 ms ahead of ours: the job ended at 51000 there, 50000 here.
    expect(endedStillShown(51_000, 1000, undefined), 'nothing decided: «Готово» stays its minute and a half');
    expect(!endedStillShown(51_000, 1000, 50_500), 'installed after it ended: off the plaque');
    expect(endedStillShown(51_000, 1000, 49_000), 'decided before this run ended: this run’s end is news');
    const plaque = source('src/shell/agent-plaque.tsx');
    expect(/endedStillShown\(job\.ended, own\.offset, decided\.get\(job\.draft\)\)/.test(plaque), 'the plaque filters its own jobs');
});

check('an_applied_theme_is_the_theme_the_panel_keeps', () => {
    const fitting = source('src/screens/fitting.tsx');
    expect(/takeDraftTheme\(id\)/.test(fitting), '«Включить» on a theme takes it onto the panel');
    expect(/currentTheme\(\)\.id === tried\.id\) setTheme\(tried\.before\)/.test(fitting), 'closed without applying: the theme before it, not the default');
    const workshop = source('src/screens/workshop.tsx');
    expect(/currentTheme\(\)\.id\.startsWith\('preview-'\)\) setTheme\(previewing\)/.test(workshop), 'the workshop gives back only a try-on still shown');
    const works = source('src/screens/works.tsx');
    expect(/takeThemeWhenInstalled\(theme\)/.test(works), '«Применить» in «Работы» takes the theme once installed');
    expect(/made\.kind === 'theme'/.test(works), 'an agent\u2019s theme too, by the work\u2019s `made`');
});

// ─── «Обновить колонку» (owner 20.11): «Доступна 0.16.3» — и «У колонки последняя версия» ───────────────────────────

check('the_station_window_asks_the_computer_to_update_itself_first_when_it_is_behind', () => {
    // 20.11: the station saw 0.16.3 in the feed, the computer ran 0.16.2 — and gives the station only its own build.
    const behind = stationUpdateStep({ plan: { way: 'computerFirst', version: '0.16.3' } }, '0.16.3');
    expect(behind?.kind === 'computerFirst' && behind.version === '0.16.3', 'the button updates the computer and then the station');
    expect(stationUpdatePressable(behind), 'there is a button');
    expect(stationOfferOf(behind) === '0.16.3', 'the dot says there is a version for the station');
    // The computer is ahead: its own build goes now.
    const ahead = stationUpdateStep({ plan: { way: 'send', version: '0.16.3' } }, '0.16.3');
    expect(ahead?.kind === 'send' && ahead.version === '0.16.3', 'the computer sends its build');
});

check('the_station_follows_the_computer_with_nothing_to_press', () => {
    const plan: StationUpdatePlan = { way: 'computerFirst', version: '0.16.3' };
    const follows = stationUpdateStep({ plan, afterComputer: '0.16.3' }, '0.16.3');
    expect(follows?.kind === 'follows' && follows.version === '0.16.3', 'the computer is updating, the station follows');
    expect(!stationUpdatePressable(follows), 'no second button that would start it again');
});

check('a_version_the_computer_cannot_give_says_why_and_offers_no_button', () => {
    const why = 'На этом компьютере DuoWave 0.16.2, а колонке он ставит только свою версию.';
    const blocked = stationUpdateStep({ plan: { way: 'blocked', version: '0.16.3', why } }, '0.16.3');
    expect(blocked?.kind === 'blocked' && blocked.why === why, 'the computer’s words');
    expect(!stationUpdatePressable(blocked), 'no button that would answer «последняя версия»');
    const ahead = stationUpdateStep({ plan: { way: 'stationAhead', station: '0.16.4', computer: '0.16.3' } }, null);
    expect(ahead?.kind === 'stationAhead' && !stationUpdatePressable(ahead), 'the station newer than the computer: the computer is to update');
    expect(stationOfferOf(ahead) === null, 'nothing new for the station');
});

check('latest_only_when_nothing_newer_is_known_anywhere', () => {
    // The station saw a version, and the computer has not said anything yet: the button asks it, it decides.
    const asked = stationUpdateStep({}, '0.16.3');
    expect(asked?.kind === 'ask' && stationUpdatePressable(asked), 'asked of the computer');
    expect(stationUpdateStep({}, null) === null, 'nothing anywhere: latest');
    expect(stationUpdateStep(null, undefined) === null, 'no view, nothing seen: latest');
});

check('the_panel_shows_the_computers_way_not_only_its_own_build', () => {
    const house = source('src/screens/house.tsx');
    expect(/stationUpdateStep\(computer, offer\?\.version\)/.test(house), 'the station window decides by the computer’s view');
    expect(/api\.updateStationFromComputer\(VIA, offer\?\.version\)/.test(house), 'it says the computer which version the station saw');
    expect(/!VIA && status\.canInstallAlone/.test(house), '«Установить без компьютера» — only in the station’s own panel');
    const places = source('src/screens/places.tsx');
    expect(/\{VIA && <Updates own title=\{tr\.core\.tabThisComputer\} \/>\}/.test(places), 'the window of the home shows the computer’s own updates');
    // The computer's own device in the station's window shows its own version, not the station's.
    expect(/<Updates own \/>/.test(textOf('src/screens/device-this.tsx', 'ThisWindow')), 'the computer’s own window shows its own version, not the home’s');
    for (const screen of ['src/screens/placement.tsx', 'src/screens/desk-widgets.tsx']) {
        expect(/stationUpdateStep\(station\)/.test(source(screen)), `${screen}: the computer’s plan, not only its own build`);
    }
});

check('the_pairs_of_an_app_are_looked_up_in_the_catalog_of_the_device_it_went_to', () => {
    // 20.11: installing at the home's centre through the computer, the pair was offered (and removed) by the computer's
    // own catalog. The pairs look where the app went: the run's and the actions' `installApi(station)`.
    const catalog = source('src/screens/catalog.tsx');
    expect(/async function catalogNow\(at: CatalogApi\)/.test(catalog), 'the catalog is the one given');
    expect(!/catalogNow\(\)/.test(catalog), 'never this panel’s own by default');
    expect(/tr\.catalog\.removedNote\), api\)/.test(catalog), 'the removal passes the actions’ api');
    const prepare = textOf('src/magicplace/plan.ts', 'prepare');
    expect(/const api = installApi\(station\)/.test(prepare) && /api\s*\.packagesCatalog\(\)/.test(prepare), 'what comes with it is read where it goes');
});

check('an_app_for_both_is_placed_where_its_gateway_is', () => {
    // DuoGram runs on a station and on a computer: on a station's gateway the gateway says `station` (catalog.rs,
    // place_of) — the card shows that station, not «нужен компьютер-Турбо» of a home without a Турбо.
    const station = { id: 's', kind: 'station', roles: [] } as unknown as HomeDevice;
    const view = { centre: 's', devices: [station] } as unknown as HomeDevices;
    expect(placeDevice('station', view).device === station, 'the station that is the centre');
    expect(placeDevice('computer', view).missing === 'computer', 'an app for a computer still asks for one');
    for (const file of ['src/magicplace/section.tsx', 'src/apppage/app.tsx']) {
        expect(source(file).includes('entry.runs, entry.place)'), `${file} passes the gateway’s place to its word`);
    }
    expect(source('src/apppage/folds.tsx').includes('view?.place ?? entry?.place)'), 'the installed app’s word too');
});

check('what_needs_a_newer_duowave_offers_the_update_only_when_it_is_enough', () => {
    expect(notOlder('0.42.0', '0.42.0') && notOlder('0.43.1', '0.42.9') && notOlder('1.0.0', '0.99.9'), 'the version it needs, or a later one');
    expect(!notOlder('0.41.9', '0.42.0') && !notOlder('0.9.0', '0.10.0'), 'an older one is not enough, by numbers and not by letters');
    expect(!notOlder('0.42.0-beta.2', '0.42.0') && notOlder('0.42.0', '0.42.0-beta.2'), 'a release comes after its previews');
    expect(notOlder('0.42.0-beta.10', '0.42.0-beta.2'), 'previews by their numbers');
    expect(!notOlder('soon', '0.42.0') && !notOlder('0.42.0', ''), 'what is no version offers nothing');
    // The button is about the hub whose catalog it is: never this computer's version in a speaker's window.
    const updates = source('src/updates.ts');
    expect(/useHubOffered\(\): string \| null \{\s*return offeredVersion\(pult\.use\(\)\);/.test(updates), 'the hub’s own offer');
    expect(source('src/magicplace/newer.tsx').includes('useHubOffered()'), 'the button reads the hub’s offer');
    expect(source('src/apppage/shared.tsx').includes('!page.station && <UpdateHub'), 'a speaker’s package seen from the computer has none');
});

check('the_update_line_speaks_of_this_computer_first_in_the_stations_window', () => {
    // owner 21.11: 0.17.2 in the tray, no line on the home screen — the line read only the station centre, which the
    // computer could not reach; and the computer, which updates first, never had a line of its own.
    const plain = { version: '0.17.2', critical: false, auto: false };
    const urgent = { version: '0.17.3', critical: true, auto: true };
    expect(bannerOffer(null, null) === null, 'nothing offered, no line');
    expect(bannerOffer(plain, null)?.computer === false, 'only the station: its line, as before');
    const mine = bannerOffer(null, plain);
    expect(mine?.computer === true && mine.version === '0.17.2', 'only the computer: the line is the computer’s');
    expect(bannerOffer(plain, { ...plain, version: '0.17.1' })?.computer === true, 'both: the computer first');
    expect(bannerOffer(urgent, plain)?.version === '0.17.3', 'an urgent station release goes before a plain one');
    expect(bannerOffer(urgent, { ...plain, critical: true })?.computer === true, 'both urgent: the computer first');
    const app = source('src/app.tsx');
    expect(app.includes('void readOwnUpdateStatus()') && app.includes('OWN_READ_MS'), 'the station’s window reads the computer too');
    expect(app.includes('computer={offered.computer && !!VIA}'), 'the line says it is this computer’s');
    expect(/own \? setOwnUpdateStatus : setUpdateStatus/.test(source('src/screens/house.tsx')), '«Этот компьютер» tells the line');
});

check('an_invitation_code_reaches_the_gateway_as_the_site_takes_it_whatever_was_typed', () => {
    expect(inviteCode('s_abc123') === 's_abc123', 'a code with s_ stays as it is');
    expect(inviteCode('  abc123 ') === 's_abc123', 'a code without s_ gets it, spaces trimmed');
    expect(inviteCode('S_AbC123') === 's_AbC123', 'a capital S_ is the same s_, the key keeps its letters');
    expect(inviteCode('https://my.duowave.app/?start=S_abc123') === 's_abc123', 'a link with a capital S_ too');
    expect(inviteCode('https://my.duowave.app/?start=s_abc123') === 's_abc123', 'the whole link gives its start');
    expect(inviteCode('my.duowave.app/connect?x=1&start=abc-1_2#top') === 's_abc-1_2', 'a link without https, start later, s_ added');
    expect(inviteCode('') === '' && inviteCode('   ') === '', 'nothing typed — nothing to keep');
    expect(inviteCode('https://my.duowave.app/?start=') === '', 'a link with an empty start — nothing to keep');
    for (const path of ['src/screens/brain-connect.ts', 'src/screens/brain.tsx', 'src/screens/onb/answer.tsx']) {
        const text = source(path);
        expect(!/setInvite\([^)]*\.trim\(\)/.test(text), `${path} hands the gateway the cleaned code`);
        expect(text.includes('inviteCode('), `${path} cleans the code`);
    }
});

check('the_thinker_is_named_by_its_model_not_by_the_providers_protocol', () => {
    // 19.12: GLM through an Anthropic-compatible API showed «Думает Claude».
    const dash = source('src/screens/dash-model.ts');
    expect(dash.includes("[/^claude/i, 'Claude']") && dash.includes("[/^glm/i, 'GLM']"), 'Claude and GLM are families of models');
    expect(!dash.includes("kind === 'anthropic' ? 'Claude'"), 'no «Claude» by the provider kind');
});

check('the_workshops_drafts_come_in_three_groups_newest_first', () => {
    // 19.12, variant Б: «Сейчас» (the agent's and the last three touched), «Стоят», «В черновиках»; a search keeps what
    // has the words in its name or its request.
    const draft = (id: string, stage: string, updated: number, title = id) => ({ id, title, files: [], problems: [], needs: [], meta: { by: 'panel', asked: `make ${title}`, kind: 'widget', stage, updated, kept: true } }) as never;
    const all = [draft('a', 'installed', 1), draft('b', 'parked', 2), draft('c', 'working', 3), draft('d', 'installed', 9), draft('e', 'parked', 8), draft('f', 'installed', 7), draft('g', 'installed', 6), draft('h', 'failed', 0, 'Hetzner')];
    const groups = draftGroups(all);
    const ids = (id: string) => groups.find((group) => group.id === id)?.drafts.map((entry) => (entry as { id: string }).id).join('');
    expect(ids('now') === 'defch', `now: the last three and the lively ones, newest first (${ids('now')})`);
    expect(ids('installed') === 'ga' && ids('parked') === 'b', 'the rest by stage, newest first');
    const found = draftGroups(all, 'hetz');
    expect(found.length === 1 && found[0].drafts.length === 1, 'a search keeps what it finds');
    expect(draftGroups([]).length === 0, 'no empty groups');
});

check('the_panels_memory_copy_belongs_to_one_home', () => {
    // 19.12: a fresh home opened the first steps in the middle: the browser's copy was another home's, and its keys
    // went to the new gateway. The copy is stamped with the home's id (which a hub move keeps), a foreign one never goes
    // to the gateway, and the steps wait for the gateway's memory.
    const memory = source('src/shell/memory.ts');
    expect(memory.includes('const mine = !!home && copyHome() === home;'), 'only a copy of this very home is its own');
    expect(memory.includes('const onlyHere = mine ?'), 'a foreign copy sends nothing to the gateway');
    expect(memory.includes('if (home) stampCopy(home);'), 'the copy takes the home it now holds');
    const app = source('src/app.tsx');
    expect(app.includes("auth === 'ok' && memoryReady && onboardingOpen"), 'the steps open once the memory came');
    expect(app.includes("auth === 'ok' && memoryReady && !VIA && !OWN_PAGE && onboardingPending()"), 'and so does a record left open');
    expect(app.includes('setTimeout(() => setMemoryReady(true), 4000)'), 'a silent gateway holds nothing up for long');
});

check('hearing that waits for the language of the home is not said to have failed', () => {
    const part = { side: 'here', title: '', state: 'missing' } as const;
    expect(waitsForLanguage({ ...part, fix: 'language' }) && !partShown({ ...part, fix: 'language' }), 'no language yet: nothing is said');
    expect(partShown({ ...part, state: 'preparing' }) && partShown({ ...part, state: 'failed', fix: 'retry' }), 'a download and a failure are');
    expect(partShown(part) && !partShown({ ...part, side: 'none' }), 'a missing one is, unless this build has none');
});

check('the_first_steps_are_four_screens_on_each_branch', () => {
    // docs/plans/onboarding-simple.md: four screens, the second one by where the hub lives, the branch picked by itself, an
    // old record going on at its first step not done.
    const same = (a: string[], b: string[]) => JSON.stringify(a) === JSON.stringify(b);
    expect(same(stepsOf('computer'), ['hi', 'agent', 'first', 'done']), 'this computer: «Агент» second');
    expect(same(stepsOf('speaker'), ['hi', 'speaker', 'first', 'done']), 'a speaker: «Колонка» second');
    expect(same(stepsOf('server'), ['hi', 'entry', 'first', 'done']), 'a server: «Вход» second');
    expect(same(stepsOf('computer', true), ['hi', 'dictation', 'done']), '«Пока без входа» here: dictation in place of what needs a model');
    expect(same(stepsOf('server', true), ['hi', 'entry', 'done']), '«Пока без входа» on a server: no first phrase');
    const mac = {
        kind: 'computer',
        place: 'home',
        managedBy: null,
        app: true,
        os: 'mac',
        arch: 'aarch64',
        chip: 'Apple M4',
        ramGb: 16,
        gpu: 'apple',
        freeDiskGb: 100,
        laptop: true,
        tier: 'strong',
    } as const;
    expect(branchOf(mac, false, true) === 'computer', 'the app on the hub’s own computer');
    expect(branchOf(mac, false, false) === 'server', 'a browser on another device');
    expect(branchOf({ ...mac, app: false }, false, true) === 'server', 'a gateway without the app (Docker)');
    expect(branchOf({ kind: 'station', place: 'home' }, false, false) === 'speaker', 'a speaker’s build');
    expect(branchOf(null, true, false) === 'speaker' && branchOf(null, false, true) === 'computer' && branchOf(null, false, false) === 'server', 'an older gateway: what the panel knows');
    const computer = stepsOf('computer');
    expect(resumeAt(computer, undefined) === 'hi', 'no record: «Привет»');
    expect(resumeAt(computer, { step: 'agent', done: ['hi'] }) === 'agent', 'a new record at its step');
    expect(resumeAt(computer, { step: 'hello', done: ['mic', 'ai'] }) === 'agent', 'an old record at its first step not done: «Агент» is new');
    expect(resumeAt(computer, { step: 'where' }) === 'hi', 'an old record at its start');
    expect(resumeAt(stepsOf('speaker'), { step: 'try', done: ['where', 'speaker', 'answer', 'character'] }) === 'first', 'a speaker’s old record');
    expect(resumeAt(stepsOf('computer', true), { step: 'agent', done: ['hi'] }) === 'dictation', 'a record of the whole way, gone on without a sign-in');
    expect(stepNamed('ai', computer) === 'hi' && stepNamed('mind', computer) === 'hi' && stepNamed('access', computer) === 'first' && stepNamed('more', computer) === 'done' && stepNamed('nothing', computer) === undefined, 'old steps by their new names');
    const frame = source('src/screens/onboarding.tsx');
    expect(!frame.includes('<StartScreen') && !frame.includes('WhereStep') && !frame.includes('choiceMap'), 'no doors and no «Где»');
    expect(frame.includes('branchOf(machine, onStation, actionable(perms.view))'), 'the branch by the machine and where the panel runs');
    expect(frame.includes('api.setupDone(') && frame.includes("report('skipped')") && frame.includes("report('finished')"), 'the end, finished or skipped, goes to the gateway');
    expect(frame.includes('useScan(joining &&'), 'the network is searched only once «Подключиться» is pressed');
    const agentStep = source('src/screens/onb/agent-step.tsx');
    const more = source('src/screens/onb/more.tsx');
    expect(more.includes('useState<Win | null>(keptWindow)') && more.includes('patchRecord({ window: win ?? undefined })') && more.includes('if (readRecord()?.window) patchRecord({ window: undefined })'), 'a card\'s window of «Готово» is in the record: after the first password restarts the hub, the steps come back into it');
    expect(more.includes("device.roles.includes('turbo') && !device.roles.includes('centre')"), 'the hub computer is «Центр» and «Турбо» at once: that is no Turbo connected');
    expect(source('src/screens/showcase.tsx').includes("key.startsWith('package.') && key !== SNAKE_TILE"), 'the snake kept from the showcase is not one\'s own widget: the showcase stays for its third card');
    expect(source('src/ui/glass-material.css').includes(':is(.widget:not(.widget-painted), .sc-card)'), 'on glass every widget of the desk and the showcase\'s cards are frosted, an app\'s widget as our own (docs/plans/desk-widgets.md, decision 6)');
    expect(/html\[data-material='glass'\] \.widget-body > :is\(section\.card, section\.widget\) \{\s*background: none;\s*box-shadow: none;\s*backdrop-filter: none;/.test(source('src/ui/glass-material.css')), 'the glass is the frame\'s alone: a sheet inside it (the music) gets neither its ground nor its shadow back');
    const deskFrame = source('src/ui/widget.tsx');
    expect(!deskFrame.includes('widget.bare') && deskFrame.includes('<div class="widget-tools">') && deskFrame.includes('deskLookOf(paint.look)'), 'one frame for every widget: no bare widget, «⋯» floats in the corner, a look paints the frame only with a sky or a picture');
    expect(source('src/cards/look.tsx').includes("if (!sky && !look.picture) return null;"), 'on the desk an app\'s own colours and decorative scenes are not drawn (decision 7)');
    const tools = source('src/screens/onb/tools.tsx');
    expect(tools.includes("system.plug !== AGENT_LINK") && tools.includes('systems.filter(foundTool)'), 'the programs found here list no agent of DuoWave');
    expect(tools.includes('!harness.ready.not && !systems.some((system) => system.id === harness.id)'), 'a card\'s ready agent (Codex) is a found program too, and one that is a system stands once');
    const connections = source('src/screens/set/connections.tsx');
    expect(connections.includes("kind === 'tool' || (kind === 'system' && !system) ? harnesses?.find") && source('src/screens/connectors.tsx').includes('<AssignChoice system={{ id: harness.id, title: harness.title }}'), '«Открыть настройки» under «Codex выключен» opens the program\'s window, and the window has the switch');
    expect(agentStep.includes('await api.ownAgentOn()') && agentStep.includes('api.ownAgentChoose(chosen)') && agentStep.includes('onNext: async'), '«Дальше» turns the chosen agent on, there is no button of its own for it');
    const ownSignIn = source('src/screens/onb/own-sign-in.ts');
    expect((ownSignIn.match(/^export const OWN_SIGN_IN_SHOWN: boolean = (true|false);$/gm) ?? []).length === 1, 'DuoWave\'s own sign-in is behind one flag');
    for (const file of ['src/screens/onb/hi.tsx', 'src/screens/onb/answer.tsx', 'src/screens/onb/dictation-step.tsx']) expect(source(file).includes('useOwnSignIn'), `${file} asks that flag`);
    const word = source('src/screens/onb/word.tsx');
    expect(word.includes('voice.here') && word.includes('setTalkVoice({ word: true })'), '«Звать по слову» only in the app on this computer');
    expect(/\^#\\\/\?onboarding/.test(source('src/app.tsx')), '#/onboarding opens the steps');
});

check('the_built_in_agent_is_read_often_only_while_it_moves_and_shows_once_in_its_card', () => {
    const same = (a: string[], b: string[]) => JSON.stringify(a) === JSON.stringify(b);
    const status = (extra: Partial<OwnAgentStatus> = {}): OwnAgentStatus => ({
        supported: true,
        on: false,
        phase: 'off',
        bytes: 0,
        total: 0,
        paused: false,
        diskMb: 6000,
        ramMb: 4096,
        box: 'hermes',
        version: '0.23.5',
        ...extra,
    });
    for (const phase of ['downloading', 'unpacking', 'starting', 'stopping'] as const) {
        expect(ownAgentMoving(status({ on: true, phase })) && ownAgentEvery(status({ on: true, phase })) === 1500, `${phase}: read every 1.5 s`);
    }
    expect(ownAgentMoving(status({ on: true })), 'just turned on, before the machine starts');
    expect(ownAgentMoving(status({ phase: 'running' })), 'just turned off, before it stops');
    expect(ownAgentMoving(status({ on: true, phase: 'failed' })), 'a failure it retries by itself in 2 or 10 s');
    expect(!ownAgentMoving(status({ on: true, phase: 'failed', paused: true })), 'three failures wait for «Повторить»');
    expect(ownAgentEvery(status({ on: true, phase: 'running' })) === 30_000 && ownAgentEvery(status()) === 30_000, 'running or off: every 30 s');
    expect(!ownAgentMoving(status({ supported: false, phase: 'unsupported' })) && ownAgentEvery(null) === 30_000, 'nothing to hurry elsewhere');

    expect(!ownAgentShown(status()) && !ownAgentShown(status({ link: 'k1' })), 'off, installed or not: the main button again');
    expect(ownAgentShown(status({ on: true })) && ownAgentShown(status({ on: true, phase: 'running', link: 'k1' })), 'on: its own line in the card');
    expect(ownAgentShown(status({ phase: 'stopping' })), 'stopping: its line until it is off');
    expect(!ownAgentShown(status({ supported: false, phase: 'unsupported', on: true })), 'not on this computer: only «Подключить своего»');

    const step = { id: 'wsl-install', text: 'WSL', button: 'Install WSL', running: true };
    const before = status({ supported: false, phase: 'unsupported', machine: 'wslc', setup: [step] });
    expect(ownAgentMoving(before) && !ownAgentMoving({ ...before, setup: [{ ...step, running: false }] }), 'the installer of a set-up step at work: read often');
    expect(ownAgentPlace(status()) === 'inVm' && ownAgentPlace(status({ machine: 'krun' })) === 'inOwnVm' && ownAgentPlace(status({ machine: 'wslc' })) === 'inWindowsVm', 'where the machine runs, by its kind; an older gateway is a Mac');
    expect(ownAgentPlace(status({ machine: 'container' })) === null, 'a container on a server is not called a machine');
    expect(ownAgentInFirstSteps(status()) && !ownAgentInFirstSteps(status({ machine: 'krun' })) && !ownAgentInFirstSteps(status({ machine: 'wslc' })) && !ownAgentInFirstSteps(before), 'on Windows and Linux the first steps do not offer it yet');
    expect(ownAgentPercent(status({ on: true, phase: 'downloading', bytes: 603, total: 1206 })) === 50, 'the download in per cent');
    expect(ownAgentPercent(status({ on: true, phase: 'unpacking', bytes: 1, total: 4 })) === 25, 'the unpacking has its own bar');
    expect(ownAgentPercent(status({ on: true, phase: 'downloading', bytes: 5 })) === null, 'size unknown: no bar');
    expect(ownAgentPercent(status({ on: true, phase: 'starting', bytes: 5, total: 10 })) === null, 'no bar once the machine starts');

    const links = [{ id: 'k1' }, { id: 'k2' }] as AgentLinkView[];
    expect(same(connectedApart(links, status({ link: 'k1' })).map((link) => link.id), ['k2']), 'the built-in connection is not among the connected');
    expect(connectedApart(links, null) === links && connectedApart(links, status()) === links, 'an older gateway or none built in: the list as before');
    const simple = [...links, { id: 'k3', kind: 'simple' }] as AgentLinkView[];
    expect(same(connectedApart(simple, null).map((link) => link.id), ['k1', 'k2']), 'the simple agent is in «Кто берёт задачи», not among the connected');
    const takers = source('src/screens/set/agent-takers.tsx');
    expect(takers.includes("kind !== 'simple'") && takers.includes('setSimpleAgent'), 'the simple agent stays last and is switched in «Кто берёт задачи»');
    const card = source('src/screens/connectors.tsx');
    expect(card.indexOf('agentTakesWarn') < card.indexOf('t.agentTakes}'), '«Брать задачи» says what the agent may before the switch');
    const api = source('src/screens/agent-connect.tsx');
    expect(api.includes('error.status === 404') && api.includes('on: may && !gone'), 'a 404 stops asking: the old «Агент» row stays');
});

check('the_first_steps_wait_for_the_hub_and_never_take_a_queued_change_for_its_answer', () => {
    // 24.11, hub on a Lite 2, this Mac its Turbo: the hub rebooted after the move, the pass kept «Применить» of the
    // invite code in its queue and answered «правка сохранена» — the step drew that as the hub's brain and fell
    // («Этот шаг не открылся»), and a provider «added» the same way had no id: `providers/undefined/signin`.
    const api = source('src/api.ts');
    const fetcher = api.slice(api.indexOf('async function stationFetch'), api.indexOf('export async function stationCall'));
    expect(fetcher.includes('new QueuedChange('), 'a queued change through the pass is an error, never a value');
    expect(fetcher.includes('new HubAway('), 'the hub away for one who waits is told apart');
    const proxy = source('../crates/duowave-pc/src/placement/proxy.rs');
    for (const name of ['x-duowave-wait', 'x-duowave-away']) {
        expect(api.includes(`'${name}'`) && proxy.includes(`"${name}"`), `the panel and the pass name ${name} alike`);
    }
    const answer = source('src/screens/onb/answer.tsx');
    const gate = answer.slice(answer.indexOf('function viaStation'), answer.indexOf('const MODES'));
    for (const call of ['setInvite', 'addProvider', 'signInProvider', 'chooseBrain', 'setMode', 'brain']) {
        expect(new RegExp(`${call}: \\([^)]*\\) => hub<`).test(gate), `«Кто отвечает»: ${call} waits for the hub itself`);
    }
    expect(/disabled=\{busy \|\| held/.test(answer) && answer.includes('disabled: busy || held'), 'while DuoWave moves, the step waits');
    expect(answer.includes('t.hubWait'), 'and says the speaker is restarting');
    const character = source('src/screens/onb/character.tsx');
    expect(!character.includes('stationCall(') && character.includes('hubCall('), '«Персонаж» waits for the hub too');
    for (const lang of ['ru', 'en']) expect(source(`src/i18n/locales/${lang}/onbConnect.ts`).includes('hubWait:'), `${lang}: the waiting words`);
});

check('duowaves_access_shows_its_kind_and_never_a_date', () => {
    const connect = source('src/screens/brain-connect.ts');
    expect(!connect.includes('formatDate') && !connect.includes('access.endsAt'), 'the access line takes no date');
    expect(/tier === 'trial'\) return tr\.brain\.accessTrial/.test(connect), 'a trial is worded by its kind');
    for (const lang of ['ru', 'en']) {
        const words = source(`src/i18n/locales/${lang}/brain.ts`);
        expect(!words.includes('accessUntil'), `${lang}: no «until a date» wording is left`);
    }
});

check('a_choice_whose_feed_the_speaker_cannot_read_says_why_instead_of_waiting_forever', () => {
    // A tester's Station Mini 2 (22.11): the demo feed closed to it, the pill said «готовлю у колонки» for ever.
    const demo = 'https://demo.example.invalid/catalog.json';
    const feed = (over: Partial<CatalogSource>): CatalogSource => ({ url: demo, publisher: 'demo', title: 'Демо', offline: false, count: 0, ...over });
    expect(sameFeed(demo, 'https://demo.example.invalid/') && sameFeed(demo, 'https://DEMO.example.invalid'), 'the same feed with or without catalog.json');
    expect(!sameFeed(demo, 'https://store.example.invalid/catalog.json'), 'another feed is another');
    expect(blockedOf(undefined, demo, 'не отвечает') === undefined, 'an older speaker says nothing of its feeds: keep waiting');
    expect(blockedOf([feed({})], demo, 'не отвечает') === undefined, 'read, or not tried yet: keep waiting');
    expect(blockedOf([feed({ offline: true, problem: 'Лента «Демо» недоступна' })], 'https://demo.example.invalid', 'x') === 'Лента «Демо» недоступна', 'closed: its words');
    expect(blockedOf([feed({ offline: true })], demo, 'не отвечает') === 'не отвечает', 'closed without words: the general ones');
    expect(blockedOf([feed({ closed: true, problem: 'закрыт' })], demo, 'x') === 'закрыт', 'an own source taken down');
    const pending = source('src/magicplace/pending-install.tsx');
    expect(pending.includes('blockedOf(view?.feeds, chosen.url') && pending.includes('BLOCKED_RETRY_MS'), 'the wait asks it and tries again rarely');
    expect(source('src/magicplace/pill.tsx').includes('t.pillBlocked('), 'the pill says it');
});

check('the_stations_window_on_a_turbo_asks_this_computers_ear_not_the_station', () => {
    // 27.11 (stage 3, Н1 on a Турбо): the station's window asked the station about the app's ear, which it has not, so
    // the panel would say a work's «Готово» itself while the computer's channel said it too.
    const api = source('src/api.ts');
    for (const call of ['talkVoice', 'setTalkVoice', 'voicePress', 'voiceRelease', 'voiceStop', 'voiceCheck', 'voicePanel']) {
        expect(new RegExp(`${call}: \\([^)]*\\) => ear<`).test(api), `${call} goes to this computer's gateway`);
    }
    expect(api.includes('VIA ? ownCall<T>(method, path, body) : call<T>(method, path, body)'), 'past the pass in the station’s window');
    expect(/message\.type === 'voice'\) \{\s*heardAppVoice\(message\)/.test(source('src/live.ts')), 'the station’s window hears the ear’s messages');
});

check('a_turbo_computer_page_shows_the_app_ear_s_card_and_its_key', () => {
    // 27.11 (the trial of main): on a Турбо of a station hub the key «Сказать», «слышит ли себя» and the strip's switch
    // were only on «Микрофон», the hub-computer's page — nowhere to change them.
    // Since the devices round: the window «Этот компьютер», «Микрофон и клавиша» (one-interface-devices.md, D7).
    expect(/open === 'mic'[\s\S]*?<ComputerEar \/>/.test(textOf('src/screens/device-this.tsx', 'ThisWindow')), 'the Турбо page shows the ear');
    const places = source('src/screens/places.tsx');
    expect(/export function ComputerEar\(\)[\s\S]*?<AppVoiceCard \/>[\s\S]*?<TalkKeyChoice \/>/.test(places), 'the ear: its card and its key');
});

check('the_key_card_offers_handy_s_three_modes', () => {
    // 27.11, the owner: the key «Сказать» works as Handy's does — hold or tap, while held, two presses.
    const choice = source('src/screens/voice-input.tsx');
    expect(/export function TalkKeyChoice\([^)]*\)[\s\S]*?<KeyActivationChoice /.test(choice), 'the key card holds the choice');
    expect(/'hold_or_toggle', 'push_to_talk', 'toggle'/.test(choice), 'the three modes');
    expect(/activation\?: KeyActivation;/.test(source('src/api.ts')), 'the gateway’s field');
});

// ─── The voice pill (docs/plans/voice-pill.md) ──────────────────────────────────────────────────────────────────────

// 28.11, the owner: the pill said «Answering» over a line of the question and a line of the answer, both cut. Now the
// answer reads whole, and the phrase the voice says is underlined.
check('the_pill_underlines_the_phrase_that_sounds_now', () => {
    const answer = 'Завтра на Пхукете +31. К вечеру ливень, лучше взять зонт.';
    const parts = splitAnswer(answer, 'К вечеру ливень, лучше взять зонт.');
    expect(parts.said === 'Завтра на Пхукете +31. ' && parts.now === 'К вечеру ливень, лучше взять зонт.' && parts.next === '', JSON.stringify(parts));
    const first = splitAnswer(answer, 'Завтра на Пхукете +31.');
    expect(first.said === '' && first.next === ' К вечеру ливень, лучше взять зонт.', 'the rest is still to be said');
    expect(splitAnswer('', 'Курс валют: готово.').now === 'Курс валют: готово.', 'a «Готово» without an answer in the journal');
    expect(splitAnswer(answer, 'чего нет в ответе').said === answer, 'a phrase not found: the answer as it is');
    expect(splitAnswer(answer).said === answer, 'nothing sounds: the answer as it is');
});

check('an_answer_stays_on_the_pill_long_enough_to_read', () => {
    expect(readMs('Да.') === 4_000, 'a short one: 4 s');
    expect(readMs('а'.repeat(90)) === 6_000, '90 letters: 6 s');
    expect(readMs('а'.repeat(1000)) === 12_000, 'a long one: 12 s at most');
});

check('the_strip_shows_the_talk_first_then_the_answer_then_a_work_and_folds_a_question_into_the_line', () => {
    const now = 10_000_000;
    const base: StripInput = {
        now,
        voice: 'quiet',
        answeredUntil: 0,
        problemUntil: 0,
        readyUntil: 0,
        parked: false,
        questions: [],
        results: [],
        hover: false,
        index: 0,
    };
    const question = { id: 'work:q', seenAt: now - 1000, dotted: false };
    const result = { id: 'work:r', updatedAt: now - 2000, seenAt: now - 1000 };
    const line = stripShown(base);
    expect(line.kind === 'line' && !line.waiting, 'nothing goes on: the line, always there (28.11, the owner)');
    expect(stripShown({ ...base, voice: 'listening', questions: [question] }).kind === 'voice', 'a talk comes first');
    expect(stripShown({ ...base, answeredUntil: now + 1, questions: [question] }).kind === 'answered', 'then the answer is read');
    expect(stripShown({ ...base, problemUntil: now + 1, questions: [question] }).kind === 'problem', 'then the ear’s problem');
    expect(stripShown({ ...base, parked: true, questions: [question] }).kind === 'parked', 'a hanging thought is the talk’s');
    const both = stripShown({ ...base, questions: [question], results: [result] });
    expect(both.kind === 'question' && both.more === 1, 'a decision before a result, one more beside');
    const next = stripShown({ ...base, questions: [question], results: [result], index: 1 });
    expect(next.kind === 'result' && next.id === 'work:r', 'the circle «ещё» goes to the next');
    const late = { ...question, seenAt: now - ASK_FOR_MS - 1 };
    const folded = stripShown({ ...base, questions: [late] });
    expect(folded.kind === 'line' && folded.waiting === 'work:q', 'after 2 minutes the question is a light on the line');
    expect(stripShown({ ...base, questions: [{ ...question, dotted: true }] }).kind === 'line', 'its × folds it into the line');
    expect(stripShown({ ...base, questions: [late], hover: true }).kind === 'question', 'the mouse on the pill holds it');
    expect(stripShown({ ...base, results: [{ ...result, seenAt: now - DONE_FOR_MS - 1 }] }).kind === 'line', 'a result goes after 15 s');
    expect(stripShown({ ...base, results: [{ ...result, updatedAt: now - DONE_FRESH_MS - 1 }] }).kind === 'line', 'an old result never comes');
    expect(stripShown({ ...base, readyUntil: now + 1, questions: [question] }).kind === 'ready', 'a tap on the line: ready to listen');
});

// 04.12, the owner: a click beside the island while it thought stopped the talk, and its answer never came.
check('a_click_beside_folds_a_talk_that_thinks_and_its_answer_opens_the_island', () => {
    const now = 10_000_000;
    const base: StripInput = {
        now,
        voice: 'thinking',
        answeredUntil: 0,
        problemUntil: 0,
        readyUntil: 0,
        parked: false,
        questions: [],
        results: [],
        hover: false,
        index: 0,
    };
    expect(stripShown(base).kind === 'voice', 'a talk that thinks is open');
    expect(stripShown({ ...base, folded: true }).kind === 'line', 'folded, it is the line while it thinks');
    expect(stripShown({ ...base, voice: 'speaking', folded: true }).kind === 'line', 'or speaks');
    const late = { id: 'work:q', seenAt: now - ASK_FOR_MS - 1, dotted: false };
    const waits = stripShown({ ...base, folded: true, questions: [late] });
    expect(waits.kind === 'line' && waits.waiting === 'work:q', 'a work’s question still waits as the light');
    const asks = stripShown({ ...base, folded: true, questions: [{ ...late, seenAt: now - 1000 }] });
    expect(asks.kind === 'question', 'something new opens the island over a folded talk');
    expect(stripShown({ ...base, voice: 'quiet', answeredUntil: now + 1 }).kind === 'answered', 'its answer at the end is read');
    const page = source('src/screens/voice-strip.tsx');
    const dismiss = page.slice(page.indexOf('dismissRef.current = () =>'), page.indexOf("window.addEventListener('duowave-strip-close'"));
    expect(
        /goesOn = voice\.state === 'recognizing' \|\| voice\.state === 'thinking' \|\| voice\.state === 'speaking'/.test(dismiss) &&
            /if \(shown\.kind === 'voice' && goesOn\) \{[\s\S]*?setFolded\(true\);[\s\S]*?\} else if \(shown\.kind === 'voice' \|\| shown\.kind === 'parked'\) stop\(\);/.test(dismiss),
        'thinking or speaking it folds; listening, the microphone stops',
    );
    expect(/\(voice\.state === 'speaking' && was !== 'speaking'\) \|\|/.test(page), 'its answer beginning to sound opens the island');
    expect(/stoppedAt\.current > 3000 && !heardFolded/.test(page), 'an answer heard while folded is not opened again to read');
});

// 28.11, the owner: the answer stayed and did not go («бесит»). The mouse holds the pill, but not for ever: a window
// without the focus never hears that the mouse left, and the pill folds back into the line anyway.
check('the_mouse_holds_the_pill_but_not_for_ever', () => {
    const now = 10_000_000;
    const base: StripInput = {
        now,
        voice: 'quiet',
        answeredUntil: now - 1000,
        problemUntil: 0,
        readyUntil: 0,
        parked: false,
        questions: [],
        results: [],
        hover: false,
        index: 0,
    };
    expect(stripShown(base).kind === 'line', 'read out: the answer folds into the line');
    expect(stripShown({ ...base, hover: true }).kind === 'answered', 'the mouse on it: it stays a little');
    expect(stripShown({ ...base, hover: true, answeredUntil: now - HOVER_HOLD_MS - 1 }).kind === 'line', 'but not for ever');
    const asked = { id: 'work:q', seenAt: now - ASK_FOR_MS - HOVER_HOLD_MS - 1, dotted: false };
    expect(stripShown({ ...base, answeredUntil: 0, hover: true, questions: [asked] }).kind === 'line', 'a question too');
});

// 28.11, the owner: on a Mac with a notch the line merged into it and could not be seen; on other screens it should
// hang in the air. 04.12, the owner: under the notch it covered the tabs. At a notch it rests as Vorssaint's island
// does, the notch itself with a wing on each side; without one it floats inside the menu bar. Nothing below the bar.
check('the_line_rests_beside_the_notch_or_inside_the_menu_bar', () => {
    const notch = { width: 185, height: 32, bar: 32 };
    const rest = lineBox(notch, false);
    expect(rest.top === 0 && rest.height === notch.height, `from the top edge, as tall as the notch: ${JSON.stringify(rest)}`);
    expect(rest.width === notch.width + 2 * WING.rest, `a wing of ${WING.rest} on each side: ${rest.width}`);
    expect(lineBox(notch, true).width === rest.width, 'the waiting light takes the right wing, no wider');
    const hovered = lineBox(notch, false, true, '⌥ Пробел');
    expect(hovered.width > rest.width && hovered.height === rest.height, 'the mouse widens the wings, in the menu bar');
    expect((hovered.width - notch.width) / 2 >= keyWidth('⌥ Пробел') + 2 * WING.pad, 'the right wing holds the key');
    expect(lineBox(notch, false, true, '⌃⌥⇧ Пробел').width > hovered.width, 'a longer key, wider wings');
    const fit = lineFit(notch, true, '⌥ Пробел');
    expect(fit.height === notch.height && fit.width >= hovered.width, `the mouse is caught in the menu bar only: ${JSON.stringify(fit)}`);
    for (const bar of [24, 25, 30]) {
        const plain = { width: 0, height: 0, bar };
        for (const box of [lineBox(plain, false), lineBox(plain, true, true)]) {
            expect(box.top > 0 && box.top + box.height <= bar, `inside a menu bar of ${bar}: ${JSON.stringify(box)}`);
        }
        expect(lineFit(plain, true, '⌥ Пробел').height === bar, `no notch: the mouse is caught in the bar of ${bar}`);
    }
    expect(lineBox({ width: 0, height: 0 }, false).top > 0, 'the menu bar unknown: still off the edge');
    expect(
        lineBox({ width: 0, height: 0, bar: 24 }, false, true).width > lineBox({ width: 0, height: 0, bar: 24 }, false).width,
        'no notch: the mouse grows it a little',
    );
    // The shoulders: 0.19 of the height, at most 14, as Vorssaint's.
    expect(Math.abs(shoulderOf(32) - 6.08) < 0.01 && shoulderOf(200) === 14 && shoulderOf(-5) === 0, 'the shoulders follow the height');
    expect(islandTop(notch) === 0 && islandTop({ width: 0, height: 0, bar: 24 }) === 0, 'the island hangs from the top edge, with a notch or without (01.12)');
    // As in the design (board «Chosen»): the talk has no × — on the right is what goes on, fixed there.
    const page = source('src/screens/voice-strip.tsx');
    const talk = page.slice(page.indexOf('function voiceView('), page.indexOf('function problemView('));
    expect(talk.length > 0 && !/close:/.test(talk), 'no × while listening, thinking or speaking');
    expect(!/headOnTop|pill-top-head/.test(source('src/voice/pill.tsx')), 'the top row keeps only the mark and what goes on');
});

// Stage 6 of docs/plans/agent-first-decisions.md: the gateway keeps and rings the computer's timers. One that rings
// holds the island with its «Стоп» until it stops; the soonest going one counts down in the capsule.
check('a_ringing_timer_holds_the_island_and_a_going_one_counts_down_on_the_line', () => {
    const now = 10_000_000;
    const base: StripInput = {
        now,
        voice: 'quiet',
        answeredUntil: 0,
        problemUntil: 0,
        readyUntil: 0,
        parked: false,
        questions: [],
        results: [],
        hover: false,
        index: 0,
    };
    const question = { id: 'work:q', seenAt: now - 1000, dotted: false };
    expect(stripShown({ ...base, ringing: true }).kind === 'ringing', 'a ringing timer opens the island');
    expect(stripShown({ ...base, ringing: true, voice: 'listening' }).kind === 'voice', 'a «стоп» said to the computer is a talk, first');
    expect(stripShown({ ...base, ringing: true, answeredUntil: now + 1, questions: [question] }).kind === 'ringing', 'before an answer or a question');
    expect(stripShown({ ...base, ringing: true, hover: false, readyUntil: 0 }).kind === 'ringing', 'it stays: no time runs it out');

    expect(timerClock(42) === '0:42' && timerClock(179.2) === '3:00' && timerClock(725) === '12:05', 'minutes and seconds');
    expect(timerClock(3900) === '1:05:00' && timerClock(-3) === '0:00', 'from an hour, the hours too; never below zero');
    const timer = (id: string, endsAt: number, more: Partial<TimerView> = {}): TimerView => ({
        id,
        seconds: 600,
        left: Math.round((endsAt - now) / 1000),
        paused: false,
        endsAt,
        source: 'computer',
        ...more,
    });
    const timers = [timer('late', now + 300_000), timer('soon', now + 179_000), timer('held', now + 5_000, { paused: true }), timer('rings', now - 1_000, { ringing: true })];
    expect(timerCount(timers, now) === '2:59', `the soonest going one, none paused or ringing: ${timerCount(timers, now)}`);
    expect(timerCount([timer('held', now + 5_000, { paused: true })], now) === null && timerCount(undefined, now) === null, 'nothing goes: no count');

    const notch = { width: 185, height: 32, bar: 32 };
    const rest = lineBox(notch, false);
    const counting = lineBox(notch, false, false, undefined, '12:05');
    expect(counting.width > rest.width && (counting.width - notch.width) / 2 >= countWidth('12:05') + 2 * WING.pad, 'the count widens both wings');
    expect(lineBox(notch, false, true, '⌥ L', '12:05').width >= counting.width, 'under the mouse the capsule does not shrink');
    expect(lineFit(notch, false, '⌥ L', '1:05:00').width >= lineBox(notch, false, false, undefined, '1:05:00').width, 'the mouse is caught over all of it');
    const plain = { width: 0, height: 0, bar: 24 };
    expect(lineBox(plain, false, false, undefined, '2:59').width === lineBox(plain, false).width, 'in the menu bar the capsule holds it as it is');

    const page = source('src/screens/voice-strip.tsx');
    expect(/const onlyLine = front && tappedUntil <= now && shown\.kind !== 'ringing';/.test(page), 'over the window of DuoWave too');
    const dismiss = page.slice(page.indexOf('dismissRef.current = () =>'), page.indexOf("window.addEventListener('duowave-strip-close'"));
    expect(!/ringing|voiceTimersStop/.test(dismiss), 'a click beside does not stop a ringing timer');
    expect(/of\('asking'\)\.filter\(\(card\) => card\.from\.kind !== 'timer'\)/.test(page), 'its card in «Сейчас» is no work question on the island');
});

check('each_shoulder_starts_at_the_island_s_edge', () => {
    // WebKit draws a small SVG from where it starts and cuts its width to whole pixels. The left shoulder, drawn from
    // its outer side, ended a pixel short of the island: a light line between them while talking (owner 04.12).
    const pill = source('src/voice/pill.tsx');
    // One piece drawn twice (fix 10: it carries ScreenWave's edge too), so both are one shape.
    const piece = /const shoulder = [\s\S]*?class=\{`vpill-shoulder[\s\S]*?<path d="M10 0H0V10A10 10 0 0 1 10 0Z" \/>/.test(pill);
    expect(
        piece && /\{shoulder\(shoulderLeft\)\}\s*\{shoulder\(shoulderRight\)\}/.test(pill),
        'both shoulders are one shape, its black side against the island',
    );
    expect(
        /-half \+ under, ' scaleX\(-1\)'/.test(pill) && /half - under, ''/.test(pill),
        'the left one is mirrored at the edge, both a little under it',
    );
    expect(/\.vpill-shoulder \{[^}]*transform-origin: 0 0;/.test(source('src/ui/pill.css')), 'the mirror turns about the edge');
});

check('a_question_s_yes_is_the_lime_button_and_its_choices_stop_at_three', () => {
    const asked = cardButtons({
        cap: 'Разрешить команду?',
        buttons: [
            { text: 'Разрешить', tap: 'answer', with: { answer: 'yes' } },
            { text: 'Не разрешать', tap: 'answer', with: { answer: 'no' } },
        ],
    });
    expect(asked.buttons.length === 2 && asked.buttons[0].main && !asked.buttons[1].main, 'only «yes» is lime');
    const choice = cardButtons({
        choice: { tap: 'answer', options: ['а', 'б', 'в', 'г'].map((text, id) => ({ id: String(id), text })) },
    });
    expect(choice.buttons.length === 3 && choice.moreChoices, 'three choices, the rest in DuoWave');
    expect(JSON.stringify(choice.buttons[1].with) === '{"id":"1"}', 'a choice taps with its id');
    const later = cardButtons({
        buttons: [{ text: 'Не сейчас', tap: 'answer', with: { answer: 'later' } }],
        choice: { tap: 'answer', options: [{ id: '0', text: 'У реки' }, { id: '1', text: 'В центре' }] },
    });
    expect(later.buttons.map((button) => button.label).join() === 'У реки,В центре,Не сейчас', 'what does not answer the choice stands after it');
    // What it asks to allow stands over the buttons: the command, the sum; a row with no words is no line.
    expect(cardRows({ cap: 'Можно?', rows: [{ text: 'rm -rf build' }] }).join('|') === 'rm -rf build', 'the command');
    expect(cardRows({ rows: [{ text: 'Два места', value: '24 $' }, { text: ' ' }, {}] }).join('|') === 'Два места · 24 $', 'the sum');
    expect(cardRows({ cap: 'Что делать?' }).length === 0, 'nothing to show');
    const dangerous = cardButtons({ buttons: [{ text: 'Подтвердить на компьютере', tap: 'panel' }] });
    expect(!dangerous.buttons[0].main, 'a dangerous «yes» is never the lime button here');
});

check('the_pill_says_where_the_ai_thinks_and_which_tool_works_by_its_name_for_people', () => {
    expect(thinkPlace([]) === null, 'not thinking yet');
    const out = thinkPlace([
        { phase: 'recognize', at: 0, by: 'own' },
        { phase: 'think', at: 400, by: 'cloud', what: 'duowave-fast' },
        { phase: 'tool', at: 900, what: 'погода', app: 'weather-app' },
    ]);
    expect(out?.out === true && out.model === 'duowave-fast' && out.tool?.name === 'погода', JSON.stringify(out));
    expect(thinkPlace([{ phase: 'think', at: 0, by: 'own', what: 'qwen' }])?.out === false, 'at home');
    // The hand check of 11.12, finding 20: never an app's id; a tool with no name is a plain «Смотрю…».
    const nameless = thinkPlace([
        { phase: 'think', at: 0, by: 'own', what: 'qwen' },
        { phase: 'tool', at: 300, app: 'weather-app' },
    ]);
    expect(nameless?.tool !== undefined && nameless.tool.name === undefined, JSON.stringify(nameless));
    const back = thinkPlace([
        { phase: 'think', at: 0, by: 'own', what: 'qwen', ms: 300 },
        { phase: 'tool', at: 300, what: 'погода', ms: 200 },
        { phase: 'think', at: 500, by: 'own', what: 'qwen' },
    ]);
    expect(back?.tool === undefined, 'the tool is done: the AI thinks again');
    expect(voiceRu.looking('погода') === 'Смотрю: погода…' && voiceRu.looking() === 'Смотрю…', 'ru');
    expect(voiceEn.looking('weather') === 'Checking: weather…' && voiceEn.looking(undefined) === 'Checking…', 'en');
});

check('a_narrow_window_leaves_the_talk_its_room', () => {
    // The hand check of 11.12, finding 32: the kit table's names stuck only under the kit page's «Узкое окно» flag, and
    // a project's head took two or three rows of chips at 390 wide. Since the owner's variant Б (11.12) the head stands
    // in the top bar on a computer and is one row with «⋯» on a phone.
    const css = source('src/cards/cards.css');
    expect(!/is-narrow[^{]*k-cards-table/.test(css), 'the names do not wait for a narrow flag');
    expect(/\.k-cards-table-wrap\.is-over \.k-cards-table :is\(thead, tbody\) > tr > :first-child \{[^}]*position: sticky/.test(css), 'they stick whenever the table is wider than its place');
    expect(/useWiderThanPlace\(\)/.test(source('src/cards/parts.tsx')), 'the table measures its own wrap');
    const screen = source('src/screens/projects.tsx');
    expect(/<OnTopBar>/.test(screen), 'on a computer the head stands in the top bar');
    // Since the simpler hub (docs/plans/simpler-hub.md, decision 5) the name is the menu, on a phone as on a computer.
    expect(/class="k-proj-phone-head"/.test(screen) && /<MoreMenu title=\{title\} items=\{menu\} face=\{words\(top\)\}/.test(screen), 'on a phone one row, the name opens the menu');
    expect(/label: t\.folderChip\(total\)/.test(screen) && /label: tr\.desk\.projectDesk/.test(screen) && /label: tr\.hub\.pause/.test(screen), 'the folder, the desk and the pause are in the name\'s menu');
    expect(/end=\{card && <PlanButton /.test(screen), '«План и результаты» stand at the top bar\'s right');
    const projects = source('src/kit/areas/projects.css');
    expect(/\.k-proj-sub \{[^}]*flex: 0 100 auto/.test(projects), 'the line under the name gives way first');
    const frame = source('src/kit/frame.tsx');
    expect(/takers > 0 \? null : <h1 class="k-top-title">/.test(frame), 'the place\'s name gives way to the page\'s');
});

check('the_line_under_a_project_s_title_is_the_board_s_in_the_head_and_the_list', () => {
    // The hand check of 11.12, finding 30: the rhythm «Каждый день в 08:00» was in the board's `sub` and on no screen.
    const projects = source('src/screens/projects.tsx');
    expect(/const sub = \[band\.card \? band\.card\.row\.sub : thread\.sub,/.test(projects), 'the head takes the board\'s line');
    // Since the sketch's list (owner 18.12) a row is its name and its mark: the line is the row's hint.
    expect(/title=\{row\.sub \? `\$\{row\.sub\} · \$\{words\}` : words\}/.test(projects), 'the list shows the same line');
    expect(!/projectLead/.test(projects), 'the panel adds nothing of its own there');
});

check('what_holds_a_work_comes_from_the_hub_and_the_strip_never_covers_its_card', () => {
    // The hand check of 11.12, finding 24: the strip knew the holding kinds by a list of its own, and an agent's own
    // question got no strip. The hub says `holds`; the strip about a work stands back where its card is on screen.
    const flow = source('src/voice/flow.tsx');
    expect(!/HOLDING|'permission', 'plan'/.test(flow), 'no list of kinds in the strip');
    expect((flow.match(/work\.holds/g) ?? []).length >= 2, 'the hub says what holds a work');
    const strip = source('src/voice/strip.tsx');
    expect(/message\.work && shown\(message\.work\)\) return null/.test(strip), 'not drawn over the card that asks it');
    expect(/noteWorksShown\(/.test(source('src/screens/chat.tsx')), 'a conversation says which works it shows');
});

check('the_no_web_hint_names_the_agents_with_no_way_to_the_web', () => {
    // The hand check of 11.12, finding 22: «агенты отвечают по памяти» while the main agent read the web on its own Mac.
    const agent = (id: string, title: string, kind: ListedAgent['kind']): ListedAgent => ({ id, title, kind, ready: true, computer: kind !== 'simple' });
    const box = agent('agent-a', 'Агент', 'box');
    const simple = agent('agent-s', 'Простой агент', 'simple');
    expect(JSON.stringify(offWeb([box, simple], false)) === '["Простой агент"]', 'one on its own computer is not named');
    expect(offWeb([box], false).length === 0, 'every agent reaches the web: no hint');
    expect(offWeb([box, simple], true).length === 0, 'a search connected: every agent reaches it');
    expect(setAgentRu.noWebSearch(['Простой агент']).startsWith('Поиска в интернете нет: «Простой агент» отвечает по памяти'), 'one');
    expect(setAgentRu.noWebSearch(['А', 'Б', 'В']).includes('«А», «Б» и «В» отвечают'), 'several');
    expect(/offWeb\(/.test(source('src/screens/set/connections.tsx')), 'the hint is built from what each agent reaches');
});

check('a_card_s_file_and_a_work_s_file_sheet_are_one_file_view_with_the_same_words', () => {
    // The hand check of 11.12, finding 23: the card said «Сохранено в «Документы» как «sun.png»», the sheet «Сохранено в
    // Документы/sun (2).png», and the card's «Открыть» said nothing after it opened the file.
    const part = source('src/cards/file-part.tsx');
    const sheet = source('src/screens/ask-sheet.tsx');
    for (const [name, text] of [['file-part', part], ['ask-sheet', sheet]] as const) {
        expect(/tr\.cards\.fileOpened/.test(text), `${name} says «Открыто» in the one words`);
        expect(/tr\.cards\.fileSaved\(/.test(text), `${name} says «Сохранено в «Документы» как «…»» in the one words`);
    }
    expect(/openHomeFile\(/.test(sheet), 'the sheet opens a file as the card does');
    expect(!/keptAt/.test(sheet) && !/keptAt/.test(source('src/i18n/locales/ru/ask.ts')), 'no second words for «saved»');
});

check('the_chat_s_live_line_takes_what_the_hub_says_is_done_and_an_older_hub_s_tool', () => {
    const send = source('src/chat/send.ts');
    expect(/event\.type === 'tool' && !tells/.test(send) && /item\.doing = doingOfTool\(event\)/.test(send), 'a tool speaks only for a hub that tells nothing more');
    expect(/item\.doing = \{ kind: event\.kind, site: event\.site, name: event\.name \}/.test(send), 'the line takes what is done as it comes');
    const chat = source('src/screens/chat.tsx');
    expect(/<LiveLine doing=\{item\.doing\} since=\{item\.at\} \/>/.test(chat) && !/voice\.looking/.test(chat), 'one line says it, in its own words');
});

check('the_strip_window_page_is_see_through_and_posts_its_pill_s_box', () => {
    const page = source('src/screens/voice-strip.tsx');
    expect(/api\.voiceStrip\(/.test(page), 'the page tells the app its pill’s box');
    expect(/background: transparent !important/.test(source('src/ui/voice-strip.css')), 'nothing but the pill is painted');
    expect(/addEventListener\('duowave-strip'/.test(page), 'the app tells the page where the mouse is and what is in front');
    const pill = source('src/voice/pill.tsx');
    // 28.11, the owner: the 3D Deevi looked poor this small; the simple live mark has states of its own.
    expect(/mountDivi\(/.test(pill) && !/<Mascot/.test(pill), 'the pill shows the live DuoWave mark, not the 3D Deevi');
    // 28.11: the answer ran off the right edge. WebKit does not wrap text inside a <button>: rows are never in one.
    expect(!/<button[^>]*class="vpill-rows/.test(pill), 'the rows are not inside a button');
    // 28.11, the owner, in the app: the content stood in a narrow column, the icon and the level were not at the edges,
    // the buttons wrapped. The panel's own small chips are «.pill» (glass.css: inline-flex, padding, bold): the island
    // took them on. Its classes are its own now.
    expect(!/class=(?:"|\{`)pill[\s"`-]/.test(pill), 'no «pill» class of the panel’s chips on the island');
    // And «размыто, когда уже зафиксировано»: an entrance that kept its end (both) left the text on a layer rastered
    // mid-move. Entrances keep only their start.
    const css = source('src/ui/pill.css');
    const enters = css.match(/\.vpill-in\.enter-[a-z]+ \{[^}]*\}/g) ?? [];
    expect(enters.length === 3 && enters.every((rule) => /backwards/.test(rule)), 'entrances leave no blur or scale behind');
    // 28.11, the owner: Escape or a click elsewhere folds the open island. The app catches both while the page says
    // the island is open, and tells the page.
    expect(/open: true/.test(page) && /addEventListener\('duowave-strip-close'/.test(page), 'the page says when it is open and folds on close');
    expect(/white-space: normal/.test(source('src/ui/pill.css')), 'the pill wraps its lines');
});

// 01.12, the owner: the island lagged on a press and sometimes flickered. After drip (github.com/jrnxf/drip): springs
// that add up, so a change mid-move goes on from where the island is, as fast as it was going.
check('the_island_s_springs_go_on_from_where_they_are_when_the_target_changes', () => {
    const grow = ISLAND_SPRINGS.grow.height;
    expect(Math.abs(1 - springProgress(grow, settlingTime(grow))) <= 0.001, 'a spring has settled by its settling time');
    expect(springProgress(grow, 0.2) > 0.5 && springProgress(ISLAND_SPRINGS.shrink.height, 10) === 1 - 0, 'it moves and ends');
    const value = new SpringValue(26);
    value.animate(110, grow, 0);
    const turn = 0.12;
    const step = 1e-5;
    const before = value.value(turn);
    const speedBefore = (value.value(turn) - value.value(turn - step)) / step;
    value.animate(60, ISLAND_SPRINGS.shrink.height, turn);
    const after = value.value(turn);
    const speedAfter = (value.value(turn + step) - value.value(turn)) / step;
    expect(Math.abs(after - before) < 1e-9, `no jump at the new target: ${before} → ${after}`);
    expect(Math.abs(speedAfter - speedBefore) / Math.abs(speedBefore) < 0.05, `the same speed: ${speedBefore} → ${speedAfter}`);
    expect(Math.abs(value.target - 60) < 1e-9 && Math.abs(value.value(5) - 60) < 0.01, 'it ends at the new target');
    expect(value.settled(5) && value.end === null, 'and rests there');
});

check('the_island_keeps_its_rows_and_shows_the_talk_at_once', () => {
    // A row that comes or goes above another does not mount the other again.
    const keys = (rows: Array<{ t: string }>) => rowKeys(rows).map(([key]) => key).join(' ');
    expect(keys([{ t: 'sub' }, { t: 'buttons' }]) === 'sub-0 buttons-0', 'kind and count');
    expect(keys([{ t: 'you' }, { t: 'sub' }, { t: 'chip' }]) === 'you-0 sub-0 chip-0', 'the place is not in the key');
    expect(keys([{ t: 'sub' }, { t: 'sub' }]) === 'sub-0 sub-1', 'two of a kind');
    // «Говорить» on the island: it shows the talk before the ear answers, instead of folding into the capsule.
    const base: StripInput = {
        now: 1_000_000,
        voice: 'quiet',
        answeredUntil: 0,
        problemUntil: 0,
        readyUntil: 0,
        parked: false,
        questions: [],
        results: [],
        hover: false,
        index: 0,
    };
    expect(stripShown(base).kind === 'line', 'nothing goes on: the line');
    expect(stripShown({ ...base, pressed: true }).kind === 'voice', 'pressed: the talk at once');
    const strip = source('src/screens/voice-strip.tsx');
    expect(!/SHRINK_AFTER_MS/.test(strip), 'the window is not resized after the island: it has one size (strip.rs)');
    const css = source('src/ui/pill.css');
    expect(!/filter: blur/.test(css), 'nothing blurs: a blur is drawn again on every frame');
    expect(!/transition:\s*width/.test(css), 'the box is not a CSS transition: it springs from where it is');
});

check('the_panel_opens_where_it_was_left_without_a_link_s_one_off_words', () => {
    // 29.11, the owner: the app closed and opened again comes back to the section and tab it was on.
    const kept = new Map<string, string>();
    const box = globalThis as { localStorage?: unknown };
    box.localStorage = {
        getItem: (key: string) => kept.get(key) ?? null,
        setItem: (key: string, value: string) => void kept.set(key, value),
        removeItem: (key: string) => void kept.delete(key),
    };
    try {
        expect(lastPlace() === null, 'nothing is kept before the first move');
        rememberPlace({ section: 'skills', tab: 'works', item: 'w-1', query: { install: '', on: 'station' } });
        const expected = parsePlace(hashOf({ section: 'skills', tab: 'works', item: 'w-1', query: { on: 'station' } }));
        const back = lastPlace();
        expect(JSON.stringify(back) === JSON.stringify(expected), `the section, its tab and item, no «install»: ${JSON.stringify(back)}`);
    } finally {
        delete box.localStorage;
    }
});

check('every_former_address_leads_to_its_new_place', () => {
    // docs/plans/one-interface.md, stage 2: the site, notices, the search and old bookmarks open the panel by address.
    // docs/plans/simpler-hub.md, stage 2: the dock «Чат · Задачи · Стол» and «Дом»; the list and the catalog are the
    // cube's window (`#/cube/…`, opened over the place by app.tsx); projects are chats; works and tasks are «Задачи».
    const table: Array<[string, string]> = [
        ['#/home', '#/home'],
        ['#/desk', '#/desk'],
        ['#/desk/t-1', '#/desk/t-1'],
        ['#/apps', '#/desk'],
        ['#/apps/desk', '#/desk'],
        ['#/apps/desk/t-1', '#/desk/t-1'],
        ['#/apps/list', '#/cube/mine'],
        ['#/apps/list?schedule', '#/settings/persona/schedule?schedule'],
        ['#/apps/catalog', '#/cube/catalog'],
        ['#/apps/catalog/p-4?install', '#/cube/catalog/p-4?install'],
        ['#/apps/ext/tab-1', '#/apps/ext/tab-1'],
        ['#/projects', '#/chat'],
        ['#/projects/w-w1a2b3c4d', '#/tasks/w-w1a2b3c4d'],
        ['#/works', '#/tasks'],
        ['#/works/folders', '#/tasks/folders'],
        ['#/works/w1a2b3c4d/journal', '#/tasks/w1a2b3c4d/journal'],
        ['#/tasks', '#/tasks'],
        ['#/tasks/w-w1a2b3c4d', '#/tasks/w-w1a2b3c4d'],
        ['#/magicplace', '#/cube/catalog'],
        ['#/magicplace/store?kind=word', '#/cube/catalog?kind=word'],
        ['#/character', '#/settings/persona'],
        ['#/character/brain', '#/settings/thinking'],
        ['#/character/voice', '#/settings/persona'],
        ['#/character/memory/house', '#/settings/memory/house'],
        ['#/character/characters/p-0a1b2c3d4e5f', '#/settings/persona/p-0a1b2c3d4e5f'],
        ['#/mind/characters/p-0a1b2c3d4e5f?install', '#/cube/catalog/p-0a1b2c3d4e5f?install'],
        ['#/brain', '#/settings/persona'],
        ['#/voice/recognition', '#/settings/talk?row=hearing'],
        ['#/skills', '#/cube/mine'],
        ['#/skills/installed/p-1', '#/cube/mine/p-1'],
        ['#/skills/connectors/telegram', '#/cube/mine/connection:telegram'],
        // Stage 3 of the simpler hub: «Подключения» and «Наборы» are groups of «Мои».
        ['#/settings/connections', '#/cube/mine'],
        ['#/settings/connections/mcp:m-1', '#/cube/mine/connection:mcp:m-1'],
        ['#/settings/agent/set:s-1', '#/cube/mine/set:s-1'],
        ['#/settings/agent', '#/settings/agent'],
        ['#/skills/workshop/d-1', '#/apps/workshop/d-1'],
        ['#/skills/catalog', '#/cube/catalog'],
        ['#/magicplace/store/p-2', '#/cube/catalog/p-2'],
        ['#/house/packages/p-3?install', '#/cube/catalog/p-3?install'],
        ['#/workshop/drafts/d-2', '#/apps/workshop/d-2'],
        ['#/journal', '#/settings/journal'],
        ['#/egress', '#/settings/privacy/egress'],
        // Stage 4: the devices and the summary are «Дом».
        ['#/settings/station', '#/home/devices'],
        ['#/settings/devices', '#/home/devices'],
        ['#/settings/devices/add?kind=turbo', '#/home/devices/add?kind=turbo'],
        ['#/settings/devices/h-1', '#/home/devices/h-1'],
        ['#/settings/overview', '#/home'],
        ['#/home', '#/home'],
        ['#/settings/hearing', '#/settings/talk?row=hearing'],
        ['#/settings/dev', '#/settings/developer'],
        ['#/settings/updates', '#/settings/app?row=updates'],
        ['#/settings/folders', '#/folders'],
        // Stage 5: the pages of the six groups.
        ['#/settings/model/spend', '#/settings/thinking/spend'],
        ['#/settings/privacy/history', '#/settings/journal'],
        ['#/settings/voice', '#/settings/talk'],
        // docs/plans/settings-simple.md: nine pages; a former page is a row or the fold of one of them.
        ['#/settings/look', '#/settings/app'],
        ['#/settings/language', '#/settings/app?row=language'],
        ['#/settings/time', '#/settings/persona?row=quiet'],
        ['#/settings/time/schedule', '#/settings/persona/schedule'],
        ['#/settings/privacy/away', '#/settings/privacy?row=away'],
        ['#/settings/access/people', '#/settings/access'],
        ['#/settings/access/outside', '#/settings/access/outside'],
        ['#/settings/roles', '#/settings/thinking'],
        ['#/chat', '#/chat'],
        ['#/chat/t-1', '#/chat/t-1'],
        ['#/projects/t-1', '#/chat/t-1'],
        ['#/works/w1a2b3c4d', '#/tasks/w1a2b3c4d'],
    ];
    for (const [old, now] of table) {
        const place = parsePlace(old);
        expect(!!place && hashOf(place) === now, `${old} leads to ${now}, not ${place ? hashOf(place) : 'nowhere'}`);
    }
    // Since the devices round a second computer shows the one shell too (one-interface-devices.md, D7): no former moves.
});

check('the_island_shows_a_speaker_s_question_and_keeps_its_answer_to_read', () => {
    const at = Date.parse('2026-12-01T09:00:00Z');
    const trip = (over: Partial<RequestView>): RequestView => ({ id: 'r', device: 'h:1', kind: 'voice', mode: 'own', status: 'active', startedAt: '2026-12-01T09:00:00Z', steps: [], ...over });
    expect(speakerTurn([trip({ phase: 'listen', partial: 'как дела' })], at)?.phase === 'listen', 'a speaker that listens');
    expect(speakerTurn([trip({ phase: 'think', text: 'как дела' })], at)?.phase === 'think', 'a speaker that thinks');
    expect(speakerTurn([trip({ device: 'computer', phase: 'listen' })], at) === null, 'the computer\'s own ear is not the speaker');
    expect(speakerTurn([trip({ device: 'phone:dial-1a2b', phase: 'listen' })], at)?.phone === true, 'a phone\'s talk is the phone, not a speaker');
    expect(speakerTurn([trip({ phase: 'listen' })], at)?.phone === false, 'a speaker is a speaker');
    const ended = trip({ status: 'answered', ms: 3000, text: 'как дела', answer: 'Хорошо.' });
    expect(speakerTurn([ended], at + 4000)?.phase === 'answered', 'the answer stays to read');
    expect(speakerTurn([ended], at + 60_000) === null, 'and goes');
});

// ─── Dictation (docs/plans/dictation.md, Д6 and Д7) ──────────────────────────────────────────────────────────────────

check('the_dictation_pill_follows_the_stream_and_goes_clear_by_itself', () => {
    const run = (events: DictationEvent[], at = 1_000): PillState => events.reduce<PillState>((state, event) => dictation.pillNext(state, event, at), dictation.PILL_IDLE);
    const held = run([{ type: 'listening', handsFree: false, trying: false, microphone: 'Built-in', fellBack: false }, { type: 'level', level: -20 }, { type: 'text', text: 'привет' }]);
    expect(held.phase === 'listening' && !held.handsFree && held.text === 'привет' && held.wave.heard[0] === 1, 'a held dictation shows its wave and its words');
    // The key held, then released quickly: the gateway says «listening» again, hands-free. The timer and the words stay.
    const free = dictation.pillNext(held, { type: 'listening', handsFree: true, trying: false, microphone: 'Built-in', fellBack: false }, 5_000);
    expect(free.handsFree && free.text === 'привет' && free.since === held.since, 'going hands-free keeps the timer and the words');
    const soon = dictation.pillNext(free, { type: 'soon', left: 15 }, 6_000);
    expect(soon.soonUntil === 21_000, 'the ceiling counts down from its seconds');
    const done = dictation.pillNext(dictation.pillNext(soon, { type: 'finishing' }, 7_000), { type: 'done', ending: 'inserted', words: 1, seconds: 6 }, 8_000);
    expect(done.phase === 'done' && done.until === 8_000 + dictation.DONE_FOR_MS, 'an insertion stays as long as the app keeps the window');
    expect(dictation.pillAt(done, 8_000 + dictation.DONE_FOR_MS).phase === 'idle', 'and the page goes clear by itself');
    const deaf = dictation.pillNext(dictation.PILL_IDLE, { type: 'done', ending: 'not_ready', words: 0, seconds: 0 }, 0);
    expect(deaf.until === dictation.PROBLEM_FOR_MS, 'a problem stays longer');
    expect(dictation.pillNext(dictation.PILL_IDLE, { type: 'done', ending: 'cancelled', words: 0, seconds: 0 }, 0).until === dictation.CANCELLED_FOR_MS, 'Esc only nods');
    // After a test the app hides the pill as after a dictation, and the page goes clear with it.
    const tried = run([{ type: 'tried', text: 'x', seconds: 1, words: 1, perMinute: 60, recognizedMs: 300, atHome: true, model: 'm' }], 0);
    expect(tried.phase === 'tried' && dictation.pillAt(tried, dictation.DONE_FOR_MS).phase === 'idle', 'a test result goes after 2 s too');
    // A microphone that opens is not listening yet; its zeros do not say so, its first real sound does.
    const start = { handsFree: false, trying: false, microphone: 'Headset', fellBack: false };
    const opening = run([{ type: 'opening', ...start }, { type: 'queue', left: 1 }, { type: 'level', level: -60 }]);
    expect(opening.phase === 'opening' && opening.queue === 1, 'an opening microphone does not say «Слушаю»');
    const hears = dictation.pillNext(opening, { type: 'listening', ...start }, 1_600);
    expect(hears.phase === 'listening' && hears.since === 1_600 && hears.queue === 1, 'the timer counts from its first sound, the queue stays');
    // The one before ended meanwhile: one that went in is only counted off, one that did not is named for a moment.
    const inOrder = dictation.pillNext(hears, { type: 'queue', left: 0, ending: 'inserted' }, 2_000);
    expect(inOrder.phase === 'listening' && inOrder.queue === 0 && inOrder.note === undefined, 'an earlier one that went in');
    const missed = dictation.pillNext(hears, { type: 'queue', left: 0, ending: 'kept' }, 2_000);
    expect(missed.phase === 'listening' && missed.note === 'kept' && missed.noteUntil === 2_000 + dictation.NOTE_FOR_MS, 'an earlier one that did not');
    const kept = dictation.pillNext(hears, { type: 'done', ending: 'kept', words: 0, seconds: 9, kept: '17' }, 0);
    expect(kept.kept === '17' && kept.until === dictation.KEPT_FOR_MS && dictation.endingKind('kept') === 'problem', '«Ещё раз» stays long enough to press');
    // The window opened after the dictation began (its first event was missed): the level alone shows it.
    expect(dictation.pillNext(dictation.PILL_IDLE, { type: 'level', level: -30 }, 0).phase === 'listening', 'a dictation already going on is shown');
    expect(dictation.pillNext(dictation.pillNext(dictation.PILL_IDLE, { type: 'finishing' }, 0), { type: 'level', level: -10 }, 0).phase === 'finishing', 'a late level does not undo «Думаю…»');
    // The wave is measured against the room and the voice, so a quiet microphone moves it as a loud one does.
    const wave = (levels: number[]) => levels.reduce(dictation.waveNext, dictation.PILL_IDLE.wave);
    const room = (db: number): number[] => Array.from({ length: 40 }, (_, at) => db + (at % 3));
    for (const [noise, voice] of [[-50, -25], [-60, -38], [-72, -50]]) {
        const quiet = dictation.waveBars(wave(room(noise)));
        expect(quiet.length === dictation.WAVE_BARS && quiet.every((height) => height < 0.2), `a quiet room at ${noise} dB is low bars`);
        const speaks = dictation.waveBars(wave([...room(noise), voice, voice, voice, voice]));
        expect(speaks[3] > 0.6 && speaks[0] > 0.4, `speech at ${voice} dB fills the wave: ${speaks}`);
    }
    const begins = dictation.waveBars(wave([...room(-60), -30]));
    expect(begins[3] > 0.8 && begins[2] < 0.2 && begins[4] < 0.2, 'a sound begins in the middle');
    const passed = dictation.waveBars(wave([...room(-60), -30, -60, -60]));
    expect(passed[3] < 0.2 && passed[1] > 0.6 && passed[1] === passed[5], 'and runs to both ends');
    expect(dictation.waveBars(wave([-120, -120])).every((height) => height === 0.14), 'zeros are still bars');
    expect(dictation.clockOf(65_000) === '01:05' && dictation.clockOf(-1) === '00:00', 'the timer is mm:ss');
    const more = dictation.runOf('раз два', ' раз  два три');
    expect(more.stood === 'раз два' && more.fresh === ' три', 'only the new words run in');
    expect(dictation.runOf('Раз два.', 'Раз два, три').fresh === ', три', 'an end that changed is new');
    const long = dictation.runOf('а'.repeat(500), 'а'.repeat(500) + 'б');
    expect(long.stood.length === 80 && long.fresh === 'б', 'the line keeps only what may be seen');
    expect(dictation.runOf('', 'а'.repeat(5_000)).fresh.length === 240, 'a page opened late does not run the whole text');
    expect(dictation.runMs(10) === 200 && dictation.runMs(320) === 2_000 && dictation.runMs(9_000) === 4_000, 'the line runs at a pace');
});

check('the_test_window_takes_only_tests', () => {
    const ready: TryState = { phase: 'ready' };
    const elsewhere = dictation.tryNext(ready, { type: 'listening', handsFree: false, trying: false, microphone: 'm', fellBack: false });
    expect(elsewhere.phase === 'ready', 'a dictation in another program is not the test');
    expect(dictation.tryNext(ready, { type: 'done', ending: 'inserted', words: 3, seconds: 2 }).phase === 'ready', 'nor is its ending');
    expect(dictation.tryNext(ready, { type: 'opening', handsFree: false, trying: true, microphone: 'm', fellBack: false }).phase === 'starting', 'the test waits for the microphone');
    const listening = dictation.tryNext(ready, { type: 'listening', handsFree: false, trying: true, microphone: 'm', fellBack: false });
    const heard = dictation.tryNext(listening, { type: 'text', text: 'давай в среду' });
    expect(heard.phase === 'listening' && heard.text === 'давай в среду', 'the test shows the words as they come');
    const thinking = dictation.tryNext(heard, { type: 'finishing' });
    expect(thinking.phase === 'thinking' && thinking.text === 'давай в среду', 'then thinks');
    const result = dictation.tryNext(thinking, { type: 'tried', text: 'Давай в среду.', seconds: 2, words: 3, perMinute: 90, recognizedMs: 400, atHome: true, model: 'gigaam' });
    expect(result.phase === 'result' && result.tried.recognizedMs === 400, 'and shows its result');
    expect(dictation.tryNext(thinking, { type: 'done', ending: 'recognition_failed', words: 0, seconds: 2 }).phase === 'ended', 'a failed test says why');
});

check('the_dictation_key_is_written_as_the_gateway_and_the_app_both_read_it', () => {
    const press = (code: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) =>
        dictation.keyFromPress({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });
    const key = (result: ReturnType<typeof press>): string | undefined => (result && 'key' in result ? result.key : undefined);
    const problem = (result: ReturnType<typeof press>): string | undefined => (result && 'problem' in result ? result.problem : undefined);
    expect(key(press('Space', { altKey: true, shiftKey: true })) === 'Alt+Shift+Space', 'the usual combination');
    expect(key(press('KeyD', { ctrlKey: true, altKey: true, shiftKey: true, metaKey: true })) === 'Control+Alt+Shift+Super+D', 'the modifiers in one order, the key last');
    expect(press('AltRight', { altKey: true }) === null, 'a modifier waits for the rest');
    expect(problem(press('KeyA')) === 'types' && problem(press('KeyA', { shiftKey: true })) === 'types', 'a key that types is no dictation key');
    expect(key(press('F13')) === 'F13' && problem(press('F13', { shiftKey: true })) === 'types' && problem(press('F5')) === 'types', 'only F13–F20 alone');
    expect(problem(press('KeyV', { metaKey: true })) === 'editing' && problem(press('KeyV', { ctrlKey: true })) === 'editing', 'never the paste the dictation itself presses');
    expect(key(press('KeyV', { metaKey: true, altKey: true })) === 'Alt+Super+V', 'with another modifier it is free');
    // Both readers: handy-keys at the gateway, global-hotkey in the app. «[» and «`» both read, «LeftBracket» only one.
    expect(key(press('BracketLeft', { altKey: true })) === 'Alt+[' && key(press('Backquote', { altKey: true })) === 'Alt+`', 'signs as both read them');
    expect(problem(press('Numpad1', { altKey: true })) === 'unknown' && problem(press('IntlBackslash', { altKey: true })) === 'unknown', 'no key one reader lacks');
    expect(dictation.keyParts('AltRight').side === 'AltRight' && dictation.keyParts('OptRight').side === 'AltRight' && dictation.keyParts('fn').side === 'Fn', 'a modifier alone, by any of its names');
    expect(dictation.sameKey('opt+shift+space', 'Alt+Shift+Space') && !dictation.sameKey('AltRight', 'Alt+Shift+Space'), 'one key written two ways');
    expect(!dictation.sideKeys('windows').includes('Fn') && !dictation.sideKeys('linux').includes('MetaRight') && dictation.sideKeys('mac').includes('Fn'), 'fn and right ⌘ only on a Mac');
    expect(dictation.defaultKey('mac') === 'Alt+Space' && dictation.defaultKey('windows') === 'Control+Shift+Space', 'the usual key as the gateway has it');
});

// The talk key and the dictation key are never one key (owner, 19.12): each choice refuses the other's, and dictation
// switched on over the talk key takes a spare combination.
check('talk_key_and_dictation_key_never_share', () => {
    const talk = (code: string, mods: { alt?: boolean; ctrl?: boolean; shift?: boolean; meta?: boolean } = {}) => ({
        code,
        alt: !!mods.alt,
        ctrl: !!mods.ctrl,
        shift: !!mods.shift,
        meta: !!mods.meta,
    });
    const altShiftSpace = talk('Space', { alt: true, shift: true });
    expect(keysClash(altShiftSpace, 'Alt+Shift+Space') && keysClash(altShiftSpace, 'opt+shift+space'), 'one combination, any spelling');
    expect(!keysClash(talk('Space', { alt: true }), 'Alt+Shift+Space') && !keysClash(altShiftSpace, 'AltRight'), 'other keys are free');
    expect(keysClash(talk('KeyD', { meta: true, shift: true }), 'Shift+Super+D'), 'letters and ⌘ as dictation writes them');
    expect(freeDictationKey(talk('Space', { alt: true }), 'Alt+Shift+Space', 'mac') === 'Alt+Shift+Space', 'no clash keeps the chosen key');
    expect(freeDictationKey(altShiftSpace, 'Alt+Shift+Space', 'mac') === 'Alt+Space', 'a clash takes the usual key');
    expect(freeDictationKey(talk('Space', { alt: true }), 'Alt+Space', 'mac') === 'Alt+Shift+Space', 'and the first spare one where the talk holds that');
    const ctrlShiftSpace = talk('Space', { ctrl: true, shift: true });
    expect(freeDictationKey(ctrlShiftSpace, 'Control+Shift+Space', 'windows') === 'Control+Alt+Space', 'the same on Windows');
    for (const file of ['src/screens/onb/key-picker.tsx', 'src/screens/onb/key-rows.tsx', 'src/screens/voice-input.tsx', 'src/screens/dictation.tsx'])
        expect(/keysClash|freeDictationKey/.test(source(file)), `${file} keeps the two keys apart`);
});

// The talk key on a Mac is the right ⌥ alone (owner, 26.12). It types letters with other keys: only a tap and a hold with
// nothing else count, as crates/duowave-dictation/src/talk.rs has it for every program.
check('the_right_option_alone_is_a_tap_a_hold_or_nothing', () => {
    expect(isLone(usualTalkKey(true)) && usualTalkKey(false) === SPARE_TALK_KEY, 'the usual key on a Mac and elsewhere');
    const definitions = readFileSync(new URL('../../crates/duowave-base/src/settings/definitions.rs', import.meta.url), 'utf8');
    for (const name of ['AltRight', 'MetaRight', 'ControlRight'])
        expect(isLone(loneKey(name)) && new RegExp(`LONE_TALK_KEYS.*"${name}"`).test(definitions), `${name} on both sides`);
    for (const name of ['AltRight', 'Alt+Space', 'Control+Alt+K', 'Shift+Command+1', 'Alt+F5']) {
        const key = keyFromName(name);
        expect(!!key && keyName(key) === name, `${name} there and back`);
    }
    expect(keyFromName('Hyper+Ы') === null, 'an unknown name is no key');
    const held = { altKey: true, ctrlKey: false, metaKey: false, shiftKey: false };
    expect(!othersHeld({ code: 'AltRight', ...held }) && othersHeld({ code: 'AltRight', ...held, shiftKey: true }), 'its own flag is not another modifier');

    const did: string[] = [];
    let waiting: Array<() => void> = [];
    const pass = (): void => {
        const jobs = waiting;
        waiting = [];
        for (const job of jobs) job();
    };
    const key = lonePress({ press: () => did.push('press'), release: (ms) => did.push(`release ${ms}`), drop: () => did.push('drop') }, (job) => void waiting.push(job));
    const took = (): string => did.splice(0).join(', ');
    key.down(0);
    key.up(90);
    pass();
    expect(took() === 'press, release 90', 'a tap');
    key.down(1000);
    pass();
    key.up(3000);
    expect(took() === 'press, release 2000', 'a hold, measured from the press');
    key.down(4000);
    key.other();
    pass();
    key.up(4100);
    expect(took() === '', 'a letter typed with it opens nothing');
    key.down(5000);
    pass();
    key.other();
    key.up(6000);
    expect(took() === 'press, drop', 'typed slowly: what was heard is dropped');
    expect(keysClash(loneKey('AltRight'), 'OptRight') && !keysClash(loneKey('AltRight'), 'Alt+Shift+Space'), 'the dictation key is another one');
    expect(freeDictationKey(loneKey('AltRight'), 'AltRight', 'mac') === 'Alt+Space', 'dictation switched on over it takes its usual key');
});

check('dictation_has_its_settings_page_and_its_see_through_pill_page', () => {
    const pages = source('src/screens/set/pages.tsx');
    expect(/\{ id: 'dictation', icon: KDictation, group: 'app', Page: DictationSetPage, shown: dictationShown, parent: 'features' \}/.test(pages), '«Диктовка» is a page of «Возможности», only when the app gave its hands');
    expect(/useDictationShown\(\)/.test(source('src/screens/set/frame.tsx')), 'the list is drawn again when the page comes');
    for (const language of ['ru', 'en']) {
        expect(/dictation: \{ title:/.test(source(`src/i18n/locales/${language}/one.ts`)), `the page has its title in ${language}`);
        expect(/import dictation from '\.\/dictation';/.test(source(`src/i18n/locales/${language}/index.ts`)), `the texts are registered in ${language}`);
    }
    const main = source('src/main.tsx');
    expect(/#\\\/dictation-pill/.test(main) && /<DictationPillPage /.test(main), 'the app opens the pill at #/dictation-pill');
    expect(/\.dpill-root[^{]*\{[^}]*background: transparent !important/.test(source('src/ui/dictation-pill.css')), 'nothing but the pill is painted');
    const pill = source('src/voice/dictation-pill.tsx');
    // The pill only reads the stream: it never inserts, copies or changes anything. Its buttons finish the dictation.
    expect(!/copyLastDictation|setDictation|tryDictation|new EventSource/.test(pill), 'the pill reads the stream and inserts nothing');
    expect(/class=(?:"|\{`)dpill/.test(pill) && !/class=(?:"|\{`)pill[\s"`-]/.test(pill), 'its classes are its own, not the panel’s «.pill» chips');
    const api = source('src/api.ts');
    // An EventSource cannot send the sign-in header: the stream is read by fetch with it, from this computer's gateway.
    expect(/fetch\('\/api\/v1\/dictation\/events', \{\s*headers: \{ Accept: 'text\/event-stream', \.\.\.authHeaders\(\) \}/.test(api), 'the stream signs in like every other call');
    expect(/dictation: \(\) => ownCall<DictationView>\('GET', '\/api\/v1\/dictation'\)/.test(api), 'dictation goes to this computer past the pass');
    expect(/pauseDictation: \(paused: boolean\) => ownCall<DictationView>\('POST', '\/api\/v1\/dictation\/pause', \{ paused \}\)/.test(api), 'the pause too');
    const page = source('src/screens/dictation.tsx');
    // Recording a new key, the key set now rests, else pressing it there would start a dictation; it wakes after.
    expect(/pauseDictationKey\(true\)/.test(page) && /pauseDictationKey\(false\)/.test(page), 'the key rests while a new one is recorded');
    // Closing «Попробовать» takes back a test still waiting, so the next dictation is inserted again.
    expect(/hear\(null\);\s*(?:\/\/[^\n]*\n\s*)*void api\.finishDictation\(true\)/.test(page), 'the test window takes its test back on closing');
});

// ─── Call notes (docs/plans/hearing-core-and-apps.md, stage 3) ────────────────────────────────────────────────────────

check('a_meeting_on_the_page_follows_the_stream', () => {
    const line = (id: number, who: 'you' | 'others', startMs: number, text: string): MeetingLine => ({ id, who, startMs, endMs: startMs + 1_000, text });
    let live = meetings.liveNext(null, { type: 'started', id: 'm1', startedMs: 1_000, microphone: 'Built-in', fellBack: false, systemSound: true });
    expect(!!live && live.lines.length === 0 && live.startedMs === 1_000, 'a start shows the meeting');
    live = meetings.liveNext(live, { type: 'line', line: line(2, 'others', 4_000, 'а это они') });
    live = meetings.liveNext(live, { type: 'line', line: line(1, 'you', 1_500, 'привет') });
    expect(live!.lines.map((said) => said.id).join() === '1,2', 'the two sides in the order they were said');
    live = meetings.liveNext(live, { type: 'echo', id: 1, kept: null });
    expect(live!.lines.length === 1 && live!.lines[0].id === 2, 'an echo of the others leaves «Вы»');
    live = meetings.liveNext(live, { type: 'savingFailed', error: 'disk full' });
    expect(live!.trouble?.kind === 'saving', 'a recording that cannot be written is said');
    live = meetings.liveNext(live, { type: 'saved', lengthMs: 30_000 });
    expect(!live!.trouble && live!.savedMs === 30_000, 'and goes once it is written again');
    live = meetings.liveNext(live, { type: 'trackFailed', who: 'you', error: 'unplugged' });
    live = meetings.liveNext(live, { type: 'saved', lengthMs: 60_000 });
    expect(live!.trouble?.kind === 'track', 'a stopped microphone stays said');
    live = meetings.liveNext(live, { type: 'finishing', pieces: 2 });
    expect(live!.finishing === 2, '«Остановить» shows what is left');
    expect(meetings.liveNext(live, { type: 'stopped', id: 'm1', lengthMs: 60_000, lines: 1 }) === null, 'a stop clears it');
    expect(meetings.liveNext(null, { type: 'line', line: line(3, 'you', 0, 'x') }) === null, 'a line of a meeting not seen starting waits for the view');
    expect(meetings.lengthOf(65_000) === '1:05' && meetings.lengthOf(3_723_000) === '1:02:03', 'the length');
    expect(meetings.minutesOf(10_000) === 1 && meetings.minutesOf(125_000) === 2, 'whole minutes, at least one');
});

check('the_notes_are_drawn_as_text_never_as_html', () => {
    const blocks = meetings.notesBlocks('# Планёрка\n\n## Решения\n- **Запуск** в пятницу\n  - вторым пунктом\n- [ ] Позвонить клиенту\n- [x] Отправить счёт\nПросто строка <b>');
    expect(blocks[0].kind === 'heading' && blocks[0].text === 'Решения', 'the title is the page’s, the rest begins with its heading');
    expect(blocks[1].kind === 'item' && blocks[1].depth === 0 && blocks[2].kind === 'item' && blocks[2].depth === 1, 'points and their depth');
    expect(blocks[3].kind === 'item' && blocks[3].done === false && blocks[4].kind === 'item' && blocks[4].done === true, 'tasks with their box');
    expect(blocks[5].kind === 'text' && blocks[5].text === 'Просто строка <b>', 'a line stays text, tags and all');
    const parts = meetings.strongParts('**Запуск** в пятницу');
    expect(parts.length === 2 && parts[0].strong && parts[0].text === 'Запуск' && !parts[1].strong, 'bold kept');
    expect(meetings.strongParts('a ** b').length === 1, 'an unclosed mark stays');
    expect(meetings.notesBody('# T\n\nbody') === 'body' && meetings.notesBody('no title') === 'no title', 'the body without its title');
});

check('meetings_have_their_settings_page_after_dictation', () => {
    const pages = source('src/screens/set/pages.tsx');
    expect(
        /\{ id: 'dictation'[^\n]*\n\s*\{ id: 'meetings', icon: KMeetings, group: 'app', Page: MeetingsSetPage, shown: meetingsShown, parent: 'features', deeper: 'any' \}/.test(pages),
        '«Встречи» follow «Диктовка» on «Возможности», only when the app gave its ears, a meeting deeper',
    );
    const frame = source('src/screens/set/frame.tsx');
    expect(/useMeetingsShown\(\)/.test(frame) && /isDeeper\(/.test(frame), 'the list is drawn again when the page comes, a meeting leads back to it');
    for (const language of ['ru', 'en']) {
        expect(/meetings: \{ title:/.test(source(`src/i18n/locales/${language}/one.ts`)), `the page has its title in ${language}`);
        expect(/import meetings from '\.\/meetings';/.test(source(`src/i18n/locales/${language}/index.ts`)), `the texts are registered in ${language}`);
    }
    const api = source('src/api.ts');
    expect(/fetch\('\/api\/v1\/meetings\/events', \{\s*headers: \{ Accept: 'text\/event-stream', \.\.\.authHeaders\(\) \}/.test(api), 'the stream signs in like every other call');
    expect(/meetings: \(\) => ownCall<MeetingsView>\('GET', '\/api\/v1\/meetings'\)/.test(api), 'call notes go to this computer past the pass');
    // The notes are the model's words: drawn as text, never put in as HTML.
    expect(!/dangerouslySetInnerHTML|innerHTML/.test(source('src/screens/meetings.tsx')), 'no HTML from the notes');
});

check('a_turbo_of_a_speaker_hub_opens_the_hubs_chat_and_projects_and_its_lines_stay_at_the_hub', () => {
    // 07.12, variant А (docs/plans/one-interface-later.md, item 1): «Чат» and «Проекты» of a second computer are the
    // hub's through the pass. Before, they said «Разговор идёт на хабе» on every second computer.
    const app = source('src/app.tsx');
    expect(/const hubChat = !!VIA && !VIA_LINK;/.test(app), 'the hub that is a speaker gives its chat through the pass');
    // Since the simpler hub (stage 2) the projects' chats are «Чат» too.
    // With the settings as a window, the place under it decides (owner 18.12).
    expect(/const onHub = second && !hubChat && place === 'chat';/.test(app), 'the placeholder only where the chat does not come');
    // A typed line goes to the hub alone: the Turbo's own gateway keeps another chat and may have no model.
    const api = source('src/api.ts');
    expect(/if \(hubOnly\) return fetch\(gw\(path\), init\);/.test(api), 'no fall back to this computer for the hub’s line');
    expect(/talk\(turn, \(event\) => \{[\s\S]*?\}, going\.stream\.signal, true\)/.test(source('src/chat/send.ts')), 'the chat’s line asks for the hub alone');
});

check('a_mode_the_hub_holds_by_itself_becomes_the_persons_when_picked_in_the_first_steps', () => {
    // 06.12: the hub stood in «Вместе» by itself (its Turbo away), the person picked «Алиса + ваш ИИ» = the same mode, the
    // step sent nothing, and at the Turbo's return the hub went back to «Своё» by itself (`ModeService::return_by_itself`).
    const answer = source('src/screens/onb/answer.tsx');
    expect(/setAuto\(view\.by === 'auto'\)/.test(answer), 'the step knows the hub holds the mode by itself');
    expect(/if \(mayPick && \(want !== now\.current \|\| now\.auto\)\)/.test(answer), 'the same mode is sent while the hub holds it by itself');
});

check('an_own_voice_on_a_turbo_of_a_speaker_hub_is_made_at_the_turbo_and_the_speaker_is_asked_to_speak_it', () => {
    // 07.12: «Этот компьютер» → «Модели и голоса» read the Turbo's voices, but the wizard asked the speaker through the
    // pass, and the speaker's build answered «Голосовой лаборатории нет в этой сборке».
    const lab = source('src/screens/voice-lab.tsx');
    expect(/export const speakerHub = \(\): boolean => !!VIA && !VIA_LINK;/.test(lab), 'a speaker hub’s window is known');
    expect(/const gate: Gateway = speakerHub\(\) \? ownApi : \(at \?\? api\);/.test(lab), 'the wizard makes the voice at this computer there');
    expect(!/\bapi\.(voiceLab|voiceLabRecheck|installEngine|stopVoiceJob|addTake|removeTake|takeAudio|imprint|activateTts|sampleAudio|renameVoice|deleteVoice|reimprintVoice)\(/.test(lab), 'no lab call goes past the chosen gateway');
    expect(/enabling === 'done' && speakerHub\(\) && !pendingNote \? \(\s*<HubVoice \/>/.test(lab), 'the voice on, the speaker’s own choice is shown');
    expect(/api\.setHomeVoice\('computer'\)/.test(lab), 'one press makes the speaker speak the computer’s voice');
    const models = source('src/screens/models.tsx');
    expect((models.match(/<VoiceWizard\s+at=\{m\.api\}/g) ?? []).length === 2, 'the models’ wizards take the models’ gateway');
    expect((models.match(/at=\{m\.api\}/g) ?? []).length === 5, 'the voice rows take the models’ gateway');
});

check('an_app_part_that_did_not_load_is_tried_again_and_not_kept_as_loaded', () => {
    // 07.12: the snake was on at the station, yet missing on the Turbo's desk: a probe that failed through the pass (the
    // station restarting, a slow answer) left the part marked loaded, never tried again until the window was reopened.
    const loader = source('src/plugins/loader.ts');
    expect(/catch \(error\) \{[\s\S]*?loaded\.delete\(part\.id\);\s*failed = true;/.test(loader), 'a failed part is not kept as loaded');
    expect(/if \(failed\) retryLater\(\);/.test(loader), 'a failed part is tried again after a pause');
    expect(/const RETRY_MS = \[15_000, 30_000, 60_000, 120_000, 300_000\];/.test(loader), 'the pauses grow and end');
});

// ─── The colours of a card's data (shell/data-colors.ts, docs/plans/widgets-apps.md §1) ─────────────────────────────

check('the_actions_on_screen_have_ids_and_go_to_the_gateway_when_no_phrase_took_what_was_heard', () => {
    const { SCREEN_MAX, addAction, dropAction, matchAction, runAction, screenActions } = voiceActions;
    const ran: string[] = [];
    const ids: string[] = [];
    const add = (words: string[], name: string, hint = true) => {
        const id = addAction(words, (rest, phrase) => void ran.push(`${name}|${rest}|${phrase}`), hint);
        ids.push(id);
        return id;
    };
    try {
        const desk = add(['Открыть стол', 'стол'], 'desk');
        const stem = add(['~показыв'], 'stem');
        const quiet = add(['~друг', 'Другой вид'], 'other', false);
        const again = add(['стол'], 'desk-again');
        expect(new Set([desk, stem, quiet, again]).size === 4, 'every action has its own id');
        // The words go as compared, stems are skipped, an action of stems only is left out, unhinted ones go too, and
        // one phrase goes once: the newest action has it.
        const screen = screenActions();
        expect(
            JSON.stringify(screen) === JSON.stringify([
                { id: again, words: 'стол' },
                { id: quiet, words: 'другой вид' },
                { id: desk, words: 'открыть стол' },
            ]),
            `the screen list is newest first, first phrases only: ${JSON.stringify(screen)}`,
        );
        // A picked id runs its action as if its phrase had been said, with nothing after it.
        expect(runAction(quiet) && ran.at(-1) === 'other||другой вид', 'a picked action runs with its first phrase');
        // The phrases on screen still match first, by the same rules.
        expect(matchAction('открыть стол кофейни')?.phrase === 'открыть стол', 'a phrase on screen is still matched');
        // A button that left the screen is not run, and its id is not given again.
        dropAction(quiet);
        expect(!runAction(quiet), 'an action gone from the screen is not run');
        expect(!screenActions().some((entry) => entry.id === quiet), 'a gone action is not sent');
        const next = add(['Другой вид'], 'other-next');
        expect(next !== quiet && !ids.slice(0, -1).includes(next), 'an id is never given twice in a page session');
        // At most SCREEN_MAX go, the newest first.
        for (let index = 0; index < SCREEN_MAX + 5; index++) add([`кнопка ${index}`], `many-${index}`);
        const many = screenActions();
        expect(many.length === SCREEN_MAX && many[0].words === `кнопка ${SCREEN_MAX + 4}`, `at most ${SCREEN_MAX}, the newest first`);
    } finally {
        for (const id of ids) dropAction(id);
    }
    expect(screenActions().length === 0, 'the check leaves the registry empty');
    // The panel sends the list only after its own phrases missed, and runs a picked action from the talk's stream.
    const mic = source('src/voice/mic.ts');
    expect(/const screen = buttons \? screenActions\(\) : \[\];/.test(mic) && /screen: screen\.length \? screen : undefined/.test(mic), 'act() sends the actions on screen');
    expect(/if \(event\.type === 'action'\) runAction\(event\.id\);/.test(source('src/voice/speak.ts')), 'the talk stream runs a picked action');
    expect(!/from 'preact|document\.|window\./.test(source('src/voice/actions.ts')), 'the registry stays DOM-free');
});

check('a_themes_data_colours_read_on_its_sheets_and_neighbours_part_for_every_eye', () => {
    // The grounds of the glass and the plain themes in both modes, with the sheets cards lie on, and accents of every
    // kind: a lime, a grey, a near-black, the reds and greens the meanings use.
    const grounds = [
        { bg: '#ecebea', text: '#111111', surfaces: ['#ffffff', '#f9f9f8'] },
        { bg: '#fdfcfc', text: '#000000', surfaces: ['#ffffff', '#fafafa'] },
        { bg: '#161617', text: '#f5f3f7', surfaces: ['#201f1d', '#2d2d2e'] },
        { bg: '#11100f', text: '#f5f3f1', surfaces: ['#201f1d', '#1a1918'] },
    ];
    const accents = ['#b6f36a', '#2563eb', '#e11d48', '#f97316', '#7c3aed', '#14b8a6', '#eab308', '#6b7280', '#111111', '#16a34a'];
    for (const ground of grounds) {
        for (const accent of accents) {
            const colors = dataColors({ ...ground, accent });
            const where = `${ground.bg} with ${accent}`;
            expect(colors.series.length === SERIES && new Set(colors.series).size === SERIES, `${where}: six different series`);
            for (const mark of [...colors.series, colors.up, colors.down, colors.warn]) {
                for (const under of [ground.bg, ...ground.surfaces]) expect(contrastOf(mark, under) >= 2.99, `${where}: ${mark} keeps 3:1 on ${under}`);
            }
            // Neighbours in a chart: 15 apart for normal eyes (the dataviz floor), 6 for colour-blind ones (legal with
            // the legend and the gaps every chart has).
            colors.series.slice(1).forEach((mark, index) => {
                const apart = apartOf(colors.series[index], mark);
                expect(apart.normal >= 15, `${where}: series ${index + 1} and ${index + 2} part for normal eyes (${apart.normal.toFixed(1)})`);
                expect(Math.min(apart.protan, apart.deutan) >= 6, `${where}: series ${index + 1} and ${index + 2} part for colour-blind eyes`);
            });
            expect(apartOf(colors.up, colors.down).normal >= 15, `${where}: up and down differ`);
            // «Ждёт вас» (amber) beside «Идёт» (green) and «Не вышло» (red): a dot of each reads apart from the others.
            expect(apartOf(colors.warn, colors.up).normal >= 10, `${where}: warn and up differ`);
            expect(apartOf(colors.warn, colors.down).normal >= 4, `${where}: warn and down differ`);
        }
    }
    // The kit reads them as theme tokens, and every theme mode writes them.
    const kit = source('src/kit/kit.css');
    expect(/--k-series-1: var\(--series-1, #[0-9a-f]{6}\);/.test(kit) && /--k-tone-up: var\(--tone-up, #[0-9a-f]{6}\);/.test(kit), 'the kit reads the theme’s data tokens');
    expect(/Object\.assign\(tokens, dataTokensOf\(tokens\)\);/.test(source('src/shell/themes.ts')), 'every theme mode writes its data tokens');
    // A work's state is drawn in the theme's meanings (docs/plans/projects-board-look.md).
    for (const [mark, tone] of [['ok', 'up'], ['warn', 'warn'], ['danger', 'down'], ['off', 'flat']]) {
        expect(new RegExp(`--k-mark-${mark}: var\\(--tone-${tone}, var\\(--k-${mark}\\)\\);`).test(kit), `the kit's ${mark} mark is the theme's ${tone}`);
    }
});

check('the_board_draws_in_the_theme_s_tokens_and_the_state_s_marks_only', () => {
    // The look of «Проекты» (docs/plans/projects-board-look.md): no colour written, the states' marks and tints from the
    // theme, the plan's marks the kit's, the question the chat's own sheet, the stop the chat's round button.
    const css = source('src/kit/areas/projects.css');
    expect(!/#[0-9a-fA-F]{3,6}\b|rgba?\(/.test(css), 'the board writes no colour: the theme\'s tokens only');
    expect(/--k-tint-warn/.test(css) && /--k-mark-danger/.test(css), 'a state is the theme\'s mark and tint');
    const kit = source('src/kit/kit.css');
    const plan = kit.slice(kit.indexOf('.k-plan {'), kit.indexOf('@keyframes k-plan-turn'));
    expect(!/var\(--k-(ok|warn|danger|off)\)/.test(plan) && /--k-mark-ok/.test(plan) && /--k-tint-warn/.test(plan), 'the plan\'s marks are the state\'s');
    expect(!/var\(--k-(ok|warn|danger|off)\)/.test(kit.slice(kit.indexOf('.k-dot {'), kit.indexOf('.k-state {'))), 'a dot is the state\'s mark');
    const card = source('src/screens/project-card.tsx');
    expect(/<AskSheet card=\{sheet\} task=\{work\.task\} \/>/.test(card), 'a question with a sheet is the chat\'s sheet');
    expect(/class="k-chat-round"/.test(card), 'the stop is the chat\'s round button');
    expect(/placesAny\(made\.parts, 'work'\)/.test(card), 'no heading over nothing');
});

check('an_app_window_brings_a_screen_and_a_tile_and_panel_js_stays_framed', () => {
    const page = '/app-window/p-0123456789ab/1.0.0';
    const part = (window?: PanelPart['window']): PanelPart => ({ id: 'p-0123456789ab', title: 'Tally', version: '1.0.0', ...(window ? { window } : {}) });
    const uri = 'ui://p-0123456789ab/window.html';
    const both = windowContributions(part({ uri, page, icon: 'list', screen: true, tile: { size: 'large', initial: true } }));
    expect(both.section?.id === 'app-p-0123456789ab' && both.section.nav === 'link' && both.section.title === 'Tally', 'a screen opened by a link');
    expect(both.tile?.id === WINDOW_TILE && both.tile.size === 'large' && both.tile.initial && both.tile.icon === 'list', 'a large tile on the desk at once');
    const tileOnly = windowContributions(part({ uri, page, screen: false, tile: { size: 'small', initial: false } }));
    expect(!tileOnly.section && tileOnly.tile?.size === 'small' && !tileOnly.tile.initial, 'screen: false gives the tile only');
    const screenOnly = windowContributions(part({ uri, page, screen: true }));
    expect(screenOnly.section && !screenOnly.tile, 'no tile without one');
    expect(Object.keys(windowContributions(part())).length === 0, 'no window, nothing');
    // A draft's manifest reads as the gateway reads it.
    const plain = windowOfManifest(true, 'p-0123456789ab', page);
    expect(plain?.screen === true && !plain.tile && plain.uri === uri, '`true` is a screen');
    const tiled = windowOfManifest({ screen: false, tile: {} }, 'p-0123456789ab', page);
    expect(tiled?.screen === false && tiled.tile?.size === 'large' && tiled.tile.initial === false, 'a tile is large and waits in «+»');
    expect(windowOfManifest(undefined, 'x', page) === null && windowOfManifest([], 'x', page) === null, 'no field, no window');
    // The panel.js path is untouched: a module is still framed, a window joins the same plugin and the signature.
    const loader = source('src/plugins/loader.ts');
    expect(/if \(!part\.module\) return \{ id: pluginKey\(part\.id\) \};/.test(loader), 'no module, no frame');
    expect(/return framedPlugin\(pluginKey\(part\.id\), part\.id, module, styles, shape, fills\(part\)\);/.test(loader), 'panel.js stays framed');
    expect(/part\.window \?\? null/.test(loader), 'the window is in the signature');
    expect(/h\(AppWindow, \{ \.\.\.props, mode: 'screen', fill \}\)/.test(loader) && /h\(AppWindow, \{ \.\.\.props, mode: 'tile' \}\)/.test(loader), 'a screen and a tile');
});

check('an_apps_page_is_told_its_place_and_asks_for_the_menu_as_itself_only', () => {
    // docs/plans/app-places.md, stage 3. Both kinds of a page may take the whole place.
    const loader = source('src/plugins/loader.ts');
    expect(/const fills = \(part: PanelPart\): boolean => !!part\.menu && part\.menu\.fill === true;/.test(loader), '`fill` is the manifest’s');
    const host = source('src/frame/host.tsx');
    expect(/part\.kind === 'section' && !draft && isPageOf\(id, part\.id, panel\.section\) \? panel\.link : null/.test(host), 'the address is told to the page open now, not to a tile and not to a draft');
    expect(/if \(!draft\) openPlacesOf\(id\);/.test(host), 'the setup opens at the row of the app whose frame asked, a draft has none');
    expect(/if \(message\.replace && isPageOf\(id, String\(message\.section\), now\.section\)\)/.test(host), 'only a page itself takes the step it is at');
    expect(/plugin\.app && plugin\.app\.menu !== false && appPageOf/.test(source('src/shell/sections.ts')), '`menu: false` is offered nowhere');
});

check('an_app_windows_tools_go_to_its_own_app_or_to_the_panel', () => {
    expect(toolRoute('duowave_file') === 'file' && toolRoute('duowave_theme') === 'theme' && toolRoute('duowave_language') === 'language', 'the extras');
    expect(toolRoute('list') === 'app' && toolRoute('duowave_other') === 'app' && toolRoute('toString') === 'app', 'any other name is the app’s');
    const object = asToolResult({ items: [1] });
    expect(object.content[0].type === 'text' && object.content[0].text === '{"items":[1]}' && (object.structuredContent as { items: number[] }).items[0] === 1, 'an object');
    const text = asToolResult('hi');
    expect(text.content[0].type === 'text' && text.content[0].text === '"hi"' && !text.structuredContent && !text.isError, 'a string');
    const none = asToolResult(null);
    expect(none.content[0].type === 'text' && none.content[0].text === 'null' && !none.structuredContent, 'null');
    expect(asToolResult(undefined).content[0].type === 'text' && !asToolResult([1]).structuredContent, 'undefined and arrays have no structured content');
    const refused = refusal('no');
    expect(refused.isError === true && refused.content[0].type === 'text' && refused.content[0].text === 'no', 'a refusal');

    // By the sources: the same frame as an outside view, the app from the props, no talk.
    const code = source('src/mcp-view/app-window.tsx');
    expect(code.includes('sandbox="allow-scripts allow-forms"') && !code.includes('allow-same-origin'), 'scripts and forms only');
    expect(code.includes('referrerpolicy="no-referrer"'), 'no referrer');
    expect(/api\.callPackage\(now\.props\.app, name, args\)/.test(code) && /fetchPluginFile\(now\.props\.app,/.test(code), 'calls go to the app of the props');
    expect(!/callPackage\((?!now\.props\.app)/.test(code) && !/fetchPluginFile\((?!now\.props\.app)/.test(code), 'no other app');
    expect(/\{ talk: false \}/.test(code) && /import\('\.\/bridge'\)/.test(code) && !/^import (?!type ).* from '\.\/bridge';/m.test(code), 'no talk, the bridge lazily');
    expect(/readResource: async \(\) => \{\s*throw/.test(code), 'resources are refused');
    expect(/await ask\(\{ title: t\.linkTitle/.test(code), 'links after the sheet');
    const bridge = source('src/mcp-view/bridge.ts');
    expect(/if \(talk\) \{\s*bridge\.onmessage/.test(bridge) && /\.\.\.\(talk \? \{ updateModelContext/.test(bridge), 'talk: false offers no message and no model context');
    const stripped = code.replace(/\/\/.*$|\/\*[^]*?\*\//gm, '');
    expect(!/[а-яё]/i.test(stripped), 'no Russian in the component');
    for (const lang of ['ru', 'en']) {
        const words = source(`src/i18n/locales/${lang}/mcpView.ts`);
        for (const key of ['appFrameTitle', 'appFailed', 'appNoResources', 'appFileTooBig']) expect(new RegExp(`\\b${key}:`).test(words), `${lang}: ${key}`);
    }
});

check('the_desk_switch_names_an_archived_project_only_on_its_own_desk', () => {
    const projects = [
        { id: 'moving', archived: true, updatedAt: 5 },
        { id: 'test', updatedAt: 3 },
        { id: 'cafe', updatedAt: 9 },
    ];
    const ids = (found: { shown: Array<{ id: string }> }) => found.shown.map((project) => project.id).join(',');
    expect(ids(switchProjects(null, 'moving', projects)) === 'cafe,test', 'my desk: the archived one last open in «Проекты» stays out');
    expect(ids(switchProjects(null, 'test', projects)) === 'cafe,test', 'my desk: the live one last open stays in its place');
    expect(ids(switchProjects('moving', 'test', projects)) === 'cafe,test,moving', 'its own desk opened from the archive: last');
    expect(ids(switchProjects('test', 'moving', projects)) === 'cafe,test', 'another desk: nothing moves');
    // The hand check of 11.12: a tap chooses a desk where it stands; one from «⋯» takes the place of the oldest shown.
    const many = ['a', 'b', 'c', 'd', 'e', 'f'].map((id, at) => ({ id, updatedAt: 100 - at }));
    expect(ids(switchProjects('c', null, many)) === ids(switchProjects('a', null, many)), 'the same order whichever is chosen');
    const fromMore = switchProjects('f', null, many);
    expect(ids(fromMore) === 'a,b,c,f' && fromMore.rest.map((project) => project.id).join(',') === 'd,e', 'one from «⋯»: last, the oldest goes to «⋯»');
});

check('the_workshop_and_an_apps_tab_are_no_desk_and_scroll', () => {
    // Since the simpler hub (stage 2) the desk is a place of its own; the workshop and an app's tab stay in «apps».
    expect(hashOf(parsePlace('#/apps/workshop/d-1')!) === '#/apps/workshop/d-1', 'the Workshop is no desk');
    expect(hashOf(parsePlace('#/apps/ext/tab-1')!) === '#/apps/ext/tab-1', 'an app\'s tab is no desk');
    expect(/const desk = place === 'desk';/.test(source('src/app.tsx')), 'only the desk keeps its own scroll');
});

// ─── The chat's column (chat/lines.ts, docs/plans/landing-chat-tasks.md, §1, §2, §9) ─────────────────────────────────

// ─── A task's own talk (docs/plans/task-threads.md) ─────────────────────────────────────────

const HOUR = 3_600_000;
const taskRow = (id: string, state: TaskRow['state'], more: Partial<TaskRow> = {}): TaskRow =>
    ({
        id,
        title: id,
        state,
        at: 0,
        startedAt: 0,
        work: id,
        results: [],
        made: 0,
        fresh: false,
        said: 0,
        talk: true,
        can: { pause: state === 'going', resume: state === 'paused', stop: state === 'going', again: state === 'failed' },
        ...more,
    }) as TaskRow;
const talkLine = (id: number, who: 'person' | 'agent', more: Partial<ChatLineView> = {}): ChatLineView => ({ id, at: id * 1000, who, text: `${id}`, ...more }) as ChatLineView;
const talkItem = (id: number, who: 'person' | 'agent') => ({ kind: 'line', line: talkLine(id, who) }) as never;

check('the_list_of_tasks_puts_what_waits_first_and_older_ones_by_the_day_they_ended', () => {
    const now = new Date(2026, 11, 23, 12).getTime();
    const groups = chatTask.groupsOf(
        [
            taskRow('goes', 'going'),
            taskRow('waits', 'asking'),
            taskRow('held', 'paused'),
            taskRow('ready', 'done', { endedAt: now - HOUR }),
            taskRow('broke', 'failed', { endedAt: now - 30 * HOUR }),
            taskRow('older', 'done', { endedAt: now - 31 * HOUR }),
            taskRow('oldest', 'stopped', { endedAt: now - 80 * HOUR }),
        ],
        now,
    );
    expect(groups.map((group) => `${group.id}:${group.rows.map((row) => row.id)}`).join(' ') === 'waits:waits goes:goes,held today:ready day:broke,older day:oldest', JSON.stringify(groups.map((group) => [group.id, group.rows.map((row) => row.id)])));
    expect(chatTask.groupsOf([], now).length === 0, 'an empty group has no heading');
});

check('what_a_task_made_waits_for_a_check_in_a_group_of_its_own', () => {
    const now = new Date(2026, 11, 23, 12).getTime();
    const can = { pause: false, resume: false, stop: false, again: false, check: true };
    const old = taskRow('old', 'done', { endedAt: now - 60 * HOUR, check: 'waits', can });
    const said = (rows: TaskRow[]) => chatTask.groupsOf(rows, now).map((group) => `${group.id}:${group.rows.map((row) => row.id)}`).join(' ');
    const rest = [taskRow('goes', 'going'), taskRow('words', 'done', { endedAt: now - HOUR }), taskRow('passed', 'done', { endedAt: now - HOUR, check: 'passed', can })];
    expect(said([...rest, old, taskRow('asks', 'asking')]) === 'waits:asks check:old goes:goes today:words,passed', said([...rest, old]));
    expect(chatTask.ringOf(old) === 'check' && chatTask.wordOf(old) === 'toCheck' && chatTask.toneOfTask(old) === 'ok', 'it waits, looked at or not');
    expect(chatTask.ringOf(rest[2]) === 'done' && chatTask.wordOf(rest[2]) === 'checked' && chatTask.toneOfTask(rest[2]) === null, 'said done, it is quiet');
    expect(chatTask.wordOf(rest[1]) === 'done' && chatTask.wordOf(taskRow('broke', 'failed', { check: 'waits' })) === 'failed', 'words alone, and a run that failed since');
    // Ticked off under the pointer, it stays where it stood and can be ticked back.
    const [held] = chatTask.heldGroups(chatTask.groupsOf([old], now), chatTask.groupsOf([{ ...old, check: 'passed' }], now));
    expect(held.id === 'check' && held.rows[0].check === 'passed' && !!held.rows[0].can.check, 'it does not jump away from the pointer');
});

check('each_kind_of_answer_of_the_hub_has_its_name_in_the_panel', () => {
    // A kind the panel has no name for would stand among «Скиллы» under its file's name (docs/plans/task-threads.md, section 16).
    const skills = join(ROOT, '..', 'skills');
    const kinds = readdirSync(skills)
        .map((name) => join(skills, name, 'SKILL.md'))
        .flatMap((path) => (existsSync(path) ? (/^  answer: (\w+)$/m.exec(readFileSync(path, 'utf8')) ?? []).slice(1) : []));
    expect(kinds.length === 7, `the kinds: ${kinds}`);
    for (const lang of readdirSync(join(ROOT, 'src/i18n/locales'))) {
        const words = source(`src/i18n/locales/${lang}/setAgent.ts`);
        for (const kind of kinds) expect(new RegExp(`^        ${kind}: \\{ title: '[^']+', note: '[^']+' \\},$`, 'm').test(words), `${lang}: ${kind}`);
    }
});

check('the_list_of_tasks_stands_still_under_the_pointer', () => {
    // The hand check of 23.12: a task ended and the rows moved up between the look and the press, so «Стоп» of one task
    // was pressed on another.
    const now = new Date(2026, 11, 23, 12).getTime();
    const said = (groups: ReturnType<typeof chatTask.groupsOf>) => groups.map((group) => `${group.id}:${group.rows.map((row) => row.id)}`).join(' ');
    const old = taskRow('old', 'done', { endedAt: now - 30 * HOUR });
    const before = chatTask.groupsOf([taskRow('mine', 'going'), taskRow('theirs', 'going'), old], now);
    const made = [{ id: 'r' }] as TaskRow['results'];
    const ended = taskRow('mine', 'done', { endedAt: now, fresh: true, results: made, line: 'Готово.' });
    const after = chatTask.groupsOf([taskRow('new', 'asking'), taskRow('theirs', 'going'), ended, old], now);
    expect(said(after) === 'waits:new goes:theirs today:mine day:old', said(after));
    const held = chatTask.heldGroups(before, after);
    expect(said(held) === 'goes:mine,theirs day:old', said(held));
    const mine = held[0].rows[0];
    expect(mine.state === 'done' && mine.line === 'Готово.', 'it says what is so now');
    expect(!mine.fresh && mine.results.length === 0, 'and is as high as it was: what it made is drawn once the list may move');
    expect(before[0].rows[0].state === 'going', 'what stood is not changed');
    const [broke] = chatTask.heldGroups(before, chatTask.groupsOf([taskRow('mine', 'failed', { endedAt: now })], now))[0].rows;
    expect(broke.state === 'failed' && !Object.values(broke.can).some(Boolean), '«Again» does not come to where «Stop» stood');
    const [goes] = chatTask.heldGroups(before, chatTask.groupsOf([taskRow('mine', 'going')], now))[0].rows;
    expect(goes.can.pause && goes.can.stop, 'and what can still be done stays');
    // Deleted, it is gone; what «Раньше» loaded comes after all; another project's list is there at once.
    const rest = [taskRow('theirs', 'going'), old, taskRow('older', 'done', { endedAt: now - 31 * HOUR }), taskRow('oldest', 'done', { endedAt: now - 80 * HOUR })];
    expect(said(chatTask.heldGroups(before, chatTask.groupsOf(rest, now))) === 'goes:theirs day:old,older day:oldest', 'older ones');
    expect(said(chatTask.heldGroups(before, chatTask.groupsOf([taskRow('other', 'going')], now))) === 'goes:other', 'nothing of it stands here');
    expect(chatTask.heldGroups([], []).length === 0 && said(chatTask.heldGroups([], before)) === said(before), 'an empty list');
});

check('a_tasks_ring_says_its_state_and_a_seen_one_is_quiet', () => {
    const ring = (state: TaskRow['state'], fresh = false) => chatTask.ringOf({ state, fresh });
    expect(ring('asking') === 'asks' && ring('going') === 'going' && ring('queued') === 'queued' && ring('paused') === 'paused', 'an open task');
    expect(ring('failed') === 'failed' && ring('unfinished') === 'failed' && ring('stopped') === 'stopped', 'an ended one that did not come out');
    expect(ring('done') === 'done' && ring('done', true) === 'fresh', 'a done one, and one not looked at yet');
    expect(chatTask.toneOfTask({ state: 'done', fresh: false }) === null && chatTask.toneOfTask({ state: 'asking', fresh: false }) === 'warn', 'only what needs the person has a colour');
    expect(chatTask.shareOf({ plan: { done: 3, total: 5 } }) === 0.6 && chatTask.shareOf({}) === 0, 'the share of the plan');
});

check('a_task_goes_since_its_run_of_now_and_took_what_its_runs_did', () => {
    const now = 100 * HOUR;
    expect(chatTask.goingFor(taskRow('again', 'going', { startedAt: now - 58 * HOUR, at: now - 1000 }), now) === 1000, 'an old task that goes on has just begun');
    expect(chatTask.goingFor(taskRow('ahead', 'going', { at: now + 5 }), now) === 0, 'a clock that differs a little');
    const runs = [{ at: 0, endedAt: 2 * HOUR }, { at: 90 * HOUR, endedAt: 91 * HOUR }];
    expect(chatTask.tookInAll(runs) === 3 * HOUR && chatTask.tookInAll([{ at: 7 }]) === 0, 'the days between two runs are not work');
});

const pathStage = (text: string | undefined, state: PathStage['state'], count = 0, more: Partial<PathStage> = {}): PathStage => ({ ...(text ? { text } : {}), state, count, ...more });
const pathSteps = (count: number, from = 1) => Array.from({ length: count }, (_, at) => ({ id: from + at, at: from + at, kind: 'act', state: 'done' }) as PathStep);
const runPath = (state: RunPath['state'], stages: PathStage[], more: Partial<RunPath> = {}): RunPath => ({ v: 1, work: 'w', task: 'w', system: 'touch', name: 'ScreenWave', title: 'Письмо', state, startedAt: 0, took: 0, asOf: 0, acts: 0, stages, ...more });

check('the_path_of_a_screen_run_opens_the_stage_that_goes_and_folds_the_rest', () => {
    const stages = [pathStage(undefined, 'done', 1), pathStage('Открыть', 'done', 2), pathStage('Написать', 'working', 5, { steps: pathSteps(5) }), pathStage('Отправить', 'pending')];
    const going = runPath('going', stages);
    const views = (path: RunPath, asked?: boolean) => path.stages.map((_, at) => chatPath.stageView(path, at, asked)).join(' ');
    expect(views(going) === 'closed closed tail closed', views(going));
    expect(views(going, true) === 'open open open closed', 'a stage opens by a press, one with no steps has nothing to open');
    const tail = chatPath.shownSteps(stages[2], 'tail');
    expect(tail.steps.map((step) => step.id).join() === '3,4,5' && tail.earlier === 2, 'its last three steps, and how many before them');
    expect(chatPath.shownSteps(stages[2], 'open').steps.length === 5 && chatPath.shownSteps(stages[2], 'closed').steps.length === 0, 'all of them, none of them');
    const asks = pathStage('Написать', 'working', 5, { steps: [...pathSteps(4), { id: 5, at: 5, kind: 'ask', state: 'waits' }] });
    expect(chatPath.shownSteps(asks, 'tail').steps.map((step) => step.id).join() === '2,3,4' && chatPath.shownSteps(asks, 'tail').earlier === 1, 'the question that waits is said once, above');
    const failed = runPath('failed', [pathStage('Открыть', 'done', 2), pathStage('Написать', 'left', 3)]);
    expect(views(failed) === 'closed open', 'an ended run shows where it stopped');
    expect(views(runPath('done', [pathStage(undefined, 'done', 3)])) === 'open', 'without a plan the steps are all there is');
    expect(chatPath.piecesOf(going).join() === 'done,working,pending', 'the bar has a piece per entry of the plan');
    expect(chatPath.piecesOf(runPath('going', [pathStage(undefined, 'working', 1)])).length === 0, 'and none without one');
});

check('the_path_of_a_screen_run_counts_its_time_and_takes_the_later_of_two_readings', () => {
    expect(chatPath.workedBy({ state: 'going', took: 5000 }, 1000, 4000) === 8000, 'it counts on while it goes');
    expect(chatPath.workedBy({ state: 'paused', took: 5000 }, 1000, 4000) === 5000 && chatPath.workedBy({ state: 'going', took: 5000 }, 4000, 1000) === 5000, 'it stands, and a clock never goes back');
    const line = runPath('going', [pathStage('Открыть', 'working', 1)], { asOf: 10 });
    const whole = runPath('going', [pathStage('Открыть', 'working', 2, { steps: pathSteps(2) })], { asOf: 20 });
    expect(chatPath.pathOf(line, null) === line && chatPath.pathOf(line, whole) === whole, 'the later one');
    const ended = runPath('done', [pathStage('Открыть', 'done', 2)], { asOf: 30, title: 'Новое имя' });
    const kept = chatPath.pathOf(ended, whole);
    expect(kept.state === 'done' && kept.stages[0].state === 'done' && kept.stages[0].steps?.length === 2, 'the chat knows of the end first: the steps stay until the path is read again');
    const over = chatPath.pathOf(ended, { ...ended, title: 'Старое имя', stages: whole.stages });
    expect(over.title === 'Новое имя' && over.stages[0].steps?.length === 2, 'the name is the one of now');
    expect(chatPath.pathOf(line, { ...whole, work: 'other' }) === line, 'another run is not this one');
    expect([...(['going', 'asking', 'paused', 'queued'] as const)].every(chatPath.underWay) && !chatPath.underWay('unfinished'), 'what is under way');
});

check('a_step_of_a_screen_run_moves_its_card_and_not_the_chat', () => {
    const app = source('src/app.tsx');
    const heard = app.indexOf("if (name === 'work.path') return notePathMove(subject);");
    expect(heard > 0 && heard < app.indexOf('noteTalkChange(name, change)') && heard < app.indexOf('setVersion((value) => value + 1)'), 'nothing else of the panel is read again at a step');
});

check('a_task_and_the_pages_beside_it_scroll_themselves_and_a_runs_page_does_not', () => {
    expect(chatTask.taskOfTab(chatTask.taskTab('abc')) === 'abc' && chatTask.taskOfTab('abc') === null && chatTask.taskOfTab('w-') === null, 'a task by its address');
    expect(['', undefined, 'results', 'timed', 'w-abc'].every((tab) => chatTask.scrollsItself(tab)), 'the list, the results, the schedule, a task');
    expect(!chatTask.scrollsItself('folders') && !chatTask.scrollsItself('abc'), 'the work folders and a run');
});

/** Events of the log for a run's story, one a second: [kind, data, text]. */
const logged = (work: string, from: number, ...events: Array<[string, Record<string, unknown>?, string?]>): CourseEvent[] =>
    events.map(([kind, data, text], n) => ({ id: from + n, at: (from + n) * 1000, course: 'c', kind, work, data, text }) as unknown as CourseEvent);
const runOf = (work: string, state: TaskState, at: number, endedAt?: number): TaskRun => ({ work, at: at * 1000, endedAt: endedAt && endedAt * 1000, state, agent: 'a', words: `ask ${work}` });
/** A story in short: each entry by its name, with what tells it from another of its kind. */
const toldOf = (entries: chatStory.Entry[]): string =>
    entries
        .map((entry) => {
            switch (entry.is) {
                case 'step':
                    return `${entry.text}:${entry.state}${entry.uses.length ? `(${entry.uses.map((use) => use.kind).join('+')})` : ''}`;
                case 'deeds':
                    return `(${entry.uses.map((use) => use.kind).join('+')})`;
                case 'question':
                    return `question:${entry.reply}`;
                case 'end':
                    return entry.state;
                default:
                    return entry.is;
            }
        })
        .join(' ');

check('the_story_of_a_run_keeps_what_was_done_with_the_entry_of_the_plan_it_was_done_in', () => {
    const plan = (...states: string[]) => ({ entries: states.map((state, n) => ({ n: n + 1, text: `s${n + 1}`, state })) });
    const events = logged(
        'w',
        1,
        ['step.tool', { tool: 'read', path: '/a' }],
        ['work.plan', plan('working', 'pending')],
        ['step.tool', { tool: 'fetch', title: 'hotels in Lisbon' }],
        ['step.tool', { tool: 'fetch', title: 'https://example.com/a' }],
        ['step.tool', { tool: 'fetch', title: 'https://example.com/a' }],
        ['step.tool', { tool: 'think' }],
        ['work.plan', plan('done', 'working')],
        ['step.says', undefined, 'Here is the answer'],
        ['work.end', { outcome: 'done' }],
    );
    const run = runOf('w', 'done', 0, 12);
    const story = chatStory.storyOf([run], events);
    expect(toldOf(story) === 'asked (read) s1:done(search+page+page) s2:open done', `a step left open, and the last words are the answer's: ${toldOf(story)}`);
    const first = story[2] as Extract<chatStory.Entry, { is: 'step' }>;
    expect(first.took === 7000, `how long it took, from its run's beginning: ${first.took}`);
    expect(chatStory.countsOf(first.uses).map(({ kind, count }) => `${kind}${count}`).join() === 'search1,page1' && chatStory.usesShown(first.uses).length === 2, 'the same page twice is one');
    expect(toldOf(chatStory.storyOf([runOf('w', 'going', 0)], events.slice(0, 7))) === 'asked (read) s1:done(search+page+page) s2:working', 'a run that goes has no end, and what waits its turn is not told');
    expect(toldOf(chatStory.storyOf([run], logged('other', 1, ['work.plan', plan('done')]))) === 'asked done', 'another work of the talk is not told');
});

check('a_steps_time_in_the_story_is_without_the_time_its_run_stood', () => {
    // The moments of the hub's own test (`talk/task_tests.rs`, a_steps_time_is_without_the_time_its_run_stood).
    const plan = (...states: string[]) => ({ entries: states.map((state, n) => ({ n: n + 1, text: `s${n + 1}`, state })) });
    const at = (second: number, kind: string, data: Record<string, unknown>) => ({ ...logged('w', second, [kind, data])[0] });
    const events = [
        at(0, 'work.plan', plan('working', 'pending')),
        at(5, 'work.plan', plan('done', 'working')),
        at(7, 'work.question', { gate: 'command' }),
        at(10, 'work.state', { change: 'paused', from: 'working:stop' }),
        at(100, 'work.answer', { change: 'answered', reply: 'yes' }),
        at(100, 'work.state', { change: 'resumed', from: 'working:stop' }),
        at(101, 'work.plan', plan('done', 'pending')),
        at(102, 'work.plan', plan('done', 'working')),
        at(103, 'work.answer', {}),
        at(104, 'work.state', { change: 'paused', from: 'working' }),
        at(204, 'work.state', { change: 'resumed', from: 'working' }),
        at(207, 'work.plan', plan('done', 'done')),
    ];
    const steps = (story: chatStory.Entry[]) => story.filter((entry): entry is Extract<chatStory.Entry, { is: 'step' }> => entry.is === 'step');
    const took = steps(chatStory.storyOf([runOf('w', 'done', 0, 210)], events)).map((step) => step.took);
    expect(took.join() === '5000,9000', `the wait for an answer, the hub's stop and a pause are not its time: ${took}`);
    const together = steps(chatStory.storyOf([runOf('w', 'done', 0, 9)], logged('w', 1, ['work.plan', plan('done', 'done')])));
    expect(together.length === 2 && together.every((step) => step.took === 0), 'of two ticked off at once nobody knows');
    const next = steps(chatStory.storyOf([runOf('w', 'done', 0, 9)], logged('w', 1, ['work.plan', { ...plan('done', 'working'), from: 'carried' }], ['work.plan', plan('done', 'done')])));
    expect(next.map((step) => `${step.text}:${step.took}`).join() === 's2:2000', 'what the run before did is told there');
});

check('a_question_is_one_entry_of_the_story_with_its_command_and_its_answer', () => {
    const run = runOf('w', 'done', 0, 90);
    const asks: [string, Record<string, unknown>, string] = ['work.question', { gate: 'command', code: 'python3 x.py', wants: 'run a command' }, 'It wants to run a command'];
    const uses: [string, Record<string, unknown>] = ['step.tool', { tool: 'execute', command: 'python3 x.py' }];
    const one = (events: CourseEvent[]) => {
        const story = chatStory.storyOf([run], events);
        return { short: toldOf(story), question: story.find((entry) => entry.is === 'question') as Extract<chatStory.Entry, { is: 'question' }> };
    };
    const yes = one(logged('w', 1, uses, asks, ['work.answer', { change: 'answered', reply: 'yes' }], ['work.outcome', { word: 'allowed' }], uses));
    expect(yes.short === 'asked question:yes done' && yes.question.code === 'python3 x.py' && yes.question.waited === 1000, `its command stands with it once: ${yes.short}`);
    const kept = one(logged('w', 1, uses, asks, ['work.answer', { change: 'later' }], ['work.state', { change: 'paused' }], asks, ['work.answer', { change: 'answered', reply: 'no' }]));
    expect(kept.short === 'asked question:no done', `put off and asked again it is the same one, and its pause is its own: ${kept.short}`);
    expect(one(logged('w', 1, asks)).short === 'asked question:none done', 'no answer came');
    const words = one(logged('w', 1, ['work.question', {}, 'Which one?'], ['work.answer', { change: 'answered', reply: 'choice' }, 'The second'], ['work.answer', {}, 'And by the river']));
    expect(words.short === 'asked question:words added done' && words.question.words === 'The second', `a choice is the question's, words added are the person's own: ${words.short}`);
    expect(toldOf(chatStory.storyOf([runOf('w', 'asking', 0)], logged('w', 1, asks))) === 'asked question:waits', 'one that waits is the last thing said');
});

check('the_story_goes_through_the_runs_and_tells_a_thing_a_pause_and_a_move_once', () => {
    const first = logged(
        '1',
        1,
        ['work.state', { change: 'moved', thread: 't-1' }],
        ['work.project', { project: 't-1', title: 'Lisbon' }],
        ['work.state', { change: 'paused' }],
        ['work.state', { change: 'resumed' }],
        ['work.made', { id: 'p-1', kind: 'app' }, 'Boat'],
        ['work.made', { id: 'p-1', kind: 'widget' }, 'Boat'],
        ['step.chore', { chore: 'check', command: 'lint', ok: true }],
        ['step.chore', { chore: 'check', command: 'test', ok: false }],
    );
    const story = chatStory.storyOf([runOf('1', 'done', 0, 9), runOf('2', 'stopped', 20, 25)], [...first, ...logged('2', 21, ['work.end', { outcome: 'stopped' }, 'You stopped it'])]);
    expect(toldOf(story) === 'asked moved paused made checked done asked stopped', toldOf(story));
    const find = <K extends chatStory.Entry['is']>(is: K) => story.find((entry) => entry.is === is) as Extract<chatStory.Entry, { is: K }>;
    expect(find('moved').title === 'Lisbon' && find('paused').for === 1000 && find('made').kind === 'widget', 'the project by its name, the pause with its time, the thing as it came out');
    expect(find('checked').passed === 1 && find('checked').failed.join() === 'test', 'the checks are one line');
    const cut = chatStory.storyOf([runOf('1', 'done', 0, 9)], logged('1', 1, ['work.state', { change: 'paused', from: 'working:stop' }], ['work.state', { change: 'resumed', from: 'working:stop' }]));
    const pause = cut.find((entry) => entry.is === 'paused') as Extract<chatStory.Entry, { is: 'paused' }>;
    expect(pause.restart === true && pause.for === 1000 && find('paused').restart === undefined, "the hub's own stop is not a person's pause");
    const held = chatStory.storyOf([runOf('1', 'stopped', 0, 9)], logged('1', 1, ['work.state', { change: 'paused' }]));
    const last = held.find((entry) => entry.is === 'paused') as Extract<chatStory.Entry, { is: 'paused' }>;
    expect(last.last === true && last.for === 8000, `a pause nobody ended lasts until the end: ${last.for}`);
    const stands = chatStory.storyOf([runOf('1', 'paused', 0)], logged('1', 1, ['work.state', { change: 'paused' }]));
    expect(stands.some((entry) => entry.is === 'paused' && entry.for === undefined), 'and one of a run that goes still stands');
    const handed = chatStory.storyOf([runOf('1', 'stopped', 0, 5), runOf('2', 'done', 5, 9)], logged('1', 1, ['handoff', { to_system: 'agent:b' }]));
    expect(toldOf(handed) === 'asked handed done', `a run handed over goes on, it is not asked anew: ${toldOf(handed)}`);
});

check('the_steps_of_a_task_stand_between_its_lines_by_time', () => {
    const step = (at: number): TaskStep => ({ work: 'w', at, text: `${at}`, took: 1 });
    const items = chatTask.withSteps([talkItem(1, 'person'), talkItem(4, 'agent')], [step(2000), step(3000), step(5000)]);
    expect(items.map((item) => (item.kind === 'steps' ? item.steps.map((one) => one.at / 1000).join('+') : 'line')).join(' ') === 'line 2+3 line 5', 'two between the lines, one after them');
    const counted = chatTask.countOf(items);
    expect(counted.said === 2 && counted.steps === 3, 'what a fold holds');
});

check('a_long_talk_of_a_task_folds_its_beginning_and_opens_from_the_persons_words', () => {
    const talk = (count: number) => Array.from({ length: count }, (_, at) => talkItem(at + 1, at % 2 === 0 ? 'person' : 'agent'));
    expect(chatTask.foldAt(talk(4)) === 0, 'a short talk stands whole');
    expect(chatTask.foldAt(talk(6)) === 0, 'two messages are not worth a fold');
    expect(chatTask.foldAt(talk(8)) === 4, 'the newest four stay');
    const items = talk(9);
    const at = chatTask.foldAt(items);
    expect(at === 4 && (items[at] as { line: ChatLineView }).line.who === 'person', 'the answer is not cut from its question');
});

check('a_result_s_talk_has_the_words_about_it_and_all_they_made', () => {
    const runLine = (id: number, work: string, made: string[], request?: string) =>
        talkLine(id, 'agent', { request, card: { kind: 'run', work, agent: 'a', results: made.map((one) => ({ id: one })) } as never });
    const talk = [
        // The run that made the thing and a second one beside it, one that has nothing to do with it, and one the words began.
        runLine(1, '1', ['r-page', 'r-plan']),
        runLine(2, '2', ['r-other']),
        talkLine(3, 'person', { request: 'q', about: { result: 'r-page', version: 1, title: 'x', kind: 'page' } as never }),
        runLine(4, '3', ['r-new'], 'q'),
        runLine(5, '3', ['r-new', 'r-page']),
    ];
    expect(chatTask.linesAbout(talk, 'r-page').map((line) => line.id).join() === '1,3,4,5', 'the lines about it');
    expect([...chatTask.runsAbout(talk, 'r-page')].join() === '3', 'only the run its words began shows all it made');
    expect(/result\.id === where\.about \|\| \(!!workId && !!where\.begun\?\.has\(workId\)\)/.test(source('src/screens/chat.tsx')), 'the chat draws them so');
});

check('a_thing_drawn_in_an_answer_has_no_chip_and_a_bare_file_is_its_chip', () => {
    const made = [{ id: 'a', kind: 'card' }, { id: 'b', kind: 'file' }, { id: 'c', kind: 'widget', draft: 'd-1' }] as ResultView[];
    const left = (drawn: Parameters<typeof chatTask.chipsOf>[1]) => chatTask.chipsOf(made, drawn).map((one) => one.id).join('');
    expect(left({}) === 'abc' && left({ card: true }) === 'bc' && left({ draft: 'd-1' }) === 'ab', 'each thing stands once');
    expect(chatTask.onlyAFile({ file: {}, say: 'x', buttons: [] }) && !chatTask.onlyAFile({ file: {}, rows: [] }) && !chatTask.onlyAFile({ say: 'x' }) && !chatTask.onlyAFile(undefined), 'a card that only hands a file over');
});

check('a_task_has_one_row_in_a_chat_and_a_runs_line_is_its_agents', () => {
    const work = (id: number, row?: string) => talkLine(id, 'agent', { card: { kind: 'work', work: `w${id}`, row: row ? taskRow(row, 'going') : undefined } as never });
    expect([...chatTask.rowsOf([work(1), work(2, 't'), talkLine(3, 'person')])].join() === 't', 'the row stands once');
    const said = chatTask.saidByAgent(talkLine(1, 'agent', { card: { kind: 'run', agent: 'Codex' } as never }));
    expect(said.thought?.kind === 'agent' && said.thought.name === 'Codex', 'who did it is said');
    // The home's own agent hands a task over and ends it: one agent, named by the panel's word and not twice.
    const handed = talkLine(1, 'agent', { thought: { by: 'agent', kind: 'agent', name: 'Agent', place: 'box' } });
    const ended = chatTask.saidByAgent(talkLine(2, 'agent', { card: { kind: 'run', agent: 'Агент', place: 'box' } as never }));
    expect(chatLines.metaOf(ended.thought).who?.t === 'agent', 'by the word of the panel');
    expect(chatLines.namedAnswers([handed, ended]).size === 0, 'the same agent is not named again');
});

check('a_phrase_answered_later_stays_above_those_sent_after_it', () => {
    const [question, task, next] = ['the question', 'the task', 'the next'];
    const written = (lines: Record<string, number>) => (phrase: string) => lines[phrase];
    const stands = (phrase: string, lines: Record<string, number>) => chatLines.standsAbove(phrase, [question, task, next], written(lines));
    expect(stands(question, {}) === undefined, 'none is written yet: they stand as they were sent');
    expect(stands(question, { [task]: 7 }) === 7, 'above the task, whose answer came sooner');
    expect(stands(question, { [task]: 7, [next]: 9 }) === 7, 'above the first of them');
    expect(stands(task, { [question]: 5 }) === undefined, 'one sent before it does not move it');
});

check('a_tasks_end_in_words_alone_is_read_in_its_chat_and_what_it_made_is_opened', () => {
    const work = (id: number, row: TaskRow) => talkLine(id, 'agent', { task: row.id, card: { kind: 'work', work: row.id, row } as never });
    const row = (id: string, more: Partial<TaskRow>) => ({ ...taskRow(id, 'done'), fresh: true, made: 0, ...more });
    const lines = [
        work(1, row('words', {})),
        work(2, row('page', { made: 1 })),
        work(3, row('read', { fresh: false })),
        talkLine(4, 'agent', { task: 'words' }),
        talkLine(5, 'agent', { task: 'page' }),
        talkLine(6, 'agent', { task: 'read' }),
        talkLine(7, 'person', { task: 'words' }),
        talkLine(8, 'agent'),
    ];
    expect([...chatTask.endsToRead(lines)].join() === '4,words', JSON.stringify([...chatTask.endsToRead(lines)]));
});

// The gateway's page_helper.js over a page of made-up parts. What only an engine can say was measured in the engines
// (docs/plans/task-threads.md, «Built and checked»).
check('a_link_out_of_a_page_asks_wherever_it_stands_and_showing_a_place_leaves_nothing_behind', () => {
    type Heard = (event: unknown) => void;
    const ears = () => {
        const on = new Map<string, Set<Heard>>();
        return {
            on,
            addEventListener: (name: string, run: Heard) => void on.set(name, (on.get(name) ?? new Set()).add(run)),
            removeEventListener: (name: string, run: Heard) => void on.get(name)?.delete(run),
        };
    };
    const told: Array<{ is: string; href?: string }> = [];
    const parent = { postMessage: (said: { duowavePage: { is: string } }) => void told.push(said.duowavePage) };
    const at = 'http://hub.local/app-window/result/key/index.html';
    const location = { href: at, host: 'hub.local' };
    const put: Array<{ textContent?: string }> = [];
    const root = { ...ears(), appendChild: (one: { textContent?: string }) => void put.push(one) };
    const made = () => ({ style: {}, setAttribute: () => undefined, remove: () => void put.pop() });
    const window = { ...ears(), parent };
    const document = { ...ears(), documentElement: root, baseURI: at, createElement: made };
    runInNewContext(source('../crates/duowave-apps/src/client/page_helper.js'), { window, document, location, URL, CSS: { supports: () => true } });
    const press = (name: string, href: unknown, target: unknown = '') => {
        const event = {
            defaultPrevented: false,
            button: 0,
            target: { closest: (names: string) => (names.split(',').some((one) => one.trim().replace('[href]', '') === name) ? { href, target } : null) },
            preventDefault: () => void (event.defaultPrevented = true),
        };
        window.on.get('click')?.forEach((run) => run(event));
        return event.defaultPrevented;
    };
    const drawn = (words: string) => ({ baseVal: words });
    for (const [name, href] of [['a', 'https://text.example/'], ['area', 'https://map.example/'], ['a', drawn('https://drawing.example/')]] as const) {
        expect(press(name, href), `the page would leave by ${JSON.stringify(href)}`);
        expect(told.pop()?.href === (typeof href === 'string' ? href : href.baseVal), `the panel is not asked about ${JSON.stringify(href)}`);
    }
    expect(!press('a', '') && !press('a', drawn('')) && !press('a', drawn('#part')), 'no address, or a part of the page: the engine\'s own');
    expect(press('a', drawn('more.html'), drawn('_blank')) && location.href === new URL('more.html', at).href, 'a page beside it opens in the same frame');
    expect(told.length === 0, 'nothing of these is the panel\'s');

    const pick = (on: boolean) => window.on.get('message')?.forEach((run) => run({ source: parent, data: { duowavePick: on, accent: 'red' } }));
    pick(true);
    expect(root.on.get('click')?.size === 1 && put.some((one) => one.textContent?.includes('cursor: pointer')), 'without both a finger on plain words is no press in WebKit');
    pick(false);
    expect(root.on.get('click')?.size === 0 && put.length === 0, 'something of it stays on the page');
});

check('the_meta_says_who_thought_and_where_and_the_said_mark_how_a_phrase_came', () => {
    const { metaOf, modelShown, saidOf } = chatLines;
    const show = (view: ReturnType<typeof metaOf>) => `${view.dot}|${view.who ? (view.who.t === 'name' ? view.who.name : view.who.t) : '-'}|${view.where}`;
    expect(modelShown('claude-haiku-5-5') === 'Claude' && modelShown('qwen3:8b') === 'Qwen' && modelShown('openrouter/meta-llama/llama-3.1-8b') === 'Llama', 'a model by its family');
    expect(modelShown('my-model:7b') === 'my-model', 'an unknown model by its id without the tag');
    expect(show(metaOf({ by: 'own', kind: 'model', name: 'qwen3:8b' })) === 'own|Qwen|home', 'own model');
    expect(show(metaOf({ by: 'own', kind: 'skill', name: 'Таймер' })) === 'own|Таймер|home', 'own skill');
    expect(show(metaOf({ by: 'cloud', kind: 'model', name: 'claude-sonnet-5' })) === 'out|Claude|cloud', 'cloud');
    expect(show(metaOf({ by: 'yandex', kind: 'skill', name: '' })) === 'out|yandex|null', 'yandex');
    expect(show(metaOf({ by: 'agent', kind: 'agent', name: 'Hermes', place: 'box' })) === 'agent|agent|box', 'the box is «Агент», never its engine');
    expect(show(metaOf({ by: 'agent', kind: 'agent', name: 'x', place: 'turbo' })) === 'agent|agent|turbo', 'a box on a Турбо');
    expect(show(metaOf({ by: 'agent', kind: 'agent', name: 'x', place: 'simple' })) === 'agent|simple|hub', 'the simple agent');
    expect(show(metaOf({ by: 'agent', kind: 'agent', name: 'Codex', place: 'linked' })) === 'agent|Codex|null', 'a linked agent by its name alone');
    expect(show(metaOf(undefined)) === 'null|-|null', 'no thought: the time alone');
    const person = (more: Partial<ChatLineView>) => saidOf({ who: 'person', ...more });
    const mark = (more: Partial<ChatLineView>) => {
        const said = person(more);
        return said ? `${said.device} ${said.aloud ? 'aloud' : 'typed'}${said.place ? ` ${said.place}` : ''}` : null;
    };
    expect(mark({ via: 'voice', channel: 'speaker', place: 'Кухня' }) === 'speaker aloud Кухня', 'said to a speaker, with its place');
    expect(mark({ channel: 'speaker' }) === 'speaker aloud', 'an old speaker line was said aloud');
    expect(mark({ channel: 'phone', via: 'text' }) === 'phone typed' && mark({ channel: 'phone', via: 'voice' }) === 'phone aloud', 'the phone, typed and said');
    expect(mark({ channel: 'telegram' }) === 'telegram typed', 'Telegram');
    expect(mark({ channel: 'computer', via: 'voice' }) === 'computer aloud' && mark({ channel: 'computer', via: 'text' }) === 'computer typed', 'the microphone and the keyboard');
    expect(mark({ channel: 'computer' }) === null, 'an old line that does not say how: no mark');
    expect(saidOf({ who: 'character', via: 'voice' }) === null, 'only a person\'s phrase has the mark');
});

// docs/plans/panel-languages.md, stage 1: a language pack made for another version of the panel shows English where its
// line does not fit (another kind, a function of other parameters), never a wrong line; Urdu waits for the mirrored panel.
check('a_pack_line_that_does_not_fit_shows_english', () => {
    const english = { yes: 'Yes', count: (n: number) => `${n} items`, group: { title: 'Title' } };
    const pack = { yes: 'Ja', count: (n: number, more: string) => `${n} ${more}`, group: 'Gruppe', extra: 'x' };
    const out = merged(english, pack) as Record<string, unknown>;
    expect(out.yes === 'Ja', 'a fitting line is taken');
    expect((out.count as (n: number) => string)(2) === '2 items', 'a function of other parameters is not');
    expect((out.group as { title: string }).title === 'Title', 'a string in place of a group is not');
    const fitting = merged(english, { count: (n: number) => `${n} Stück` }) as typeof english;
    expect(fitting.count(3) === '3 Stück', 'a function of the same parameters is taken');
    const urdu = LANGUAGES.find((language) => language.code === 'ur');
    expect(!!urdu?.hidden && !!urdu.rtl, 'Urdu is hidden until the panel is mirrored');
    expect(LANGUAGES.filter((language) => language.builtIn).map((language) => language.code).join(' ') === 'en ru', 'only en and ru are built in');
    expect(LANGUAGES[0].code === 'en' && LANGUAGES[1].code !== 'ru', 'English is the first of a list, Russian is lower');
});

// The first steps set one language for the panel and the home (25.12): an English panel over a home that had turned
// Russian offered Russian voices, and they read the English sample.
check('the_first_steps_change_the_panel_and_the_home_together', () => {
    const [steps, words, client] = ['src/screens/onboarding.tsx', 'src/i18n/index.ts', 'src/api.ts'].map((file) => source(file));
    expect(steps.includes('void pickLanguage((event.currentTarget'), 'the choice in the head goes through pickLanguage');
    expect(/await api\.setLanguage\(code\);[\s\S]{0,80}await setLanguage\(code\);/.test(steps), 'the home first, then the panel');
    expect(words.includes('return readChoice() ?? household ?? systemLanguage() ?? language();'), "the home's own language goes before the window's");
    expect(client.includes('const wanted = homeLanguage(household);'), 'the first setup asks what the home has');
});

// An app's window has no network: it is told the panel's language and the pack it comes from, or it speaks English in the
// twelve languages of the packs, whatever words the app has of its own (24.12).
check('an_apps_window_is_told_the_language_and_its_pack', () => {
    const [host, boot, words] = ['src/frame/host.tsx', 'src/frame/boot.tsx', 'src/i18n/index.ts'].map((file) => source(file));
    const told = [...host.matchAll(/^\s+locale(?:: language\(\))?,\n\s+pack: offeredLanguage\((?:locale|language\(\))\),$/gm)];
    expect(told.length === 2, `the page's state and the probe's name the pack: ${told.length}`);
    expect((boot.match(/setWindowLanguage\(message\.state\.locale, message\.state\.pack\)/g) ?? []).length === 2, 'at the start and when it changes');
    expect(!/\bsetLanguage\(/.test(boot), 'the window does not ask the gateway');
    const own = words.slice(words.indexOf('export async function setWindowLanguage'), words.indexOf('/** Язык, который сейчас загружается'));
    expect(/setOffered\(\[pack\]\)/.test(own) && !/languageAnswer|waitForPack/.test(own), 'it takes the pack as told');
});

// «p-8711b037a2db asks: Remove the series?» (24.12): a person knows an app by its name, not by its package's id.
check('a_question_of_an_app_calls_it_by_its_name', () => {
    const host = source('src/frame/host.tsx');
    expect(/title: tr\.frame\.asks\(appTitle\(id\), /.test(host) && /frame\.title = tr\.frame\.frameTitle\(appTitle\(id\)\)/.test(host), 'the question and the frame say the name');
    expect(!/tr\.frame\.\w+\(id[,)]/.test(host.replace(/tr\.frame\.probe\w+\(id\)/g, '')), 'nothing a person reads says the id');
});

// «Открой Ленту», «пауза» (24.12): an app's answer to a person's words opens its page and gives a word to its windows.
check('an_apps_answer_opens_its_page_and_its_word_reaches_only_its_own_windows', () => {
    const heard: string[] = [];
    const stop = onAppWord('p-0123456789ab', (word) => heard.push(word));
    noteAppWord('packages.word', 'p-0123456789ab', 'pause');
    noteAppWord('packages.word', 'p-ffffffffffff', 'next');
    noteAppWord('packages.data', 'p-0123456789ab', 'badge');
    noteAppWord('packages.word', 'p-0123456789ab');
    stop();
    noteAppWord('packages.word', 'p-0123456789ab', 'play');
    expect(heard.join() === 'pause', `its own words, while it listens: ${heard.join()}`);
    expect(/draft \? null : onAppWord\(id, \(word\) => started && post\(frame, \{ type: 'duowave:word', word \}\)\)/.test(source('src/frame/host.tsx')), 'a frame hears the words of its own app');

    const place = (asked: string): string => JSON.stringify(appPlaceOf(asked));
    expect(place('app:p-0123456789ab/watch/x-01') === '{"app":"p-0123456789ab","tab":"watch","item":"x-01"}', 'the page and the place in it');
    expect(place('app:p-0123456789ab') === '{"app":"p-0123456789ab"}' && place('chat') === 'null' && place('app:') === 'null', 'the page alone, another place, no app');
    const app = source('src/app.tsx');
    expect(/onAppAsked\(\(app, tab, item\) => goRef\.current\(`app-\$\{app\}`, tab, item\)\)/.test(app), 'the panel goes to the page wherever it stands');
    expect(/const page = appPlaceOf\(asked\);/.test(source('src/chat/state.ts')), 'asked for by voice as any other place');
});

check('the_meta_names_who_thought_only_where_it_changed', () => {
    const { namedAnswers } = chatLines;
    const qwen = { by: 'own', kind: 'model', name: 'qwen3:8b' } as const;
    const claude = { by: 'cloud', kind: 'model', name: 'claude-sonnet-5' } as const;
    const lines = [
        { id: 1, thought: qwen },
        { id: 2 },
        { id: 3, thought: { ...qwen, name: 'qwen3:14b' } },
        { id: 4, thought: claude },
        { id: 5, thought: claude },
        { id: 6, thought: qwen },
    ];
    const named = [...namedAnswers(lines)].join(' ');
    expect(named === '4 6', `the first names nobody, a line without a thought is skipped, one family is one name: ${named}`);
    const agent = { by: 'agent', kind: 'agent', name: 'Agent', place: 'simple' } as const;
    const beside = [...namedAnswers([{ id: 1, thought: claude }, { id: 2, thought: agent }, { id: 3, thought: claude }, { id: 4, thought: agent }, { id: 5, thought: qwen }])].join(' ');
    expect(beside === '5', `an agent is never named, and the same model after it is not named again: ${beside}`);
});

check('a_card_joins_the_answer_above_it_inside_when_short_and_one_inside_at_most', () => {
    const { columnOf } = chatLines;
    let id = 0;
    const line = (who: ChatLineView['who'], card?: ChatLineView['card']): ChatLineView => ({ id: ++id, at: id, who, text: card ? '' : 'w', card });
    const result = (short: boolean): ChatLineView['card'] => ({ kind: 'result', parts: { empty: short ? 'short' : 'long' } });
    const fits: Parameters<typeof columnOf>[1] = (card) => card.parts.empty === 'short';
    const lines = [line('person'), line('character'), line('character', result(true)), line('character', result(true)), line('character', { kind: 'timer', timer: 't', title: 'Чай' })];
    const items = columnOf(lines, fits);
    expect(items.length === 2 && items[1].kind === 'answer', 'the person, then one answer');
    const answer = items[1] as chatLines.AnswerGroup;
    expect(answer.inline === lines[2] && answer.under.length === 2 && answer.under[0] === lines[3] && answer.under[1] === lines[4], 'one card inside, the next one and the timer under');
    const corrected = columnOf([line('character'), line('character', { kind: 'correction' }), line('character', result(false))], fits);
    const group = corrected[0] as chatLines.AnswerGroup;
    expect(corrected.length === 1 && !!group.correction && group.under.length === 1, 'the correction right under, the long card after it');
    const alone = columnOf([line('person'), line('character', result(true))], fits)[1] as chatLines.AnswerGroup;
    expect(alone.inline === alone.line, 'a card with no answer above stands inside its own bubble');
    const sheet = line('character', { kind: 'sheet', work: 'w1', ask: 'a', state: 'waiting', sheet: { head: 'h', yes: 'allow', facts: [] }, folded: false, dangerous: false, always: false, asks: true });
    expect(columnOf([line('character'), sheet], fits)[1].kind === 'line', 'a sheet is a line of its own');
    // The phones' request of 23.12: a question before an action is two lines, and the chat said it twice.
    const asks = (work: string) => line('character', { kind: 'work', work, title: 'Стоимость', then: 'working', folded: false, asked: true });
    const [question, after] = columnOf([asks('w1'), sheet, line('character', result(true))], fits) as chatLines.AnswerGroup[];
    expect(question.sheet === sheet && !after.sheet && after.inline === after.line, 'its sheet says a question, and closes it');
    expect(columnOf([asks('w2'), sheet], fits).length === 2, 'another work\'s sheet says nothing of it');
    expect(chatLines.newestWaitingQuestion([sheet, line('character')]) === sheet, 'the newest waiting question is pinned on a narrow window');
    // The hand check of 11.12, finding 32: a file's sheet is no question and stays in the talk.
    const file = line('character', { kind: 'sheet', work: 'w1', ask: 'file-x', state: 'waiting', sheet: { head: 'план-переезда.md', yes: 'open', facts: [] }, folded: false, dangerous: false, always: false, asks: false });
    expect(chatLines.newestWaitingQuestion([sheet, file]) === sheet, 'a file\'s sheet is not pinned, the question under it is');
    expect(chatLines.newestWaitingQuestion([file]) === null, 'only a file: nothing pinned');
    expect(chatLines.answeredAfter([line('person'), line('character')], 0) && !chatLines.answeredAfter([line('person')], 0), 'a person\'s time only when nothing answered');
});

check('the_chip_cuts_the_step_and_the_sheet_says_what_came_of_it', () => {
    const { cutStep, outcomeOf } = chatLines;
    expect(cutStep('Бронирую места') === 'Бронирую места…', 'a short step gets «…»');
    expect(cutStep('Ищу билеты на вечерний сеанс в кино рядом') === 'Ищу билеты на вечерний сеан…' && cutStep('Ищу билеты на вечерний сеанс в кино рядом').length === 28, 'cut to 28');
    expect(cutStep('  ') === '', 'no step, no words');
    expect(outcomeOf({ state: 'yes', outcome: { word: 'allowed', text: 'Разрешено', tail: 'ряд 7' } })?.tail === 'ряд 7', 'the agent\'s tail');
    const failed = outcomeOf({ state: 'yes', outcome: { word: 'failed', text: 'Не вышло', error: '\nкарта отклонена\nдальше' } });
    expect(failed?.tone === 'fail' && failed.tail === 'карта отклонена', 'the error\'s first line');
    const none = outcomeOf({ state: 'expired' });
    expect(none?.tone === 'quiet' && none.text === null, 'no outcome after the wait: the panel says «Ответа не было»');
    expect(outcomeOf({ state: 'waiting' }) === null, 'a waiting sheet has buttons');
    const putOff = outcomeOf({ state: 'later' });
    expect(putOff?.tone === 'quiet' && putOff.later === true, 'a gate put off: the panel says «Отложено»');
    const putOffWord = outcomeOf({ state: 'later', outcome: { word: 'later', text: 'Отложено' } });
    expect(putOffWord?.tone === 'quiet' && putOffWord.text === 'Отложено', 'the hub\'s «Отложено» is quiet');
});

// ─── The table of places (cards/places.ts; docs/architecture/cards.md, «The places») ─────────────────────────────

check('every_part_has_a_line_for_every_place_and_the_table_names_only_parts', () => {
    const values = ['drawn', 'words', 'under', 'none'];
    for (const part of PARTS) {
        expect(Object.hasOwn(PLACE_TABLE, part), `the part «${part}» has no line in the table of places`);
        for (const place of PLACES) {
            const shown = PLACE_TABLE[part][place];
            expect(values.includes(shown), `«${part}» has no line for the place «${place}»`);
            expect(shown !== 'under' || place === 'inline', `«${part}» goes under an answer from «${place}»: only the inside of an answer sends a card under it`);
            expect(shown !== 'none' || part === 'say' || part === 'look', `«${part}» is left out silently in «${place}»: draw it or give its words`);
        }
        expect(Object.keys(PLACE_TABLE[part]).every((place) => (PLACES as string[]).includes(place)), `«${part}» names a place the table does not have`);
        expect(PLACE_TABLE[part].voice !== 'drawn', `«${part}» is drawn by the voice`);
    }
    for (const part of Object.keys(PLACE_TABLE)) expect(PARTS.includes(part), `the table of places names «${part}», which is not a part of the kit`);
    expect(PLACES.every((place) => place === 'desk' || PLACE_TABLE.look[place] === 'none') && PLACE_TABLE.look.desk === 'drawn', 'a card\'s look is drawn on the desk only');
    expect(PLACES.every((place) => (place === 'voice' ? PLACE_TABLE.say[place] === 'words' : PLACE_TABLE.say[place] === 'none')), 'say is the voice\'s');
    expect(PLACE_TABLE.items.peek === 'drawn' && PLACE_TABLE.model3d.under === 'words', 'things in a peek, a 3D model in the chat as its words');
    expect(placeOf('rings', 'inline') === 'drawn' && placeOf('bars', 'inline') === 'under' && placeOf('nothing', 'desk') === null, 'placeOf reads the table');
    const families = Object.values(PART_FAMILIES).flat();
    for (const part of PARTS) expect(families.filter((entry) => entry === part).length === 1, `«${part}» stands in ${families.filter((entry) => entry === part).length} families of the kit's page`);
    expect(families.every((part) => PARTS.includes(part)), 'the kit\'s page names a part that is not one');
    expect(!/export const PARTS\s*=\s*\[/.test(source('src/cards/parts.tsx')), 'parts.tsx keeps a list of parts of its own: it is places.ts\'s');
});

check('the_panel_and_the_gateway_name_the_same_parts', () => {
    const rust = source('../crates/duowave-apps/src/bus/cards.rs');
    const list = /pub const PARTS: &\[\(&str, &str\)\] = &\[([\s\S]*?)\n\];/.exec(rust);
    expect(list, 'the gateway\'s PARTS not found in bus/cards.rs');
    // A tuple opens a line, or stands on two when its words are long: `(` then the name on the next line.
    const gateway = [...list[1].matchAll(/^\s*\(\s*"([a-z0-9]+)",/gm)].map((match) => match[1]);
    expect(gateway.length > 0, 'the gateway\'s PARTS read empty');
    const missing = gateway.filter((part) => !PARTS.includes(part));
    const extra = PARTS.filter((part) => !gateway.includes(part));
    expect(missing.length === 0 && extra.length === 0, `the panel and the gateway differ: the gateway only ${missing.join(', ') || '—'}, the panel only ${extra.join(', ') || '—'}`);
});

check('a_card_goes_inside_an_answer_by_the_inline_sets', () => {
    const tiles = (count: number) => Array.from({ length: count }, (_, at) => ({ label: `Д${at}`, value: `${15 + at}°` }));
    const ring = { label: 'Чай', endsAt: '2026-12-10T08:17:00Z', total: 180 };
    const row = { text: 'Купить хлеб', value: 'сегодня' };
    const clock = { label: 'Лиссабон', offset: 0 };
    expect(fitsInline({ big: '+14°', cap: 'Ясно', tiles: tiles(3) }), 'the weather: a number, its caption, three tiles');
    expect(!fitsInline({ big: '+14°', cap: 'Ясно', tiles: tiles(4) }), 'four tiles do not fit');
    expect(fitsInline({ big: '$74 280', delta: { text: '+2,4 %', tone: 'up' }, line: { points: [1, 2, 3] } }), 'bitcoin: a number, its change, a small line');
    expect(fitsInline({ big: '92,40 ₽' }) && fitsInline({ cap: 'Ясно' }), 'a number alone, a caption alone');
    expect(!fitsInline({ big: '1 284', cap: 'шагов', delta: { text: '−3 %', tone: 'down' } }), 'a caption and a change are of two sets');
    expect(!fitsInline({ big: '1', delta: { text: '+1' }, tiles: tiles(2) }), 'a change and tiles are of two sets');
    expect(fitsInline({ rings: [ring, ring, ring] }) && !fitsInline({ rings: [ring, ring, ring, ring] }), 'three rings at most');
    expect(fitsInline({ clocks: [clock, clock] }) && !fitsInline({ clocks: [clock, clock, clock] }), 'two clocks at most');
    expect(fitsInline({ rows: [row, row, row] }) && !fitsInline({ rows: [row, row, row, row] }), 'three rows at most');
    expect(fitsInline({ progress: { value: 0.6, text: 'Скачано 60 %' } }), 'a bar with its words');
    expect(!fitsInline({ rings: [ring], rows: [row] }), 'rings and rows are of two sets');
    expect(!fitsInline({ items: [{ title: 'Тихий берег' }] }) && !fitsInline({ bars: { points: [1, 2] } }) && !fitsInline({ picture: { name: 'a.png' } }), 'things, bars and a picture stand under');
    expect(fitsInline({ big: '+14°', say: 'Плюс четырнадцать', look: { scene: 'sun' } } as never), 'say and look decide nothing');
    expect(!fitsInline({}) && !fitsInline({ say: 'Привет' }) && !fitsInline({ empty: 'Пусто' }), 'a card with nothing of a set is not inline');
    expect(fitsInline({ big: '1', v: 2 } as never), 'a key that is not a part is not a part');
    const long = { rows: [{ text: 'я'.repeat(1100) }] };
    expect(cardBytes(long) > INLINE_BYTES && !fitsInline(long), 'over 2 KB (a Cyrillic letter is two bytes) is not inline');
    expect(partsOf({ big: '1', cap: undefined, rows: null } as never).join() === 'big', 'parts with no value are not parts');
});

// ─── «Чутьё»'s thresholds in words ───────────────────────────────────────────────────────────────────────────────────

// 11.12, the hand check: the night's «Чутьё учится» showed «Порог «agent»: 0.85 → 0.87», bare keys and the dot, where
// «Настройки → Чутьё» says «Отдать агенту» and «0,85». Both screens name a threshold from one place.
check('a_threshold_is_named_and_written_alike_on_the_sense_page_and_in_the_night', () => {
    expect(thresholdMove('agent', 0.85, 0.87, senseRu, 'ru') === 'Отдать агенту: 0,85 → 0,87', 'ru: the name and the decimal comma');
    expect(thresholdMove('seat:ru', 0.5, 0.52, senseRu, 'ru') === 'Место «Чутьё» · ru: 0,50 → 0,52', 'ru: a key with its language');
    expect(thresholdName('small:en', senseRu) === 'Малая модель · en', 'the small model');
    expect(thresholdMove('agent', 0.85, 0.87, senseEn, 'en') === 'Give to the agent: 0.85 → 0.87', 'en: its name and the dot');
    expect(thresholdName('later:ru', senseRu) === 'later:ru' && thresholdAbout('later:ru', senseRu) === '', 'a kind with no entry keeps its key');
    expect(thresholdAbout('seat:ru', senseEn) === senseEn.keyAbout.seat && thresholdNumber(0.8, 'ru') === '0,80', 'about and the number');
    for (const screen of ['src/screens/sleep.tsx', 'src/screens/set/sense.tsx']) {
        expect(source(screen).includes("from './set/sense-words'") || source(screen).includes("from './sense-words'"), `${screen}: the words from one place`);
    }
});

// ─── «Шаги» in people's words (the hand check of 11.12, N40) ─────────────────────────────────────────────────────────

// «Шаги» of a work showed «pick: …», «work.plan» and «agent-4941e145d195»: kinds the locale did not name came out as
// they are written. The gateway's list of kinds says once which kinds are the story's; each of those has its name in
// every language of the panel, and the screen names an unknown one with a word, never its id.
check('every_kind_of_the_story_has_its_name_in_each_language', () => {
    const list = source('../crates/duowave-base/src/course/kinds.rs');
    const marked = [...list.matchAll(/^\s+[A-Z_]+ = "([a-z._]+)", (Shown|Hidden) =>/gm)];
    expect(marked.length > 50, `the list of kinds is read: ${marked.length}`);
    const shown = marked.filter((found) => found[2] === 'Shown').map((found) => found[1]);
    expect(shown.includes('work.plan') && !shown.includes('pick'), 'the plan is the story\'s, the pick the system\'s own');
    for (const language of ['ru', 'en']) {
        const text = source(`src/i18n/locales/${language}/course.ts`);
        const block = /\n {4}kinds: \{([^]*?)\n {4}\}/.exec(text)?.[1] ?? '';
        const named = new Set([...block.matchAll(/^\s+'?([a-z._]+)'?:/gm)].map((found) => found[1]));
        const missing = shown.filter((kind) => !named.has(kind));
        expect(!missing.length, `${language}: no name for ${missing.join(', ')}`);
    }
    const screen = source('src/screens/work-course.tsx');
    expect(screen.includes('t.someEvent') && !/\?\? event\.kind\b/.test(screen), 'an unnamed kind reads as a word, not its id');
    expect(!/parts\.push\(event\.system\)/.test(screen), 'who did a step goes by its name, not its id');
});

// The second re-check of 11.12: a `work.state` row read «Работа · Агент» and said nothing of the change, a `model` row
// «Модель: agent · duowave-smart» with the seat's id. A work's state has its word for every state the works have, and a
// model call's seat its name for every seat the router has, in each language.
check('a_work_s_state_and_a_model_s_seat_read_in_words_in_the_steps', () => {
    const works = source('../crates/duowave-brain/src/talk/works.rs');
    const states = [...works.matchAll(/WorkState::[A-Za-z]+ => "([a-z]+)"/g)].map((found) => found[1]);
    expect(states.length >= 9 && states.includes('paused'), `the works' states are read: ${states.join(', ')}`);
    const router = source('../crates/duowave-brain/src/router/mod.rs');
    const seats = [...router.matchAll(/Seat::([A-Za-z]+) => "([a-z]+)"/g)].map((found) => [found[1], found[2]]);
    expect(seats.length >= 10 && seats.some(([, id]) => id === 'agent'), `the router's seats are read: ${seats.length}`);
    const words = textOf('src/screens/spend.tsx', 'seatWord');
    for (const language of ['ru', 'en']) {
        const course = source(`src/i18n/locales/${language}/course.ts`);
        const block = /\n {4}outcomes: \{([^]*?)\n {4}\}/.exec(course)?.[1] ?? '';
        const named = new Set([...block.matchAll(/^\s+'?([a-z._]+)'?:/gm)].map((found) => found[1]));
        const missing = states.filter((state) => !named.has(state));
        expect(!missing.length, `${language}: no word for the state ${missing.join(', ')}`);
        const locale = source(`src/i18n/locales/${language}/router.ts`);
        for (const [name, id] of seats) {
            expect(new RegExp(`\\bseat${name}: '`).test(locale), `${language}: no name for the seat ${id}`);
            expect(words.includes(`case '${id}':`) && words.includes(`tr.router.seat${name}`), `seatWord does not name ${id}`);
        }
    }
    const screen = source('src/screens/work-course.tsx');
    expect(/seatWord\(data\.seat\)/.test(screen), 'a model call names its seat by seatWord');
    expect(/event\.kind === 'work\.state'[^\n]*t\.outcomes\[data\.to\]/.test(screen), 'a work\'s state reads its `to` in words');
});

// The hand check of 11.12: the project's folder chip said «Папка, 0 файлов» until a reload. It reads the folder again
// on the talk's and the works' news (a work of the project ended, its files are its things) and on the folders'.
check('the_projects_folder_chip_reads_again_on_the_talks_and_the_folders_news', () => {
    const folder = textOf('src/screens/projects.tsx', 'useFolder');
    expect(folder.includes('useTalkVersion()') && folder.includes('useFoldersVersion()'), 'the folder reads again on the news');
});

// The second re-check of 11.12, N45: «Передать работу Простой агент?» — an agent's or a work system's name put bare
// into a sentence reads as a broken phrase («Простой агент» cannot be declined). Every sentence that takes one holds
// it whole in quotes, «…» in Russian and “…” in English.
check('a_card_at_any_place_draws_its_pictures_and_a_thing_without_one_its_initial', () => {
    // The hand check of 11.12: «Что уже сделано» on a work's sheet drew the films without their posters, the chat with
    // them: every place's card gives its parts the panel's pictures unless the place gave its own (the kit's page).
    const line = source('src/cards/line-card.tsx');
    const placed = /export function PlacedParts[^]*?\n\}\n/.exec(line)?.[0] ?? '';
    expect(/useMedia\(app\)/.test(placed) && /<CardMediaContext\.Provider value=\{media\}>/.test(placed), 'PlacedParts gives its pictures');
    // A thing with no picture where others have one: its initial on a colour; a list with none stays words.
    const parts = source('src/cards/parts.tsx');
    const items = /\nfunction Items\([^]*?\n\}\n/.exec(parts)?.[0] ?? '';
    expect(/const pictured = items\.some/.test(items) && /pictured && <ItemInitial/.test(items), 'the initial only beside pictures');
    expect(/hasPicture\(item\.mark\) && Thumb \? \(\s*<Thumb picture=\{item\.mark\}[^>]*is-mark/.test(items), 'a site\'s mark small, never as a poster');
    expect(/function initialOf[^]*?Array\.from\(name\.trim\(\)\)\.find\(\(char\) => \/\[\\p\{L\}\\p\{N\}\]\/u/.test(parts), 'the first letter or digit of any script, a quote passed over, one rule with «who»');
});

check('the_desks_head_stays_put_when_another_desk_is_chosen', () => {
    // The hand check of 11.12: «Сделать своё» jumped from the right edge to the project's title, and the switch went
    // away for a second at a tap on a desk. Since the simpler hub (docs/plans/simpler-hub.md, H1 and decision 11)
    // «Сделать своё» left the desk for «Мои», and the desk is picked by its title in the top bar; the next desk still
    // starts from the chats last read.
    const desk = source('src/screens/desk.tsx');
    expect(!/ways\?\.make/.test(desk) && !/MakeOwn/.test(source('src/screens/apps.tsx')), 'no «Сделать своё» on the desk');
    const sw = source('src/screens/desk-switch.tsx');
    expect(/export function DeskTitle/.test(sw) && /<OnTopBar>/.test(sw) && /switchProjects\(project, projectNow\(\), projects\)/.test(sw), 'the title in the top bar picks the desk');
    expect(/useState<ThreadsView \| null>\(lastThreads\)/.test(sw) && /lastThreads = next/.test(sw), 'the chats last read');
});

check('the_desk_has_an_edit_mode_and_no_lock', () => {
    // docs/plans/simpler-hub.md, decision 12 and H9: widgets move by hand only in the edit mode, which is never saved.
    // docs/plans/desk-widgets.md, stage 2: «Изменить» in the desk's top line, beside «+»; no pan, zoom or minimap.
    const grid = source('src/screens/desk-grid.tsx');
    expect(/const \[editing, setEditing\] = useState\(false\)/.test(grid), 'the edit mode starts off and lives in the page');
    expect(/handle: editing && !narrow \? grip\(widget\.key\) : undefined/.test(grid), 'no handle outside it');
    expect(!/actions\.lock|layout\.locked/.test(grid) && !/lock: \(on/.test(source('src/shell/widgets.ts')), 'the lock is gone');
    expect(!/MiniMap|zoom/.test(grid) && /tr\.desk\.editGrid/.test(grid), '«Изменить» in the top line, no minimap or zoom');
    expect(!existsSync(new URL('../src/screens/desk-canvas.tsx', import.meta.url)) && !existsSync(new URL('../src/screens/desk-places.ts', import.meta.url)), 'the canvas is gone');
});

check('home_is_one_screen_with_one_hook_for_the_app_switches', () => {
    // docs/plans/simpler-hub.md, stage 4: «Дом» gathers the summary, «Этот Mac», the agents and the devices.
    const home = source('src/screens/home-place.tsx');
    for (const part of ['<HubCard />', '<OverviewPage place />', '<ThisComputerSection />', '<ConnectionsList agents />', '<DevicesPage />'])
        expect(home.includes(part), `«Дом» has ${part}`);
    // Keep-awake and start at login are read in one place: the hook, never a copy in a screen.
    for (const file of ['src/screens/set/overview.tsx', 'src/screens/device-hub.tsx', 'src/screens/device-this.tsx', 'src/screens/helpers.tsx', 'src/screens/helper-pc.tsx'])
        expect(!/desktopAwake\(|desktopAutostart\(|setDesktopAwake\(|setDesktopAutostart\(/.test(source(file)), `${file} reads the switches through screens/this-computer.tsx`);
});

check('settings_are_nine_pages_with_one_fold_each', () => {
    // docs/plans/settings-simple.md: nine pages in one list, two rows that lead out, the rest inside the nine.
    const pages = source('src/screens/set/pages.tsx');
    const rows = [...pages.matchAll(/\{ id: '(\w+)', icon: \w+, group: '(\w+)'[^\n]*/g)];
    const listed = rows.filter((found) => !/parent: '/.test(found[0])).map((found) => `${found[2]}:${found[1]}`);
    const want = ['divi:persona', 'divi:thinking', 'divi:memory', 'divi:talk', 'divi:agent', 'app:features', 'app:access', 'app:privacy', 'app:app', 'away:devices', 'away:connections'];
    expect(listed.join() === want.join(), `the pages in their order, not ${listed.join()}`);
    const inside = rows.filter((found) => /parent: '/.test(found[0])).map((found) => `${/parent: '(\w+)'/.exec(found[0])![1]}/${found[1]}`);
    expect(inside.join() === 'features/dictation,features/meetings,features/touch,privacy/journal,thinking/sense,app/menu,app/developer', `the pages inside, not ${inside.join()}`);
    expect(/id: 'connections'[^\n]*link: 'mine'/.test(pages) && /id: 'devices'[^\n]*link: 'home'/.test(pages), '«Подключения» and «Устройства» are link rows');
    // Every page says what is in its fold, and has one: a fold of a page is named by the page.
    const folds: Array<[string, string]> = [
        ['src/screens/character.tsx', 'persona'], ['src/screens/brain.tsx', 'thinking'], ['src/screens/recall.tsx', 'memory'], ['src/screens/talk-parts.tsx', 'talk'],
        ['src/screens/set/agent.tsx', 'agent'], ['src/screens/set/access.tsx', 'access'], ['src/screens/set/privacy.tsx', 'privacy'], ['src/screens/set/app.tsx', 'app'],
    ];
    for (const [file, id] of folds) expect(source(file).split(`<More id="${id}"`).length === 2, `${file} has one «Дополнительно»`);
    // «Тонкие настройки» hid rows behind a switch: what it hid is in the folds now, for everyone.
    for (const file of sources(join(ROOT, 'src'))) expect(!/useFineMode|setFineMode/.test(readFileSync(file, 'utf8')), `${relative(ROOT, file)} still asks for the fine mode`);
    const frame = source('src/screens/set/frame.tsx');
    // Decision 39 (19.12): no person row on top; the top bar's gear opens the settings.
    expect(!/k-nav-me/.test(frame), 'no person row on top of the settings list');
    expect(/KGear/.test(source('src/shell/one-shell.tsx')) && !/KUser/.test(source('src/shell/one-shell.tsx')), 'the top bar has a gear, not a person');
    expect(/class="k-nav-item k-nav-out"/.test(frame) && /panel\.signOut\(\)/.test(frame), '«Выйти» at the bottom');
    expect(/placeholder=\{tr\.hub\.findSetting\}/.test(frame) && /rowsShown\(panel\)/.test(frame), '«Найти настройку» finds rows too');
    // The day first, then the character, then who answers on a hub on the speaker (the owner, 28.12).
    const divi = source('src/screens/set/character.tsx');
    const page = divi.slice(divi.indexOf('<WaitingCard />'));
    const at = ['<DayPart', '<CharacterPage', '<StationModeRow page'].map((part) => page.indexOf(part));
    expect(at.every((place, index) => place > (at[index - 1] ?? 0)), '«ДиВи»: the day, the character, «Кто отвечает на колонке»');
    const brain = source('src/screens/brain.tsx');
    expect(brain.indexOf('title={w.whoThinks}') > 0 && brain.lastIndexOf('title={w.whoThinks}') < brain.lastIndexOf('title={t.accounts}'), '«Кто думает» stands above the accounts');
});

check('a_row_the_search_finds_has_its_page_and_its_words', () => {
    // docs/plans/settings-simple.md: a row is found on its page by the words it shows, so its title is a key the page uses.
    const list = source('src/screens/set/row-list.ts');
    const rows = [...list.matchAll(/\{ id: '(\w+)', page: '(\w+)'[^\n]*title: \(\) => tr\.([\w.]+)/g)];
    expect(rows.length > 60, `the rows are read, not ${rows.length}`);
    expect(new Set(rows.map((row) => row[1])).size === rows.length, 'no two rows of one id');
    const screens = [...sources(join(ROOT, 'src/screens')), join(ROOT, 'src/shell/theme-picker.tsx')].filter((file) => !file.endsWith('row-list.ts')).map((file) => readFileSync(file, 'utf8')).join('\n');
    for (const [, id, , key] of rows) expect(new RegExp(`\\.${key.split('.').at(-1)}\\b`).test(screens), `the row ${id} (${key}) is on no page`);
    for (const id of ['hearing', 'quiet', 'language', 'updates', 'away']) expect(rows.some((row) => row[1] === id), `an old address asks for the row ${id}`);
});

check('an_agent_or_a_system_name_in_a_sentence_is_quoted_whole', () => {
    // Read from the sources: some of these locale files import without an extension, which node does not run as is.
    const takers: Array<[string, string]> = [
        ['projects', 'handTitle'],
        ['face', 'giveTo'],
        ['router', 'openIn'],
        ['connectors', 'agentDisconnectTitle'],
        ['connectors', 'agentDisconnectRow'],
        ['connectors', 'assignQuestion'],
        ['connectors', 'signedOut'],
        ['connectors', 'signInThere'],
        ['connectors', 'authTitle'],
        ['connectors', 'authTerminalSub'],
        ['connectors', 'terms'],
        ['setAgent', 'noWebSearch'],
    ];
    for (const [file, key] of takers)
        for (const [lang, open] of [['ru', '«$'], ['en', '“$']]) {
            const text = source(`src/i18n/locales/${lang}/${file}.ts`);
            const at = text.search(new RegExp(`\\b${key}: \\(`));
            expect(at >= 0, `${lang}/${file}.ts has no ${key}`);
            // The entry runs to the next line at its own depth or shallower that starts a key or ends the object.
            const indent = at - text.lastIndexOf('\n', at) - 1;
            const rest = text.slice(at).slice(1);
            const next = rest.search(new RegExp(`\\n {0,${indent}}(?:[A-Za-z'"]|\\}[;)]|\\};?\\n)`));
            const body = text.slice(at, next < 0 ? undefined : at + 1 + next);
            expect(body.includes(`${open}{`), `${lang}/${file}.ts ${key} puts the name bare: ${body.trim()}`);
        }
    expect(setAgentRu.noWebSearch(['Простой агент']).includes('«Простой агент» отвечает'), 'the no-web hint quotes the name');
});

check('a hub is typed by its address, a name or the panel\'s own address, its port only when written', () => {
    const same = (text: string, address: string, port?: number) => {
        const hub = hubAddress(text);
        expect(hub?.address === address && hub.port === port, `${text} → ${JSON.stringify(hub)}`);
    };
    same('100.101.102.103', '100.101.102.103');
    same(' hub.lan:7790 ', 'hub.lan', 7790);
    same('[fd7a:115c:a1e0::1]:7780', 'fd7a:115c:a1e0::1', 7780);
    same('fd7a:115c:a1e0::1', 'fd7a:115c:a1e0::1');
    same('http://100.101.102.103:7780/panel/', '100.101.102.103', 7780);
    expect(hubAddress('') === null, 'nothing is no address');
    expect(hubAddress('hub:99999') === null && hubAddress('hub:') === null, 'no such port');
    expect(hubAddress('my hub') === null, 'a space is no address');
});

// ─── An answer's Markdown in the chat (chat/markdown.ts; hand check 154) ─────────────────────────────────────────────

// 19.12, the owner: a morning summary showed «**Суббота, 19 декабря**» and «1. …» with their marks.
check('an_answer_s_markdown_is_read_into_bold_lists_and_paragraphs_and_its_marks_are_gone', () => {
    const summary = [
        'Сводка собрана: на Пхукете +33.',
        '',
        '**Суббота, 19 декабря**',
        '',
        '🌤 **Погода (Пхукет):** сейчас +33, днём до +33.',
        '',
        '📅 **Дела на день:** ужин у друзей в **19:00**.',
        'Выходной, о работе молчу.',
        '',
        '📰 **Важное за ночь:**',
        '1. В России повысят минимальные цены.',
        '2. В Германии создадут комиссию.',
        '3. Еврокомиссия обязала россиян.',
        '',
        'Спокойного дня!',
    ].join('\n');
    const blocks = parseMarkdown(summary);
    expect(blocks.map((block) => block.t).join(' ') === 'p p p p p list p', `blocks: ${blocks.map((block) => block.t).join(' ')}`);
    const head = blocks[1] as Extract<Block, { t: 'p' }>;
    expect(head.inline.length === 1 && head.inline[0].t === 'strong', 'the day is bold');
    const day = blocks[3] as Extract<Block, { t: 'p' }>;
    expect(day.inline.filter((node) => node.t === 'strong').length === 2 && day.inline.some((node) => node.t === 'br'), 'two bolds and a break in one paragraph');
    const list = blocks[5] as Extract<Block, { t: 'list' }>;
    expect(list.ordered && list.start === 1 && list.items.length === 3, 'a numbered list of three');
    const plain = plainOf(blocks);
    expect(!/\*\*|^\d\. /m.test(plain), `no marks left: ${plain}`);
});

check('markdown_headings_lists_quotes_code_and_links_are_read_and_unsafe_links_are_words', () => {
    const kinds = (text: string) => parseMarkdown(text).map((block) => block.t).join(' ');
    expect(kinds('# Утро\n## План\ntext') === 'h h p', kinds('# Утро\n## План\ntext'));
    expect(kinds('- a\n- b\n\n* c') === 'list list', 'another bullet is another list');
    const nested = parseMarkdown('- a\n  - b\n  - c\n- d')[0] as Extract<Block, { t: 'list' }>;
    expect(nested.items.length === 2 && nested.items[0][1]?.t === 'list', 'a deeper item is a list inside');
    const loose = parseMarkdown('1. a\n\n2. b\n\n7) c')[0] as Extract<Block, { t: 'list' }>;
    expect(loose.items.length === 2, 'blank lines keep one list, another delimiter starts another');
    expect(kinds('> said\n> twice\n\nafter') === 'quote p', 'a quote then a paragraph');
    const code = parseMarkdown('```js\nconst a = **b**;\n```')[0];
    expect(code.t === 'code' && code.lang === 'js' && code.text === 'const a = **b**;', 'a code block keeps its marks');
    expect(kinds('2026. год был длинным') === 'p', 'a year is not a list');
    const one = (text: string): Inline => parseInline(text)[0];
    const link = one('[Meduza](https://meduza.io/rss)');
    expect(link.t === 'link' && link.href === 'https://meduza.io/rss', 'a link');
    const bad = one('[click](javascript:alert(1))');
    expect(bad.t === 'span', `a javascript: link is its words: ${JSON.stringify(bad)}`);
    expect(safeHref('javascript:alert(1)') === null && safeHref(' JaVaScRiPt:x') === null && safeHref('data:text/html,x') === null, 'only the web and mail');
    expect(safeHref('mailto:a@b.c') === 'mailto:a@b.c', 'mail opens');
    const bare = parseInline('see https://example.org/a_(b). Next');
    expect(bare[1]?.t === 'link' && bare[1].href === 'https://example.org/a_(b)' && bare[2]?.t === 'text' && bare[2].text === '. Next', `a bare address: ${JSON.stringify(bare)}`);
    expect(one('`a **b**`').t === 'code', 'marks inside code are code');
    expect(parseInline('snake_case_name').length === 1, 'an underscore inside a word marks nothing');
    expect(parseInline('5 * 3 * 2').length === 1, 'a star between spaces marks nothing');
    expect(one('***both***').t === 'strong', 'three stars are bold and italic');
    expect(one('~~old~~').t === 'del', 'struck');
    expect(one('\\*not\\*').t === 'text', 'an escaped star is a star');
});

check('markdown_tables_are_read_with_their_sides_and_a_bar_in_a_sentence_is_a_bar', () => {
    type Table = Extract<Block, { t: 'table' }>;
    const words = (cells: Inline[][]) => cells.map((cell) => cell.map((node) => (node.t === 'text' ? node.text : node.t)).join('')).join(',');
    const kinds = (text: string, live = false) => parseMarkdown(text, live).map((block) => block.t).join(' ');
    const read = parseMarkdown('Три отеля:\n| Отель | Ночь |\n|:---|---:|\n| **Riverside** | 92 € |\n| a \\| b |\n\nafter');
    expect(read.map((block) => block.t).join(' ') === 'p table p', `a table ends a paragraph and a blank line ends it: ${read.map((block) => block.t).join(' ')}`);
    const table = read[1] as Table;
    expect(words(table.head) === 'Отель,Ночь' && table.sides.join() === 'left,right', 'its head and sides');
    expect(table.rows.length === 2 && words(table.rows[0]) === 'strong,92 €' && words(table.rows[1]) === 'a | b,', 'a row short of cells has empty ones, and an escaped bar is a bar');
    expect(kinds('a | b\n---|---\n1 | 2') === 'table', 'bars at the ends may be left out');
    expect(kinds('a | b\nand more') === 'p' && kinds('| a | b |\n|---|') === 'p' && kinds('text\n---') !== 'table', 'no rule of as many columns: words');
    expect(kinds('| Отель | Но', true) === 'table' && kinds('| Отель | Ночь |\n|--', true) === 'table', 'its head is a table at once while it streams');
    expect(kinds('| Отель | Но') === 'p', 'a finished answer without the rule is words');
    const amounts = parseMarkdown('| a | b | c | d | e |\n|--|--|--|--|--|\n| 118 € | **2 ч 30 мин** | Alfama Terrace | трамвай 28 до самого верха | 8,9 |')[0] as Table;
    expect(amounts.rows[0].map((cell) => +isAmount(cell)).join('') === '11001', 'a cell with one amount never breaks, words do');
});

check('a_streaming_answer_s_unclosed_marks_hold_to_the_end_and_a_finished_one_keeps_them_as_characters', () => {
    const streaming = parseInline('**Суб', true);
    expect(streaming.length === 1 && streaming[0].t === 'strong', `live: bold already: ${JSON.stringify(streaming)}`);
    const done = parseInline('**Суб');
    expect(done.length === 1 && done[0].t === 'text' && done[0].text === '**Суб', 'finished: the stars as they are');
    const half = parseInline('see [Meduza](https://medu', true);
    expect(half[1]?.t === 'span', `live: half a link shows its words: ${JSON.stringify(half)}`);
    expect(parseInline('`npm ru', true)[0].t === 'code', 'live: code goes on');
    const fence = parseMarkdown('```\nconst a', true);
    expect(fence.length === 1 && fence[0].t === 'code' && fence[0].text === 'const a', 'live: an open fence is code');
    for (const text of ['**', '*', '[', '[a](', '- ', '1.', '> ', '#', '```', '__a', '~~', '<http'])
        expect(Array.isArray(parseMarkdown(text, true)) && Array.isArray(parseMarkdown(text)), `${text} reads without a throw`);
});

// 19.12, the owner: «2*3*4» stays a sum; raw HTML is shown as tags in the look of code; paths and file names too.
check('digits_keep_their_stars_raw_html_and_paths_wear_the_look_of_code_and_plain_words_stay_words', () => {
    const shape = (nodes: Inline[]): string =>
        nodes.map((node) => (node.t === 'text' ? node.text : node.t === 'code' ? `[${node.of ?? 'code'}:${node.text}]` : node.t === 'br' ? '\n' : `${node.t}(${shape(node.children)})`)).join('');
    const same = (text: string, want: string) => expect(shape(parseInline(text)) === want, `${text} → ${shape(parseInline(text))}, want ${want}`);
    same('2*3*4', '2*3*4');
    same('2**3**4', '2**3**4');
    same('*курсив* и **жирный**', 'em(курсив) и strong(жирный)');
    same('в **19:00**.', 'в strong(19:00).');
    same('<b>не жирный</b>', '[tag:<b>]не жирный[tag:</b>]');
    same('<script>alert(1)</script>', '[tag:<script>]alert(1)[tag:</script>]');
    same('<div class="x"> и <br/>', '[tag:<div class="x">] и [tag:<br/>]');
    for (const text of ['a < b > c', '5 > 3', '<3', '→ <- ->', 'x <= y'] as const) same(text, text);
    for (const [text, path] of [
        ['/usr/local/bin', '/usr/local/bin'],
        ['~/Projects/site/x.txt', '~/Projects/site/x.txt'],
        ['./run.sh', './run.sh'],
        ['../a/b', '../a/b'],
        ['C:\\Users\\x\\file.txt', 'C:\\Users\\x\\file.txt'],
        ['my_file_name.txt', 'my_file_name.txt'],
        ['duowave.sqlite.', 'duowave.sqlite'],
        ['index.html,', 'index.html'],
        ['main.rs', 'main.rs'],
    ] as const)
        expect(pathAt(text) === path, `${text} is the path ${path}: ${pathAt(text)}`);
    same('открой ~/Projects/site/x.txt и main.rs.', 'открой [path:~/Projects/site/x.txt] и [path:main.rs].');
    same('(см. ./run.sh)', '(см. [path:./run.sh])');
    for (const text of ['19/12', '19.12.2026', 'и/или', 'км/ч', '50/50', '3.5', '0.39.0', 'конец.Начало', 'example.com', 'user@mail.ru', 'Next.js', '/start', '/12/2026', 'a/b'])
        expect(pathAt(text) === null && shape(parseInline(text)) === text, `${text} stays words: ${shape(parseInline(text))}`);
    const web = parseInline('https://example.org/files/main.rs');
    expect(web.length === 1 && web[0].t === 'link', 'a web address stays a link');
    const linked = parseInline('[~/Projects/x.txt](https://example.org)')[0];
    expect(linked.t === 'link' && linked.children.length === 1 && linked.children[0].t === 'text', 'a path inside a link stays words');
    const code = parseMarkdown('```\ncat /usr/local/bin/x.sh\n```')[0];
    expect(code.t === 'code' && code.text === 'cat /usr/local/bin/x.sh', 'a code block keeps its paths as they are');
    expect(shape(parseInline('`main.rs`')) === '[code:main.rs]', 'inline code stays code');
});

// 19.12, the owner: answers came abruptly. A new answer is typed from a buffer at a steady pace, by whole words; a long
// block that came whole ends in at most CAP_MS; a streamed answer's line goes on from where the stream left it.
check('an_answer_is_typed_by_whole_words_at_a_steady_pace_and_a_long_block_ends_within_the_cap', () => {
    const run = (text: string, from = 0, frame = 16) => {
        let state = reveal.revealFrom(from, 0);
        const seen: number[] = [];
        let now = 0;
        while (!reveal.revealed(state, text) && now < 10_000) {
            now += frame;
            state = reveal.step(state, text, now);
            seen.push(reveal.shownOf(state, text));
        }
        return { ms: now, seen };
    };
    const short = 'Хорошо, напомню в 18:00.';
    const typed = run(short);
    expect(typed.ms > 150 && typed.ms <= (short.length / reveal.BASE_CPS) * 1000 + 50, `a short answer types for a moment: ${typed.ms} ms`);
    for (const shown of typed.seen) expect(shown === 0 || shown === short.length || /\s/.test(short[shown - 1]), `a cut inside a word: ${short.slice(0, shown)}`);
    const long = 'слово '.repeat(1500);
    const block = run(long);
    expect(block.ms <= reveal.CAP_MS + 50, `a long block ends within the cap: ${block.ms} ms`);
    expect(block.seen.length > 40, `and it still types over many frames: ${block.seen.length}`);
    const steps = block.seen.map((shown, at) => shown - (block.seen[at - 1] ?? 0)).slice(1, -2);
    expect(Math.max(...steps) - Math.min(...steps) <= 12, `an even pace: ${Math.min(...steps)}…${Math.max(...steps)}`);
    // A stream: the text grows by phrases; the pace is set again each time, and nothing shown goes back.
    let state = reveal.revealFrom(0, 0);
    let text = '';
    let shown = 0;
    for (let now = 0, phrase = 0; now < 4_000; now += 16) {
        if (now % 400 === 0 && phrase < 8) text += `Фраза номер ${++phrase} готова. `;
        state = reveal.step(state, text, now);
        expect(reveal.shownOf(state, text) >= shown, 'a stream never goes back');
        shown = reveal.shownOf(state, text);
    }
    expect(shown === text.length, 'a stream ends shown whole');
    // The hand-over: the line written after the stream goes on from the same words, cut back to a word's start.
    reveal.forgetShown();
    expect(reveal.startOf('Новый ответ', 0) === 0, 'no stream: from the start');
    reveal.noteShown('Завтра до плюс шести, к вечеру дождь.', 22, 1_000);
    expect(reveal.startOf('Завтра до плюс шести, к вечеру дождь.', 2_000) === 22, 'from where the stream left it');
    expect(reveal.startOf('Завтра до плюс семи.', 2_000) === 15, `words that part in a word: back to its start: ${reveal.startOf('Завтра до плюс семи.', 2_000)}`);
    expect(reveal.startOf('Другой ответ совсем.', 2_000) === 0, 'other words: from the start');
    expect(reveal.startOf('Завтра до плюс шести, к вечеру дождь.', 60_000) === 0, 'too late: from the start');
    reveal.forgetShown();
});

check('the_talk_sticks_to_its_end_offers_a_way_down_and_types_only_what_came_while_open', () => {
    const chat = source('src/screens/chat.tsx');
    const talk = chat.slice(chat.indexOf('export function Conversation('), chat.indexOf('function EmptyChat('));
    expect(talk.includes("behavior: glide && !reducedMotion() ? 'smooth' : 'auto'"), 'a glide to the end, a jump with less motion');
    expect(talk.includes('toEnd(false)') && talk.includes('landed.current = true'), 'opening lands at the end at once');
    expect(/if \(pending\.length > sent\.current\) \{[^}]*toEnd\(true\)/.test(talk), "one's own message always goes to the end");
    expect(talk.includes('else if (grew) setNews(true)') && talk.includes('k-chat-down-dot'), 'read higher up: not pulled, the «↓» gets a dot');
    expect(talk.includes('openedWith.current = Math.max(0, ...next.lines.map((line) => line.id))'), 'the lines the chat opened with are known');
    expect(chat.includes("reveal={fresh ? 'new' : undefined}") && chat.includes('reveal="stream"'), 'new answers and the stream are typed');
    const view = source('src/chat/markdown-view.tsx');
    expect(view.includes('!reducedMotion()') && view.includes('parseMarkdown(shown, partly)'), 'less motion shows at once; the shown part is read as live');
    const css = source('src/kit/areas/chat.css');
    expect(css.includes('.k-chat-msg.is-fresh') && css.includes('k-chat-fade-in'), 'cards fade in, not typed');
    for (const lang of ['ru', 'en']) expect(source(`src/i18n/locales/${lang}/chat.ts`).includes('toEndNew:'), `${lang} names the «↓»`);
});

// 19.12, the owner: a direct answer's paragraphs, lists and code reached the chat as one line. The phrases carry the
// model's text they were cut from (`written`), joined as they are; an older gateway's phrases join with a space.
check('a_streamed_answer_joins_its_written_pieces_as_they_are_and_keeps_its_markdown', () => {
    const pieces: Array<[string, string]> = [
        ['Суббота, 19 декабря', '**Суббота, 19 декабря**'],
        ['Погода: +33.', '\n\n- Погода: +33.'],
        ['Ужин в 19:00.', '\n- Ужин в **19:00**.'],
        ['Спокойного дня!', '\n\nСпокойного дня!'],
    ];
    const answer = pieces.reduce((text, [spoken, written]) => withPhrase(text, spoken, written), '');
    expect(answer === '**Суббота, 19 декабря**\n\n- Погода: +33.\n- Ужин в **19:00**.\n\nСпокойного дня!', `as written: ${JSON.stringify(answer)}`);
    const blocks = parseMarkdown(answer);
    expect(blocks.map((block) => block.t).join(' ') === 'p list p', `drawn: ${blocks.map((block) => block.t).join(' ')}`);
    const older = pieces.reduce((text, [spoken]) => withPhrase(text, spoken), '');
    expect(older === 'Суббота, 19 декабря Погода: +33. Ужин в 19:00. Спокойного дня!', `an older gateway: ${older}`);
    expect(withPhrase('Готово.', 'Ещё?') === 'Готово. Ещё?' && withPhrase('Абзац.\n', 'Ещё?') === 'Абзац.\nЕщё?', 'a phrase without its text joins with a space, unless one is there');
    expect(doneAnswer(answer, 'spoken words', answer) === answer, 'done: as written');
    expect(doneAnswer(older, 'spoken words') === 'spoken words', 'an older gateway: the said words, as before');
    expect(doneAnswer('what came', '', undefined) === 'what came', 'nothing said: what came stays');
    const send = source('src/chat/send.ts');
    expect(send.includes('withPhrase(item.answer, event.text, event.written)') && send.includes('doneAnswer(item.answer, event.said, event.written)'), 'the chat joins by them');
    expect(source('src/voice/speak.ts').includes('answer.phrases.push({ text: event.text, '), 'the voice still says the cleaned text');
});

// 23.12: an app reads somebody's message aloud (docs/plugins/AUTHORING.md, «Личные слова»). The strip shows one line in
// place of all of it, and the voice is asked for with the mark, so no cloud gets words kept from it.
check('private_words_are_said_and_the_strip_has_their_line', () => {
    const said = [{ text: 'Читаю.' }, { text: 'Анна: пароль семь.', private: true }, { text: 'Это всё.', private: true }, { text: 'Виджет ставить?' }];
    expect(shownOf(said, 'Личное.') === 'Читаю. Личное. Виджет ставить?', `shown: ${shownOf(said, 'Личное.')}`);
    expect(shownOf(said) === 'Читаю. Виджет ставить?', 'without a line they are not shown either');
    expect(shownOf([{ text: 'Сейчас' }, { text: 'пять.' }]) === 'Сейчас пять.', 'an ordinary answer as before');
    const speak = source('src/voice/speak.ts');
    expect(!speak.includes('phrases.map((phrase) => phrase.text).join') || speak.split('phrases.map((phrase) => phrase.text).join').length === 2, 'the words join once, to hear a question in them');
    expect(speak.split('shownOf(answer.phrases, answer.private?.instead)').length === 3, 'both places of the strip show the line');
    expect(speak.includes('talkSpeech(phrase.text, answer.abort.signal, undefined, phrase.private)'), 'the voice is asked for with the mark');
});

// 19.12, the owner's variant В: on a screen the voice says the answer's first part, the details are only shown. The
// stream sends them as `details`; the chat shows them, the voice never gets them; the line carries `voice` apart.
check('an_answers_details_are_shown_in_the_chat_and_never_said', () => {
    let answer = withPhrase('', 'Нашла три рейса.', 'Нашла три рейса.');
    answer = withPhrase(answer, '', '\n\n- **Вт**, 8:10');
    answer = withPhrase(answer, 'Подробности в чате.', '');
    expect(answer === 'Нашла три рейса.\n\n- **Вт**, 8:10', `shown: ${JSON.stringify(answer)}`);
    expect(source('src/chat/send.ts').includes("event.type === 'details'"), 'the chat takes the details');
    const speak = source('src/voice/speak.ts');
    expect(!speak.includes("'details'") && speak.includes("event.type === 'phrase'"), 'the voice says phrases only');
    const api = source('src/api.ts');
    expect(api.includes("{ type: 'details'; written: string }") && /first part is said\. Old lines[^]*?\n\s+voice\?: string;/.test(api), 'the event and the line\'s voice are typed');
});

// 19.12, the owner: text in ``` fences is shown as it is, in a frame, and can be copied.
check('fenced_text_is_one_block_as_written_with_a_copy_button_even_on_one_line', () => {
    const one = (text: string, live = false) => {
        const blocks = parseMarkdown(text, live);
        expect(blocks.length === 1 && blocks[0].t === 'code', `${JSON.stringify(text)} → ${JSON.stringify(blocks)}`);
        return blocks[0] as Extract<Block, { t: 'code' }>;
    };
    expect(one('```npm run dev```').text === 'npm run dev', 'a block on one line');
    expect(one('```\n**не жирный**\n  отступ\n```').text === '**не жирный**\n  отступ', 'marks and indents stay as written');
    const lang = one('```ts\nconst a = 1;\n```');
    expect(lang.lang === 'ts' && lang.text === 'const a = 1;', 'a language word');
    expect(one('```npm run de', true).text === 'npm run de', 'a one-line block while it streams is code already');
    expect(parseInline('see ```x``` here')[1]?.t === 'code', 'fences inside a sentence are code in the line');
    const view = source('src/chat/markdown-view.tsx');
    expect(view.includes('navigator.clipboard.writeText(text)') && view.includes('class="k-md-copy"') && view.includes('selection.addRange(range)'), 'a copy button, and the text selected where the clipboard is closed');
    for (const lang of ['ru', 'en']) expect(source(`src/i18n/locales/${lang}/chat.ts`).includes('copyCode:'), `${lang} names the copy button`);
});

check('the_chat_draws_answers_with_markdown_and_the_person_s_words_as_typed', () => {
    const chat = source('src/screens/chat.tsx');
    expect(chat.includes("{words && <Words text={words} reveal={fresh ? 'new' : undefined} />}"), "an answer's words are drawn with Markdown");
    expect(chat.includes("<Words text={item.answer} live={going && !item.doing} reveal=\"stream\" />"), 'a streaming answer is live');
    const person = chat.slice(chat.indexOf('function Person('), chat.indexOf('function CharMsg('));
    expect(person.length > 0 && !person.includes('<Words'), "the person's words stay as typed");
    const view = source('src/chat/markdown-view.tsx');
    expect(!view.includes('dangerouslySetInnerHTML') && !view.includes('innerHTML'), 'no HTML from an answer');
    expect(view.includes('target="_blank" rel="noopener noreferrer"'), 'links open apart');
});

let failed = 0;
// The assistant's name in every language (brand/DIVI.md, owner 19.12): «ДиВи» in Russian, «ДіВі» in Ukrainian,
// «Deevi» everywhere else; never «DiVi» or «Divi» in what people read. Keys like `groupDivi` are left alone.
check('the assistant is ДиВи, ДіВі or Deevi in every language, never DiVi', () => {
    const wrong = /(?<![A-Za-z_])(DiVi|Divi)(?![A-Za-z_])/;
    const ukWrong = /(?<![A-Za-z_А-Яа-яІіЇїЄєҐґ])(Діві|DiVi|Divi|Deevi)(?![A-Za-z_А-Яа-яІіЇїЄєҐґ])/;
    const folder = join(ROOT, 'src', 'i18n', 'locales');
    for (const lang of readdirSync(folder)) {
        if (lang === 'ru' || !/^[a-z]{2}$/.test(lang)) continue;
        for (const file of sources(join(folder, lang))) {
            const text = readFileSync(file, 'utf8');
            const bad = lang === 'uk' ? ukWrong.exec(text) : wrong.exec(text);
            expect(!bad, `${relative(ROOT, file)} writes «${bad?.[1]}»`);
        }
    }
});

// The voice list's internet voices (onb/hearing-voice.tsx): the one speaking first, four at most, no repeats.
check('the voice list shows the speaking internet voice first, four at most', () => {
    const all = ['alloy', 'ash', 'coral', 'marin', 'cedar', 'sage'];
    expect(cloudVoicesShown(all).join() === 'alloy,ash,coral,marin', 'four in the service order');
    expect(cloudVoicesShown(all, 'cedar').join() === 'cedar,alloy,ash,coral', 'the speaking one first');
});

// A character is offered by the languages it speaks, not by those its card is translated into (23.12: an English home
// was offered Russian characters). Here the interface is Russian.
check('a character is offered in the languages it speaks as itself', () => {
    const character = (rest: object) => ({ kind: 'character' as const, installed: null, ...rest });
    const here = (entry: Parameters<typeof offeredIn>[0]) => offeredIn(entry, 'ru', 'ru');
    expect(here(character({ languages: ['en', 'ru'], speaks: ['en', 'ru'] })), 'a kit in Russian');
    expect(!here(character({ languages: ['en', 'ru'], speaks: ['en'] })), 'only its card is in Russian');
    expect(!here(character({ languages: ['en', 'ru'] })), 'an older gateway: the first language is its own');
    expect(here(character({ languages: ['ru', 'en'] })) && here(character({})), 'a Russian one');
    expect(here(character({ languages: ['en'], installed: '1.0.0' })), 'installed here already');
    expect(here({ kind: 'app', languages: ['en'], installed: null }), 'an app is offered to everyone');
    for (const file of ['src/magicplace/widget.tsx', 'src/magicplace/section.tsx', 'src/screens/characters.tsx', 'src/screens/onb/character.tsx']) {
        expect(source(file).includes('speaksHere'), `${file} offers characters by it`);
    }
});

// Fourteen languages looked like four on a character's page (24.12): past four it names two and says how many are left.
check('a character’s page tells of all its languages, the interface’s first', () => {
    const line = (codes: string[], language: string): string => {
        const { named, more } = namedLanguages(codes, language);
        return `${named.join(' ')} +${more}`;
    };
    const all = ['ru', 'en', 'bn', 'de', 'es', 'fr', 'hi', 'id', 'pt', 'tl', 'tr', 'uk', 'ur', 'vi'];
    expect(line(all, 'ru') === 'ru en +12' && line(all, 'de') === 'de en +12' && line(all, 'en') === 'en ru +12', 'two of many');
    expect(line(['ru', 'en', 'de', 'fr'], 'fr') === 'fr en ru de +0', 'four are all named');
    expect(line(['ru'], 'en') === 'ru +0' && line([], 'en') === ' +0', 'one, and none');
});

// One word listens in a home (docs/plugins/AUTHORING.md, «Слово дома и слова персонажей»). A character's own comes in its
// package and the home's word app hears it; before 0.44.0 it was an app apart.
check('a character is called by its own word, by an app apart, or by the home’s', () => {
    type Entry = Parameters<typeof calledBy>[1][number];
    const pkg = (id: string, rest: object): Entry => ({ id, title: id, version: '1.0.0', state: 'available', installed: null, ...rest }) as Entry;
    const app = (id: string, title: string, rest: object = {}): Entry => pkg(id, { title, kind: 'app', permissions: ['call:system/mic', 'call:system/activator'], ...rest });
    const home = app('word', 'Эй ДиВи', { word: 'Эй ДиВи', characterWords: true });
    const [jarvis, plain] = [pkg('jarvis', { kind: 'character', word: 'Джарвис' }), pkg('cat', { kind: 'character' })];
    const said = (entry: Entry | null, all: Entry[], atSpeaker = false): string => {
        const by = calledBy(entry, all, atSpeaker);
        return by ? [by.word, by.app.id, by.id, by.whose].join() : 'none';
    };
    expect(said(jarvis, [home, jarvis], true) === 'Джарвис,word,jarvis,own', 'its own, by the character’s switch');
    expect(said(plain, [home, plain]) === 'Эй ДиВи,word,word,home' && said(null, [home]) === 'Эй ДиВи,word,word,home', 'without one, by the home’s');
    expect(said(plain, [home, plain], true) === 'none', 'a speaker hears «Алиса» by itself');
    const former = app('former', 'Слово «Джарвис» (демо)');
    expect(said(pkg('old', { kind: 'character', companions: [{ id: 'former' }] }), [home, former]) === 'Джарвис,former,former,apart', 'a pair, as before');
    expect(said(jarvis, [home, former, jarvis]) === 'Джарвис,word,jarvis,own', 'an app apart that is not here is not needed');
    expect(said(jarvis, [home, { ...former, installed: '0.2.0', state: 'installed' }, jarvis]) === 'Джарвис,former,former,apart', 'one that stands hears it');
    expect(said(jarvis, [jarvis]) === 'none', 'nothing here hears words');
    expect(said(plain, [app('other', 'Hey', { word: 'Hey', characterWords: true }), { ...home, installed: '1.0.0' }]).startsWith('Эй ДиВи'), 'the app that stands goes first');
});

// A module that imports a name `panel-sdk.js` does not give does not load at all, and its app is gone from the panel: the
// neon snake was (21.12). The frame's SDK, the module's names and the authors' types hold the same names.
check('every_name_of_the_apps_sdk_is_given_by_name_and_typed', () => {
    const read = (path: string): string => readFileSync(join(ROOT, path), 'utf8');
    const object = /export const sdk = \{([\s\S]*?)\n\};/.exec(read('src/frame/sdk.tsx'))?.[1] ?? '';
    const names = [...object.matchAll(/^ {4}(\w+)(?::|,)/gm)].map((found) => found[1]);
    const given = new Set([...read('public/sdk/panel-sdk.js').matchAll(/^export const \{([^}]*)\} = sdk;/gm)].flatMap((found) => found[1].split(',').map((name) => name.trim())));
    const typed = new Set([...read('../docs/plugins/panel-sdk.d.ts').matchAll(/export (?:function|const) (\w+)/g)].map((found) => found[1]));
    expect(names.includes('definePlugin') && names.includes('useTileBox'), `the names were read: ${names.join()}`);
    expect(names.filter((name) => !given.has(name)).join() === '', `not given by name: ${names.filter((name) => !given.has(name)).join()}`);
    expect([...given].filter((name) => !names.includes(name)).join() === '', `given, but not in the SDK: ${[...given].filter((name) => !names.includes(name)).join()}`);
    expect(names.filter((name) => !typed.has(name)).join() === '', `not typed for authors: ${names.filter((name) => !typed.has(name)).join()}`);
});

// The number on an app's row (docs/plans/app-places.md, «A count on the row») changes many times a day. Among what tells
// one state of an app from another it would load the app anew, and lose what stood open in its page.
check('a new number or picture of an app draws its row anew and loads no app', () => {
    const read = (path: string): string => readFileSync(join(ROOT, path), 'utf8');
    const signature = /const signature = JSON\.stringify\(\[(.*?)\]\);/.exec(read('src/plugins/loader.ts'))?.[1] ?? '';
    expect(signature.includes('part.module') && signature.includes('part.menu'), `the signature was read: ${signature}`);
    expect(!/part\.(badge|picture)/.test(signature), `a mark of the row is in the signature: ${signature}`);
    const news = read('src/app.tsx').split('\n').filter((line) => line.includes("'packages.data'"));
    expect(news.length === 1 && news[0].includes("change === 'badge') void syncMarks()"), `the list is read again for a count alone: ${news.join(' ')}`);
});

// «Первая фраза»: the spinner stands on the step under way, from the key to the last word (onb/trip.ts).
check('the first phrase shows a spinner on the step that goes on', () => {
    const step = (phase: RequestStep['phase'], ms?: number): RequestStep => ({ phase, at: 0, ms });
    const trip = (steps: RequestStep[], text?: string, answer?: string, status: RequestView['status'] = 'active') => ({ status, steps, text, answer });
    expect(pendingOf(null, true) === 'listen', 'the key held: listening');
    expect(pendingOf(trip([], undefined, undefined, 'answered'), true) === 'listen', 'a new talk over the last answer');
    expect(pendingOf(trip([step('recognize')]), false) === 'heard', 'recognizing');
    expect(pendingOf(trip([step('recognize', 300)], 'привет'), false) === 'thought', 'thinking');
    expect(pendingOf(trip([step('recognize', 300), step('think', 900)], 'привет', 'Привет!'), false) === 'said', 'voicing');
    expect(pendingOf(trip([step('recognize', 300), step('think', 900), step('speak', 400)], 'привет', 'Привет!'), false) === null, 'all done');
    expect(pendingOf(trip([], 'привет', 'Привет!', 'answered'), false) === null, 'answered');
});

// The live line (docs/plans/phone-tasks/README.md, section 5a): the panel says every kind, and its time only once it is long.
check('the_live_line_says_every_kind_and_counts_only_what_takes_long', () => {
    const said = (doing: Parameters<typeof wordOfDoing>[0], passed = 0): string => {
        const { word, of } = wordOfDoing(doing, passed);
        return of ? `${word}:${of}` : word;
    };
    expect(said({ kind: 'fetch', site: 'thomann.example' }) === 'fetch:thomann.example' && said({ kind: 'fetch' }) === 'page', 'a page with a site and without');
    expect(said({ kind: 'connection', name: 'Calendar' }) === 'connection:Calendar' && said({ kind: 'connection' }) === 'other', 'a connection with a name and without');
    for (const kind of ['think', 'search', 'read', 'edit', 'execute', 'plan', 'write'] as const) expect(said({ kind }, LONG_MS) === kind, `${kind} has its own word`);
    expect(said(undefined) === 'other' && said({ kind: 'other' }, LONG_MS - 1) === 'other', 'a plain word at first');
    expect(said(undefined, LONG_MS) === 'long' && said({ kind: 'dance' } as never, LONG_MS) === 'long', 'and that it needs time later');
    expect(said(doingOfTool({ name: 'Weather' })) === 'connection:Weather' && said(doingOfTool({})) === 'other', 'an older hub tells a tool alone');
    expect(nextMove(0) === 20_000 && nextMove(19_990) === 10 && nextMove(20_000) === 1000 && nextMove(25_400) === 600, 'nothing, then seconds');
    expect(nextMove(60_000) === 60_000 && nextMove(150_000) === 30_000, 'then minutes');
});

// Marks (docs/plans/file-marks.md, section 1): the panel numbers a list as the hub will (`files::mark`, the same cases there).
check('marks_are_numbered_along_the_thing_and_gathered_on_nothing_of_the_panel_s_places', () => {
    const made = (key: string, place?: MarkPlace, more: Partial<Draft> = {}): Draft => ({ key, result: 'r-1', version: 1, title: '', look: 'film', words: key, at: 0, ...(place ? { place } : {}), ...more });
    const numbers = (drafts: Draft[], known?: number): string => numbered(drafts, known).map(({ n, draft }) => `${n}${draft.key}`).join(' ');
    expect(numbers([made('c', { at: 30 }), made('w'), made('a', { at: 2.5 }), made('b', { at: 2.51 })]) === '1a 2b 3c 4w', 'a film goes along its time, about all of it last');
    expect(numbers([made('b', { x: 0.1, y: 0.1, page: 2 }), made('a', { x: 0.9, y: 0.9, page: 1 }), made('c', { x: 0, y: 0, page: 2 })]) === '1a 2b 3c', 'pages go in order, spots as they were made');
    expect(numbers([made('c', { from: 'B10' }), made('b', { from: 'C2' }), made('a', { from: 'B2' })]) === '1a 2b 3c', 'cells go by rows as numbers');
    expect(numbers([made('x', undefined, { result: 'r-2' }), made('a', { at: 1 })]) === '1x 2a', 'things stand as they came');
    expect(numbers([made('a', { at: 1 }), made('q', undefined, { answer: 3 })], 5) === '3q 5a', 'an answer keeps the number of its question, a new one goes on');
    expect(cellName(0, 1) === 'A1' && cellName(26, 7) === 'AA7' && cellAt('AA7')?.column === 26 && cellAt('7') === null, 'cells have the letters of a sheet');
    expect(JSON.stringify(cellsPlace({ column: 2, row: 5 }, { column: 1, row: 4 })) === '{"from":"B4","to":"C5"}', 'cells pulled backwards are named from the upper left');
    expect(markClock(6.9) === '0:06' && markClock(3723) === '1:02:03', 'a time as people read it');
    expect(noRoom(Array.from({ length: 50 }, (_, at) => made(`${at}`)), 'x') === 'many' && noRoom([], 'x'.repeat(1001)) === 'long' && noRoom([made('a')], 'x', 'a') === null, 'the limits of the hub');
    const sent = (n: number, more: Partial<MarkOfResult>): MarkOfResult => ({ n, line: 7, result: 'r-1', version: 1, title: '', look: 'film', words: '', state: 'wait', ...more });
    const marks = [sent(1, {}), sent(2, { state: 'done', now: { version: 2, place: { at: 9 } } }), sent(3, { state: 'asks' })];
    expect(standing(marks, 1, null).map(({ n }) => n).join() === '1,3', 'one that is done is not drawn over the thing');
    const [became] = standing(marks, 2, keyOf(7, 2));
    expect(became?.n === 2 && isTime(became.place) && became.place.at === 9, 'looked at, it stands where it is now');
    // The module can be put anywhere: it knows no screens.
    const folder = join(ROOT, 'src/marks');
    const files = readdirSync(folder, { recursive: true }).map(String).filter((name) => /\.tsx?$/.test(name));
    for (const name of files) for (const [, from] of readFileSync(join(folder, name), 'utf8').matchAll(/from '(\.[^']+)'/g)) expect(!/\/(screens|chat|tasks|projects|results|talk|shell)\//.test(from), `marks/${name} imports ${from}`);
});

// docs/plans/phone-cards/README.md: the phones draw a card's sizes, the desk's cells and the skies by these files.
check('a_yes_said_aloud_is_to_the_newest_dangerous_question_in_sight', () => {
    const card = (id: string, q: string | null) =>
        ({ id, card: { buttons: [{ text: 'Разрешить', tap: 'answer', with: { answer: 'yes', ...(q ? { q } : {}) }, ...(q ? { read: true } : {}) }] } }) as unknown as ClientCardView;
    const [plain, first, second] = [card('a', null), card('b', 'q-b'), card('c', 'q-c')];
    expect(askedOf(plain.card) === null && askedOf(first.card) === 'q-b', 'only a button that has to be read names its question');
    const seen: Record<string, number> = { a: 900, b: 500, c: 800 };
    const at = (now: number, dotted: string[] = []) => askedAloud([plain, first, second], (id) => seen[id], (id) => dotted.includes(id), now)?.id ?? null;
    expect(at(1_000) === 'c', 'the newest one');
    expect(at(1_000, ['c']) === 'b', 'not the one the person folded');
    expect(at(1_000 + ASK_FOR_MS) === null, 'none that folded by itself');
    const [button] = cardButtons(first.card).buttons;
    expect(button.read === true && button.main && !cardButtons(plain.card).buttons[0].read, 'the button keeps that it has to be read');
});

check('a_character_is_drawn_by_the_home_s_word_and_the_size_of_its_place', () => {
    const file = (url: string): LookFile => ({ url });
    const idle: LookMood = { from: 'idle', color: null, still: file('still'), loop: file('loop'), big: file('big'), enter: null };
    const moods = Object.fromEntries(['idle', 'listen'].map((id) => [id, { ...idle }])) as CharacterLook['moods'];
    const look: CharacterLook = {
        rev: '1', character: { id: 'a:a', title: 'A', builtin: false }, draw: 'files', color: null, mark: null, portrait: null, glyph: null,
        face: { x: 0.45, y: 0.5, size: 0.8 }, stand: null, moods,
    };
    expect(fileFor(idle, 128, false)?.url === 'loop' && fileFor(idle, 200, false)?.url === 'big', 'a big place takes the big loop');
    expect(fileFor({ ...idle, big: null }, 200, false)?.url === 'loop', 'a hub on a speaker has none: the usual one is stretched');
    expect(fileFor(idle, 200, true)?.url === 'still' && fileFor({ ...idle, loop: null }, 56, false)?.url === 'still', 'the first frame where nothing moves');
    const near = placeFor(look, 20);
    expect(Math.abs(near.left + look.face!.x * near.side - 0.5) < 1e-9 && near.side === 1.25, 'the head stands in the middle of a small place');
    expect(placeFor(look, 64).side === 1 && placeFor({ ...look, face: null }, 20).side === 1, 'the whole figure');
    expect(moodOf(look, 'sad') === look.moods.idle, 'a mood the hub does not say');
    expect(hasMoods(look) && !hasMoods({ ...look, draw: 'deevi' }), 'the built-in one is drawn by his code');
    expect(!hasMoods({ ...look, moods: { ...moods, idle: { ...idle, from: 'portrait' } } }), 'one picture is no set');
});

check('the_phones_rules_of_cards_and_the_desk_are_the_panel_s', () => {
    // The public tree has no plans.
    if (!existsSync(PHONE_SAMPLES)) return;
    for (const [name, value] of Object.entries(phoneFiles())) {
        const kept = readFileSync(join(PHONE_SAMPLES, name), 'utf8');
        expect(kept === written(value), `${name} is not what the panel does now: node panel/scripts/phone-cards.ts`);
    }
});

for (const [name, run] of checks) {
    try {
        await run();
        console.log(`ok   ${name}`);
    } catch (error) {
        failed++;
        console.log(`FAIL ${name}: ${(error as Error).message}`);
    }
}
console.log(failed ? `${failed} of ${checks.length} failed` : `all ${checks.length} passed`);
process.exitCode = failed ? 1 : 0;
