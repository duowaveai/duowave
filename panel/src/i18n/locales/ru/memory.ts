// Тексты: screens/memory.tsx («Ресурсы колонки»).

export default {
    pressureNormal: 'ОЗУ хватает',
    pressureWarn: 'ОЗУ мало',
    pressureCritical: 'ОЗУ очень мало',
    segSystem: 'Система и Алиса',
    segGateway: 'DuoWave',
    segPlugins: 'Приложения',
    segFree: 'Свободно',
    title: 'Ресурсы колонки',
    segLine: (label: string, mb: number) => `${label} · ${mb} МБ`,
    budget: (budget: number, reserve: number) =>
        `Приложениям отведено ${budget} МБ ОЗУ. Приложение занимает свою долю, только пока загружено. Те, что простаивают, выгружаются и освобождают ОЗУ. Системе и Алисе оставлен запас в ${reserve} МБ.`,
    actionWarn: ' Когда ОЗУ совсем мало, приложения не выключаются, пульт только предупреждает.',
    actionOff: ' Когда ОЗУ совсем мало, последнее включённое из загруженных приложений выключается само.',
    disk: (free: number, packages: number, reserve: number) =>
        `Память: свободно ${free} МБ, приложения занимают ${packages} МБ, ещё ${reserve} МБ оставлено на обновление DuoWave.`,
    pictures: (used: string, limit: string | null) => `Картинки приложений: ${used} МБ${limit ? ` из ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `ОЗУ ${used} из ${budget} МБ`,
    lineBudget: (budget: number) => `бюджет ОЗУ ${budget} МБ`,
    lineCalls: (n: number) => `вызовов ${n}`,
    lineErrors: (n: number) => `ошибок ${n}`,
};
