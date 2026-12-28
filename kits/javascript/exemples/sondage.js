// Un sondage avec boutons, une commande sur un message, et un formulaire.   node exemples/sondage.js [ligne d'ajout]
const { Bot, row, button, field, input } = require("../declined.js");

const bot = new Bot({ dir: "bot-sondage", name: "Sondage", join: process.argv[2] });
const votes = new Map(); // message → Map(personne → réponse)

const draw = (question, v) => {
  const n = (x) => [...v.values()].filter((y) => y === x).length;
  return { embeds: [{ title: question, description: `Oui : **${n("oui")}** · Non : **${n("non")}**` }], components: [row(button("vote:oui", "Oui", "success"), button("vote:non", "Non", "danger"))] };
};

bot.command({ name: "sondage", description: "Pose une question au salon", options: [{ type: "string", name: "question", description: "La question", required: true, maxLength: 200 }] }, async (i) => {
  const m = await i.reply(draw(i.options.question, new Map()));
  votes.set(m.id, { question: i.options.question, v: new Map() });
});

bot.component(/^vote:/, async (i) => {
  const s = votes.get(i.messageId);
  if (!s) return i.reply({ content: "Ce sondage date d'avant mon redémarrage.", ephemeral: true });
  s.v.set(i.userId, i.componentId.split(":")[1]);
  await i.update(draw(s.question, s.v));
});

bot.messageCommand("Compter les mots", (i) => i.reply({ content: `${i.target.content.split(/\s+/).filter(Boolean).length} mots.`, ephemeral: true }));

bot.command("avis", "Donne ton avis en privé", (i) => i.form({ id: "avis", title: "Ton avis", components: [field("Qu'en penses-tu ?", input("texte", { multiline: true, max: 500 }))] }));
bot.form("avis", (i) => i.reply({ content: `Merci ! Tu as écrit ${i.values.texte.length} caractères.`, ephemeral: true }));

bot.start().then(() => console.log(`${bot.me.displayName} est prêt.`), (e) => { console.error(e.message); process.exit(1); });
