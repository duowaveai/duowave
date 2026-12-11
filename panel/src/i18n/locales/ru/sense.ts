// Тексты: screens/set/sense.tsx, «Настройки → Чутьё» (docs/plans/agent-first-decisions.md, этап 7).

export default {
    reading: 'Читаю…',
    // «Как учится»
    learnTitle: 'Как учится',
    learn: 'Учиться по ночам',
    learnAbout:
        'Ночью сон ищет в журнале событий, где вы поправили «Чутьё» или окно разговора, и находит примеры и сдвиги порогов — по простым правилам, без модели. Ночь можно запустить сейчас в «Память → Сон».',
    learnOff: 'Выключено: «Чутьё» решает, как задано в коде.',
    apply: 'Применять самой',
    applyAbout: 'Найденное за ночь сразу идёт в дело, убрать его можно здесь. Выключено — каждое ждёт «Принять».',
    onlySee: 'Менять это может тот, у кого есть право менять настройки.',
    // «Ждёт решения»
    waitingTitle: (n: number) => `Ждёт решения · ${n}`,
    waitingAbout: 'Пока его не приняли, «Чутьё» им не пользуется.',
    accept: 'Принять',
    reject: 'Отклонить',
    acceptAll: 'Принять всё',
    rejectAll: 'Отклонить всё',
    // «В деле»
    inUseTitle: 'В деле',
    noneInUse: 'Пока ничего: «Чутьё» решает, как задано в коде.',
    remove: 'Убрать',
    reset: 'Вернуть как было',
    resetTitle: 'Вернуть как было?',
    resetText:
        'Все примеры и сдвиги порогов, что сейчас в деле, уйдут, и «Чутьё» снова решает, как задано в коде. То, что ждёт решения, останется.',
    resetOk: 'Вернуть',
    // Пример
    forSense: '«Чутьё»',
    forWindow: 'Окно разговора',
    rights: {
        self: 'отвечать самой',
        new: 'новая задача агенту',
        work: 'к работе, о которой речь',
        take: 'сказано дому: брать',
    } as Record<string, string>,
    whys: {
        undone: 'задачу сразу остановили',
        moved: 'слова перенесли в другую работу',
        gave_away: 'лицо само отдало задачу',
        asked_agent: 'попросили агента',
        again: 'повторили со словом',
    } as Record<string, string>,
    // Пороги
    thresholdsTitle: 'Пороги',
    thresholdsAbout: 'Ночь сдвигает порог не больше чем на 0,05 и только после 20 решений с прошлого сдвига: ошибки выше порога поднимают его, поправленные ответы «сама» чуть ниже — опускают.',
    keys: {
        agent: 'Отдать агенту',
        small: (lang: string) => `Малая модель · ${lang}`,
        seat: (lang: string) => `Место «Чутьё» · ${lang}`,
    },
    keyAbout: {
        agent: 'Насколько «Чутьё» уверено, чтобы само отдать задачу агенту.',
        small: 'Насколько малая модель уверена, чтобы её ответ встал.',
        seat: 'Насколько модель места «Чутьё» уверена, чтобы её ответ встал.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · в коде ${code}` : `${now}, как в коде`),
    bounds: (min: string, max: string) => `от ${min} до ${max}`,
    // Сдвиг порога: «Отдать агенту: 0,85 → 0,87» (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `ошибок выше порога: ${wrong}, поправленных ниже: ${missed}, решений: ${decisions}`,
    removeMove: (then: string) => `Убрать — вернётся ${then}`,
    // «За 7 дней»
    weekTitle: 'За 7 дней',
    weekAbout: 'Из журнала событий.',
    picks: 'Куда шли слова',
    by: {
        sense: '«Чутьё»',
        face: 'Лицо',
        reader: 'Чтение фразы',
        rules: 'Правила',
    } as Record<string, string>,
    decisions: 'Решений «Чутья»',
    corrections: 'Поправок',
    moved: 'Слова перенесли',
    receipts: 'Сказала «сделано» без подтверждения',
    offers: 'Предложила отдать агенту',
    offersLine: (yes: number, no: number, late: number) => `да ${yes} · нет ${no} · поздно ${late}`,
    window: 'Окно разговора',
    windowLine: (taken: number, dropped: number, missed: number) => `взяло ${taken} · не взяло ${dropped} · зря ${missed}`,
};
