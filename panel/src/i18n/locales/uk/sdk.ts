// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const uk: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Клавіатура',

    // midi.ts
    noBrowserMidi: 'У цьому вікні немає MIDI в браузері (додаток DuoWave, Safari): клавіатуру чує сам комп’ютер.',
    httpNoMidi: 'Браузер не дає MIDI сторінці за домашньою адресою (http): відкрийте панель на комп’ютері з клавіатурою.',
    exampleKeyboard: 'Приклад: клавіатура на екрані. Ваша клавіатура підключиться після «так».',
    gatewayNoKeyboardBrowser: 'У хаба немає клавіатури. Клавіатура в цього пристрою? Підключіть її через браузер.',
    gatewayNoKeyboard: 'У хаба немає клавіатури.',
    plugKeyboardBrowser: 'Підключіть клавіатуру до комп’ютера з DuoWave (USB). Клавіатура в цього пристрою? Підключіть через браузер.',
    plugKeyboard: 'Підключіть клавіатуру до комп’ютера з DuoWave (USB).',
    midiDenied: 'Браузер не дозволив MIDI: дозвил — у налаштуваннях сайту (значок замка в адресному рядку).',
    browserNoKeyboard: 'Браузер не бачить клавіатуру: підключіть її до цього пристрою.',
    midiTooBig: 'Файл більший за 256 КБ — це не проста мелодія.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} не виконалася`,
    appOffOnStation: (title: string) => `Додаток «${title}» вимкнено на колонці.`,
};

export default uk;
