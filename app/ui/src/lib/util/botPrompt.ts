// Le prompt affiché sur GitHub (docs/PROMPT-BOT.md), tel quel : une seule source, donc jamais deux versions.
export type BotLanguage = "js" | "py";

/** Le bloc à copier, entre ses barrières de code. */
export const promptOf = (doc: string) => /````text\r?\n([\s\S]*?)\r?\n````/.exec(doc)?.[1] ?? "";

export async function botPrompt(idea: string, language: BotLanguage): Promise<string> {
  const doc = (await import("../../../../../docs/PROMPT-BOT.md?raw")).default;
  return `${promptOf(doc)}\nLangage : ${language === "py" ? "Python (bot.py)" : "JavaScript (bot.js)"}.\n${idea.trim()}\n`;
}
