// Ключ окна приложения — первым, до любого другого модуля (window-key.ts).
import './window-key';
import './return-to';
import { Fragment, render } from 'preact';

// «Минимал»: заголовки — Inter Tight 300, код — JetBrains Mono 400, текст — Inter 400/500 (ui/fonts-minimal.css).
// Файлы шрифтов в сборке пульта: он работает дома и без интернета.
import '@fontsource/inter-tight/300.css';
import '@fontsource/jetbrains-mono/400.css';
import './ui/fonts-minimal.css';

import './ui/glass.css';
import './ui/packages.css';
import './ui/duowave.css';
import { App } from './app';
// После стилей экранов: классы вместо инлайн-стилей перекрывают их, как перекрывал style="…".
import './ui/utilities.css';
// Материал «Минимал»: его правила под html[data-look='minimal'] перекрывают базовые элементы (ui/glass.css).
import './ui/minimal.css';
// Стол, док, окна и виджеты (docs/plans/desk.md) — последними.
import './ui/desk.css';
import './ui/activity.css';
import './ui/recall.css';
// Первые шаги (screens/onboarding.tsx).
import './ui/onboarding.css';
// Клавиатура на экране для приложений (sdk/piano-keys.tsx).
import './ui/piano-keys.css';
// Окна пульта — одна анатомия (ui/sheet.tsx): поверх всех правил окон и кнопок выше.
import './ui/window.css';
// The kit of the one interface (docs/plans/one-interface.md): last, its own prefix `k-`.
import './kit/kit.css';
// «Стекло» (docs/plans/glass-theme.md): the second material, on top of everything above, under html[data-material].
import './ui/glass-material.css';
import { registerPlugin } from './shell/registry';
import { applyTheme } from './shell/theme';
import { ThemeBackdrop } from './shell/backdrop';
import core from './builtin';
import { ConfirmHost } from './ui/confirm';
import { ScreenPage } from './screen/page';
import { HerePlayerPage } from './player/here';
import { ShotPage } from './results/shot';
import { AppShareHost } from './frame/share';
import { MediaViewerHost } from './media/viewer';
import { initLanguage, useLanguage } from './i18n';
import { VoiceStripPage } from './screens/voice-strip';
import { DictationPillPage } from './voice/dictation-pill';
import { ScreenLayerPage } from './screens/screen-layer';
import { GuidePage } from './screens/guide';
import type { PermissionItem } from './api';
import { FLOAT } from './via';

// Встроенное — тем же путём, что плагины: разделы, слоты и темы приходят в реестр, тема применяется до первой отрисовки.
registerPlugin(core);
applyTheme();

// Окно на экране компьютера (screen/page.tsx): своё окно приложения DuoWave — только то, что оно показывает.
const screen = /^#\/screen\/([^/?]+)/.exec(location.hash);
// Полоса поверх окон (screens/voice-strip.tsx): своё окно приложения, пока идёт разговор с ухом приложения.
const strip = /^#\/voice-strip/.test(location.hash);
// The computer's own player (player/here.tsx): the app's hidden window that plays the radio, music and tales here. By
// its path, not a hash: this address alone may take sound from the stations' own addresses (the gateway's
// panel/controller.rs), so nothing but the player is ever drawn there.
const herePlayer = location.pathname === '/panel/player';
// The hidden window that draws a result for its small picture (results/shot.tsx): it is signed in as nobody.
const shot = /^#\/shot\/([0-9a-f]{32})$/.exec(location.hash);
// The dictation pill (voice/dictation-pill.tsx, docs/plans/dictation.md, Д7): the app's own small window over the
// windows while a dictation goes on.
const dictationPill = /^#\/dictation-pill/.test(location.hash);
// The layer over the screen while «Управление экраном» acts (screens/screen-layer.tsx): the badge and the question in place.
const screenLayer = /^#\/screen-layer/.test(location.hash);
// Окно-подсказка рядом с «Системными настройками» Mac (screens/guide.tsx): своё окно приложения, пока человек включает
// разрешение.
// A desk widget on the computer's screen (float/page.tsx): the page is see-through, only the widget shows.
if (FLOAT) document.documentElement.classList.add('is-float');
const guide = /^#\/guide\/(localNetwork|microphone|notifications|accessibility|screenRecording)\b/.exec(location.hash);

/**
 * Корень пульта по языку (docs/plans/i18n.md): смена языка пересоздаёт его — каждый текст читается из словаря нового
 * языка, страница не перезагружается.
 */
function Root() {
    const language = useLanguage();
    // Not keyed by the language: a new language must not cut the music.
    if (herePlayer) return <HerePlayerPage />;
    if (shot) return <ShotPage ticket={shot[1]} />;
    if (strip) return <VoiceStripPage key={language} />;
    if (dictationPill) return <DictationPillPage key={language} />;
    if (screenLayer) return <ScreenLayerPage key={language} />;
    if (guide) return <GuidePage key={language} item={guide[1] as PermissionItem} />;
    // A widget on the screen: the panel without the scene's backdrop, the confirm windows and the viewer — App draws it only.
    if (FLOAT) return <App key={language} />;
    return screen ? (
        <ScreenPage key={language} id={decodeURIComponent(screen[1])} />
    ) : (
        <Fragment key={language}>
            <ThemeBackdrop />
            <App />
            <ConfirmHost />
            <AppShareHost />
            <MediaViewerHost />
        </Fragment>
    );
}

// Язык — до первой отрисовки: выбор на этом устройстве, язык дома со шлюза или язык системы.
void initLanguage().finally(() => render(<Root />, document.getElementById('root')!));
