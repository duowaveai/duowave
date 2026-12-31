// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const pt: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Testar',
        stop: 'Parar',
        idle: 'Toque em Testar e diga algumas palavras.',
        listening: 'Estou ouvindo você. Diga algo. A barra mostra quão bem você é ouvido.',
        heard: 'Você está sendo ouvido bem. Nada é gravado em lugar nenhum.',
        level: 'Nível de som',
        unavailable: 'O microfone não está disponível aqui.',
        output: 'Alto-falantes',
        outputSystem: 'Como no sistema',
        listen: 'Ouvir',
        chimed: 'Não ouviu o aviso sonoro? Escolha outros alto-falantes.',
    },
    hello: {
        listening: 'Ouvindo…',
        keyOwn: 'A sua',
        keyPress: 'Pressione as teclas…',
        atTalk: 'para conversar',
        atDictation: 'para ditar',
        atTalkHint: 'A conversa usa esta tecla',
        atDictationHint: 'O ditado usa esta tecla',
        heard: 'Ouviu',
        thought: 'Pensou',
        said: 'Disse',
        pendingHeard: 'Reconhecendo…',
        pendingThought: 'Pensando…',
        pendingSaid: 'Falando a resposta…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'Tudo funciona. Diga outra coisa ou veja os exemplos.',
        textOnly: 'A resposta veio em texto: a voz ainda não está pronta.',
        notReady: 'Enquanto isso fica pronto, você pode continuar.',
    },
    tools: {
        looking: 'Procurando ferramentas neste computador…',
        looking__mac: 'Procurando ferramentas neste Mac…',
        pluginRun: 'Executar',
        pluginCancel: 'Agora não',
        pluginRunning: 'Executando…',
        pluginByHand: 'Execute-os você mesmo em um terminal:',
        pluginMoves: 'O Claude Code está conectado agora a outro DuoWave neste computador. Os comandos abaixo trazem ele para cá.',
        pluginMoves__mac: 'O Claude Code está conectado agora a outro DuoWave neste Mac. Os comandos abaixo trazem ele para cá.',
        copy: 'Copiar',
        copied: 'Copiado',
    },
};

export default pt;
