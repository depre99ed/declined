"""Un bot écrit pour Discord (discord.py), qui tourne sur Declined grâce au pont. Seules les deux lignes marquées changent.

    pip install discord.py        python exemples/discord_bot.py [ligne d'ajout]
"""
import datetime
import io
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import discord  # noqa: E402
from discord import app_commands  # noqa: E402
from discord.ext import commands, tasks  # noqa: E402

import pont_discord  # noqa: E402

pont_discord.installer(dir="bot-discord", name="Venu de Discord", join=sys.argv[1] if len(sys.argv) > 1 else None)  # ←

intents = discord.Intents.default()
intents.members = intents.message_content = True
bot = commands.Bot(command_prefix="!", intents=intents)


class Avis(discord.ui.Modal, title="Ton avis"):
    texte = discord.ui.TextInput(label="Dis-nous tout", style=discord.TextStyle.paragraph, min_length=3, max_length=300)

    async def on_submit(self, interaction):
        await interaction.response.send_message(f"Merci {interaction.user.mention} : {self.texte.value}", ephemeral=True)


class Panneau(discord.ui.View):
    """Des boutons qui marchent encore après un redémarrage."""

    def __init__(self):
        super().__init__(timeout=None)

    @discord.ui.button(label="Compter", style=discord.ButtonStyle.primary, custom_id="compter")
    async def compter(self, interaction, bouton):
        e = interaction.message.embeds[0]
        n = int(e.footer.text.split()[0]) + 1
        await interaction.response.edit_message(embed=e.set_footer(text=f"{n} clic(s)"))

    @discord.ui.button(label="Donner son avis", custom_id="avis")
    async def avis(self, interaction, bouton):
        await interaction.response.send_modal(Avis())

    @discord.ui.select(placeholder="Une couleur", custom_id="couleur", options=[discord.SelectOption(label=c, value=c) for c in ("Rouge", "Vert")])
    async def couleur(self, interaction, menu):
        await interaction.response.defer(ephemeral=True, thinking=True)
        await interaction.followup.send(f"Tu as choisi {menu.values[0]}.", ephemeral=True)


@bot.event
async def setup_hook():
    bot.add_view(Panneau())
    await bot.tree.sync()
    horloge.start()


@tasks.loop(minutes=30)
async def horloge():
    print("Toujours là.", flush=True)


@bot.event
async def on_ready():
    print("Prêt :", bot.user, [g.name for g in bot.guilds], flush=True)


@bot.event
async def on_member_join(member):
    await member.send(f"Bienvenue sur {member.guild.name} !")


@bot.tree.command(description="Pose le panneau")
async def panneau(interaction: discord.Interaction):
    image = discord.File(io.BytesIO(b"Bonjour"), "note.txt")
    e = discord.Embed(title="Panneau", description=f"Demandé par {interaction.user.mention}", color=0x3B6EF5).set_footer(text="0 clic(s)")
    await interaction.response.send_message(embed=e, view=Panneau(), file=image)


sanction = app_commands.Group(name="sanction", description="Modération", default_permissions=discord.Permissions(moderate_members=True))
bot.tree.add_command(sanction)


@sanction.command(description="Exclut quelqu'un")
@app_commands.describe(membre="Qui", minutes="Combien de temps")
async def exclure(interaction: discord.Interaction, membre: discord.Member, minutes: app_commands.Range[int, 1, 60] = 5):
    try:
        await membre.timeout(discord.utils.utcnow() + datetime.timedelta(minutes=minutes), reason="Exemple")
    except discord.Forbidden as e:
        return await interaction.response.send_message(f"Refusé : {e.text}", ephemeral=True)
    await interaction.response.send_message(f"{membre.display_name} est exclu {minutes} min.")


@bot.tree.command(description="Donne ou retire un rôle")
async def role(interaction: discord.Interaction, membre: discord.Member, role: discord.Role):
    await (membre.remove_roles(role) if role in membre.roles else membre.add_roles(role))
    await interaction.response.send_message("C'est fait.", ephemeral=True)


@bot.tree.command(description="Cherche un fruit")
async def fruit(interaction: discord.Interaction, nom: str):
    await interaction.response.send_message(nom)


@fruit.autocomplete("nom")
async def fruits(interaction, debut):
    return [app_commands.Choice(name=f, value=f) for f in ("Pomme", "Poire", "Prune") if f.lower().startswith(debut.lower())]


@bot.tree.context_menu(name="Compter les mots")
async def mots(interaction: discord.Interaction, message: discord.Message):
    await interaction.response.send_message(f"{len(message.content.split())} mots", ephemeral=True)


@bot.command()
async def ping(ctx):
    """!ping, dans un salon ouvert au bot."""
    m = await ctx.reply("pong")
    await m.add_reaction("🏓")


if __name__ == "__main__":
    bot.run("declined")  # ← le jeton ne sert plus
