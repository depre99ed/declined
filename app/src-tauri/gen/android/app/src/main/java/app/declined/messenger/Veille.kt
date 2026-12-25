package app.declined.messenger

import android.accessibilityservice.AccessibilityServiceInfo
import android.app.KeyguardManager
import android.content.ComponentName
import android.content.Context
import android.content.pm.ApplicationInfo
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.accessibility.AccessibilityManager
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.LocalDate
import java.time.temporal.ChronoUnit

/**
 * Ce qui, sur ce téléphone, pourrait lire l'appli : la même veille que sous Windows pour les logiciels de contrôle à
 * distance. On prévient, on ne bloque rien. Rien n'est envoyé : tout reste entre cette page et la personne.
 */
object Veille {
    private val fil = Handler(Looper.getMainLooper())
    private var lances = false

    /** Au premier affichage, puis à chaque retour : Android ne prévient pas de tout. */
    fun suivre(c: Context) {
        if (!lances) {
            lances = true
            val a = c.getSystemService(AccessibilityManager::class.java)
            val revoir = Runnable { dire(c) }
            a.addAccessibilityStateChangeListener { fil.post(revoir) }
            if (Build.VERSION.SDK_INT >= 33) a.addAccessibilityServicesStateChangeListener { fil.post(revoir) }
        }
        dire(c)
    }

    private fun dire(c: Context) = Natif.dire("controle", "noms" to services(c).filter { !it.getBoolean("trusted") }.map { it.getString("name") }.enJson())

    private fun nom(c: Context, paquet: String): String = runCatching {
        val pm = c.packageManager
        pm.getApplicationLabel(pm.getApplicationInfo(paquet, 0)).toString()
    }.getOrDefault(paquet)

    private fun livreAvecLeTelephone(c: Context, paquet: String): Boolean = runCatching {
        c.packageManager.getApplicationInfo(paquet, 0).flags and (ApplicationInfo.FLAG_SYSTEM or ApplicationInfo.FLAG_UPDATED_SYSTEM_APP) != 0
    }.getOrDefault(false)

    /**
     * Services d'accessibilité allumés. Ils lisent tout ce qui s'affiche et peuvent toucher à la place de la personne : la
     * voie ordinaire des logiciels espions. `trusted` : lecteur d'écran livré avec le téléphone, ou outil déclaré comme tel
     * et venu d'un magasin d'applis. Un espion installé à la main peut se déclarer « outil » : il est signalé quand même.
     */
    fun services(c: Context): List<JSONObject> =
        c.getSystemService(AccessibilityManager::class.java).getEnabledAccessibilityServiceList(AccessibilityServiceInfo.FEEDBACK_ALL_MASK).mapNotNull { s ->
            val i = s.resolveInfo?.serviceInfo ?: return@mapNotNull null
            if (i.packageName == c.packageName) return@mapNotNull null
            val outil = if (Build.VERSION.SDK_INT >= 31) s.isAccessibilityTool else s.feedbackType and (AccessibilityServiceInfo.FEEDBACK_SPOKEN or AccessibilityServiceInfo.FEEDBACK_BRAILLE) != 0
            val sur = livreAvecLeTelephone(c, i.packageName) || outil && duMagasin(c, i.packageName)
            JSONObject().put("name", nom(c, i.packageName)).put("tool", outil).put("trusted", sur)
        }

    private fun duMagasin(c: Context, paquet: String): Boolean = runCatching {
        val par = if (Build.VERSION.SDK_INT >= 30) c.packageManager.getInstallSourceInfo(paquet).installingPackageName
        else @Suppress("DEPRECATION") c.packageManager.getInstallerPackageName(paquet)
        par != null && livreAvecLeTelephone(c, par) && !par.contains("packageinstaller")
    }.getOrDefault(false)

    /** Applis qui reçoivent une copie de toutes les notifications. `livrees` : celles du téléphone (montre, PC relié…), à part. */
    private fun lecteurs(c: Context, livrees: Boolean): List<String> =
        Settings.Secure.getString(c.contentResolver, "enabled_notification_listeners").orEmpty().split(':')
            .mapNotNull { ComponentName.unflattenFromString(it)?.packageName }.distinct()
            .filter { it != c.packageName && livreAvecLeTelephone(c, it) == livrees }.map { nom(c, it) }

    private fun reglage(n: String): String = runCatching {
        ProcessBuilder("getprop", n).start().inputStream.bufferedReader().use { it.readText().trim() }
    }.getOrDefault("")

    /** État du téléphone lui-même. `null` : Android ne le dit pas. */
    fun etat(c: Context): JSONObject {
        val clavier = Settings.Secure.getString(c.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD).orEmpty().substringBefore('/')
        val boot = reglage("ro.boot.verifiedbootstate")
        val ouvert = when {
            boot == "green" || reglage("ro.boot.flash.locked") == "1" -> false
            boot == "orange" || boot == "yellow" || reglage("ro.boot.flash.locked") == "0" -> true
            else -> null
        }
        val racine = listOf("/system/bin/su", "/system/xbin/su", "/sbin/su", "/system/app/Superuser.apk", "/data/adb/magisk", "/debug_ramdisk/su").any { runCatching { File(it).exists() }.getOrDefault(false) } ||
            Build.TAGS.orEmpty().contains("test-keys")
        val age = runCatching { ChronoUnit.DAYS.between(LocalDate.parse(Build.VERSION.SECURITY_PATCH), LocalDate.now()) }.getOrNull()
        return JSONObject()
            .put("accessibility", JSONArray(services(c)))
            .put("listeners", lecteurs(c, false).enJson())
            .put("builtinListeners", lecteurs(c, true).enJson())
            .put("keyboard", if (clavier.isEmpty()) JSONObject.NULL else nom(c, clavier))
            .put("samsung", Build.MANUFACTURER.equals("samsung", true))
            .put("rooted", racine)
            .put("unlocked", ouvert ?: JSONObject.NULL)
            .put("screenLock", c.getSystemService(KeyguardManager::class.java).isDeviceSecure)
            .put("patchDays", age ?: JSONObject.NULL)
    }
}
