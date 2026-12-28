"""Lance des dés, avec suggestions et un bouton pour relancer.   python exemples/des.py [ligne d'ajout]"""
import random
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, button, row  # noqa: E402

bot = Bot(dir="bot-des", name="Dés", join=sys.argv[1] if len(sys.argv) > 1 else None)


def throw(faces):
    return {"content": f"🎲 **{random.randint(1, faces)}** sur {faces}", "components": [row(button(f"encore:{faces}", "Relancer"))]}


async def faces(i):
    typed = str(i.options.get("faces", ""))
    await i.suggest([n for n in (4, 6, 8, 10, 12, 20, 100) if str(n).startswith(typed)])


@bot.command("dé", "Lance un dé", options=[{"type": "integer", "name": "faces", "description": "Nombre de faces", "min": 2, "max": 1000, "autocomplete": True}], suggest=faces)
async def dice(i):
    await i.reply(**throw(i.options.get("faces", 6)))


@bot.component(re.compile(r"^encore:"))
async def again(i):
    await i.update(**throw(int(i.component_id.split(":")[1])))


@bot.on("memberJoin")
async def hello(d):
    print("Nouveau membre :", d["member"]["userId"][:8])


@bot.on("ready")
async def ready(d):
    print(bot.me["displayName"], "est prêt.", flush=True)


bot.run()
