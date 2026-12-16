// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const pt: PartialTranslation<typeof ru> = {
    modeRelay: 'Alto-falante',
    modeGateway: 'Alto-falante + sua IA',
    modeOwn: 'Sua IA',
    modeUnavailable: 'Este modo não pode ser ativado aqui agora.',
    modeGroup: 'Quem responde',
    switching: 'Trocando — o alto-falante vai reconectar em alguns segundos…',
    reconnecting: 'O alto-falante está reconectando no novo modo…',
    collapse: 'recolher',
    more: 'mais',
    adminSwitches: ' Um administrador faz a troca.',
    yandexEar: 'Escuta na nuvem do alto-falante',
    yandexEarNote: 'Sem escuta própria, a nuvem do alto-falante reconhece a pergunta e sua IA responde. A voz vai para a nuvem do alto-falante nisso.',
    autoNow: (mode, reason, since, from) => `Agora “${mode}”: ${reason} desde ${since}. Volto para “${from}” quando estiver disponível de novo.`,
    stayIn: (mode) => `Ficar em “${mode}”`,
    warnTitle: 'A voz do alto-falante está escolhida — ela não soa sem a nuvem do alto-falante',
    warnText: 'No modo “Sua IA”, a nossa voz vai falar no lugar (ou o alto-falante fica mudo se não houver servidor de voz próprio). Escolha sua própria voz — ou continue assim.',
    pickOwnVoice: 'Escolher sua própria voz',
    proceed: 'Continuar',
    cancel: 'Cancelar',
    whoAnswered: 'Quem respondeu quanto',
    relayObserves: 'Modo “Alto-falante”: o alto-falante responde, o DuoWave só observa.',
    warmingUp: 'O DuoWave está aquecendo — isso vai aparecer em um segundo.',
    legendOwn: 'própria',
    legendYandex: 'Alto-falante',
    legendOff: 'desl.',
    capabilities: (n) => `${n} ${plural(n, { one: 'capacidade', other: 'capacidades' })}`,
    sayToStation: 'Diga algo para o alto-falante — quem respondeu vai aparecer aqui.',
    servedSince: (own, yandex) => `atendidos desde o início: por nós — ${own} · pelo alto-falante — ${yandex}`,
    couldNot: (n) => ` · sem atender — ${n}`,
    recentRequests: 'Pedidos recentes',
    conversationHistory: 'Histórico de conversas',
    notYet: 'Ainda não é compatível',
    allCount: (n) => `Todos ${n}`,
    quoted: (text) => `“${text}”`,
};

export default pt;
