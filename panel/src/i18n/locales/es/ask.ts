// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const es: PartialTranslation<typeof ru> = {
    title: 'Preguntar a la IA',
    aboutStation: 'El mismo modelo y las mismas herramientas que el altavoz, solo que sin él.',
    aboutComputer: 'La misma conversación que por voz, solo en texto y con todos los servidores conectados.',
    metaModel: 'modelo',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · herramientas MCP: ${tools}`,
    unreachable: 'DuoWave no responde. Inténtalo de nuevo.',
    questionLabel: 'Pregunta',
    placeholder: 'Por ejemplo: ¿qué tenemos hoy en Todoist?',
    ask: 'Preguntar',
    restart: 'Empezar de nuevo',
    introStation:
        'Pregunta lo que le preguntarías al altavoz: el modelo responde con palabras y, si hace falta, llama a herramientas de los servidores conectados. Los comandos para el propio altavoz no se ejecutan aquí.',
    introComputer:
        'Pregunta lo que preguntarías por voz: el modelo responde con palabras y, si hace falta, llama a herramientas de los servidores conectados. Es la misma conversación que con el botón «Decir».',
    firstWord: (seconds: string) => `Primera palabra en ${seconds} s`,
    outsideText: 'texto de internet',
    waitingServer: 'Esperando al servidor',

    sheet: {
        allow: 'Permitir',
        decline: 'Rechazar',
        open: 'Abrir',
        keep: 'Guardar en Documentos',
        details: 'Más detalles',
        fewer: 'Ocultar los detalles',
        always: 'Siempre permitido',
        alwaysNote: 'Ese paso no volverá a preguntar.',
        savedHere: 'Guardado en este equipo',
        savedHere__mac: 'Guardado en este Mac',
        allowed: 'Permitido',
        declined: 'Rechazado',
        failed: 'No funcionó',
        noAnswer: 'No llegó respuesta',
        later: 'Ahora no',
        putOff: 'Aplazado',
        unfold: (head: string) => `Desplegar: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Puedes permitirlo en casa, en la ventana de DuoWave.',
        tapOnly: 'Solo con un toque',
        working: 'Enviando la respuesta…',
    },
};

export default es;
