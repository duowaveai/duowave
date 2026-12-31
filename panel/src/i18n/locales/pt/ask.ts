// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const pt: PartialTranslation<typeof ru> = {
    title: 'Perguntar à IA',
    aboutStation: 'O mesmo modelo e as mesmas ferramentas do alto-falante, só que sem ele.',
    aboutComputer: 'A mesma conversa por voz, só que em texto e com todos os servidores conectados.',
    metaModel: 'modelo',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · ferramentas MCP: ${tools}`,
    unreachable: 'O DuoWave não responde. Tente de novo.',
    questionLabel: 'Pergunta',
    placeholder: 'Por exemplo: o que temos hoje no Todoist?',
    ask: 'Perguntar',
    restart: 'Começar de novo',
    introStation:
        'Pergunte o que você perguntaria ao alto-falante: o modelo responde em palavras e, se precisar, chama ferramentas dos servidores conectados. Comandos para o próprio alto-falante não rodam aqui.',
    introComputer:
        'Pergunte o que você perguntaria por voz: o modelo responde em palavras e, se precisar, chama ferramentas dos servidores conectados. É a mesma conversa do botão “Falar”.',
    firstWord: (seconds: string) => `Primeira palavra em ${seconds} s`,
    outsideText: 'texto da internet',
    waitingServer: 'Esperando o servidor',

    sheet: {
        allow: 'Permitir',
        decline: 'Recusar',
        open: 'Abrir',
        keep: 'Salvar em Documentos',
        details: 'Detalhes',
        fewer: 'Ocultar os detalhes',
        always: 'Sempre permitido',
        alwaysNote: 'Um passo assim não vai perguntar de novo.',
        savedHere: 'Salvo neste computador',
        savedHere__mac: 'Salvo neste Mac',
        allowed: 'Permitido',
        declined: 'Recusado',
        failed: 'Não deu certo',
        noAnswer: 'Não veio resposta',
        later: 'Agora não',
        putOff: 'Adiado',
        unfold: (head: string) => `Expandir: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Você pode permitir isso em casa, na janela do DuoWave.',
        tapOnly: 'Só com um toque',
        working: 'Enviando a resposta…',
    },
};

export default pt;
