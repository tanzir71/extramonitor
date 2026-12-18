package io.github.tanzir71.extramonitor.ui

import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import app.opendisplay.android.R

/**
 * All ExtraMonitor Android overlays (screens android-01 through android-11):
 * - Home (400dp side card on tablets >= 600dp, bottom sheet on phones < 600dp)
 * - Nearby devices permission primer (android-07)
 * - Same number comparison (android-09)
 * - In-use floating ink controls pill bar (android-03)
 * - Link lost dimmed card over frozen last picture (android-04)
 * - Windows USB tethering cable card (android-05)
 * - Settings (android-11)
 */
class ExtraMonitorOverlays(
    private val ctx: Context,
    private val prefs: ExtraMonitorPrefs,
    private val callbacks: Callbacks,
) {
    interface Callbacks {
        fun onScanCode()
        fun onConnectComputer(computer: PairedComputer)
        fun onTypeAddress(address: String)
        fun onOpenKeyboard()
        fun onTogglePointerMode(): Boolean
        fun onLockOrientation(): Boolean
        fun onStepTextSize()
        fun onLeaveSession()
        fun onCancelPairing()
        fun onSettingsChanged()
        fun onRequestNearbyPermission()
        fun onDismissCableCard(computerId: String)
    }

    private var theme = ExtraMonitorTheme(ctx)

    // Root container overlaid above SurfaceView + CursorView
    val container = FrameLayout(ctx)

    private var currentDelayMs: Int? = null
    private var currentPath: String = "Wi-Fi"
    private var keysSupported: Boolean = false
    private var pointerMode: Boolean = false

    fun refreshTheme() {
        theme = ExtraMonitorTheme(ctx)
    }

    fun updateTelemetry(path: String, delayMs: Int?, keys: Boolean) {
        currentPath = path
        currentDelayMs = delayMs
        keysSupported = keys
    }

    fun showHome(nearbyNames: List<PairedComputer> = emptyList()) {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        container.setBackgroundColor(Color.TRANSPARENT)

        // Wallpaper behind home card/sheet
        val bg = ImageView(ctx).apply {
            setImageResource(R.drawable.desk_wallpaper)
            scaleType = ImageView.ScaleType.CENTER_CROP
        }
        container.addView(bg, FrameLayout.LayoutParams(-1, -1))

        val card = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(24f))
            background = if (theme.isTablet) {
                theme.roundedBg(theme.surface, 14f)
            } else {
                android.graphics.drawable.GradientDrawable().apply {
                    setColor(theme.surface)
                    val r = theme.dp(20f).toFloat()
                    cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
                }
            }
        }

        // Header row: mark (tablet) + settings button
        val topRow = LinearLayout(ctx).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        if (theme.isTablet) {
            val mark = ImageView(ctx).apply {
                setImageResource(R.mipmap.ic_launcher)
            }
            topRow.addView(mark, LinearLayout.LayoutParams(theme.dp(28f), theme.dp(28f)))
        }
        topRow.addView(View(ctx), LinearLayout.LayoutParams(0, 1, 1f))
        val gearBtn = theme.quietButton("Settings") { showSettings(nearbyNames) }
        topRow.addView(gearBtn)
        card.addView(topRow)

        val title = TextView(ctx).apply {
            text = "Show which computer here?"
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (theme.isTablet) 26f else 22f)
            setTextColor(theme.ink)
            setPadding(0, theme.dp(16f), 0, theme.dp(16f))
        }
        card.addView(title)

        // Paired + nearby list
        val paired = prefs.pairedComputers()
        val all = paired + nearbyNames.filter { n -> paired.none { it.id == n.id } }
        if (all.isEmpty()) {
            val empty = TextView(ctx).apply {
                text = "Open ExtraMonitor on your computer, or scan the code it shows."
                typeface = theme.sansRegular
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                setTextColor(theme.ink2)
                setPadding(0, theme.dp(8f), 0, theme.dp(20f))
            }
            card.addView(empty)
        } else {
            for (pc in all) {
                val isPaired = paired.any { it.id == pc.id }
                val row = LinearLayout(ctx).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(0, theme.dp(12f), 0, theme.dp(12f))
                }
                val info = LinearLayout(ctx).apply { orientation = LinearLayout.VERTICAL }
                info.addView(TextView(ctx).apply {
                    text = pc.name
                    typeface = theme.sansSemi
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
                    setTextColor(theme.ink)
                })
                if (pc.os.isNotEmpty()) {
                    info.addView(TextView(ctx).apply {
                        text = pc.os
                        typeface = theme.sansRegular
                        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                        setTextColor(theme.ink3)
                    })
                }
                row.addView(info, LinearLayout.LayoutParams(0, -2, 1f))
                val actionBtn = if (isPaired) {
                    theme.primaryButton("Show") { callbacks.onConnectComputer(pc) }
                } else {
                    theme.secondaryButton("Ask to join") { callbacks.onConnectComputer(pc) }
                }
                row.addView(actionBtn)
                card.addView(row)
                card.addView(View(ctx).apply { setBackgroundColor(theme.line) }, LinearLayout.LayoutParams(-1, theme.dp(1f)))
            }
        }

        if (theme.isTablet) {
            card.addView(View(ctx), LinearLayout.LayoutParams(1, 0, 1f))
        } else {
            card.addView(View(ctx), LinearLayout.LayoutParams(1, theme.dp(20f)))
        }

        card.addView(
            theme.secondaryButton("Scan the code on a computer") { callbacks.onScanCode() },
            LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = theme.dp(10f) }
        )

        val addrContainer = LinearLayout(ctx).apply { orientation = LinearLayout.VERTICAL }
        val typeBtn = theme.quietButton("Type an address") {
            addrContainer.removeAllViews()
            val input = EditText(ctx).apply {
                hint = "192.168.0.14"
                typeface = theme.mono
                setTextColor(theme.ink)
                setHintTextColor(theme.ink3)
                background = theme.roundedBg(theme.raised, 6f, theme.lineStrong, 1f)
                setPadding(theme.dp(12f), theme.dp(10f), theme.dp(12f), theme.dp(10f))
                isSingleLine = true
            }
            addrContainer.addView(input, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = theme.dp(8f) })
            addrContainer.addView(theme.primaryButton("Connect") {
                val addr = input.text.toString().trim()
                if (addr.isNotEmpty()) callbacks.onTypeAddress(addr)
            }, LinearLayout.LayoutParams(-1, -2))
        }
        addrContainer.addView(typeBtn, LinearLayout.LayoutParams(-1, -2))
        card.addView(addrContainer)

        val lp = if (theme.isTablet) {
            FrameLayout.LayoutParams(theme.dp(360f), -1, Gravity.START).apply {
                setMargins(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(24f))
            }
        } else {
            FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM)
        }
        container.addView(card, lp)
    }

    fun showPermissionPrimer() {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        val bg = ImageView(ctx).apply {
            setImageResource(R.drawable.desk_wallpaper)
            scaleType = ImageView.ScaleType.CENTER_CROP
        }
        container.addView(bg, FrameLayout.LayoutParams(-1, -1))
        val sheet = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(28f))
            background = theme.roundedBg(theme.surface, 18f)
        }
        sheet.addView(TextView(ctx).apply {
            text = "Android asks about nearby devices next"
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 22f)
            setTextColor(theme.ink)
        })
        sheet.addView(TextView(ctx).apply {
            text = "ExtraMonitor needs it to find your computer on this Wi-Fi. It does not look for anything else."
            typeface = theme.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setTextColor(theme.ink2)
            setPadding(0, theme.dp(10f), 0, theme.dp(24f))
        })
        sheet.addView(theme.primaryButton("Continue") { callbacks.onRequestNearbyPermission() })
        container.addView(
            sheet,
            FrameLayout.LayoutParams(if (theme.isTablet) theme.dp(400f) else -1, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL)
                .apply { setMargins(theme.dp(16f), 0, theme.dp(16f), theme.dp(16f)) }
        )
    }

    fun showSameNumber(computerName: String, number: String) {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        val bg = ImageView(ctx).apply {
            setImageResource(R.drawable.desk_wallpaper)
            scaleType = ImageView.ScaleType.CENTER_CROP
        }
        container.addView(bg, FrameLayout.LayoutParams(-1, -1))
        val sheet = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(28f))
            background = theme.roundedBg(theme.surface, 18f)
        }
        sheet.addView(TextView(ctx).apply {
            text = "$computerName should show this too"
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            setTextColor(theme.ink)
        })
        sheet.addView(TextView(ctx).apply {
            text = number
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, if (theme.isTablet) 64f else 72f)
            setTextColor(theme.ink)
            setPadding(0, theme.dp(16f), 0, theme.dp(16f))
        })
        sheet.addView(TextView(ctx).apply {
            text = "If the numbers match, press Let it join on the computer."
            typeface = theme.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setTextColor(theme.ink2)
            setPadding(0, 0, 0, theme.dp(24f))
        })
        sheet.addView(theme.secondaryButton("They do not match") { callbacks.onCancelPairing() })
        container.addView(
            sheet,
            FrameLayout.LayoutParams(if (theme.isTablet) theme.dp(400f) else -1, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL)
                .apply { setMargins(theme.dp(16f), 0, theme.dp(16f), theme.dp(16f)) }
        )
    }

    fun hideAll() {
        container.removeAllViews()
        container.visibility = View.GONE
    }

    /** Floating ink controls pill bar (android-03-tablet-controls). */
    fun showControlsBar() {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        container.setBackgroundColor(Color.TRANSPARENT)

        val pill = LinearLayout(ctx).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(theme.dp(8f), theme.dp(8f), theme.dp(8f), theme.dp(8f))
            background = theme.roundedBg(0xFF0F1B22.toInt(), 14f)
        }

        fun pillItem(label: String, onClick: () -> Unit): TextView = TextView(ctx).apply {
            text = label
            typeface = theme.sansMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            setTextColor(Color.WHITE)
            minHeight = theme.dp(48f)
            gravity = Gravity.CENTER
            setPadding(theme.dp(12f), 0, theme.dp(12f), 0)
            setOnClickListener { onClick() }
        }

        if (keysSupported) {
            pill.addView(pillItem("Keyboard") { callbacks.onOpenKeyboard() })
        }
        lateinit var touchBtn: TextView
        touchBtn = pillItem(if (pointerMode) "Pointer" else "Touch") {
            pointerMode = callbacks.onTogglePointerMode()
            touchBtn.text = if (pointerMode) "Pointer" else "Touch"
        }
        pill.addView(touchBtn)
        pill.addView(pillItem("Turn") { callbacks.onLockOrientation() })
        pill.addView(pillItem("Text size") { callbacks.onStepTextSize() })

        currentDelayMs?.let { ms ->
            pill.addView(TextView(ctx).apply {
                text = "$ms ms"
                typeface = theme.mono
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                setTextColor(0xFFA3B3BA.toInt())
                setPadding(theme.dp(10f), 0, theme.dp(10f), 0)
            })
        }

        val leave = TextView(ctx).apply {
            text = "Leave"
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            setTextColor(0xFF0F1B22.toInt())
            background = theme.roundedBg(Color.WHITE, 8f)
            minHeight = theme.dp(44f)
            gravity = Gravity.CENTER
            setPadding(theme.dp(16f), 0, theme.dp(16f), 0)
            setOnClickListener { callbacks.onLeaveSession() }
        }
        pill.addView(leave, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = theme.dp(6f) })

        container.addView(
            pill,
            FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply {
                bottomMargin = theme.dp(24f)
            }
        )
    }

    /** Link lost dimmed card over the frozen last picture (android-04-tablet-lost). */
    fun showLinkLost(computerName: String) {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        container.setBackgroundColor(0x880F1B22.toInt())

        val card = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(24f))
            background = theme.roundedBg(theme.surface, 14f)
        }
        card.addView(TextView(ctx).apply {
            text = "Looking for $computerName"
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            setTextColor(theme.ink)
        })
        card.addView(TextView(ctx).apply {
            text = "This is the last picture it sent. It comes back by itself when the computer does."
            typeface = theme.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setTextColor(theme.ink2)
            setPadding(0, theme.dp(8f), 0, theme.dp(20f))
        })
        card.addView(theme.secondaryButton("Leave") { callbacks.onLeaveSession() })

        container.addView(
            card,
            FrameLayout.LayoutParams(theme.dp(340f), -2, Gravity.CENTER)
        )
    }

    /** Windows USB tethering card (android-05-tablet-cable). */
    fun showCableCard(computerId: String) {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        container.setBackgroundColor(0x550F1B22.toInt())

        val card = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(24f))
            background = theme.roundedBg(theme.surface, 14f)
        }
        card.addView(TextView(ctx).apply {
            text = "Use the cable?"
            typeface = theme.sansSemi
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            setTextColor(theme.ink)
        })
        card.addView(TextView(ctx).apply {
            text = "It is steadier than Wi-Fi. Android needs USB tethering turned on for this, and opens the right page."
            typeface = theme.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setTextColor(theme.ink2)
            setPadding(0, theme.dp(8f), 0, theme.dp(20f))
        })
        card.addView(theme.primaryButton("Open the Android page") {
            try {
                ctx.startActivity(Intent("android.settings.TETHER_SETTINGS").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (_: Exception) {
                try {
                    ctx.startActivity(Intent(Settings.ACTION_WIRELESS_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } catch (_: Exception) {}
            }
            hideAll()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = theme.dp(10f) })
        card.addView(theme.quietButton("Stay on Wi-Fi") {
            prefs.suppressCablePrompt(computerId)
            callbacks.onDismissCableCard(computerId)
            hideAll()
        }, LinearLayout.LayoutParams(-1, -2))

        container.addView(card, FrameLayout.LayoutParams(theme.dp(340f), -2, Gravity.CENTER))
    }

    /** Settings view (android-11-phone-settings, 400dp panel on tablet). */
    fun showSettings(nearbyNames: List<PairedComputer> = emptyList()) {
        container.removeAllViews()
        container.visibility = View.VISIBLE
        if (theme.isTablet) {
            val bg = ImageView(ctx).apply {
                setImageResource(R.drawable.desk_wallpaper)
                scaleType = ImageView.ScaleType.CENTER_CROP
            }
            container.addView(bg, FrameLayout.LayoutParams(-1, -1))
        } else {
            container.setBackgroundColor(theme.surface)
        }

        val scroll = ScrollView(ctx).apply {
            setBackgroundColor(theme.surface)
        }
        val list = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(24f), theme.dp(24f), theme.dp(24f), theme.dp(24f))
        }

        val header = LinearLayout(ctx).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, theme.dp(16f))
        }
        header.addView(theme.quietButton("<  Settings") { showHome(nearbyNames) })
        list.addView(header)

        fun toggleRow(label: String, initial: Boolean, onToggle: (Boolean) -> Unit) {
            val row = LinearLayout(ctx).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, theme.dp(14f), 0, theme.dp(14f))
            }
            row.addView(TextView(ctx).apply {
                text = label
                typeface = theme.sansRegular
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
                setTextColor(theme.ink)
            }, LinearLayout.LayoutParams(0, -2, 1f))
            val sw = Switch(ctx).apply {
                isChecked = initial
                setOnCheckedChangeListener { _, checked ->
                    onToggle(checked)
                    callbacks.onSettingsChanged()
                }
            }
            row.addView(sw)
            list.addView(row)
            list.addView(View(ctx).apply { setBackgroundColor(theme.line) }, LinearLayout.LayoutParams(-1, theme.dp(1f)))
        }

        toggleRow("Open full screen at once", prefs.openFullScreen) { prefs.openFullScreen = it }
        toggleRow("Keep the screen awake", prefs.keepAwake) { prefs.keepAwake = it }
        toggleRow("Use 120 Hz while things move", prefs.use120Hz) { prefs.use120Hz = it }
        toggleRow("Dark when the computer sleeps", prefs.darkOnSleep) { prefs.darkOnSleep = it }
        toggleRow("Show the delay", prefs.showDelay) { prefs.showDelay = it }

        list.addView(TextView(ctx).apply {
            text = "Computers"
            typeface = theme.sansMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setTextColor(theme.ink3)
            setPadding(0, theme.dp(24f), 0, theme.dp(8f))
        })

        for (pc in prefs.pairedComputers()) {
            val row = LinearLayout(ctx).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, theme.dp(10f), 0, theme.dp(10f))
            }
            row.addView(TextView(ctx).apply {
                text = pc.name
                typeface = theme.sansSemi
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
                setTextColor(theme.ink)
            }, LinearLayout.LayoutParams(0, -2, 1f))
            row.addView(theme.quietButton("Forget") {
                prefs.forgetComputer(pc.id)
                showSettings(nearbyNames)
            })
            list.addView(row)
            list.addView(View(ctx).apply { setBackgroundColor(theme.line) }, LinearLayout.LayoutParams(-1, theme.dp(1f)))
        }

        list.addView(TextView(ctx).apply {
            text = "ExtraMonitor 1.0.0"
            typeface = theme.sansRegular
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setTextColor(theme.ink3)
            setPadding(0, theme.dp(32f), 0, 0)
        })

        scroll.addView(list)
        val lp = if (theme.isTablet) {
            FrameLayout.LayoutParams(theme.dp(400f), -1, Gravity.START)
        } else {
            FrameLayout.LayoutParams(-1, -1)
        }
        container.addView(scroll, lp)
    }
}
