// Игры на модели шлюза (перенос gateway/src/skills/own/games_skill.rs, этап 10 плана): модель ведёт игру ответом
// `model`, ходы игрока идут обратно в плагин без «Алиса» (`continue`), пока он не скажет «хватит».

// Стоп-слова — на любом языке: игрок по-английски в русском доме тоже может сказать «stop». The packs' stop command
// comes from host.i18n.stop; these are the game's own words for quitting («надоело», «I quit», «ich hör auf»).
const STOP = /^(хватит|стоп|закончим|закончить|выход|выйти|надоело|не хочу( больше)?( играть)?|давай закончим|конец игры)$/;
const STOP_EN = /^(stop|quit|enough|exit|end|end game|end the game|game over|i'?m done|i quit|stop playing|let'?s stop|that'?s enough|no more|i don'?t want to play( anymore)?)$/;
const STOP_MORE = [
  /^(genug|stopp|aufhören|ich hör auf|ich höre auf|ich will nicht mehr( spielen)?|keine lust mehr|spiel beenden|ende|schluss)$/, // de
  /^(basta|para|parar|ya está|ya basta|me rindo|no quiero jugar( más)?|se acabó|terminar|fin del juego)$/, // es
  /^(arrête|stop|ça suffit|j'arrête|j'abandonne|je ne veux plus jouer|fin du jeu|on arrête|terminé)$/, // fr
  /^(chega|para|parar|basta|desisto|não quero mais jogar|não quero jogar|fim de jogo|acabou)$/, // pt
  /^(досить|стоп|вистачить|набридло|не хочу( більше)?( грати)?|давай закінчимо|кінець гри|вихід)$/, // uk
  /^(dur|yeter|bitir|bıktım|oynamak istemiyorum|oyunu bitir|pes ediyorum|tamam bu kadar)$/, // tr
  /^(থামো|থাক|যথেষ্ট|আর খেলব না|খেলা শেষ|আমি আর খেলতে চাই না)$/, // bn
  /^(बस|रुको|बस करो|अब नहीं खेलना|मुझे नहीं खेलना|खेल ख़त्म|खेल खत्म|मैं हार मानता हूँ)$/, // hi
  /^(berhenti|cukup|sudah|udahan|aku menyerah|nggak mau main lagi|tidak mau main lagi|selesai)$/, // id
  /^(tama na|ayoko na|tigil na|suko na ako|ayoko nang maglaro|tapos na)$/, // tl
  /^(بس|رکو|بس کرو|اب نہیں کھیلنا|مجھے نہیں کھیلنا|کھیل ختم)$/, // ur
  /^(dừng|thôi|đủ rồi|không chơi nữa|tôi không muốn chơi nữa|kết thúc|tôi chịu thua)$/, // vi
];

// Homes in the other languages get the host prompt in English, naming the language to play in.
const NAMES = {
  de: "German", es: "Spanish", fr: "French", pt: "Portuguese", uk: "Ukrainian", tr: "Turkish", bn: "Bengali",
  hi: "Hindi", id: "Indonesian", tl: "Tagalog (Filipino)", ur: "Urdu", vi: "Vietnamese",
};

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
    hostIn: [
      "You are hosting the voice game “{game}” with one player on a smart speaker; everything you write will be spoken aloud.",
      "Speak in {language} and keep it short: one or two sentences per turn, no lists or markup. End every turn with a question or",
      "an invitation to make a move. Keep track of the rules and the score yourself. The game goes on until the player says to stop.",
    ].join("\n"),
  },
  de: {
    anyGame: "nach Wahl des Spielers: Quiz, Städte oder Rätsel",
    playersChoice: "nach Wahl des Spielers",
    begin: "Fangen wir an! Erkläre die Regeln in einem Satz und mach den ersten Zug.",
    bye: "Gut, spielen wir ein andermal.",
  },
  es: {
    anyGame: "a elección del jugador: preguntas, ciudades o adivinanzas",
    playersChoice: "a elección del jugador",
    begin: "¡Empecemos! Explica las reglas en una frase y haz la primera jugada.",
    bye: "Vale, jugamos otro día.",
  },
  fr: {
    anyGame: "au choix du joueur : quiz, villes ou devinettes",
    playersChoice: "au choix du joueur",
    begin: "On commence ! Explique les règles en une phrase et joue le premier coup.",
    bye: "D’accord, on jouera une autre fois.",
  },
  pt: {
    anyGame: "à escolha do jogador: quiz, cidades ou adivinhas",
    playersChoice: "à escolha do jogador",
    begin: "Vamos começar! Explique as regras numa frase e faça a primeira jogada.",
    bye: "Tudo bem, jogamos outra vez.",
  },
  uk: {
    anyGame: "на вибір гравця: вікторина, міста або загадки",
    playersChoice: "на вибір гравця",
    begin: "Почнімо! Поясни правила одним реченням і зроби перший хід.",
    bye: "Добре, пограємо іншим разом.",
  },
  tr: {
    anyGame: "oyuncunun seçimi: bilgi yarışması, şehirler ya da bilmeceler",
    playersChoice: "oyuncunun seçimi",
    begin: "Başlayalım! Kuralları tek cümleyle anlat ve ilk hamleyi yap.",
    bye: "Tamam, başka zaman oynarız.",
  },
  bn: {
    anyGame: "খেলোয়াড়ের পছন্দ: কুইজ, শহর বা ধাঁধা",
    playersChoice: "খেলোয়াড়ের পছন্দ",
    begin: "শুরু করি! এক বাক্যে নিয়ম বলো আর প্রথম চাল দাও।",
    bye: "ঠিক আছে, অন্য সময় খেলব।",
  },
  hi: {
    anyGame: "खिलाड़ी की पसंद: क्विज़, शहर या पहेलियाँ",
    playersChoice: "खिलाड़ी की पसंद",
    begin: "चलो शुरू करें! एक वाक्य में नियम बताओ और पहली चाल चलो।",
    bye: "ठीक है, फिर कभी खेलेंगे।",
  },
  id: {
    anyGame: "pilihan pemain: kuis, kota, atau teka-teki",
    playersChoice: "pilihan pemain",
    begin: "Ayo mulai! Jelaskan aturannya dalam satu kalimat dan buat langkah pertama.",
    bye: "Oke, kita main lain kali.",
  },
  tl: {
    anyGame: "pinili ng manlalaro: quiz, mga lungsod o mga bugtong",
    playersChoice: "pinili ng manlalaro",
    begin: "Simulan na natin! Ipaliwanag ang mga patakaran sa isang pangungusap at gawin ang unang tira.",
    bye: "Sige, sa susunod na lang tayo maglaro.",
  },
  ur: {
    anyGame: "کھلاڑی کی پسند: کوئز، شہر یا پہیلیاں",
    playersChoice: "کھلاڑی کی پسند",
    begin: "چلو شروع کریں! ایک جملے میں اصول بتاؤ اور پہلی چال چلو۔",
    bye: "ٹھیک ہے، پھر کبھی کھیلیں گے۔",
  },
  vi: {
    anyGame: "người chơi chọn: đố vui, nối tên thành phố hoặc câu đố",
    playersChoice: "người chơi chọn",
    begin: "Bắt đầu nào! Hãy giải thích luật trong một câu và đi nước đầu tiên.",
    bye: "Được rồi, để lần khác mình chơi nhé.",
  },
};
const t = (name, params) => host.i18n.t(T, name, params);

function normalize(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[’‘]/g, "'").replace(/[^\p{L}\p{M}\p{N}\s']+/gu, " ").replace(/\s+/g, " ").trim();
}

// Русские слова — как прежде, без апострофа; английские — с ним («i'm done») и без.
function stopped(text) {
  const said = normalize(text);
  return (
    STOP.test(said.replace(/'/g, " ").replace(/\s+/g, " ").trim()) ||
    STOP_EN.test(said) ||
    STOP_MORE.some((words) => words.test(said)) ||
    host.i18n.stop(String(text ?? ""))
  );
}

// The prompt in Russian or English for those homes; for the rest, in English naming the home's language.
function hostPrompt(game) {
  const language = NAMES[host.i18n.locale];
  return language ? T.en.hostIn.replace("{game}", game).replace("{language}", language) : t("host", { game });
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
