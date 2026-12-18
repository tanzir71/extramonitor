package io.github.tanzir71.extramonitor.ui

import android.content.Context
import android.content.res.Configuration
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.util.TypedValue
import android.view.Gravity
import android.widget.Button
import androidx.core.content.res.ResourcesCompat
import app.opendisplay.android.R

class ExtraMonitorTheme(private val ctx: Context) {
    val isDark: Boolean =
        (ctx.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
    val isTablet: Boolean = ctx.resources.configuration.smallestScreenWidthDp >= 600

    val ground: Int get() = if (isDark) ExtraMonitorColors.Dark.ground else ExtraMonitorColors.ground
    val desk: Int get() = if (isDark) ExtraMonitorColors.Dark.desk else ExtraMonitorColors.desk
    val surface: Int get() = if (isDark) ExtraMonitorColors.Dark.surface else ExtraMonitorColors.surface
    val raised: Int get() = if (isDark) ExtraMonitorColors.Dark.raised else ExtraMonitorColors.raised
    val line: Int get() = if (isDark) ExtraMonitorColors.Dark.line else ExtraMonitorColors.line
    val lineStrong: Int get() = if (isDark) ExtraMonitorColors.Dark.lineStrong else ExtraMonitorColors.lineStrong
    val ink: Int get() = if (isDark) ExtraMonitorColors.Dark.ink else ExtraMonitorColors.ink
    val ink2: Int get() = if (isDark) ExtraMonitorColors.Dark.ink2 else ExtraMonitorColors.ink2
    val ink3: Int get() = if (isDark) ExtraMonitorColors.Dark.ink3 else ExtraMonitorColors.ink3
    val onInk: Int get() = if (isDark) ExtraMonitorColors.Dark.onInk else ExtraMonitorColors.onInk
    val edge: Int get() = if (isDark) ExtraMonitorColors.Dark.edge else ExtraMonitorColors.edge
    val warn: Int get() = if (isDark) ExtraMonitorColors.Dark.warn else ExtraMonitorColors.warn

    val sansRegular: Typeface = ResourcesCompat.getFont(ctx, R.font.host_grotesk_regular) ?: Typeface.SANS_SERIF
    val sansMedium: Typeface = ResourcesCompat.getFont(ctx, R.font.host_grotesk_medium) ?: Typeface.SANS_SERIF
    val sansSemi: Typeface = ResourcesCompat.getFont(ctx, R.font.host_grotesk_semibold) ?: Typeface.DEFAULT_BOLD
    val mono: Typeface = ResourcesCompat.getFont(ctx, R.font.spline_sans_mono_regular) ?: Typeface.MONOSPACE

    fun dp(v: Float): Int = TypedValue.applyDimension(
        TypedValue.COMPLEX_UNIT_DIP, v, ctx.resources.displayMetrics
    ).toInt()

    fun roundedBg(fill: Int, radiusDp: Float, strokeColor: Int = 0, strokeWidthDp: Float = 0f): GradientDrawable =
        GradientDrawable().apply {
            setColor(fill)
            cornerRadius = dp(radiusDp).toFloat()
            if (strokeColor != 0 && strokeWidthDp > 0f) {
                setStroke(dp(strokeWidthDp), strokeColor)
            }
        }

    fun primaryButton(label: String, onClick: () -> Unit): Button = Button(ctx).apply {
        text = label
        isAllCaps = false
        typeface = sansSemi
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        setTextColor(onInk)
        background = roundedBg(ink, 6f)
        minHeight = dp(48f)
        minimumHeight = dp(48f)
        setPadding(dp(16f), 0, dp(16f), 0)
        gravity = Gravity.CENTER
        stateListAnimator = null
        setOnClickListener { onClick() }
    }

    fun secondaryButton(label: String, onClick: () -> Unit): Button = Button(ctx).apply {
        text = label
        isAllCaps = false
        typeface = sansMedium
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        setTextColor(ink)
        background = roundedBg(surface, 6f, lineStrong, 1f)
        minHeight = dp(48f)
        minimumHeight = dp(48f)
        setPadding(dp(16f), 0, dp(16f), 0)
        gravity = Gravity.CENTER
        stateListAnimator = null
        setOnClickListener { onClick() }
    }

    fun quietButton(label: String, onClick: () -> Unit): Button = Button(ctx).apply {
        text = label
        isAllCaps = false
        typeface = sansMedium
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        setTextColor(ink)
        background = null
        minHeight = dp(44f)
        minimumHeight = dp(44f)
        setPadding(dp(10f), 0, dp(10f), 0)
        gravity = Gravity.CENTER
        stateListAnimator = null
        setOnClickListener { onClick() }
    }
}
