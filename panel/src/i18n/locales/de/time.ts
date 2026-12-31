// German: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'Der Tag zu Hause mit den Ruhezeiten',
    night: 'Ruhe',
    day: 'DuoWave darf von sich aus sprechen',
    dayAll: 'Keine Ruhezeiten',
    fromChip: 'Von',
    toChip: 'Bis',
    fromLabel: 'Beginn der Ruhezeit',
    toLabel: 'Ende der Ruhezeit',
    now: (time: string) => `Jetzt ${time}`,
    dnd: 'Nicht stören',
    dndOn: (at: string) => `Ruhe bis ${at}: DuoWave, Agenten und Apps antworten nur. Neuigkeiten warten.`,
    dndOff: 'Einschalten, wenn Sie jetzt sofort Ruhe brauchen. Nach 12 Stunden geht es von selbst aus.',
    quiet: 'Ruhezeiten',
    quietAbout: 'DuoWave, die Agenten und die Apps antworten dann nur und sprechen nie von sich aus. Neuigkeiten warten bis zum Morgen.',
    quietOff: 'Aus: DuoWave, die Agenten und die Apps dürfen jederzeit sprechen.',
    when: 'Wann es ruhig ist',
    until: 'bis',
    zone: 'Zeitzone',
    zoneAbout: 'Nach ihr richten sich die Ruhezeiten, die Zeitpläne, die nächtlichen Aufgaben und die Uhrzeit in Antworten.',
    zoneOwn: 'Wie auf diesem Computer',
    zoneOwn__mac: 'Wie auf diesem Mac',
    zoneOwnStation: 'Wie auf dem Lautsprecher',
    zoneNone: 'Nicht gewählt',
    zoneNoneAbout: 'Dieser Computer hat seine Zeitzone nicht genannt. Wählen Sie, wo Sie wohnen.',
    zoneNoneAbout__mac: 'Dieser Mac hat seine Zeitzone nicht genannt. Wählen Sie, wo Sie wohnen.',
    zonePick: 'Zeitzone wählen',
    zoneSearch: 'Stadt oder Land',
    zoneNotFound: 'Nichts gefunden. Versuchen Sie ein Land oder eine größere Stadt.',
    zoneMore: (n: number) => `Die ersten ${n} werden angezeigt. Grenzen Sie die Suche ein.`,
    nightWork: 'Nächtliche Aufgaben',
    nightAbout: 'Deevi ordnet Gedächtnis und Lektionen, während Sie schlafen.',
    schedule: 'Zeitplan',
    toTime: 'Ruhezeiten und Zeitplan',
    toTimeSub: 'Wann der Agent schweigt, seine Beobachtungen, Erinnerungen und Aufgaben nach Uhrzeit',
};

export default words;
