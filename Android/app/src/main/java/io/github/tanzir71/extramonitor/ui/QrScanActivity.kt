package io.github.tanzir71.extramonitor.ui

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import com.google.zxing.BinaryBitmap
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * QR code scanner (android-08-phone-scan) using CameraX + ZXing core (Apache-2.0).
 * Requests CAMERA permission only when opened.
 */
class QrScanActivity : AppCompatActivity() {
    companion object {
        const val EXTRA_PAYLOAD = "qr_payload"
        private const val REQ_CAMERA = 401
    }

    private lateinit var previewView: PreviewView
    private val executor = Executors.newSingleThreadExecutor()
    private val finished = AtomicBoolean(false)
    private val reader = MultiFormatReader()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val theme = ExtraMonitorTheme(this)

        val root = FrameLayout(this).apply { setBackgroundColor(0xFF0F1B22.toInt()) }
        previewView = PreviewView(this)
        root.addView(previewView, FrameLayout.LayoutParams(-1, -1))
        root.addView(BracketsOverlay(this), FrameLayout.LayoutParams(-1, -1))

        val hint = TextView(this).apply {
            text = "Point at the code on your computer"
            typeface = theme.sansMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER
        }
        root.addView(
            hint,
            FrameLayout.LayoutParams(-2, -2, Gravity.CENTER).apply {
                topMargin = theme.dp(156f)
            }
        )

        val cancel = TextView(this).apply {
            text = "Cancel"
            typeface = theme.sansMedium
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setTextColor(Color.WHITE)
            setPadding(theme.dp(24f), theme.dp(14f), theme.dp(24f), theme.dp(14f))
            setOnClickListener {
                setResult(Activity.RESULT_CANCELED)
                finish()
            }
        }
        root.addView(
            cancel,
            FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply {
                bottomMargin = theme.dp(40f)
            }
        )

        setContentView(root)

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            startCamera()
        } else {
            ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.CAMERA), REQ_CAMERA)
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_CAMERA && grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
            startCamera()
        } else {
            setResult(Activity.RESULT_CANCELED)
            finish()
        }
    }

    private fun startCamera() {
        val future = ProcessCameraProvider.getInstance(this)
        future.addListener({
            val provider = try { future.get() } catch (_: Exception) { return@addListener }
            val preview = Preview.Builder().build().also {
                it.setSurfaceProvider(previewView.surfaceProvider)
            }
            val analysis = ImageAnalysis.Builder()
                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                .build()
                .also { it.setAnalyzer(executor, ::analyze) }
            try {
                provider.unbindAll()
                provider.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
            } catch (_: Exception) {}
        }, ContextCompat.getMainExecutor(this))
    }

    private fun analyze(proxy: ImageProxy) {
        if (finished.get()) {
            proxy.close()
            return
        }
        try {
            val plane = proxy.planes[0]
            val buf = plane.buffer
            val bytes = ByteArray(buf.remaining())
            buf.get(bytes)
            val src = PlanarYUVLuminanceSource(
                bytes, plane.rowStride, proxy.height,
                0, 0, proxy.width, proxy.height, false
            )
            val result = reader.decodeWithState(BinaryBitmap(HybridBinarizer(src)))
            val text = result.text ?: ""
            if (text.contains("#v1~") || text.startsWith("v1~")) {
                if (finished.compareAndSet(false, true)) {
                    runOnUiThread {
                        setResult(Activity.RESULT_OK, Intent().putExtra(EXTRA_PAYLOAD, text))
                        finish()
                    }
                }
            }
        } catch (_: Exception) {
            // No QR in this frame
        } finally {
            reader.reset()
            proxy.close()
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        executor.shutdownNow()
    }

    private class BracketsOverlay(ctx: android.content.Context) : View(ctx) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            style = Paint.Style.STROKE
            strokeWidth = 6f
            strokeCap = Paint.Cap.ROUND
        }
        override fun onDraw(canvas: Canvas) {
            val sz = (minOf(width, height) * 0.62f)
            val l = (width - sz) / 2f
            val t = (height - sz) / 2f
            val r = l + sz
            val b = t + sz
            val arm = sz * 0.16f
            // Top-left
            canvas.drawLine(l, t + arm, l, t, paint); canvas.drawLine(l, t, l + arm, t, paint)
            // Top-right
            canvas.drawLine(r - arm, t, r, t, paint); canvas.drawLine(r, t, r, t + arm, paint)
            // Bottom-left
            canvas.drawLine(l, b - arm, l, b, paint); canvas.drawLine(l, b, l + arm, b, paint)
            // Bottom-right
            canvas.drawLine(r - arm, b, r, b, paint); canvas.drawLine(r, b, r, b - arm, paint)
        }
    }
}
