// The words of an app as its page lays them out (docs/plans/app-windows.md): the first sentence of a description stands
// under the name, the rest below; a phrase of a manifest as people say it. Pure: tested by text.test.ts.

/** So long the line under the name may be: two lines of the head on a computer. */
const LINE = 120;

/** A full stop, a question or an exclamation that ends a sentence, not a dot inside «2.0» or «т. д.». Urdu opens a
 * quotation with «”». */
const END = /[.!?…।。۔؟](?=\s+[\p{Lu}\p{Lo}«"“”¿¡]|\s*$)/u;

/** The stop of the languages that have a sign of their own for it. */
const STOP: Record<string, string> = { bn: '।', hi: '।', ur: '۔' };

/**
 * The line under the name and the text of the page. A description begins with a sentence of what the app is: it is the
 * line, without its stop, and is not said twice. A first sentence too long for a line stays in the text.
 */
export function splitText(description?: string | null): { line: string | null; text: string | null } {
    const whole = (description ?? '').trim();
    if (!whole) return { line: null, text: null };
    const end = END.exec(whole);
    const first = end ? whole.slice(0, end.index + 1) : whole;
    if (first.length > LINE) return { line: null, text: whole };
    const rest = whole.slice(first.length).trim();
    return { line: first.replace(/[.।。۔]$/, ''), text: rest || null };
}

/** Short sentences in one line, each language's own stop between them. One that has a stop, a question or an exclamation
 * of its own keeps it; the last one ends as it is. */
export function inOneLine(parts: readonly (string | null | undefined | false)[], language: string): string {
    const said = parts.map((part) => (part || '').trim()).filter(Boolean);
    const ended = (part: string) => (/[.!?…।。۔؟:]$/.test(part) ? part : part + (STOP[language] ?? '.'));
    return said.map((part, at) => (at === said.length - 1 ? part : ended(part))).join(' ');
}

/** «какая погода {when}» → «какая погода …»; two that are the same after that are one. */
export function saidPhrases(phrases: readonly string[]): string[] {
    return [...new Set(phrases.map((phrase) => phrase.replace(/\{[^}]+\}/g, '…').trim()).filter(Boolean))];
}
