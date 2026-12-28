// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const es: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `¿Bloquear «${name}»?`,
    blockText: 'Dejará de responder hasta que vuelvas a permitirlo.',
    blockOk: 'Bloquear',
    addressUnknown: 'dirección desconocida',
    lastSeen: (address, ago) => `${address} · visto ${ago}`,
    feedNoAnswer: (error) => `El canal no respondió: ${error}`,
    latestInstalled: 'Ya está instalada la última versión.',
    installTitle: (version) => `¿Instalar la versión ${version}?`,
    installTextStation: 'DuoWave se reiniciará y el altavoz se volverá a conectar solo.',
    installTextDevice: 'DuoWave se reiniciará y el panel lo esperará solo.',
    installTextFromComputer: 'La instalará el equipo que ejecuta el altavoz: hará una copia de los ajustes, probará la nueva versión desde la RAM y reiniciará DuoWave. El altavoz se vuelve a conectar solo.',
    fromComputerStarted: 'El equipo está instalando la nueva versión en el altavoz — un minuto aproximadamente.',
    installOk: 'Instalar',
    updates: 'Actualizaciones',
    version: (version) => `versión ${version}`,
    urgent: 'Actualización urgente',
    urgentText: 'Corrige algo importante en esta versión.',
    urgentAuto: 'DuoWave la instalará solo en menos de una hora; también puedes hacerlo ahora.',
    urgentManual: 'Instálala lo antes posible.',
    availableVersion: 'Versión disponible: ',
    noFeed: 'No hay canal de versiones configurado: DuoWave no busca actualizaciones.',
    checking: 'Buscando una versión nueva…',
    noNewVersions: (ago: string) => `No hay versiones nuevas, comprobado ${ago}`,
    notChecked: 'Aún no se ha comprobado.',
    installing: 'Instalando. DuoWave se reiniciará y volverá en unos segundos.',
    trialTrying: (version, until) =>
        `La versión ${version} se está probando desde la memoria del altavoz hasta ${until}. Si falla, el altavoz vuelve solo a la anterior.`,
    trialWaiting: (version) =>
        `La versión ${version} pasó la prueba y ocupó el lugar de la anterior: DuoWave se reiniciará un par de segundos cuando el altavoz esté en silencio.`,
    trialStuck: (version, why) => `La versión ${version} funciona desde la memoria, pero aún no está en el disco: ${why}`,
    trialAppsPaused: 'Las apps del altavoz están apagadas durante la prueba y se encenderán solas.',
    check: 'Comprobar',
    installingShort: 'Instalando…',
    updateWindowTitle: (version: string) => `Actualizando a ${version}`,
    updateWindowStarting: 'Empezando la descarga…',
    updateWindowDownloaded: (done: string, total: string) => `Descargados ${done} de ${total} MB`,
    updateWindowDownloadedSoFar: (done: string) => `Descargados ${done} MB`,
    updateWindowInstalling: 'Instalando la versión nueva…',
    updateWindowRestarting: 'DuoWave se está reiniciando. El panel vuelve solo.',
    updateWindowKeepOn: 'Mantén el equipo encendido y DuoWave abierto. Cuando todo esté listo, la app se reiniciará sola.',
    updateWindowHide: 'Ocultar',
    updateWindowFailed: 'La actualización no se instaló',
    updateWindowRetry: 'Intentar de nuevo',
    updateWindowDone: (version: string) => `Listo: la versión ${version} está instalada`,
    update: 'Actualizar',
    updateBoth: (version) => `Actualizar el equipo y el altavoz a ${version}`,
    installTextComputerFirst:
        'Al altavoz, el equipo solo le instala su propia versión, y esa es más antigua. Primero se actualiza DuoWave en este equipo: se reinicia y la ventana se abre de nuevo. Luego el equipo instala solo la versión nueva en el altavoz: hace una copia de los ajustes, la prueba desde la RAM y reinicia DuoWave. No hay que pulsar nada más.',
    computerFirstStarted: (version) => `Se está actualizando DuoWave en este equipo. Cuando ejecute ${version}, el altavoz se actualizará solo.`,
    followsComputer: (version) => `El altavoz se actualizará a ${version} después del equipo — solo, cuando el equipo ejecute la versión nueva.`,
    stationAhead: (station, computer) =>
        `El altavoz tiene DuoWave ${station}, más nuevo que este equipo (${computer}). Actualiza DuoWave en el equipo.`,
    computerFailed: (error) => `El equipo no actualizó el altavoz: ${error}`,
    installTextOwn: 'DuoWave en este equipo se reiniciará y la ventana se abrirá de nuevo.',
    urgentByComputer: 'El equipo que ejecuta el altavoz la instalará solo cuando esté conectado; también puedes hacerlo ahora.',
    installAlone: 'Instalar sin el equipo',
    installAloneTitle: (version) => `¿Instalar ${version} sin el equipo?`,
    installAloneText:
        'Normalmente el altavoz lo actualiza el equipo que lo ejecuta: hace una copia de los ajustes e instala su propia versión. Sin él, el altavoz descarga solo la versión nueva del lanzamiento, comprueba su firma y la prueba desde la RAM — si falla, vuelve a la anterior. Cuando el equipo vuelva, actualiza también DuoWave en él.',
};

export default es;
