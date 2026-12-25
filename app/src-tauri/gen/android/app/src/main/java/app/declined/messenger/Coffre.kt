package app.declined.messenger

import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import java.security.KeyStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Clés gardées par le matériel d'Android (Keystore, puce StrongBox si le téléphone en a une) : elles n'en sortent
 * jamais. L'une ne sert qu'après une empreinte, pour chaque usage ; ajouter une empreinte au téléphone la détruit.
 */
object Coffre {
    private const val LIBRE = "declined.ouverture.1"
    private const val EMPREINTE = "declined.empreinte.1"
    private const val IV = 12

    private val clefs get() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    fun sceller(empreinte: Boolean, clair: ByteArray): ByteArray? {
        oublier() // une seule façon d'ouvrir à la fois
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, creer(empreinte))
        val sur = (if (empreinte) demander(c, "Ouvrir Declined avec ton empreinte") else c) ?: return null
        return sur.iv + sur.doFinal(clair)
    }

    fun ouvrir(empreinte: Boolean, scelle: ByteArray): ByteArray? {
        if (scelle.size <= IV) return null
        val clef = clefs.getKey(if (empreinte) EMPREINTE else LIBRE, null) as? SecretKey ?: return null
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        try {
            c.init(Cipher.DECRYPT_MODE, clef, GCMParameterSpec(128, scelle, 0, IV))
        } catch (_: KeyPermanentlyInvalidatedException) {
            oublier()
            return null
        }
        val sur = (if (empreinte) demander(c, "Ouvrir Declined") else c) ?: return null
        return sur.doFinal(scelle, IV, scelle.size - IV)
    }

    fun oublier() {
        for (n in listOf(LIBRE, EMPREINTE)) runCatching { clefs.deleteEntry(n) }
    }

    /** `ready`, `none` (aucune enregistrée) ou `missing` (pas de lecteur sûr). */
    fun lecteur(): String {
        val m = DeclinedApp.ici.getSystemService(BiometricManager::class.java) ?: return "missing"
        @Suppress("DEPRECATION")
        val r = if (Build.VERSION.SDK_INT >= 30) m.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG) else m.canAuthenticate()
        return when (r) {
            BiometricManager.BIOMETRIC_SUCCESS -> "ready"
            BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> "none"
            else -> "missing"
        }
    }

    private fun creer(empreinte: Boolean): SecretKey {
        val s = KeyGenParameterSpec.Builder(if (empreinte) EMPREINTE else LIBRE, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        if (empreinte) {
            s.setUserAuthenticationRequired(true).setInvalidatedByBiometricEnrollment(true).setUnlockedDeviceRequired(true)
            if (Build.VERSION.SDK_INT >= 30) s.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
        }
        val g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        return try {
            g.init(s.setIsStrongBoxBacked(true).build())
            g.generateKey()
        } catch (_: StrongBoxUnavailableException) {
            g.init(s.setIsStrongBoxBacked(false).build())
            g.generateKey()
        }
    }

    /** Montre la fenêtre d'Android et attend. Jamais appelé sur le fil de l'interface. */
    private fun demander(c: Cipher, titre: String): Cipher? {
        val w = Etat.fenetre ?: return null
        val fini = CountDownLatch(1)
        val stop = CancellationSignal()
        var r: Cipher? = null
        w.runOnUiThread {
            val p = BiometricPrompt.Builder(w).setTitle(titre).setNegativeButton("Mot de passe", w.mainExecutor) { _, _ -> fini.countDown() }
            if (Build.VERSION.SDK_INT >= 30) p.setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
            p.build().authenticate(BiometricPrompt.CryptoObject(c), stop, w.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(ok: BiometricPrompt.AuthenticationResult) {
                    r = ok.cryptoObject?.cipher
                    fini.countDown()
                }

                override fun onAuthenticationError(code: Int, texte: CharSequence) = fini.countDown()
            })
        }
        if (!fini.await(2, TimeUnit.MINUTES)) stop.cancel()
        return r
    }
}
