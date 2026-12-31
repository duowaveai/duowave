// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const pt: PartialTranslation<typeof ru> = {
    whoAnswers: 'Quem responde',
    pillOwn: 'seu',
    pillOwnYandex: 'seu + alto-falante',
    pillYandex: 'Alto-falante',
    pillYandexOwn: 'Alto-falante + seu',
    pillOff: 'desligado',
    noteOwn: 'só o nosso código responde',
    noteOwnYandex: 'o nosso primeiro, e o alto-falante pega o que ele não conhece',
    noteYandex: 'entregue inteiro ao alto-falante',
    noteOff: 'ninguém: o pedido vai para “Ainda não suportado”',
    musicOwn: 'só a sua pasta “Música” e os apps de música',
    musicOwnYandex: 'primeiro a sua pasta “Música”, e o alto-falante toca o que não está nela',
    musicFolder: 'Pasta “Música”',
    musicEmpty: 'Ainda vazia. Coloque suas músicas aqui',
    musicAlso: {
        mac: (name: string) => `A pasta “Música” do Mac “${name}” também toca`,
        computer: (name: string) => `A pasta “Música” do computador “${name}” também toca`,
    },
    waitingGateway: 'Esperando o hub…',
    search: 'Buscar',
    searchLabel: 'Buscar capacidades',
    changeSuffix: ', alterar',
    served: (mine: number, yandex: number) => `por nós ${mine}, pelo alto-falante ${yandex}`,
    noRequests: 'nenhum pedido ainda',
    noOwnImplementation: 'sem implementação própria',
    nothingFound: 'Nada encontrado.',
    relayNote: 'O modo agora é “Alto-falante”: isto vale em “Alto-falante + sua IA” e “Sua IA”. ',
    ownNote: 'O modo agora é “Sua IA”: os passos “Alto-falante” são pulados, e em “Alto-falante + sua IA” eles funcionam como estão. ',
    mayEditNote: 'Toque numa linha para escolher quem responde. A escolha vale na hora, sem reiniciar. ',
    adminOnlyNote: 'Só o dono pode escolher quem responde. ',
    envDefault: 'ROUTES no .env continua sendo o padrão para um novo banco de dados.',
    envChanged: ' As alterações do painel estão valendo agora. ',
    envIsDefault: ' O padrão está valendo agora. ',
    count: (n: number) => `${n} ${plural(n, { one: 'capacidade', other: 'capacidades' })}.`,
    sheetLabel: (title: string) => `Quem responde: ${title}`,
    close: 'Fechar',
    withoutYandexInOwn: 'O alto-falante não responde em “Sua IA”.',
    willBecome: (to: string, from: string) => `Vai ficar “${to}” em vez de “${from}”`,
    applying: 'Aplicando…',
    apply: 'Aplicar',
    cancel: 'Cancelar',
    adminOnly: 'Só o dono pode escolher quem responde.',
};

export default pt;
