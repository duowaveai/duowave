// The Markdown of an answer in the chat, read into a small tree (docs/plans/simpler-hub-checks.md, check 154). Models
// write their answers in Markdown, and the chat showed its marks as they are: «**Суббота, 19 декабря**», «1. …».
//
// A narrow reader of our own, not a package: the panel had none, and the chat needs only the common part — bold,
// italic, struck, headings, lists, tables, links, code, quotes, paragraphs and line breaks. It gives a tree, never HTML: the
// view (markdown-view.tsx) draws it as Preact elements, so every word reaches the page as text and a tag in an
// answer is shown, not run. A link is kept only for http, https and mailto addresses; anything else is its words.
//
// While an answer streams in (`live`), a mark that is not closed yet holds to the end of its paragraph, as it will
// once closed («**Суб» is bold already), and a half-written link shows its words; a finished answer keeps an
// unclosed mark as the character it is. No DOM here: scripts/panel-check.ts reads it with node.

export type Inline =
    | { t: 'text'; text: string }
    | { t: 'strong' | 'em' | 'del' | 'span'; children: Inline[] }
    // `of`: not written as code, but drawn as it: a tag of raw HTML, a file's path or name.
    | { t: 'code'; text: string; of?: 'tag' | 'path' }
    | { t: 'link'; href: string; children: Inline[] }
    | { t: 'br' };

export type Block =
    | { t: 'p'; inline: Inline[] }
    | { t: 'h'; level: number; inline: Inline[] }
    | { t: 'list'; ordered: boolean; start: number; items: Block[][] }
    | { t: 'quote'; blocks: Block[] }
    | { t: 'code'; lang: string; text: string }
    // `sides`: where each column's words stand, as its rule says; every row has as many cells as the head.
    | { t: 'table'; sides: Side[]; head: Inline[][]; rows: Inline[][][] }
    | { t: 'hr' };

export type Side = 'left' | 'center' | 'right';

/** The address a link may open, or null: only the web and mail, written whole. */
export function safeHref(raw: string): string | null {
    const href = raw.trim();
    if (!/^(https?:\/\/|mailto:)/i.test(href)) return null;
    try {
        const url = new URL(href);
        return ['http:', 'https:', 'mailto:'].includes(url.protocol) ? url.href : null;
    } catch {
        return null;
    }
}

// ─── Blocks ──────────────────────────────────────────────────

const FENCE = /^ {0,3}(`{3,}|~{3,})[ \t]*([\w+#.-]*)(.*)$/;
// A fenced block written on one line: «```npm run dev```».
const ONE_LINE_FENCE = /^ {0,3}(`{3,}|~{3,})(?!`)(.*?[^`~])\1[ \t]*$/;
const HEADING = /^ {0,3}(#{1,6})(?:\s+(.*?))?\s*#*\s*$/;
const RULE = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
const QUOTE = /^ {0,3}>\s?/;
// At most three digits: «2026. год» is not a list.
const ITEM = /^( *)([-*+]|\d{1,3}[.)])(\s+|$)(.*)$/;

// The rule under a table's head: «|---|:---:|».
const TABLE_RULE = /^ {0,3}\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)*\|?\s*$/;

const blank = (line: string) => line.trim() === '';
const indentOf = (line: string) => line.length - line.trimStart().length;
/** A line that starts a block of its own and so ends a paragraph. */
const starts = (line: string) => FENCE.test(line) || HEADING.test(line) || RULE.test(line) || QUOTE.test(line) || ITEM.test(line);

/** The answer's text as blocks. */
export function parseMarkdown(text: string, live = false): Block[] {
    return blocksOf(text.replace(/\r\n?/g, '\n').split('\n'), live);
}

function blocksOf(lines: string[], live: boolean): Block[] {
    const out: Block[] = [];
    let i = 0;
    while (i < lines.length) {
        const line = lines[i];
        if (blank(line)) {
            i++;
            continue;
        }
        const inOne = ONE_LINE_FENCE.exec(line);
        if (inOne) {
            out.push({ t: 'code', lang: '', text: inOne[2].trim() });
            i++;
            continue;
        }
        const fence = FENCE.exec(line);
        if (fence) {
            // Code to its closing fence; one not closed yet runs to the end, so a streaming block is code already.
            // Words after the fence on its line are no language («```npm run dev» while it streams): they are code.
            const mark = fence[1];
            const tail = fence[3].trim();
            const lang = tail ? '' : fence[2];
            const body: string[] = tail ? [`${fence[2]}${fence[3]}`.trim()] : [];
            i++;
            while (i < lines.length && !new RegExp(`^ {0,3}${mark[0]}{${mark.length},}\\s*$`).test(lines[i])) body.push(lines[i++]);
            i++;
            out.push({ t: 'code', lang, text: body.join('\n') });
            continue;
        }
        if (RULE.test(line)) {
            out.push({ t: 'hr' });
            i++;
            continue;
        }
        const heading = HEADING.exec(line);
        if (heading) {
            out.push({ t: 'h', level: heading[1].length, inline: parseInline(heading[2] ?? '', live) });
            i++;
            continue;
        }
        if (QUOTE.test(line)) {
            // The quote's lines lose their «>»; a line without one goes on the quote's paragraph.
            const body: string[] = [];
            while (i < lines.length && !blank(lines[i]) && (QUOTE.test(lines[i]) || !starts(lines[i]))) body.push(lines[i++].replace(QUOTE, ''));
            out.push({ t: 'quote', blocks: blocksOf(body, live) });
            continue;
        }
        if (ITEM.test(line)) {
            i = listAt(lines, i, live, out);
            continue;
        }
        if (heads(lines, i, live)) {
            i = tableAt(lines, i, live, out);
            continue;
        }
        const body: string[] = [];
        while (i < lines.length && !blank(lines[i]) && (body.length === 0 || !(starts(lines[i]) || heads(lines, i, live)))) body.push(lines[i++].trim());
        out.push({ t: 'p', inline: parseInline(body.join('\n'), live) });
    }
    return out;
}

/** A list from line `at`: its items, each its own blocks (a list inside is a deeper indent). Returns the next line. */
function listAt(lines: string[], at: number, live: boolean, out: Block[]): number {
    const first = ITEM.exec(lines[at])!;
    const base = first[1].length;
    const ordered = /\d/.test(first[2]);
    const kind = (marker: string) => (ordered ? marker.slice(-1) : marker);
    const items: Block[][] = [];
    let i = at;
    while (i < lines.length) {
        const item = ITEM.exec(lines[i]);
        if (!item || item[1].length !== base || /\d/.test(item[2]) !== ordered || kind(item[2]) !== kind(first[2])) break;
        const inset = base + item[2].length + Math.max(1, Math.min(item[3].length, 4));
        const body = [item[4]];
        i++;
        while (i < lines.length) {
            const line = lines[i];
            if (blank(line)) {
                // A blank line goes on the item only when the item goes on after it, indented.
                let next = i + 1;
                while (next < lines.length && blank(lines[next])) next++;
                if (next < lines.length && indentOf(lines[next]) > base) {
                    body.push('');
                    i++;
                    continue;
                }
                break;
            }
            if (indentOf(line) > base) body.push(line.slice(Math.min(indentOf(line), inset)));
            else if (!starts(line)) body.push(line.trim());
            else break;
            i++;
        }
        items.push(blocksOf(body, live));
        // Blank lines between items keep one list.
        let next = i;
        while (next < lines.length && blank(lines[next])) next++;
        const again = next < lines.length ? ITEM.exec(lines[next]) : null;
        if (again && again[1].length === base) i = next;
        else break;
    }
    out.push({ t: 'list', ordered, start: ordered ? parseInt(first[2], 10) : 1, items });
    return i;
}

/** The cells of a table's line, without the bars at its ends; «\\|» is a bar of the words. */
function cellsOf(line: string): string[] {
    const cells = [''];
    const row = line.trim();
    for (let i = 0; i < row.length; i++) {
        if (row[i] === '|') cells.push('');
        else if (row[i] === '\\' && row[i + 1] === '|') cells[cells.length - 1] += row[++i];
        else cells[cells.length - 1] += row[i];
    }
    if (row.startsWith('|')) cells.shift();
    if (cells.length > 1 && blank(cells[cells.length - 1])) cells.pop();
    return cells.map((cell) => cell.trim());
}

/** Whether a table begins at this line: a rule of as many columns stands under it, or is still to come in a stream. */
function heads(lines: string[], at: number, live: boolean): boolean {
    if (!lines[at].includes('|')) return false;
    const rule = lines[at + 1];
    if (live && lines[at].trim().startsWith('|') && (rule === undefined || (at + 2 === lines.length && /^[\s|:-]*$/.test(rule)))) return true;
    return rule !== undefined && TABLE_RULE.test(rule) && cellsOf(rule).length === cellsOf(lines[at]).length;
}

/** A table from its head's line `at` to the first line that is none of its own. Returns that line. */
function tableAt(lines: string[], at: number, live: boolean, out: Block[]): number {
    const head = cellsOf(lines[at]);
    const rule = cellsOf(lines[at + 1] ?? '');
    const sides = head.map((_, n): Side => (/^:-+:$/.test(rule[n] ?? '') ? 'center' : /-:$/.test(rule[n] ?? '') ? 'right' : 'left'));
    const read = (cells: string[]) => head.map((_, n) => parseInline(cells[n] ?? '', live));
    const rows: Inline[][][] = [];
    let i = at + 2;
    while (i < lines.length && !blank(lines[i]) && !starts(lines[i])) rows.push(read(cellsOf(lines[i++])));
    out.push({ t: 'table', sides, head: read(head), rows });
    return i;
}

// ─── Inside a line ───────────────────────────────────────────

const PUNCT = /[!-/:-@[-`{-~]/;
const WORD = /[\p{L}\p{N}]/u;
// A bare address in the words (trimAddress takes off the sentence's stop after it).
const BARE = /^(?:https?:\/\/|mailto:)[^\s<>]+/i;
// A tag of raw HTML: «<b>», «</b>», «<br/>», «<div class="x">». «a < b», «<3» and arrows are not tags.
const TAG = /^<\/?[A-Za-z][A-Za-z0-9-]*(?:\s+[A-Za-z_:][\w:.-]*(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*\s*\/?>/;
// Where a path or a file's name may start: the line's start, a space, an opening bracket or quote.
const BEFORE_PATH = /[\s(\[«"'“„]/;
// A run that may be a path or a name; the sentence's stop after it is taken off.
const PATHLIKE = /^[^\s<>()\[\]«»"'`*]+/;
const SEGMENT = '[\\p{L}\\p{N}._+@-]+';
const UNIX_PATH = new RegExp(`^(?:~|\\.{1,2})?(?:/${SEGMENT})+/?$`, 'u');
const WINDOWS_PATH = /^[A-Za-z]:\\(?:[^\s\\]+\\?)*$/;
// Only a known file kind makes a name: «example.com», «0.39.0», «конец.Начало» and «19.12.2026» are not files.
const FILE_KINDS =
    'txt|md|markdown|json|jsonl|yaml|yml|toml|ini|cfg|conf|env|lock|log|csv|tsv|xml|html|htm|css|scss|' +
    'js|mjs|cjs|jsx|ts|tsx|rs|py|rb|go|java|kt|swift|c|h|cc|cpp|hpp|cs|php|lua|sh|zsh|bash|ps1|bat|sql|' +
    'sqlite|sqlite3|db|wasm|pdf|doc|docx|xls|xlsx|ppt|pptx|png|jpg|jpeg|gif|svg|webp|ico|mp3|wav|ogg|' +
    'flac|m4a|mp4|mov|webm|zip|tar|gz|tgz|bz2|xz|7z|dmg|pkg|exe|dll|so|dylib|plist|ipynb';
const FILE_NAME = new RegExp(`^[\\p{L}\\p{N}_-][\\p{L}\\p{N}._-]*\\.(?:${FILE_KINDS})$`, 'iu');

/** A path or a file's name at the start of `text`, without the stop after it; null when it is neither. */
export function pathAt(text: string): string | null {
    const run = PATHLIKE.exec(text);
    if (!run) return null;
    const word = run[0].replace(/[.,;:!?]+$/, '');
    if (!word) return null;
    if (WINDOWS_PATH.test(word)) return word;
    if (UNIX_PATH.test(word)) {
        // «/12/2026» is no path; one from the root has two parts at least (a «/start» is a command, not a folder).
        if (word.startsWith('/') && (word.split('/').filter(Boolean).length < 2 || !/\p{L}/u.test(word))) return null;
        return word;
    }
    if (FILE_NAME.test(word)) {
        // «Next.js», «Node.js»: a product's name, not a file.
        if (/^\p{Lu}[^.]*\.js$/u.test(word)) return null;
        return word;
    }
    return null;
}

/** One line's marks (the newlines of a paragraph are breaks). `inLink`: a link's words, where a path stays words. */
export function parseInline(text: string, live = false, inLink = false): Inline[] {
    const out: Inline[] = [];
    let plain = '';
    const push = (node: Inline) => {
        if (plain) out.push({ t: 'text', text: plain });
        plain = '';
        out.push(node);
    };
    let i = 0;
    while (i < text.length) {
        const c = text[i];
        if (c === '\\' && i + 1 < text.length && PUNCT.test(text[i + 1])) {
            plain += text[i + 1];
            i += 2;
            continue;
        }
        if (c === '\n') {
            push({ t: 'br' });
            i++;
            continue;
        }
        if (c === '`') {
            const run = /^`+/.exec(text.slice(i))![0];
            const end = text.indexOf(run, i + run.length);
            if (end >= 0 && text[end + run.length] !== '`') {
                push({ t: 'code', text: text.slice(i + run.length, end).replace(/\n/g, ' ') });
                i = end + run.length;
                continue;
            }
            if (live && !text.slice(i + run.length).includes('`')) {
                push({ t: 'code', text: text.slice(i + run.length).replace(/\n/g, ' ') });
                i = text.length;
                continue;
            }
            plain += run;
            i += run.length;
            continue;
        }
        if (c === '[') {
            const link = linkAt(text, i, live);
            if (link) {
                push(link.node);
                i = link.end;
                continue;
            }
        }
        if (c === '<') {
            const auto = /^<((?:https?:\/\/|mailto:)[^\s<>]+)>/i.exec(text.slice(i));
            const href = auto && safeHref(auto[1]);
            if (auto && href) {
                push({ t: 'link', href, children: [{ t: 'text', text: auto[1] }] });
                i += auto[0].length;
                continue;
            }
            // Raw HTML is never drawn: a tag is shown as itself, in the look of code.
            const tag = TAG.exec(text.slice(i));
            if (tag) {
                push({ t: 'code', text: tag[0], of: 'tag' });
                i += tag[0].length;
                continue;
            }
        }
        if ((c === 'h' || c === 'H' || c === 'm' || c === 'M') && (i === 0 || !WORD.test(text[i - 1]))) {
            const bare = BARE.exec(text.slice(i));
            if (bare) {
                const address = trimAddress(bare[0]);
                const href = safeHref(address);
                if (href) {
                    push({ t: 'link', href, children: [{ t: 'text', text: address }] });
                    i += address.length;
                    continue;
                }
            }
        }
        if (!inLink && (i === 0 || BEFORE_PATH.test(text[i - 1]))) {
            const path = pathAt(text.slice(i));
            if (path) {
                push({ t: 'code', text: path, of: 'path' });
                i += path.length;
                continue;
            }
        }
        if (c === '*' || c === '_' || c === '~') {
            const mark = emphasisAt(text, i, live, inLink);
            if (mark) {
                push(mark.node);
                i = mark.end;
                continue;
            }
            // A run that opens nothing stays as it is, whole: «**» is not an «*» and then another.
            const run = new RegExp(`^\\${c}+`).exec(text.slice(i))![0];
            plain += run;
            i += run.length;
            continue;
        }
        plain += c;
        i++;
    }
    if (plain) out.push({ t: 'text', text: plain });
    return out;
}

/** `[words](address)` at `at`; an address that may not open leaves the words. */
function linkAt(text: string, at: number, live: boolean): { node: Inline; end: number } | null {
    let depth = 0;
    let close = -1;
    for (let j = at; j < text.length; j++) {
        if (text[j] === '\\') j++;
        else if (text[j] === '[') depth++;
        else if (text[j] === ']' && --depth === 0) {
            close = j;
            break;
        }
    }
    if (close < 0 || text[close + 1] !== '(') return null;
    const words = text.slice(at + 1, close);
    const rest = text.slice(close + 2);
    const target = /^\s*<?([^\s<>()]*(?:\([^\s<>()]*\)[^\s<>()]*)*)>?(?:\s+(?:"[^"]*"|'[^']*'))?\s*\)/.exec(rest);
    // Half a link while it streams: its words, the address still coming.
    if (!target) return live && !rest.includes(')') ? { node: { t: 'span', children: parseInline(words, live, true) }, end: text.length } : null;
    const href = safeHref(target[1]);
    const children = parseInline(words, live, true);
    return { node: href ? { t: 'link', href, children } : { t: 'span', children }, end: close + 2 + target[0].length };
}

/** A bare address without the stop or quote after it; a closing bracket stays when the address opened one. */
function trimAddress(address: string): string {
    const count = (text: string, ch: string) => text.split(ch).length - 1;
    while (/[.,;:!?'"»)\]*_~]$/.test(address)) {
        if (address.endsWith(')') && count(address, '(') >= count(address, ')')) break;
        address = address.slice(0, -1);
    }
    return address;
}

/** `**strong**`, `__strong__`, `*em*`, `_em_`, `~~struck~~` at `at`, or null when it opens nothing. */
function emphasisAt(text: string, at: number, live: boolean, inLink: boolean): { node: Inline; end: number } | null {
    const c = text[at];
    const run = new RegExp(`^\\${c}+`).exec(text.slice(at))![0].length;
    if (c === '~' && run !== 2) return null;
    const size = c === '~' ? 2 : run >= 3 ? 3 : run;
    const after = text[at + size];
    // An opener stands before a word, not before a space; «_» also not inside a word (snake_case).
    if (after === undefined || /\s/.test(after)) return null;
    if (c === '_' && at > 0 && WORD.test(text[at - 1])) return null;
    // «2*3*4» is a sum, not italics: a star right after a digit opens nothing.
    if (c === '*' && at > 0 && /\p{N}/u.test(text[at - 1])) return null;
    const closer = c.repeat(size);
    for (let j = at + size; j < text.length; j++) {
        if (text[j] === '\\') {
            j++;
            continue;
        }
        if (text[j] === '`') {
            // A mark inside code is code's.
            const tick = /^`+/.exec(text.slice(j))![0];
            const end = text.indexOf(tick, j + tick.length);
            if (end > 0) j = end + tick.length - 1;
            continue;
        }
        if (!text.startsWith(closer, j)) continue;
        const own = new RegExp(`^\\${c}+`).exec(text.slice(j))![0].length;
        // For a single «*», a «**» inside is another mark: step over it.
        if (size === 1 && own === 2) {
            j += 1;
            continue;
        }
        if (/\s/.test(text[j - 1]) || j === at + size) {
            j += own - 1;
            continue;
        }
        if ((c === '_' && j + own < text.length && WORD.test(text[j + own])) || (c === '*' && /\p{N}/u.test(text[j + own] ?? ''))) {
            j += own - 1;
            continue;
        }
        return { node: wrap(c, size, parseInline(text.slice(at + size, j), live, inLink)), end: j + size };
    }
    // Not closed: while the answer streams, the mark holds to the end of the paragraph.
    if (live) return { node: wrap(c, size, parseInline(text.slice(at + size), live, inLink)), end: text.length };
    return null;
}

function wrap(c: string, size: number, children: Inline[]): Inline {
    if (c === '~') return { t: 'del', children };
    if (size === 3) return { t: 'strong', children: [{ t: 'em', children }] };
    return { t: size === 2 ? 'strong' : 'em', children };
}

/** The plain words of a line, without its marks. */
export const wordsIn = (nodes: Inline[]): string =>
    nodes.map((node) => (node.t === 'text' || node.t === 'code' ? node.text : node.t === 'br' ? '\n' : wordsIn(node.children))).join('');

/** A table's cell with one amount in it («118 €», «2 h 30 min»): it is read whole, so it never breaks in two lines. */
export function isAmount(cell: Inline[]): boolean {
    const words = wordsIn(cell).trim();
    return words.length <= 14 && /\d/.test(words);
}

/** The plain words of a tree: what an answer says, without its marks. */
export function plainOf(blocks: Block[]): string {
    return blocks
        .map((block) => {
            if (block.t === 'p' || block.t === 'h') return wordsIn(block.inline);
            if (block.t === 'code') return block.text;
            if (block.t === 'quote') return plainOf(block.blocks);
            if (block.t === 'list') return block.items.map((item) => plainOf(item)).join('\n');
            return '';
        })
        .join('\n');
}
