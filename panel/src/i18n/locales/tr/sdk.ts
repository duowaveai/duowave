// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['Do', 'Do♯', 'Re', 'Re♯', 'Mi', 'Fa', 'Fa♯', 'Sol', 'Sol♯', 'La', 'La♯', 'Si'];

const tr: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Klavye',

    // midi.ts
    noBrowserMidi: 'Bu pencerede tarayıcı MIDI yok (DuoWave uygulaması, Safari): klavyeyi bilgisayarın kendisi dinler.',
    httpNoMidi: 'Tarayıcı, ev adresindeki (http) sayfaya MIDI vermez: Paneli klavyeli bilgisayarda açın.',
    exampleKeyboard: 'Örnek: ekrandaki klavye. Kendi klavyeniz «evet»den sonra bağlanır.',
    gatewayNoKeyboardBrowser: 'Hub’da klavye yok. Klavye bu cihazda mı? Tarayıcı üzerinden bağlayın.',
    gatewayNoKeyboard: 'Hub’da klavye yok.',
    plugKeyboardBrowser: 'Klavyeyi DuoWave çalışan bilgisayara takın (USB). Klavye bu cihazda mı? Tarayıcı üzerinden bağlayın.',
    plugKeyboard: 'Klavyeyi DuoWave çalışan bilgisayara takın (USB).',
    midiDenied: 'Tarayıcı MIDI’ye izin vermedi: izin site ayarlarındadır (adres çubuğundaki kilit simgesi).',
    browserNoKeyboard: 'Tarayıcı klavyeyi görmüyor: bu cihaza takın.',
    midiTooBig: 'Dosya 256 KB’tan büyük — bu basit bir melodi değil.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} çalışmadı`,
    appOffOnStation: (title: string) => `«${title}» uygulaması Hoparlör’de kapalı.`,
};

export default tr;
