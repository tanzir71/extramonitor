package app.opendisplay.android.net

import android.os.Build
import app.opendisplay.android.Log
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.Security
import java.security.cert.X509Certificate
import java.util.Base64
import javax.net.ssl.KeyManager
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager

/**
 * Mutual TLS 1.3 link beside [AccessoryLink] (`03-SECURITY.md`).
 * Installs Conscrypt on Android 8 and 9 (API < 29) where platform TLS 1.3 is absent.
 * Verifies peer certificate SHA-256 print against the paired computers store.
 */
class TlsLink(private val socket: SSLSocket) : Link {
    override val input: InputStream = socket.inputStream
    override val output: OutputStream = socket.outputStream
    override val transport: String = "WiFi"
    override val remote: String = "TLS ${socket.remoteSocketAddress}"
    override fun close() = socket.close()

    companion object {
        const val SECURE_PORT = 9010
        const val POINTER_PORT = 9011
        const val PAIRING_PORT = 9012

        @Volatile private var conscryptInstalled = false

        fun ensureTls13Provider() {
            if (Build.VERSION.SDK_INT < 29 && !conscryptInstalled) {
                try {
                    val provider = org.conscrypt.Conscrypt.newProvider()
                    Security.insertProviderAt(provider, 1)
                    conscryptInstalled = true
                    Log.i("TlsLink", "Installed Conscrypt TLS 1.3 provider on API ${Build.VERSION.SDK_INT}")
                } catch (e: Throwable) {
                    Log.w("TlsLink", "Conscrypt install failed: ${e.message}")
                }
            }
        }

        fun certPrint(cert: X509Certificate): ByteArray =
            MessageDigest.getInstance("SHA-256").digest(cert.encoded)

        fun certPrintB64(cert: X509Certificate): String =
            Base64.getUrlEncoder().withoutPadding().encodeToString(certPrint(cert))

        /** Compute `SHA256("extramonitor-commit-v1" || Na || Pc || Pt)` (`03-SECURITY.md`). */
        fun computeCommit(na: ByteArray, pc: ByteArray, pt: ByteArray): ByteArray {
            val md = MessageDigest.getInstance("SHA-256")
            md.update("extramonitor-commit-v1".toByteArray(Charsets.UTF_8))
            md.update(na)
            md.update(pc)
            md.update(pt)
            return md.digest()
        }

        /** Compute 4-digit pairing number formatted `"38 14"` (`03-SECURITY.md`). */
        fun computeNumber(na: ByteArray, nt: ByteArray, pc: ByteArray, pt: ByteArray): String {
            val md = MessageDigest.getInstance("SHA-256")
            md.update("extramonitor-number-v1".toByteArray(Charsets.UTF_8))
            md.update(na)
            md.update(nt)
            md.update(pc)
            md.update(pt)
            val d = md.digest()
            val raw = (((d[0].toInt() and 0xFF) shl 24) or
                ((d[1].toInt() and 0xFF) shl 16) or
                ((d[2].toInt() and 0xFF) shl 8) or
                (d[3].toInt() and 0xFF)).toLong() and 0xFFFFFFFFL
            val n = (raw % 10000L).toInt()
            return "%02d %02d".format(n / 100, n % 100)
        }

        /** Build an SSLContext enforcing TLS 1.3 with custom certificate-print pinning. */
        fun buildContext(keyManagers: Array<KeyManager>?, allowedPrints: Set<String>?): SSLContext {
            ensureTls13Provider()
            val tm = object : X509TrustManager {
                override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) {
                    checkPrint(chain)
                }
                override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
                    checkPrint(chain)
                }
                override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
                private fun checkPrint(chain: Array<X509Certificate>) {
                    if (chain.isEmpty()) throw java.security.cert.CertificateException("empty certificate chain")
                    if (allowedPrints != null) {
                        val p = certPrintB64(chain[0])
                        if (!allowedPrints.contains(p)) {
                            throw java.security.cert.CertificateException("unknown peer print")
                        }
                    }
                }
            }
            val ctx = SSLContext.getInstance("TLSv1.3")
            ctx.init(keyManagers, arrayOf<TrustManager>(tm), SecureRandom())
            return ctx
        }
    }
}
