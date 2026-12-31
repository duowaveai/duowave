// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const pt: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Tem um código de convite?',
    dwInviteLabel: 'Código de convite',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Aplicar',
    dwInviteWhy: 'Digite antes de entrar: o presente de convite só é dado no seu primeiro login no site.',
    dwNoCode: 'Conectar sem código',

    keyUnknown: 'Não reconheci o serviço desta chave. Adicione-a em “Configurações” → “Raciocínio”, onde você mesmo pode escolher o serviço.',
    keyUnknownNote: 'Não reconheci o serviço pela chave. Digite o endereço dele — qualquer um compatível com OpenAI funciona.',
    keyUrlLabel: 'Endereço do serviço',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Modelo',
    keyModelPlaceholder: 'Modelo — se o serviço não indicar o dele',
    keyNeedsUrl: 'Digite o endereço do serviço: ele começa com https://.',

    localAgain: 'Verificar de novo',
    localFoundNote: (model: string) => `${model} responde, e as perguntas nunca saem de casa. Escolhemos para você; para trocar, vá em “Configurações” → “Raciocínio”.`,
    localFoundBackup: (model: string, title: string) =>
        `${model} responde. Quando o modelo deste computador fica em silêncio, a pergunta vai para o reserva, “${title}”, pela internet. Para trocar, vá em “Configurações” → “Raciocínio”.`,
    localFoundSmart: (model: string, title: string) =>
        `${model} responde; perguntas difíceis vão para “${title}” pela internet. Para trocar, vá em “Configurações” → “Raciocínio”.`,
    noBackup: 'Sem reserva',

    step: {
        waitTitle: (name: string) => `Esperando você na página do ${name}`,
        waitNote: 'Abrimos ela no navegador. Entre e toque em “Permitir”. Aqui tudo acontece sozinho.',
        openAgain: 'Abrir de novo',
        manual: 'Não voltou sozinho?',
        inviteSet: 'O código de convite já está preenchido. O presente vem com o login.',
        thinks: (model: string) => `Pensa ${model}`,
        connect: 'Conectar',
        hearingList: 'Quem escuta',
        hearCloud: 'Pela internet',
        keyOfService: (names: string) => (names ? `Precisa da chave de um serviço: ${names}.` : 'Precisa da chave de um serviço.'),
        serviceKey: 'A chave do serviço',
        keyUnknown: 'Por esta chave não dá para saber de qual serviço ela é. Conecte o serviço nas configurações, na página “Conversa”.',
        voiceList: 'Que voz responde',
        voiceDownload: 'baixa ao ser escolhida',
        voicesMore: 'Outras vozes e a sua própria voz estão nas configurações.',
        voiceDuowaveHead: 'DuoWave por assinatura',
        voiceCloudHead: 'Pela internet',
        voiceBy: (service: string) => `${service}, pela internet`,
        voiceCloud: 'Uma voz da internet',
    },
};

export default pt;
