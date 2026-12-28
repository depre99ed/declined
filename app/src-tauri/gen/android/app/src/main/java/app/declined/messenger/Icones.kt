package app.declined.messenger

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager

/** Icône de l'appli au choix : une entrée du manifeste par icône, une seule allumée. */
object Icones {
    private val entrees = linkedMapOf("bleu" to "MainActivity", "blanc" to "IconeBlanc", "clair" to "IconeClair", "rouge" to "IconeRouge", "vert" to "IconeVert")
    private var voulue: String? = null

    private fun composant(c: Context, nom: String) = ComponentName(c.packageName, "app.declined.messenger.$nom")

    private fun allumee(c: Context): String = entrees.entries.firstOrNull { (icone, nom) ->
        when (c.packageManager.getComponentEnabledSetting(composant(c, nom))) {
            PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
            PackageManager.COMPONENT_ENABLED_STATE_DEFAULT -> icone == "bleu"
            else -> false
        }
    }?.key ?: "bleu"

    /** `nom` vide : seulement savoir laquelle. */
    fun choisir(c: Context, nom: String): String {
        if (nom in entrees) voulue = nom
        return voulue ?: allumee(c)
    }

    /** En quittant l'appli seulement : Android ferme la fenêtre ouverte par l'entrée qu'on éteint. */
    fun appliquer(c: Context) {
        val nom = voulue ?: return
        voulue = null
        if (nom == allumee(c)) return
        // La nouvelle d'abord : l'appli a toujours une icône.
        for ((icone, entree) in entrees.entries.sortedByDescending { it.key == nom }) {
            val etat = if (icone == nom) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            c.packageManager.setComponentEnabledSetting(composant(c, entree), etat, PackageManager.DONT_KILL_APP)
        }
    }
}
