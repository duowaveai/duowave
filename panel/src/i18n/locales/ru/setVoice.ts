// Тексты одного интерфейса (docs/plans/one-interface.md): setVoice, страница «Голос и слух» (доска SetVoice).

export default {
    hearing: 'Слух',
    /** Under the choice while «В облаке» would be DuoWave by subscription: said before the tap that sends sound out. */
    duowaveHears: 'В облаке слышит DuoWave по подписке. Звук ваших фраз пойдёт в облако DuoWave.',
    bridge: 'Слушать через интернет, пока скачивается',
    choose: 'Выбрать',
    downloadModel: (title: string) => `Скачать ${title}`,
    languageNeeds: (language: string) => `Для языка «${language}» нужна другая модель`,
    languageNeedsSub: 'Она скачается один раз и встанет сама',
    change: 'Изменить',
    aliceVoice: 'Алиса',
    samplePhrase: 'Привет! Так звучит голос, которым я отвечаю.',
};
