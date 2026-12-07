// «@duowave/panel-sdk» для плагинов пульта: definePlugin, useApi, useSettings, картинки своего плагина (useFile), живые
// данные колонки (useLive, useStation), значки и компоненты пульта, MIDI-клавиатура (useMidi, useSynth, PianoKeys,
// readMidiFile, melodyOf, noteName — src/sdk/index.tsx), долгая задача своего приложения (useTask), видео и звук своей
// папки (useMedia, mediaUrl) и просмотрщик пульта (openMedia) — один движок показа, «Поделиться» и запись своим голосом
// (share, record — src/frame/sdk.tsx), 3D-модель своей папки (Model3D).
// Типы — docs/plugins/panel-sdk.d.ts.
const sdk = globalThis.__duowave.sdk;
export const { definePlugin, useApi, useSettings, useFile, useFolderFile, usePanelState, useLive, useStation, icons, can, Card, Action, Switch, Sheet, Note, Pill, ask } = sdk;
export const { useMidi, useSynth, PianoKeys, readMidiFile, melodyOf, noteName } = sdk;
export const { useTask, useMedia, mediaUrl, openMedia, share, record, rights, askRights, saveSettings } = sdk;
// Общий 3D-просмотр (.glb своей папки; docs/plans/models-3d.md). Окну, которое работает и со старым пультом, лучше
// брать его из `sdk` по умолчанию: `import sdk from "@duowave/panel-sdk"; const Model3D = sdk.Model3D;`.
export const { Model3D } = sdk;
// The kit's card parts (docs/plans/widgets-apps.md, §1): any card object (`Parts`) and four parts by name, drawn as the
// panel draws cards. An older panel has none: take them from `sdk` and check, `const Parts = sdk.Parts;`.
export const { Parts, Series, Donut, Rows, Feed } = sdk;
// Языки (docs/plans/i18n.md): язык пульта и тексты приложения по нему — src/i18n/app.ts.
export const { useLocale, useT, t, pick } = sdk;
export default sdk;
