// Игры на модели шлюза (перенос gateway/src/skills/own/games_skill.rs, этап 10 плана): модель ведёт игру ответом
// `model`, ходы игрока идут обратно в плагин без «Алиса» (`continue`), пока он не скажет «хватит».

// Стоп-слова — на любом языке: игрок по-английски в русском доме тоже может сказать «stop».
const STOP = /^(хватит|стоп|закончим|закончить|выход|выйти|надоело|не хочу( больше)?( играть)?|давай закончим|конец игры)$/;
const STOP_EN = /^(stop|quit|enough|exit|end|end game|end the game|game over|i'?m done|i quit|stop playing|let'?s stop|that'?s enough|no more|i don'?t want to play( anymore)?)$/;

const T = {
  ru: {
    host: [
      "Ты ведёшь голосовую игру «{game}» с одним игроком на умной колонке; всё, что ты пишешь, будет озвучено.",
      "Говори коротко: одна-две фразы за ход, без списков и разметки. Каждый твой ход заканчивай вопросом или",
      "приглашением сделать ход. Следи за правилами и счётом сам. Игра идёт, пока игрок не скажет закончить.",
    ].join("\n"),
    anyGame: "на выбор игрока: викторина, города или загадки",
    playersChoice: "на выбор игрока",
    begin: "Начнём! Объясни правила в одной фразе и сделай первый ход.",
    bye: "Хорошо, поиграем в другой раз.",
  },
  en: {
    host: [
      "You are hosting the voice game “{game}” with one player on a smart speaker; everything you write will be spoken aloud.",
      "Speak in English and keep it short: one or two sentences per turn, no lists or markup. End every turn with a question or",
      "an invitation to make a move. Keep track of the rules and the score yourself. The game goes on until the player says to stop.",
    ].join("\n"),
    anyGame: "player's choice: quiz, cities or riddles",
    playersChoice: "player's choice",
    begin: "Let's begin! Explain the rules in one sentence and make the first move.",
    bye: "Okay, let's play another time.",
  },
};
const t = (name, params) => host.i18n.t(T, name, params);

function normalize(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[’‘]/g, "'").replace(/[^\p{L}\p{N}\s']+/gu, " ").replace(/\s+/g, " ").trim();
}

// Русские слова — как прежде, без апострофа; английские — с ним («i'm done») и без.
function stopped(text) {
  const said = normalize(text);
  return STOP.test(said.replace(/'/g, " ").replace(/\s+/g, " ").trim()) || STOP_EN.test(said);
}

function hostPrompt(game) {
  return t("host", { game });
}

const key = (request) => `game:${request?.device ?? "station"}`;

// «Давай поиграем в города».
export function start({ game, request }) {
  const chosen = String(game ?? "").trim() || t("anyGame");
  host.kv.set(key(request), chosen);
  return {
    model: { system: hostPrompt(chosen), prompt: t("begin"), key: "game", fresh: true },
    continue: { handler: "move" },
  };
}

// Ход игрока — без «Алиса».
export function move({ text, request }) {
  if (stopped(text)) {
    host.kv.delete(key(request));
    return t("bye");
  }
  const game = host.kv.get(key(request)) ?? t("playersChoice");
  return { model: { system: hostPrompt(game), prompt: String(text ?? ""), key: "game" }, continue: true };
}
