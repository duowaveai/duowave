// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const pt: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB de RAM`,
        laptop: 'notebook',
        weak: 'fraco para modelos por conta própria',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Cada palavra no alto-falante usa 8–14 MB de RAM.',
    },
    mind: {
        why: {
            parakeet: 'entende 25 línguas europeias e roda rápido neste computador',
            parakeet__mac: 'entende 25 línguas europeias e roda rápido neste Mac',
            whisperTurbo: 'entende quase todas as línguas e roda bem neste computador',
            whisperTurbo__mac: 'entende quase todas as línguas e roda bem neste Mac',
            gigaam: 'entende russo melhor e economiza RAM',
            whisperSmall: 'leve: não sobrecarrega um computador fraco',
            whisperSmall__mac: 'leve: não sobrecarrega um Mac fraco',
            piper: 'soa natural e roda no processador',
            alba: 'esta língua ainda não tem voz própria, fala uma em inglês',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} de ${total} MB`,
    },
    more: {
        phoneTitle: 'Celular',
        phoneLead: 'O painel e a conversa pelo celular. Aponte a câmera para o código.',
        phoneQr: 'Mostrar o código',
        phoneNext: 'Código para o celular',
        speakerTitle: 'Alto-falante',
        speakerLead: 'Uma Yandex Station ouve e responde no cômodo.',
        speakerMac: 'O Mac pedirá acesso à rede local: é assim que o DuoWave encontra o alto-falante.',
        speakerRoot: 'O alto-falante precisa ter root e SSH.',
        speakerGuide: 'Como obter root',
        speakerOpen: 'Encontrar um alto-falante',
        speakerNext: 'Procurar o alto-falante',
        speakerDone: 'Conectado',
        turboLead: 'Um mini-PC, um Mac mini ou outro computador fica com o trabalho pesado: voz, modelos e agentes.',
        turboOpen: 'Adicionar um Turbo',
        turboWait: 'O código de 6 dígitos dele vai aparecer aqui. Esperando o computador pedir.',
        turboJoined: (name: string) => (name ? `“${name}” está conectado` : 'O Turbo está conectado'),
        turboNext: 'Segundo computador',
        wordDownloads: (size: string) => `Baixa ${size}`,
        deviceTitle: 'Um dispositivo DuoWave',
        deviceLead: 'Um chaveiro redondo com tela: nele mora o Deevi, que escuta e responde. E também relógios, fones e qualquer coisa com microfone.',
        soon: 'Em breve',
        again: 'Abrir',
        done: 'Pronto',
    },
    done: {
        dictationOff: 'desligado',
        notChosen: 'não escolhido',
    },
};

export default pt;
