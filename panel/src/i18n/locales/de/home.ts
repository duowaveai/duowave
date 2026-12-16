// German: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const de: PartialTranslation<typeof ru> = {
    modeRelay: 'Lautsprecher',
    modeGateway: 'Lautsprecher + Ihre KI',
    modeOwn: 'Ihre KI',
    modeUnavailable: 'Dieser Modus lässt sich hier gerade nicht einschalten.',
    modeGroup: 'Wer antwortet',
    switching: 'Ich schalte um — der Lautsprecher verbindet sich in wenigen Sekunden neu…',
    reconnecting: 'Der Lautsprecher verbindet sich im neuen Modus neu…',
    collapse: 'einklappen',
    more: 'mehr',
    adminSwitches: ' Das schaltet ein Administrator um.',
    yandexEar: 'Cloud-Hören des Lautsprechers',
    yandexEarNote: 'Ohne eigenes Hören erkennt die Cloud des Lautsprechers die Frage, und Ihre KI antwortet. Die Stimme geht dafür in die Cloud des Lautsprechers.',
    autoNow: (mode, reason, since, from) => `Jetzt „${mode}“: ${reason} seit ${since}. Ich gehe zurück zu „${from}“, sobald es wieder verfügbar ist.`,
    stayIn: (mode) => `Bei „${mode}“ bleiben`,
    warnTitle: 'Die Stimme des Lautsprechers ist gewählt — ohne die Cloud des Lautsprechers klingt sie nicht',
    warnText: 'Im Modus „Ihre KI“ spricht stattdessen unsere Stimme (oder der Lautsprecher bleibt stumm, wenn es keinen eigenen Stimmserver gibt). Wählen Sie eine eigene Stimme — oder machen Sie so weiter.',
    pickOwnVoice: 'Eigene Stimme wählen',
    proceed: 'Weiter',
    cancel: 'Abbrechen',
    whoAnswered: 'Wer wie viel geantwortet hat',
    relayObserves: 'Modus „Lautsprecher“: Der Lautsprecher antwortet, DuoWave beobachtet nur.',
    warmingUp: 'DuoWave wärmt sich auf — das erscheint in einer Sekunde.',
    legendOwn: 'eigene',
    legendYandex: 'Lautsprecher',
    legendOff: 'aus',
    capabilities: (n) => `${n} ${plural(n, { one: 'Fähigkeit', other: 'Fähigkeiten' })}`,
    sayToStation: 'Sagen Sie dem Lautsprecher etwas — hier erscheint, wer geantwortet hat.',
    servedSince: (own, yandex) => `bedient seit Start: von uns — ${own} · vom Lautsprecher — ${yandex}`,
    couldNot: (n) => ` · nicht geschafft — ${n}`,
    recentRequests: 'Letzte Anfragen',
    conversationHistory: 'Gesprächsverlauf',
    notYet: 'Noch nicht unterstützt',
    allCount: (n) => `Alle ${n}`,
    quoted: (text) => `„${text}“`,
};

export default de;
