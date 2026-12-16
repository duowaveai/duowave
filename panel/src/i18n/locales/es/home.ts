// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const es: PartialTranslation<typeof ru> = {
    modeRelay: 'Altavoz',
    modeGateway: 'Altavoz + tu IA',
    modeOwn: 'Tu IA',
    modeUnavailable: 'Este modo no se puede activar aquí ahora mismo.',
    modeGroup: 'Quién responde',
    switching: 'Cambiando — el altavoz se reconectará en unos segundos…',
    reconnecting: 'El altavoz se está reconectando en el nuevo modo…',
    collapse: 'contraer',
    more: 'más',
    adminSwitches: ' Lo cambia un administrador.',
    yandexEar: 'Escucha en la nube del altavoz',
    yandexEarNote: 'Sin escucha propia, la nube del altavoz reconoce la pregunta y tu IA responde. La voz va a la nube del altavoz para eso.',
    autoNow: (mode, reason, since, from) => `Ahora «${mode}»: ${reason} desde ${since}. Volveré a «${from}» cuando vuelva a estar disponible.`,
    stayIn: (mode) => `Quedarme en «${mode}»`,
    warnTitle: 'La voz del altavoz está elegida — no sonará sin la nube del altavoz',
    warnText: 'En el modo «Tu IA», hablará nuestra voz en su lugar (o el altavoz se quedará en silencio si no hay servidor de voz propio). Elige tu propia voz — o continúa así.',
    pickOwnVoice: 'Elige tu propia voz',
    proceed: 'Continuar',
    cancel: 'Cancelar',
    whoAnswered: 'Quién respondió cuánto',
    relayObserves: 'Modo «Altavoz»: responde el altavoz, DuoWave solo observa.',
    warmingUp: 'DuoWave se está preparando — esto aparecerá en un segundo.',
    legendOwn: 'propio',
    legendYandex: 'Altavoz',
    legendOff: 'desactivado',
    capabilities: (n) => `${n} ${plural(n, { one: 'capacidad', other: 'capacidades' })}`,
    sayToStation: 'Dile algo al altavoz — aquí aparecerá quién respondió.',
    servedSince: (own, yandex) => `atendidos desde el inicio: por nosotros — ${own} · por el altavoz — ${yandex}`,
    couldNot: (n) => ` · sin resolver — ${n}`,
    recentRequests: 'Solicitudes recientes',
    conversationHistory: 'Historial de conversaciones',
    notYet: 'Aún no compatible',
    allCount: (n) => `Todos ${n}`,
    quoted: (text) => `«${text}»`,
};

export default es;
