package com.onlineeye.app

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    fitIntoSafeArea()
    applyBars("#0b0e14", false)
    // Keeps the process (and the Rust tracker inside it) alive in the background.
    TrackerService.start(this)
    if (Build.VERSION.SDK_INT >= 33 &&
      ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
    ) {
      ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_NOTIFY)
    } else {
      askBatteryExemption()
    }
  }

  /**
   * Android 15+ draws apps edge-to-edge. Pad the content so the web UI never sits
   * under the status bar, the navigation bar, a display cutout or the keyboard.
   */
  private fun fitIntoSafeArea() {
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { v, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
      v.setPadding(bars.left, bars.top, bars.right, maxOf(bars.bottom, ime.bottom))
      WindowInsetsCompat.CONSUMED
    }
    ViewCompat.requestApplyInsets(content)
  }

  /** Colours the area behind the system bars to match the app theme. */
  fun applyBars(color: String, light: Boolean) {
    runOnUiThread {
      try {
        findViewById<View>(android.R.id.content).setBackgroundColor(Color.parseColor(color))
        window.decorView.setBackgroundColor(Color.parseColor(color))
      } catch (_: Exception) {
      }
      val ctl = WindowCompat.getInsetsController(window, window.decorView)
      ctl.isAppearanceLightStatusBars = light
      ctl.isAppearanceLightNavigationBars = light
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    // Lets the UI preview notification sounds without an extra tap.
    webView.settings.mediaPlaybackRequiresUserGesture = false
    // No pinch/double-tap zoom: it shifts the layout off screen.
    webView.settings.setSupportZoom(false)
    webView.settings.builtInZoomControls = false
    webView.settings.textZoom = 100
    webView.overScrollMode = View.OVER_SCROLL_NEVER
  }

  @Deprecated("Deprecated in Java")
  override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    if (requestCode == REQ_NOTIFY) askBatteryExemption()
  }

  /** Asks once to be excluded from battery optimisation so background tracking keeps running. */
  @SuppressLint("BatteryLife")
  private fun askBatteryExemption() {
    val prefs = getSharedPreferences("online_eye", MODE_PRIVATE)
    if (prefs.getBoolean("battery_asked", false)) return
    prefs.edit().putBoolean("battery_asked", true).apply()
    val pm = getSystemService(POWER_SERVICE) as PowerManager
    if (!pm.isIgnoringBatteryOptimizations(packageName)) {
      try {
        startActivity(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:$packageName")))
      } catch (_: Exception) {
      }
    }
  }

  companion object {
    private const val REQ_NOTIFY = 41
  }
}
