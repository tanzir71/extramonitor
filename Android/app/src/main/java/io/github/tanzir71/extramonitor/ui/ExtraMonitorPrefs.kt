package io.github.tanzir71.extramonitor.ui

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

data class PairedComputer(
    val id: String,
    val name: String,
    val os: String,
    val print: String,
    val addresses: List<String>,
)

class ExtraMonitorPrefs(ctx: Context) {
    private val sp = ctx.getSharedPreferences("extramonitor_prefs", Context.MODE_PRIVATE)

    var openFullScreen: Boolean
        get() = sp.getBoolean("open_full_screen", true)
        set(v) = sp.edit().putBoolean("open_full_screen", v).apply()

    var keepAwake: Boolean
        get() = sp.getBoolean("keep_awake", true)
        set(v) = sp.edit().putBoolean("keep_awake", v).apply()

    var use120Hz: Boolean
        get() = sp.getBoolean("use_120hz", true)
        set(v) = sp.edit().putBoolean("use_120hz", v).apply()

    var darkOnSleep: Boolean
        get() = sp.getBoolean("dark_on_sleep", true)
        set(v) = sp.edit().putBoolean("dark_on_sleep", v).apply()

    var showDelay: Boolean
        get() = sp.getBoolean("show_delay", false)
        set(v) = sp.edit().putBoolean("show_delay", v).apply()

    var lastComputerName: String
        get() = sp.getString("last_computer_name", "your computer") ?: "your computer"
        set(v) = sp.edit().putString("last_computer_name", v).apply()

    fun cablePromptSuppressed(computerId: String): Boolean =
        sp.getStringSet("no_cable_prompt", emptySet())?.contains(computerId) == true

    fun suppressCablePrompt(computerId: String) {
        val next = HashSet(sp.getStringSet("no_cable_prompt", emptySet()) ?: emptySet())
        next.add(computerId)
        sp.edit().putStringSet("no_cable_prompt", next).apply()
    }

    fun pairedComputers(): List<PairedComputer> {
        val raw = sp.getString("paired_computers", "[]") ?: "[]"
        val arr = try { JSONArray(raw) } catch (_: Exception) { return emptyList() }
        val out = ArrayList<PairedComputer>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            val addrs = ArrayList<String>()
            val a = o.optJSONArray("addresses")
            if (a != null) for (j in 0 until a.length()) addrs.add(a.optString(j))
            out.add(
                PairedComputer(
                    id = o.optString("id"),
                    name = o.optString("name", "Computer"),
                    os = o.optString("os", ""),
                    print = o.optString("print"),
                    addresses = addrs,
                )
            )
        }
        return out
    }

    fun savePairedComputer(pc: PairedComputer) {
        val list = pairedComputers().filter { it.id != pc.id } + pc
        writePaired(list)
    }

    fun forgetComputer(id: String) {
        writePaired(pairedComputers().filter { it.id != id })
    }

    private fun writePaired(list: List<PairedComputer>) {
        val arr = JSONArray()
        for (pc in list) {
            arr.put(JSONObject().apply {
                put("id", pc.id)
                put("name", pc.name)
                put("os", pc.os)
                put("print", pc.print)
                put("addresses", JSONArray(pc.addresses))
            })
        }
        sp.edit().putString("paired_computers", arr.toString()).apply()
    }
}
