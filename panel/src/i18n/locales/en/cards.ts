// Texts: cards/*.
import type { Translation } from '../../types';
import type ru from '../ru/cards';

const en: Translation<typeof ru> = {
    lineLabel: (from: string, to: string, min: string, max: string) => `Line: from ${from} to ${to}, lowest ${min}, highest ${max}`,
    barsLabel: (values: string) => `Bars: ${values}`,
    was: (value: string) => `was ${value}`,
    total: 'Total',
    setsLabel: 'What to show',
    previousPeriod: 'previous period',
    switchLabel: 'Switch',
    feedLabel: 'Feed',
    ready: 'done',
    pictureMissing: (name?: string) => `Picture not found${name ? `: ${name}` : ''}`,
    fieldLabel: 'Card field',
    send: 'Send',
    progress: 'How much is done',
    nothingYet: 'Nothing to show yet.',
    notACard: (fn: string) => `The ${fn} function didn’t return a card.`,
    loading: 'Loading…',
    fnFailed: (fn: string) => `${fn} didn’t finish`,
    loadingCard: 'Loading the card…',
    thingsLabel: 'Card items',
    open: 'Open',
    saveToDocuments: 'Save to “Documents”',
    fileSaved: (name: string) => `Saved to “Documents” as “${name}”`,
    fileGone: 'The file is gone',
    fileKinds: {
        pdf: 'PDF',
        table: 'spreadsheet',
        document: 'document',
        text: 'text',
        slides: 'slides',
        archive: 'archive',
        sound: 'audio',
        video: 'video',
        file: 'file',
    },
};

export default en;
