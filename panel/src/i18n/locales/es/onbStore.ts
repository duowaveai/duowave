// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const es: PartialTranslation<typeof ru> = {
    title1: 'Todo lo que puedes',
    title2: 'añadir a DuoWave',
    about: 'La tienda dentro de DuoWave: personajes, voces, personalidades y apps. Todo se instala y se desinstala con un toque.',
    checkSigned: 'El catálogo solo tiene elementos verificados. Cada app muestra a qué puede acceder y dónde se ejecuta.',
    checkUpdates: 'Las actualizaciones llegan solas; su cantidad se muestra en «Apps».',
    checkSources: 'Tus propias fuentes: los canales de otros autores se añaden con un enlace.',
    ownLine: '¿No está en el catálogo? Di lo que necesitas y DuoWave crea la app por sí solo, como la serpiente del paso anterior.',
    open: 'Abrir el catálogo',
    tabsLabel: 'Qué mostrar',
    tabs: {
        apps: 'Apps',
        chars: 'Personajes',
        voices: 'Voces',
        manners: 'Personalidades',
    },
    abouts: {
        apps: 'Las apps son widgets en el inicio, habilidades de voz y ventanas. Cada una muestra dónde se ejecuta: en el altavoz, en la computadora o en línea.',
        chars: 'Un personaje es una personalidad y una voz juntas. Al cambiarlo, cambia quién responde de inmediato; la memoria del hogar sigue siendo compartida.',
        voices: 'Las voces se pueden instalar por separado y darse a cualquier personaje. Toca para escuchar.',
        manners: 'Una personalidad es cómo habla un personaje: el modo, la longitud de las respuestas y qué recuerda. Abajo hay ejemplos para hacerte una idea.',
    },
    install: 'Instalar',
    installing: 'Instalando…',
    installed: 'Instalado ✓',
    update: 'Actualizar',
    switchOn: 'Activar',
    make: 'Crear',
    chipRecommended: 'recomendado',
    wordLine: (word: string) => `Palabra: «${word}»`,
    chipSoon: 'próximamente',
    chipHave: 'disponible',
    chipExample: 'ejemplo',
    chipUpdate: 'actualización',
    chipBoth: 'en el altavoz y la computadora',
    reading: 'Leyendo el catálogo…',
    noApps: 'El catálogo aún no tiene apps para este hogar: puedes crear la tuya con «Crea la tuya».',
    noChars: 'El catálogo aún no tiene personajes: añádelos por invitación o crea el tuyo en «Personaje».',
    more: (count: number) => `${count} más en el catálogo.`,
    examples: {
        own: { t: 'Crea la tuya', s: 'Describe lo que necesitas: un widget, una habilidad o una ventana. El taller la crea y te la muestra.' },
        vEn: { t: 'Voces en inglés', s: 'Voces para inglés: el personaje responde en el idioma en el que preguntaste.' },
        vOwn: { t: 'Tu propia voz', s: 'Una voz a partir de una muestra, creada en el laboratorio de voces de esta computadora.',
        s__mac: 'Una voz a partir de una muestra, creada en el laboratorio de voces de este Mac.' },
        mShort: { t: 'Corto y directo', s: 'Una o dos frases, sin rodeos. «¿Cuánto tardo en llegar al trabajo?» «22 minutos».' },
        mNanny: { t: 'Niñera', s: 'Suave, sencilla y cariñosa, para niños: cuentos, «¿por qué el cielo es azul?».' },
        mTeacher: { t: 'Profesor de inglés', s: 'Responde y corrige sobre la marcha: «es I went, no I goed».' },
        mCook: { t: 'Cocinero', s: 'Recetas con lo que hay en casa, y recuerda quién no come qué.' },
        mCoach: { t: 'Entrenador', s: 'Te motiva, cuenta las series y el descanso, y te felicita cuando te lo ganas.' },
        mOwn: { t: 'Tu propia personalidad', s: 'Describe con palabras cómo debe ser el personaje, con cualquier voz.' },
    },
};

export default es;
