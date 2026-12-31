// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const words: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} ГБ ОЗП`,
        laptop: 'ноутбук',
        weak: 'слабкуватий для моделей на ньому самому',
    },
    speaker: {
        alice: 'Аліса',
        callNote: 'Кожне слово на колонці бере 8–14 МБ ОЗП.',
    },
    mind: {
        why: {
            parakeet: 'розуміє 25 європейських мов і швидко працює на цьому комп’ютері',
            parakeet__mac: 'розуміє 25 європейських мов і швидко працює на цьому Mac',
            whisperTurbo: 'розуміє майже всі мови і добре працює на цьому комп’ютері',
            whisperTurbo__mac: 'розуміє майже всі мови і добре працює на цьому Mac',
            gigaam: 'найкраще розуміє російську і береже ОЗП',
            whisperSmall: 'легкий: не навантажує слабкий комп’ютер',
            whisperSmall__mac: 'легкий: не навантажує слабкий Mac',
            piper: 'звучить природно і працює на процесорі',
            alba: 'для цієї мови свого голосу ще немає, звучить англійський',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} із ${total} МБ`,
    },
    more: {
        phoneTitle: 'Телефон',
        phoneLead: 'Панель і розмова з телефона. Наведіть камеру на код.',
        phoneQr: 'Показати код',
        phoneNext: 'Код для телефона',
        speakerTitle: 'Колонка',
        speakerLead: 'Яндекс Станція чує й відповідає в кімнаті.',
        speakerMac: 'Mac попросить доступ до локальної мережі: так DuoWave знайде колонку.',
        speakerRoot: 'Колонка має бути з root і SSH.',
        speakerGuide: 'Як отримати root',
        speakerOpen: 'Знайти колонку',
        speakerNext: 'Пошук колонки',
        speakerDone: 'Під’єднана',
        turboLead: 'Міні-ПК, Mac mini або інший комп’ютер візьме на себе важку роботу: мовлення, моделі й агентів.',
        turboOpen: 'Додати Turbo',
        turboWait: 'Тут з’явиться його код із 6 цифр. Чекаємо, коли комп’ютер попроситься.',
        turboJoined: (name: string) => (name ? `«${name}» під’єднаний` : 'Turbo під’єднаний'),
        turboNext: 'Другий комп’ютер',
        wordDownloads: (size: string) => `Завантажить ${size}`,
        deviceTitle: 'Пристрій DuoWave',
        deviceLead: 'Круглий брелок з екраном: на ньому живе ДіВі, слухає й відповідає. А ще годинник, навушники й усе, де є мікрофон.',
        soon: 'Незабаром',
        again: 'Відкрити',
        done: 'Готово',
    },
    done: {
        dictationOff: 'вимкнено',
        notChosen: 'не вибрано',
    },
};

export default words;
