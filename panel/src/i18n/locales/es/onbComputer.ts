// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const words: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Probar',
        stop: 'Parar',
        idle: 'Presiona Probar y di unas palabras.',
        listening: 'Te escucho. Di algo. La barra muestra qué tan bien se te escucha.',
        heard: 'Se te escucha bien. No se graba nada en ninguna parte.',
        level: 'Nivel de sonido',
        unavailable: 'El micrófono no está disponible aquí.',
        output: 'Altavoces',
        outputSystem: 'Como en el sistema',
        listen: 'Escuchar',
        chimed: '¿No sonó el aviso? Elige otros altavoces.',
    },
    hello: {
        listening: 'Escuchando…',
        keyOwn: 'Propia',
        keyPress: 'Presiona las teclas…',
        atTalk: 'para hablar',
        atDictation: 'para dictar',
        atTalkHint: 'La conversación ocupa esta tecla',
        atDictationHint: 'El dictado ocupa esta tecla',
        heard: 'Escuchó',
        thought: 'Pensó',
        said: 'Dijo',
        pendingHeard: 'Reconociendo…',
        pendingThought: 'Pensando…',
        pendingSaid: 'Diciendo la respuesta…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'Todo funciona. Di algo más o mira los ejemplos.',
        textOnly: 'La respuesta llegó como texto: la voz aún no está lista.',
        notReady: 'Mientras esto se prepara, puedes continuar.',
    },
    tools: {
        looking: 'Buscando herramientas en esta computadora…',
        looking__mac: 'Buscando herramientas en este Mac…',
        pluginRun: 'Ejecutarlos',
        pluginCancel: 'Ahora no',
        pluginRunning: 'Ejecutando…',
        pluginByHand: 'Ejecútalos tú mismo en una terminal:',
        pluginMoves: 'Claude Code está conectado ahora a otro DuoWave en este ordenador. Los comandos de abajo lo traen aquí.',
        pluginMoves__mac: 'Claude Code está conectado ahora a otro DuoWave en este Mac. Los comandos de abajo lo traen aquí.',
        copy: 'Copiar',
        copied: 'Copiado',
    },
};

export default words;
