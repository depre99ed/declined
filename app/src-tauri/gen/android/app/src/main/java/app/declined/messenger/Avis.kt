package app.declined.messenger

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.PowerManager
import androidx.core.app.NotificationCompat

/** Notifications. Sur l'écran verrouillé : « Nouveau message », jamais un nom ni un texte. */
object Avis {
    const val LIAISON = "liaison"
    const val MESSAGES = "messages"
    const val APPELS = "appels"
    const val EN_COURS = "appel_en_cours"
    // Android fige la vibration d'une catégorie à sa création : une seconde, muette, pour les deux cas.
    const val MESSAGES_CALMES = "messages_sans_vibration"
    const val APPELS_CALMES = "appels_sans_vibration"

    const val N_LIAISON = 1
    const val N_APPEL = 2
    const val N_SONNERIE = 3
    private const val N_OUVRIR = 4
    private const val N_MESSAGE = 5

    private fun service(c: Context) = c.getSystemService(NotificationManager::class.java)

    fun canaux(c: Context) {
        val sonnerie = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
        service(c).createNotificationChannels(
            listOf(
                canal(MESSAGES, "Messages", NotificationManager.IMPORTANCE_HIGH, "Messages privés, mentions et demandes d'amis."),
                canal(APPELS, "Appels", NotificationManager.IMPORTANCE_HIGH, "Quelqu'un t'appelle.").apply {
                    setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE), sonnerie)
                    vibrationPattern = longArrayOf(0, 700, 900)
                    enableVibration(true)
                },
                canal(MESSAGES_CALMES, "Messages sans vibration", NotificationManager.IMPORTANCE_HIGH, "En mode fantôme, ou quand les vibrations sont coupées.").apply { enableVibration(false) },
                canal(APPELS_CALMES, "Appels sans vibration", NotificationManager.IMPORTANCE_HIGH, "Quand les vibrations sont coupées.").apply {
                    setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE), sonnerie)
                    enableVibration(false)
                },
                canal(EN_COURS, "Appel en cours", NotificationManager.IMPORTANCE_LOW, "Visible pendant tes appels."),
                canal(LIAISON, "Rester joignable", NotificationManager.IMPORTANCE_MIN, "Garde la liaison avec tes amis quand l'appli n'est pas à l'écran."),
            ),
        )
    }

    private fun canal(id: String, nom: String, importance: Int, texte: String) = NotificationChannel(id, nom, importance).apply {
        description = texte
        lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        setShowBadge(id != EN_COURS && id != LIAISON)
    }

    fun ouvrir(c: Context, code: Int, extra: Pair<String, String>? = null): PendingIntent {
        val i = Intent(c, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        extra?.let { i.putExtra(it.first, it.second).putExtra("jeton", Etat.jeton) }
        return PendingIntent.getActivity(c, code, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    /** `setLocalOnly` : pas recopiée sur une montre, ce qui la ferait passer par les services de Google. */
    fun base(c: Context, canal: String): NotificationCompat.Builder =
        NotificationCompat.Builder(c, canal).setSmallIcon(R.drawable.ic_avis).setColor(c.getColor(R.color.accent)).setLocalOnly(true).setShowWhen(true).setAllowSystemGeneratedContextualActions(false)

    private class Recu(val titre: String, val texte: String, val vibre: Boolean, val quand: Long)
    /** Ce qui est affiché en ce moment, par conversation : seulement en mémoire, oublié avec la notification. */
    private val recus = HashMap<String, Recu>()

    /** Téléphone verrouillé, ou écran éteint d'un téléphone à code : le verrou peut n'arriver que quelques secondes après. */
    private fun verrouille(c: Context): Boolean {
        val k = c.getSystemService(KeyguardManager::class.java)
        return Ecran.actif || k.isKeyguardLocked || k.isDeviceSecure && !c.getSystemService(PowerManager::class.java).isInteractive
    }

    fun message(c: Context, titre: String, texte: String, salon: String, vibre: Boolean) = synchronized(recus) {
        val r = Recu(titre, texte, vibre, System.currentTimeMillis())
        recus[salon] = r
        poser(c, salon, r, verrouille(c), false)
    }

    /**
     * `cache` : ni nom ni texte, dans la notification elle-même. La « version publique » ne suffit pas : si Android est réglé
     * pour tout montrer sur l'écran verrouillé, il affiche la version complète, et une appli ne peut pas l'en empêcher.
     */
    private fun poser(c: Context, salon: String, r: Recu, cache: Boolean, muet: Boolean) {
        val canal = if (r.vibre) MESSAGES else MESSAGES_CALMES
        val public = base(c, canal).setContentTitle("Declined").setContentText("Nouveau message").setWhen(r.quand).build()
        val n = base(c, canal)
            .setContentTitle(if (cache) "Declined" else r.titre)
            .setContentText(if (cache) "Nouveau message" else r.texte)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(public)
            .setWhen(r.quand)
            .setAutoCancel(true)
            .setGroup("message-$salon")
            .setOnlyAlertOnce(muet)
            .setContentIntent(ouvrir(c, salon.hashCode(), "salon" to salon))
        if (!cache) n.setStyle(NotificationCompat.BigTextStyle().bigText(r.texte))
        // Une par conversation : la suivante remplace la précédente.
        service(c).notify("message:$salon", N_MESSAGE, n.build())
    }

    /** Écran éteint : les noms et les textes déjà affichés disparaissent. Déverrouillé : ils reviennent, sans bruit. */
    fun masquer(c: Context, cache: Boolean) = synchronized(recus) {
        val la = service(c).activeNotifications.filter { it.id == N_MESSAGE }.mapNotNull { it.tag?.removePrefix("message:") }.toSet()
        recus.keys.retainAll(la)
        recus.forEach { (salon, r) -> poser(c, salon, r, cache, true) }
    }

    /** Coffre fermé après un redémarrage : sans la personne, rien ne peut arriver. */
    fun aOuvrir(c: Context) {
        val n = base(c, MESSAGES)
            .setContentTitle("Declined est verrouillée")
            .setContentText("Ouvre-la pour recevoir tes messages et tes appels.")
            .setSilent(true)
            .setAutoCancel(true)
            .setGroup("ouvrir")
            .setContentIntent(ouvrir(c, 0))
            .build()
        service(c).notify(N_OUVRIR, n)
    }

    fun effacer(c: Context) = synchronized(recus) {
        recus.clear()
        val s = service(c)
        s.activeNotifications.filter { it.id == N_MESSAGE || it.id == N_OUVRIR }.forEach { s.cancel(it.tag, it.id) }
    }
}
