package app.opendisplay.android.net

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import app.opendisplay.android.Log
import app.opendisplay.android.protocol.WireProtocol
import io.github.tanzir71.extramonitor.ui.PairedComputer

/**
 * Bonjour/mDNS advertisement and Wi-Fi peer discovery:
 * - Advertises `_opensidecar._tcp` (OpenDisplay compatibility) AND `_extramonitor._tcp`
 *   so ExtraMonitor desktop computers immediately see this phone/tablet on the same Wi-Fi.
 * - Browses `_extramonitor._tcp` so ExtraMonitor desktop computers on the same Wi-Fi
 *   appear on the home screen automatically without typing an address.
 */
class Advertiser(context: Context) {
    private val appCtx = context.applicationContext
    private val nsd = appCtx.getSystemService(Context.NSD_SERVICE) as NsdManager
    private var registration: NsdManager.RegistrationListener? = null
    private var xmRegistration: NsdManager.RegistrationListener? = null
    private var discovery: NsdManager.DiscoveryListener? = null
    private val main = android.os.Handler(android.os.Looper.getMainLooper())
    private var retries = 0
    private val discovered = LinkedHashMap<String, PairedComputer>()
    private var myInstallId: String = ""

    var registeredName: String? = null
        private set

    fun register(name: String, installId: String, port: Int = WireProtocol.TCP_PORT) {
        main.removeCallbacksAndMessages(null)
        retries = 0
        myInstallId = installId
        registerOnce(name, installId, port)
        registerExtraMonitor(name, installId, port)
    }

    private fun registerOnce(name: String, installId: String, port: Int) {
        unregisterQuietly()
        val info = NsdServiceInfo().apply {
            serviceName = name
            serviceType = WireProtocol.SERVICE_TYPE
            setPort(port)
            setAttribute("id", installId)
            setAttribute("pv", WireProtocol.VERSION.toString())
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(info: NsdServiceInfo) {
                registeredName = info.serviceName
                Log.i(TAG, "advertising '${info.serviceName}' as ${WireProtocol.SERVICE_TYPE}")
                if (info.serviceName != name && retries < MAX_RETRIES && registration === this) {
                    retries++
                    main.postDelayed({
                        if (registration === this) registerOnce(name, installId, port)
                    }, RETRY_DELAY_MS)
                }
            }

            override fun onRegistrationFailed(info: NsdServiceInfo, errorCode: Int) {
                Log.w(TAG, "NSD registration failed: $errorCode")
            }

            override fun onServiceUnregistered(info: NsdServiceInfo) {}
            override fun onUnregistrationFailed(info: NsdServiceInfo, errorCode: Int) {}
        }
        registration = listener
        nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
    }

    private fun registerExtraMonitor(name: String, installId: String, port: Int) {
        unregisterXmQuietly()
        val isTablet = appCtx.resources.configuration.smallestScreenWidthDp >= 600
        val info = NsdServiceInfo().apply {
            serviceName = name
            serviceType = EXTRAMONITOR_SERVICE_TYPE
            setPort(port)
            setAttribute("id", installId)
            setAttribute("name", name)
            setAttribute("kind", if (isTablet) "tablet" else "phone")
            setAttribute("os", "Android")
            setAttribute("role", "extra")
            setAttribute("v", "1")
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(info: NsdServiceInfo) {
                Log.i(TAG, "advertising '${info.serviceName}' as $EXTRAMONITOR_SERVICE_TYPE")
            }

            override fun onRegistrationFailed(info: NsdServiceInfo, errorCode: Int) {
                Log.w(TAG, "ExtraMonitor NSD registration failed: $errorCode")
            }

            override fun onServiceUnregistered(info: NsdServiceInfo) {}
            override fun onUnregistrationFailed(info: NsdServiceInfo, errorCode: Int) {}
        }
        xmRegistration = listener
        try {
            nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (e: Exception) {
            Log.w(TAG, "ExtraMonitor NSD register: $e")
        }
    }

    /** Browse `_extramonitor._tcp.` on the local Wi-Fi and deliver live computer list updates on the main thread. */
    fun startBrowsing(onChanged: (List<PairedComputer>) -> Unit) {
        stopBrowsing()
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {}
            override fun onDiscoveryStopped(serviceType: String) {}
            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                Log.w(TAG, "NSD browse start failed: $errorCode")
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}

            override fun onServiceFound(service: NsdServiceInfo) {
                @Suppress("DEPRECATION")
                nsd.resolveService(service, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {}
                    override fun onServiceResolved(info: NsdServiceInfo) {
                        val attrs = info.attributes
                        fun attr(k: String): String =
                            attrs[k]?.toString(Charsets.UTF_8)?.trim().orEmpty()
                        val id = attr("id").ifEmpty { info.serviceName }
                        if (id == myInstallId) return
                        val role = attr("role").lowercase()
                        if (role == "extra") return
                        val name = attr("name").ifEmpty { info.serviceName }
                        val os = attr("os").ifEmpty { "On this Wi-Fi" }
                        @Suppress("DEPRECATION")
                        val host = info.host?.hostAddress ?: return
                        val pc = PairedComputer(
                            id = id,
                            name = name,
                            os = os,
                            print = attr("print"),
                            addresses = listOf("$host:${info.port}"),
                        )
                        main.post {
                            discovered[id] = pc
                            onChanged(discovered.values.toList())
                        }
                    }
                })
            }

            override fun onServiceLost(service: NsdServiceInfo) {
                main.post {
                    val before = discovered.size
                    discovered.entries.removeAll { it.value.name == service.serviceName || it.key == service.serviceName }
                    if (discovered.size != before) {
                        onChanged(discovered.values.toList())
                    }
                }
            }
        }
        discovery = listener
        try {
            nsd.discoverServices(EXTRAMONITOR_SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (e: Exception) {
            Log.w(TAG, "NSD browse failed: $e")
        }
    }

    fun stopBrowsing() {
        val d = discovery ?: return
        discovery = null
        discovered.clear()
        try {
            nsd.stopServiceDiscovery(d)
        } catch (_: Exception) {
        }
    }

    fun unregister() {
        main.removeCallbacksAndMessages(null)
        unregisterQuietly()
        unregisterXmQuietly()
        stopBrowsing()
    }

    private fun unregisterQuietly() {
        val listener = registration ?: return
        registration = null
        registeredName = null
        try {
            nsd.unregisterService(listener)
        } catch (e: IllegalArgumentException) {
            Log.w(TAG, "NSD unregister: $e")
        }
    }

    private fun unregisterXmQuietly() {
        val listener = xmRegistration ?: return
        xmRegistration = null
        try {
            nsd.unregisterService(listener)
        } catch (_: IllegalArgumentException) {
        }
    }

    private companion object {
        const val TAG = "ExtraMonitor"
        const val EXTRAMONITOR_SERVICE_TYPE = "_extramonitor._tcp."
        const val MAX_RETRIES = 6
        const val RETRY_DELAY_MS = 5000L
    }
}
