package app.popbro.tabs

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
import android.content.ClipData
import android.content.ClipboardManager
import android.database.Cursor
import android.provider.DocumentsContract
import android.view.HapticFeedbackConstants
import android.view.inputmethod.InputMethodManager
import android.webkit.MimeTypeMap
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.net.Uri
import android.net.http.HttpResponseCache
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.nio.charset.Charset
import java.security.KeyStore
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@InvokeArg
class ViewportArgs {
    var x: Double = 0.0
    var y: Double = 0.0
    var width: Double = 0.0
    var height: Double = 0.0
}

@InvokeArg
class CreateArgs {
    var id: Int = 0
    var url: String? = null
    var incognito: Boolean = false
}

@InvokeArg
class IdArgs {
    var id: Int = 0
}

@InvokeArg
class NavArgs {
    var id: Int = 0
    var url: String = ""
}

@InvokeArg
class EvalArgs {
    var id: Int = 0
    var script: String = ""
}

@InvokeArg
class SnapArgs {
    var id: Int = 0
    var scale: Double = 0.5
}

@InvokeArg
class FlagArgs {
    var enabled: Boolean = true
}

@InvokeArg
class TabFlagArgs {
    var id: Int = 0
    var enabled: Boolean = false
}

@InvokeArg
class DlArgs {
    var id: String = ""
    var name: String = ""
    var mode: String = "auto"
    var deleteFile: Boolean = false
}

@InvokeArg
class KeyboardArgs {
    var incognito: Boolean = false
    var always: Boolean = false
}

@InvokeArg
class FindArgs {
    var id: Int = 0
    var text: String = ""
    var forward: Boolean = true
    var zoom: Int = 100
}

@InvokeArg
class BarsArgs {
    var dark: Boolean = true
}

/** One browser tab = one real Android WebView. */
class Tab(val id: Int, val web: WebView, val incognito: Boolean) {
    @Volatile var pageUrl: String = ""
    @Volatile var blocked: Int = 0
    @Volatile var scriptsBlocked: Int = 0
    @Volatile var desktop: Boolean = false
    /** last reported scroll direction: 1 down, -1 up */
    var scrollDir: Int = 0
    /** Hosts the user chose to open despite a script-guard warning. */
    val allowedHosts: MutableSet<String> = ConcurrentHashMap.newKeySet()
}

/**
 * PopBro on Android: Tauri can only show one WebView per window there, so
 * every tab is a native android.webkit.WebView living in a FrameLayout that
 * sits on top of the PopBro UI (the Tauri WebView) at the rect the UI asks
 * for. Events go back to the UI as `window.__pbNative(name, payload)`.
 */
@TauriPlugin
class TabsPlugin(private val activity: Activity) : Plugin(activity) {
    private val main = Handler(Looper.getMainLooper())
    private var ui: WebView? = null
    private lateinit var container: FrameLayout
    private val tabs = ConcurrentHashMap<Int, Tab>()
    private var visibleId: Int? = null
    private var density = 1f

    @Volatile private var blockerOn = true
    @Volatile private var guardOn = true

    private var privateProfile: String? = null
    private var privateCounter = 0

    private var fileCallback: ValueCallback<Array<Uri>>? = null
    private var fileParams: WebChromeClient.FileChooserParams? = null
    private var customView: View? = null
    private var customCallback: WebChromeClient.CustomViewCallback? = null

    private val downloads = java.util.LinkedHashMap<String, Dl>()
    private var dlCounter = 0
    private var pickingId: String? = null
    private var polling = false
    private var dmLoaded = false

    companion object {
        const val URL_WARN_SCORE = 70
        const val MAX_SCRIPT_BYTES = 3 * 1024 * 1024
        const val KEY_ALIAS = "popbro-vault-pepper"
        const val DESKTOP_UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
    }

    // ------------------------------------------------------------ setup

    override fun load(webView: WebView) {
        ui = webView
        density = activity.resources.displayMetrics.density
        // No screenshots / screen recording, and a blank card in the app switcher.
        activity.window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        try {
            HttpResponseCache.install(File(activity.cacheDir, "guard-http"), 32L * 1024 * 1024)
        } catch (_: Exception) {}

        val root = activity.findViewById<FrameLayout>(android.R.id.content)
        container = FrameLayout(activity)
        container.visibility = View.GONE
        container.setBackgroundColor(Color.TRANSPARENT)
        root.addView(container, FrameLayout.LayoutParams(1, 1))

        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            emit(
                "insets",
                JSObject()
                    .put("top", (bars.top / density).toDouble())
                    .put("bottom", (bars.bottom / density).toDouble())
                    .put("left", (bars.left / density).toDouble())
                    .put("right", (bars.right / density).toDouble())
                    .put("ime", (ime.bottom / density).toDouble())
            )
            insets
        }

        val owner = activity as? AppCompatActivity
        owner?.onBackPressedDispatcher?.addCallback(
            owner,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    if (customView != null) {
                        hideCustomView()
                        return
                    }
                    emit("back", JSObject())
                }
            }
        )
    }

    override fun onPause() {
        main.post { tabs.values.forEach { it.web.onPause() } }
        emit("lifecycle", JSObject().put("state", "pause"))
    }

    override fun onResume() {
        // Only the tab in front wakes up; background tabs stay paused.
        main.post { applyVisibility() }
        emit("lifecycle", JSObject().put("state", "resume"))
    }

    private fun emit(name: String, data: JSONObject) {
        val js = "window.__pbNative&&window.__pbNative(${JSONObject.quote(name)},$data)"
        main.post { ui?.evaluateJavascript(js, null) }
    }

    private fun onMain(invoke: Invoke, block: () -> Unit) {
        main.post {
            try {
                block()
            } catch (e: Exception) {
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    private fun tab(invoke: Invoke, id: Int): Tab? {
        val t = tabs[id]
        if (t == null) invoke.resolve()
        return t
    }

    // ------------------------------------------------------------ layout

    @Command
    fun setViewport(invoke: Invoke) {
        val a = invoke.parseArgs(ViewportArgs::class.java)
        onMain(invoke) {
            val lp = FrameLayout.LayoutParams(
                Math.max(1, Math.round(a.width * density).toInt()),
                Math.max(1, Math.round(a.height * density).toInt())
            )
            lp.leftMargin = Math.round(a.x * density).toInt()
            lp.topMargin = Math.round(a.y * density).toInt()
            container.layoutParams = lp
            invoke.resolve()
        }
    }

    @Command
    fun show(invoke: Invoke) {
        val a = invoke.parseArgs(IdArgs::class.java)
        onMain(invoke) {
            visibleId = a.id
            applyVisibility()
            invoke.resolve()
        }
    }

    @Command
    fun hideAll(invoke: Invoke) {
        onMain(invoke) {
            visibleId = null
            applyVisibility()
            invoke.resolve()
        }
    }

    private fun applyVisibility() {
        var any = false
        for (t in tabs.values) {
            val on = t.id == visibleId
            t.web.visibility = if (on) View.VISIBLE else View.GONE
            if (on) {
                any = true
                t.web.onResume()
            } else {
                // Background tabs: no animations/rendering work, saves battery and CPU.
                t.web.onPause()
            }
        }
        container.visibility = if (any) View.VISIBLE else View.GONE
    }

    // ------------------------------------------------------------ tabs

    @Command
    fun create(invoke: Invoke) {
        val a = invoke.parseArgs(CreateArgs::class.java)
        onMain(invoke) {
            if (a.incognito && !WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
                invoke.reject("private-unsupported")
                return@onMain
            }
            tabs.remove(a.id)?.let { destroyTab(it) }
            val web = PbWebView(activity, a.incognito)
            if (a.incognito) {
                val name = privateProfile ?: "popbro-private-${++privateCounter}".also {
                    ProfileStore.getInstance().getOrCreateProfile(it)
                    privateProfile = it
                }
                WebViewCompat.setProfile(web, name)
            }
            val t = Tab(a.id, web, a.incognito)
            setup(t)
            tabs[a.id] = t
            web.visibility = View.GONE
            container.addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            applyVisibility()
            val url = a.url
            if (!url.isNullOrEmpty()) web.loadUrl(url)
            invoke.resolve()
        }
    }

    @Command
    fun navigate(invoke: Invoke) {
        val a = invoke.parseArgs(NavArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.web.loadUrl(a.url)
            invoke.resolve()
        }
    }

    @Command
    fun back(invoke: Invoke) {
        val a = invoke.parseArgs(IdArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            val could = t.web.canGoBack()
            if (could) t.web.goBack()
            invoke.resolve(JSObject().put("went", could))
        }
    }

    @Command
    fun forward(invoke: Invoke) {
        val a = invoke.parseArgs(IdArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            if (t.web.canGoForward()) t.web.goForward()
            invoke.resolve()
        }
    }

    @Command
    fun reload(invoke: Invoke) {
        val a = invoke.parseArgs(IdArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.web.reload()
            invoke.resolve()
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        val a = invoke.parseArgs(IdArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.web.stopLoading()
            invoke.resolve()
        }
    }

    @Command
    fun close(invoke: Invoke) {
        val a = invoke.parseArgs(IdArgs::class.java)
        onMain(invoke) {
            tabs.remove(a.id)?.let { destroyTab(it) }
            if (visibleId == a.id) visibleId = null
            applyVisibility()
            maybeDropPrivateProfile()
            invoke.resolve()
        }
    }

    /** Close every tab (vault lock). Private data is deleted. */
    @Command
    fun closeAll(invoke: Invoke) {
        onMain(invoke) {
            tabs.values.forEach { destroyTab(it) }
            tabs.clear()
            visibleId = null
            applyVisibility()
            maybeDropPrivateProfile()
            invoke.resolve()
        }
    }

    private fun destroyTab(t: Tab) {
        container.removeView(t.web)
        t.web.stopLoading()
        t.web.destroy()
    }

    private fun maybeDropPrivateProfile() {
        val name = privateProfile ?: return
        if (tabs.values.any { it.incognito }) return
        privateProfile = null
        // The WebView needs a moment to release the profile after destroy().
        main.postDelayed({
            try {
                ProfileStore.getInstance().deleteProfile(name)
            } catch (_: Exception) {
                main.postDelayed({ try { ProfileStore.getInstance().deleteProfile(name) } catch (_: Exception) {} }, 3000)
            }
        }, 500)
    }

    @Command
    fun setDesktop(invoke: Invoke) {
        val a = invoke.parseArgs(TabFlagArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.desktop = a.enabled
            val s = t.web.settings
            s.userAgentString = if (a.enabled) DESKTOP_UA else null
            s.useWideViewPort = true
            s.loadWithOverviewMode = a.enabled
            t.web.reload()
            invoke.resolve()
        }
    }

    @Command
    fun evaluate(invoke: Invoke) {
        val a = invoke.parseArgs(EvalArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.web.evaluateJavascript(a.script) { res -> invoke.resolve(JSObject().put("result", res ?: "null")) }
        }
    }

    /** JPEG data URL of a tab, for the tab overview and behind open sheets. */
    @Command
    fun snapshot(invoke: Invoke) {
        val a = invoke.parseArgs(SnapArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            val w = t.web.width
            val h = t.web.height
            if (w <= 0 || h <= 0) {
                invoke.resolve(JSObject().put("data", ""))
                return@onMain
            }
            val s = a.scale.coerceIn(0.1, 1.0).toFloat()
            val bmp = Bitmap.createBitmap(Math.max(1, (w * s).toInt()), Math.max(1, (h * s).toInt()), Bitmap.Config.RGB_565)
            val c = Canvas(bmp)
            c.scale(s, s)
            c.translate(-t.web.scrollX.toFloat(), -t.web.scrollY.toFloat())
            t.web.draw(c)
            val out = ByteArrayOutputStream()
            bmp.compress(Bitmap.CompressFormat.JPEG, 72, out)
            bmp.recycle()
            val b64 = Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
            invoke.resolve(JSObject().put("data", "data:image/jpeg;base64,$b64"))
        }
    }

    // ------------------------------------------------------------ protection switches

    @Command
    fun setBlocker(invoke: Invoke) {
        blockerOn = invoke.parseArgs(FlagArgs::class.java).enabled
        invoke.resolve()
    }

    @Command
    fun setGuard(invoke: Invoke) {
        guardOn = invoke.parseArgs(FlagArgs::class.java).enabled
        invoke.resolve()
    }

    /** "Open anyway" on the script-guard warning. */
    @Command
    fun guardProceed(invoke: Invoke) {
        val a = invoke.parseArgs(NavArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            Uri.parse(a.url).host?.let { t.allowedHosts.add(it) }
            t.web.loadUrl(a.url)
            invoke.resolve()
        }
    }

    // ------------------------------------------------------------ system

    @Command
    fun exitApp(invoke: Invoke) {
        onMain(invoke) {
            activity.moveTaskToBack(true)
            invoke.resolve()
        }
    }

    @Command
    fun setBars(invoke: Invoke) {
        val a = invoke.parseArgs(BarsArgs::class.java)
        onMain(invoke) {
            val c = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            c.isAppearanceLightStatusBars = !a.dark
            c.isAppearanceLightNavigationBars = !a.dark
            invoke.resolve()
        }
    }

    @Command
    fun share(invoke: Invoke) {
        val a = invoke.parseArgs(NavArgs::class.java)
        onMain(invoke) {
            val i = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, a.url)
            activity.startActivity(Intent.createChooser(i, null))
            invoke.resolve()
        }
    }

    @Command
    fun clearBrowsingData(invoke: Invoke) {
        onMain(invoke) {
            CookieManager.getInstance().removeAllCookies(null)
            android.webkit.WebStorage.getInstance().deleteAllData()
            tabs.values.forEach { it.web.clearCache(true); it.web.clearHistory() }
            invoke.resolve()
        }
    }

    /**
     * 32 random bytes that only this device can produce: stored encrypted
     * with an AES key that lives in the Android Keystore (hardware-backed
     * where available) and never leaves it. The vault key is derived from
     * PIN + this secret, so a copied vault cannot be brute-forced offline.
     */
    @Command
    fun deviceSecret(invoke: Invoke) {
        try {
            val ks = KeyStore.getInstance("AndroidKeyStore")
            ks.load(null)
            if (!ks.containsAlias(KEY_ALIAS)) {
                val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
                gen.init(
                    KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setKeySize(256)
                        .build()
                )
                gen.generateKey()
            }
            val key = ks.getKey(KEY_ALIAS, null) as SecretKey
            val prefs = activity.getSharedPreferences("popbro_secret", Context.MODE_PRIVATE)
            val stored = prefs.getString("pepper", null)
            val secret: ByteArray
            if (stored != null) {
                val raw = Base64.decode(stored, Base64.NO_WRAP)
                val c = Cipher.getInstance("AES/GCM/NoPadding")
                c.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, raw, 0, 12))
                secret = c.doFinal(raw, 12, raw.size - 12)
            } else {
                secret = ByteArray(32).also { SecureRandom().nextBytes(it) }
                val c = Cipher.getInstance("AES/GCM/NoPadding")
                c.init(Cipher.ENCRYPT_MODE, key)
                val ct = c.doFinal(secret)
                val raw = c.iv + ct
                prefs.edit().putString("pepper", Base64.encodeToString(raw, Base64.NO_WRAP)).commit()
            }
            invoke.resolve(JSObject().put("secret", Base64.encodeToString(secret, Base64.NO_WRAP)))
        } catch (e: Exception) {
            invoke.reject("keystore: ${e.message}")
        }
    }

    /** The UI answers a `filechooser` event with this call (needs an Invoke for the result). */
    @Command
    fun pickFiles(invoke: Invoke) {
        val p = fileParams
        if (fileCallback == null || p == null) {
            invoke.resolve()
            return
        }
        try {
            startActivityForResult(invoke, p.createIntent(), "onFilesPicked")
        } catch (e: ActivityNotFoundException) {
            fileCallback?.onReceiveValue(null)
            fileCallback = null
            invoke.reject("no file picker")
        }
    }

    @ActivityCallback
    fun onFilesPicked(invoke: Invoke, result: ActivityResult) {
        val uris = WebChromeClient.FileChooserParams.parseResult(result.resultCode, result.data)
        fileCallback?.onReceiveValue(uris)
        fileCallback = null
        fileParams = null
        invoke.resolve()
    }

    // ------------------------------------------------------------ WebView wiring

    @SuppressLint("SetJavaScriptEnabled")
    private fun setup(t: Tab) {
        val web = t.web
        val s = web.settings
        s.javaScriptEnabled = true
        s.domStorageEnabled = true
        s.databaseEnabled = true
        s.setSupportZoom(true)
        s.builtInZoomControls = true
        s.displayZoomControls = false
        s.useWideViewPort = true
        s.loadWithOverviewMode = false
        s.mediaPlaybackRequiresUserGesture = true
        s.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        s.allowFileAccess = false
        s.allowContentAccess = false
        s.setSupportMultipleWindows(true)
        s.javaScriptCanOpenWindowsAutomatically = false
        if (t.incognito) {
            s.cacheMode = WebSettings.LOAD_NO_CACHE
        }
        if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
            androidx.webkit.WebSettingsCompat.setAlgorithmicDarkeningAllowed(s, true)
        }
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false)
        web.setBackgroundColor(Color.WHITE)
        // Tell the UI which way the page scrolls (it folds the toolbar away).
        web.setOnScrollChangeListener { _, _, y, _, oldY ->
            val dy = y - oldY
            val dir = if (dy > 6) 1 else if (dy < -6) -1 else 0
            if (dir != 0 && (dir != t.scrollDir || y < 40)) {
                t.scrollDir = dir
                emit("scroll", JSObject().put("id", t.id).put("dir", dir).put("y", y / density.toDouble()))
            }
        }

        web.webViewClient = object : WebViewClient() {
            override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
                t.pageUrl = url
                t.blocked = 0
                t.scriptsBlocked = 0
                emit("loading", JSObject().put("id", t.id).put("loading", true).put("url", url))
                emitNav(t)
            }

            override fun onPageFinished(view: WebView, url: String) {
                emit("loading", JSObject().put("id", t.id).put("loading", false).put("url", url))
                emitNav(t)
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
                t.pageUrl = url
                emitNav(t)
            }

            override fun shouldOverrideUrlLoading(view: WebView, req: WebResourceRequest): Boolean {
                return overrideUrl(t, req)
            }

            override fun shouldInterceptRequest(view: WebView, req: WebResourceRequest): WebResourceResponse? {
                return intercept(t, req)
            }

            override fun onRenderProcessGone(view: WebView, detail: android.webkit.RenderProcessGoneDetail): Boolean {
                // Without this the whole app would be killed with the renderer.
                tabs.remove(t.id)
                container.removeView(view)
                view.destroy()
                if (visibleId == t.id) visibleId = null
                applyVisibility()
                emit("crashed", JSObject().put("id", t.id))
                return true
            }
        }

        web.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                emit("progress", JSObject().put("id", t.id).put("progress", newProgress))
            }

            override fun onReceivedTitle(view: WebView, title: String?) {
                emit("title", JSObject().put("id", t.id).put("title", title ?: ""))
            }

            override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: android.os.Message): Boolean {
                if (!isUserGesture) return false // no pop-ups without a tap
                // Catch the URL with a throw-away WebView, then open it as a PopBro tab.
                val probe = WebView(activity)
                var probeGone = false
                val killProbe = { if (!probeGone) { probeGone = true; probe.destroy() } }
                // Pop-ups that never navigate would otherwise leak a WebView.
                main.postDelayed({ killProbe() }, 8000)
                if (t.incognito && privateProfile != null) {
                    try { WebViewCompat.setProfile(probe, privateProfile!!) } catch (_: Exception) {}
                }
                probe.webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest): Boolean {
                        emit("open", JSObject().put("url", r.url.toString()).put("from", t.id))
                        main.post { killProbe() }
                        return true
                    }

                    override fun onPageStarted(v: WebView, url: String, favicon: Bitmap?) {
                        if (url.startsWith("http")) {
                            emit("open", JSObject().put("url", url).put("from", t.id))
                        }
                        v.stopLoading()
                        main.post { killProbe() }
                    }
                }
                val transport = resultMsg.obj as WebView.WebViewTransport
                transport.webView = probe
                resultMsg.sendToTarget()
                return true
            }

            override fun onShowFileChooser(
                view: WebView,
                callback: ValueCallback<Array<Uri>>,
                params: FileChooserParams
            ): Boolean {
                fileCallback?.onReceiveValue(null)
                fileCallback = callback
                fileParams = params
                emit("filechooser", JSObject().put("id", t.id))
                return true
            }

            override fun onShowCustomView(view: View, callback: CustomViewCallback) {
                if (customView != null) {
                    callback.onCustomViewHidden()
                    return
                }
                customView = view
                customCallback = callback
                val decor = activity.window.decorView as FrameLayout
                decor.addView(view, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
                emit("fullscreen", JSObject().put("on", true))
            }

            override fun onHideCustomView() {
                hideCustomView()
            }
        }

        web.setDownloadListener { url, userAgent, contentDisposition, mimeType, length ->
            queueDownload(t, url, userAgent, contentDisposition, mimeType, length)
        }

        web.setFindListener { active, count, isDone ->
            if (isDone) emit("find", JSObject().put("id", t.id).put("active", active).put("count", count))
        }

        // Long press on a link or image: PopBro context sheet.
        web.setOnLongClickListener {
            val h = web.hitTestResult
            when (h.type) {
                WebView.HitTestResult.SRC_ANCHOR_TYPE -> {
                    emitContext(t, h.extra, null)
                    true
                }
                WebView.HitTestResult.IMAGE_TYPE -> {
                    emitContext(t, null, h.extra)
                    true
                }
                WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> {
                    val img = h.extra
                    val msg = Handler(Looper.getMainLooper()) { m ->
                        emitContext(t, m.data.getString("url"), img ?: m.data.getString("src"))
                        true
                    }.obtainMessage()
                    web.requestFocusNodeHref(msg)
                    true
                }
                else -> false
            }
        }
    }

    private fun emitContext(t: Tab, link: String?, image: String?) {
        val l = link?.takeIf { it.length < 8192 && (it.startsWith("http") || it.startsWith("mailto:") || it.startsWith("tel:")) }
        val i = image?.takeIf { it.length < 8192 && it.startsWith("http") }
        if (l == null && i == null) return
        t.web.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        emit("context", JSObject().put("id", t.id).put("link", l ?: "").put("image", i ?: ""))
    }

    private fun hideCustomView() {
        val v = customView ?: return
        (activity.window.decorView as FrameLayout).removeView(v)
        customView = null
        customCallback?.onCustomViewHidden()
        customCallback = null
        emit("fullscreen", JSObject().put("on", false))
    }

    private fun emitNav(t: Tab) {
        emit(
            "nav",
            JSObject()
                .put("id", t.id)
                .put("url", t.web.url ?: t.pageUrl)
                .put("canBack", t.web.canGoBack())
                .put("canForward", t.web.canGoForward())
        )
    }

    /** Main-thread decision for link clicks and redirects. */
    private fun overrideUrl(t: Tab, req: WebResourceRequest): Boolean {
        val uri = req.url
        val url = uri.toString()
        when (uri.scheme?.lowercase()) {
            "http", "https" -> {
                if (!req.isForMainFrame) return false
                // Private tabs: HTTPS only.
                if (t.incognito && uri.scheme == "http") {
                    t.web.loadUrl(uri.buildUpon().scheme("https").build().toString())
                    return true
                }
                if (guardOn && uri.host != null && !t.allowedHosts.contains(uri.host!!)) {
                    val verdict = try { JSONObject(Rules.checkUrl(url)) } catch (_: Throwable) { null }
                    if (verdict != null && verdict.optInt("score") >= URL_WARN_SCORE) {
                        emit("guard", JSObject().put("id", t.id).put("url", url).put("verdict", verdict))
                        return true
                    }
                }
                return false
            }
            "about", "data", "blob", "javascript" -> return false
            else -> {
                // tel:, mailto:, intent:, market:, … → hand to the system.
                try {
                    val intent = if (uri.scheme == "intent") {
                        Intent.parseUri(url, Intent.URI_INTENT_SCHEME)
                    } else {
                        Intent(Intent.ACTION_VIEW, uri)
                    }
                    intent.addCategory(Intent.CATEGORY_BROWSABLE)
                    intent.component = null
                    intent.selector = null
                    try {
                        activity.startActivity(intent)
                    } catch (e: ActivityNotFoundException) {
                        intent.getStringExtra("browser_fallback_url")?.let {
                            if (it.startsWith("https://") || it.startsWith("http://")) t.web.loadUrl(it)
                        }
                    }
                } catch (_: Exception) {}
                return true
            }
        }
    }

    /** Worker thread: tracker blocker + script guard for every subresource. */
    private fun intercept(t: Tab, req: WebResourceRequest): WebResourceResponse? {
        if (req.isForMainFrame) return null
        val url = req.url.toString()
        if (!url.startsWith("http")) return null
        val page = t.pageUrl
        if (blockerOn) {
            val block = try { Rules.blockRequest(url, page) } catch (_: Throwable) { false }
            if (block) {
                t.blocked++
                emit("blocked", JSObject().put("id", t.id).put("count", t.blocked).put("host", req.url.host ?: ""))
                return WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
            }
        }
        if (guardOn && req.method == "GET" && looksLikeScript(req.url)) {
            return scanScript(t, req, url, page)
        }
        return null
    }

    private fun looksLikeScript(u: Uri): Boolean {
        val p = (u.path ?: "").lowercase()
        return p.endsWith(".js") || p.endsWith(".mjs")
    }

    /**
     * Fetch the script ourselves (through an HTTP cache), let the Rust
     * script guard look at it, then hand the very same bytes to the page or
     * block it. On any trouble, return null and let the WebView load it.
     */
    private fun scanScript(t: Tab, req: WebResourceRequest, url: String, page: String): WebResourceResponse? {
        var conn: HttpURLConnection? = null
        try {
            conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 10000
            conn.readTimeout = 15000
            conn.instanceFollowRedirects = true
            for ((k, v) in req.requestHeaders) {
                if (k.equals("Accept-Encoding", true) || k.equals("Range", true)) continue
                conn.setRequestProperty(k, v)
            }
            if (!t.incognito) {
                CookieManager.getInstance().getCookie(url)?.let { conn.setRequestProperty("Cookie", it) }
            }
            val code = conn.responseCode
            if (code !in 200..299) return null
            val len = conn.contentLengthLong
            if (len > MAX_SCRIPT_BYTES) return null
            val bytes = conn.inputStream.use { input ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(16384)
                var total = 0
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    total += n
                    if (total > MAX_SCRIPT_BYTES) return null
                    out.write(buf, 0, n)
                }
                out.toByteArray()
            }
            val ctype = conn.contentType ?: "application/javascript"
            val mime = ctype.substringBefore(';').trim().ifEmpty { "application/javascript" }
            val charset = Regex("charset=([^;]+)", RegexOption.IGNORE_CASE).find(ctype)?.groupValues?.get(1)?.trim() ?: "utf-8"
            val text = try { String(bytes, Charset.forName(charset)) } catch (_: Exception) { String(bytes, Charsets.UTF_8) }

            val verdict = try { JSONObject(Rules.scanScript(text, url, page)) } catch (_: Throwable) { null }
            if (verdict != null && verdict.optString("level") == "malicious") {
                t.scriptsBlocked++
                emit("script-blocked", JSObject().put("id", t.id).put("url", url).put("count", t.scriptsBlocked).put("verdict", verdict))
                return WebResourceResponse("application/javascript", "utf-8", ByteArrayInputStream(ByteArray(0)))
            }

            val headers = HashMap<String, String>()
            for ((k, v) in conn.headerFields) {
                if (k == null) continue
                if (k.equals("Content-Encoding", true) || k.equals("Content-Length", true) || k.equals("Transfer-Encoding", true)) continue
                if (k.equals("Set-Cookie", true)) {
                    if (!t.incognito) v.forEach { CookieManager.getInstance().setCookie(url, it) }
                    continue
                }
                headers[k] = v.joinToString(", ")
            }
            val reason = conn.responseMessage?.takeIf { it.isNotBlank() } ?: "OK"
            return WebResourceResponse(mime, charset, code, reason, headers, ByteArrayInputStream(bytes))
        } catch (_: Exception) {
            return null
        } finally {
            conn?.disconnect()
        }
    }

    // ------------------------------------------------------------ incognito keyboard

    @Command
    fun setKeyboard(invoke: Invoke) {
        val a = invoke.parseArgs(KeyboardArgs::class.java)
        onMain(invoke) {
            val want = a.incognito || a.always
            val changed = want != PrivateKeyboard.active || a.always != PrivateKeyboard.always
            PrivateKeyboard.always = a.always
            PrivateKeyboard.active = want
            if (changed) {
                // Make an open keyboard pick up the new flag right away.
                val imm = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                ui?.let { imm.restartInput(it) }
                tabs[visibleId ?: -1]?.let { imm.restartInput(it.web) }
            }
            invoke.resolve()
        }
    }

    // ------------------------------------------------------------ find in page

    @Command
    fun find(invoke: Invoke) {
        val a = invoke.parseArgs(FindArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            if (a.text.isEmpty()) t.web.clearMatches() else t.web.findAllAsync(a.text)
            invoke.resolve()
        }
    }

    @Command
    fun findNext(invoke: Invoke) {
        val a = invoke.parseArgs(FindArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.web.findNext(a.forward)
            invoke.resolve()
        }
    }

    @Command
    fun setZoom(invoke: Invoke) {
        val a = invoke.parseArgs(FindArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            t.web.settings.textZoom = a.zoom.coerceIn(50, 200)
            invoke.resolve()
        }
    }

    @Command
    fun copyText(invoke: Invoke) {
        val a = invoke.parseArgs(NavArgs::class.java)
        onMain(invoke) {
            val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("PopBro", a.url))
            invoke.resolve()
        }
    }

    // ------------------------------------------------------------ downloads

    private fun cookiesFor(incognito: Boolean, url: String): String? = try {
        if (incognito) {
            privateProfile?.let { ProfileStore.getInstance().getProfile(it)?.cookieManager?.getCookie(url) }
        } else {
            CookieManager.getInstance().getCookie(url)
        }
    } catch (_: Exception) {
        null
    }

    /** A page wants to download something: the UI asks or starts it right away. */
    private fun queueDownload(t: Tab, url: String, ua: String?, cd: String?, mime: String?, length: Long) {
        if (!url.startsWith("http://") && !url.startsWith("https://")) {
            emit("download-error", JSObject().put("reason", "unsupported"))
            return
        }
        val name = URLUtil.guessFileName(url, cd, mime)
        val d = Dl("d${++dlCounter}", name, url, mime, length, t.incognito, ua ?: t.web.settings.userAgentString, t.id)
        downloads[d.id] = d
        emit("download-request", d.json())
    }

    @Command
    fun downloadUrl(invoke: Invoke) {
        val a = invoke.parseArgs(NavArgs::class.java)
        onMain(invoke) {
            val t = tab(invoke, a.id) ?: return@onMain
            val ext = MimeTypeMap.getFileExtensionFromUrl(a.url)
            val mime = ext?.let { MimeTypeMap.getSingleton().getMimeTypeFromExtension(it.lowercase()) }
            queueDownload(t, a.url, null, null, mime, -1)
            invoke.resolve()
        }
    }

    @Command
    fun downloadStart(invoke: Invoke) {
        val a = invoke.parseArgs(DlArgs::class.java)
        onMain(invoke) {
            val d = downloads[a.id]
            if (d == null || d.status != "pending") {
                invoke.resolve()
                return@onMain
            }
            val n = a.name.trim().replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001f]"), "_")
            if (n.isNotEmpty()) d.name = n
            if (a.mode == "pick") {
                pickingId = d.id
                val i = Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(d.mime?.takeIf { it.isNotBlank() } ?: "application/octet-stream")
                    .putExtra(Intent.EXTRA_TITLE, d.name)
                try {
                    startActivityForResult(invoke, i, "onDownloadPicked")
                } catch (e: ActivityNotFoundException) {
                    pickingId = null
                    startDm(d)
                    invoke.resolve()
                }
                return@onMain
            }
            startDm(d)
            invoke.resolve()
        }
    }

    @ActivityCallback
    fun onDownloadPicked(invoke: Invoke, result: ActivityResult) {
        val d = pickingId?.let { downloads[it] }
        pickingId = null
        val uri = result.data?.data
        if (d == null) {
            invoke.resolve()
            return
        }
        if (result.resultCode != Activity.RESULT_OK || uri == null) {
            downloads.remove(d.id)
            emitDownloads()
            invoke.resolve(JSObject().put("canceled", true))
            return
        }
        d.kind = "saf"
        d.uri = uri
        // The picker may have changed the name.
        try {
            activity.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0)?.let { d.name = it }
            }
        } catch (_: Exception) {}
        fetchTo(d, uri)
        invoke.resolve()
    }

    private fun startDm(d: Dl) {
        try {
            val req = DownloadManager.Request(Uri.parse(d.url))
                .addRequestHeader("User-Agent", d.userAgent)
                .setTitle(d.name)
                .setNotificationVisibility(
                    if (d.incognito) DownloadManager.Request.VISIBILITY_VISIBLE
                    else DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED
                )
                .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, d.name)
            d.mime?.takeIf { it.isNotBlank() }?.let { req.setMimeType(it) }
            cookiesFor(d.incognito, d.url)?.let { req.addRequestHeader("Cookie", it) }
            val dm = activity.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
            d.dmId = dm.enqueue(req)
            d.kind = "dm"
            d.status = "running"
            if (d.incognito) hideDm(d.dmId) // not listed again after a restart
            emitDownloads()
            schedulePoll()
        } catch (e: Exception) {
            d.status = "failed"
            emitDownloads()
            emit("download-error", JSObject().put("reason", e.message ?: "failed"))
        }
    }

    /** Download into a place the user picked (Storage Access Framework). */
    private fun fetchTo(d: Dl, uri: Uri) {
        d.status = "running"
        emitDownloads()
        Thread {
            var conn: HttpURLConnection? = null
            try {
                var target = URL(d.url)
                var hops = 0
                while (true) {
                    conn = (target.openConnection() as HttpURLConnection).apply {
                        useCaches = false
                        instanceFollowRedirects = false
                        connectTimeout = 15000
                        readTimeout = 30000
                        setRequestProperty("User-Agent", d.userAgent)
                        cookiesFor(d.incognito, target.toString())?.let { setRequestProperty("Cookie", it) }
                    }
                    val code = conn.responseCode
                    if (code in 300..399 && hops < 8) {
                        val loc = conn.getHeaderField("Location") ?: break
                        target = URL(target, loc)
                        if (target.protocol != "https" && target.protocol != "http") throw Exception("redirect")
                        conn.disconnect()
                        hops++
                        continue
                    }
                    if (code >= 400) throw Exception("HTTP $code")
                    break
                }
                val c = conn!!
                if (d.total <= 0) d.total = c.contentLengthLong
                var last = 0L
                activity.contentResolver.openOutputStream(uri, "w")!!.use { out ->
                    c.inputStream.use { inp ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            if (d.cancel) throw InterruptedException()
                            val r = inp.read(buf)
                            if (r < 0) break
                            out.write(buf, 0, r)
                            d.done += r
                            val now = System.currentTimeMillis()
                            if (now - last > 400) {
                                last = now
                                main.post { emitDownloads() }
                            }
                        }
                    }
                }
                d.status = "done"
                if (d.total <= 0) d.total = d.done
            } catch (e: Exception) {
                d.status = if (d.cancel) "canceled" else "failed"
                try { DocumentsContract.deleteDocument(activity.contentResolver, uri) } catch (_: Exception) {}
            } finally {
                conn?.disconnect()
            }
            main.post {
                emitDownloads()
                emit("download-finished", d.json())
            }
        }.start()
    }

    private fun dm() = activity.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager

    private fun hiddenDm(): MutableSet<String> =
        activity.getSharedPreferences("popbro_dl", Context.MODE_PRIVATE).getStringSet("hidden", null)?.toMutableSet() ?: mutableSetOf()

    private fun hideDm(id: Long) {
        val set = hiddenDm()
        set.add(id.toString())
        activity.getSharedPreferences("popbro_dl", Context.MODE_PRIVATE).edit().putStringSet("hidden", set).apply()
    }

    private fun col(c: Cursor, name: String): Int = c.getColumnIndex(name)

    /** Older downloads (from before this app start) come from the DownloadManager. */
    private fun loadDmHistory() {
        if (dmLoaded) return
        dmLoaded = true
        val hidden = hiddenDm()
        val known = downloads.values.map { it.dmId }.toSet()
        try {
            dm().query(DownloadManager.Query()).use { c ->
                val old = ArrayList<Dl>()
                while (c.moveToNext()) {
                    val id = c.getLong(col(c, DownloadManager.COLUMN_ID))
                    if (id in known || hidden.contains(id.toString())) continue
                    val d = Dl(
                        "m$id",
                        c.getString(col(c, DownloadManager.COLUMN_TITLE)) ?: "download",
                        c.getString(col(c, DownloadManager.COLUMN_URI)) ?: "",
                        c.getString(col(c, DownloadManager.COLUMN_MEDIA_TYPE)),
                        c.getLong(col(c, DownloadManager.COLUMN_TOTAL_SIZE_BYTES)),
                        false, "", -1
                    )
                    d.dmId = id
                    d.time = c.getLong(col(c, DownloadManager.COLUMN_LAST_MODIFIED_TIMESTAMP))
                    applyDmRow(d, c)
                    old.add(d)
                }
                old.sortBy { it.time }
                val now = LinkedHashMap(downloads)
                downloads.clear()
                old.takeLast(100).forEach { downloads[it.id] = it }
                downloads.putAll(now)
            }
        } catch (_: Exception) {}
        if (downloads.values.any { it.kind == "dm" && it.status == "running" }) schedulePoll()
    }

    private fun applyDmRow(d: Dl, c: Cursor) {
        d.done = c.getLong(col(c, DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR))
        val total = c.getLong(col(c, DownloadManager.COLUMN_TOTAL_SIZE_BYTES))
        if (total > 0) d.total = total
        d.status = when (c.getInt(col(c, DownloadManager.COLUMN_STATUS))) {
            DownloadManager.STATUS_SUCCESSFUL -> "done"
            DownloadManager.STATUS_FAILED -> "failed"
            else -> "running"
        }
    }

    private fun schedulePoll() {
        if (polling) return
        polling = true
        main.postDelayed({ pollDm() }, 600)
    }

    private fun pollDm() {
        polling = false
        val running = downloads.values.filter { it.kind == "dm" && it.status == "running" && it.dmId >= 0 }
        if (running.isEmpty()) return
        try {
            val byId = running.associateBy { it.dmId }
            dm().query(DownloadManager.Query().setFilterById(*running.map { it.dmId }.toLongArray())).use { c ->
                val seen = HashSet<Long>()
                while (c.moveToNext()) {
                    val d = byId[c.getLong(col(c, DownloadManager.COLUMN_ID))] ?: continue
                    seen.add(d.dmId)
                    applyDmRow(d, c)
                    if (d.status != "running") emit("download-finished", d.json())
                }
                // Removed from the system list (e.g. canceled in the notification).
                running.filter { it.dmId !in seen }.forEach { it.status = "canceled" }
            }
        } catch (_: Exception) {}
        emitDownloads()
        if (downloads.values.any { it.kind == "dm" && it.status == "running" }) schedulePoll()
    }

    private fun emitDownloads() {
        val arr = JSONArray()
        downloads.values.filter { it.status != "pending" }.forEach { arr.put(it.json()) }
        emit("downloads", JSObject().put("items", arr))
    }

    @Command
    fun downloadsList(invoke: Invoke) {
        onMain(invoke) {
            loadDmHistory()
            val arr = JSONArray()
            downloads.values.filter { it.status != "pending" }.forEach { arr.put(it.json()) }
            invoke.resolve(JSObject().put("items", arr))
        }
    }

    @Command
    fun downloadCancel(invoke: Invoke) {
        val a = invoke.parseArgs(DlArgs::class.java)
        onMain(invoke) {
            val d = downloads[a.id]
            if (d != null) {
                if (d.status == "pending") downloads.remove(d.id)
                else if (d.kind == "saf") d.cancel = true
                else if (d.dmId >= 0) {
                    dm().remove(d.dmId)
                    d.status = "canceled"
                }
                emitDownloads()
            }
            invoke.resolve()
        }
    }

    @Command
    fun downloadRemove(invoke: Invoke) {
        val a = invoke.parseArgs(DlArgs::class.java)
        onMain(invoke) {
            val d = downloads.remove(a.id)
            if (d != null) {
                if (d.kind == "dm" && d.dmId >= 0) {
                    if (a.deleteFile) dm().remove(d.dmId) else hideDm(d.dmId)
                } else if (a.deleteFile) {
                    d.uri?.let { try { DocumentsContract.deleteDocument(activity.contentResolver, it) } catch (_: Exception) {} }
                }
                emitDownloads()
            }
            invoke.resolve()
        }
    }

    /** Clear the finished entries from the list (files stay). */
    @Command
    fun downloadsClear(invoke: Invoke) {
        onMain(invoke) {
            downloads.values.filter { it.status != "running" && it.status != "pending" }.forEach {
                if (it.kind == "dm" && it.dmId >= 0) hideDm(it.dmId)
                downloads.remove(it.id)
            }
            emitDownloads()
            invoke.resolve()
        }
    }

    @Command
    fun downloadOpen(invoke: Invoke) {
        val a = invoke.parseArgs(DlArgs::class.java)
        onMain(invoke) {
            val d = downloads[a.id]
            val uri = when {
                d == null -> null
                d.kind == "saf" -> d.uri
                d.dmId >= 0 -> dm().getUriForDownloadedFile(d.dmId)
                else -> null
            }
            if (d == null || uri == null) {
                invoke.reject("missing")
                return@onMain
            }
            val type = d.mime?.takeIf { it.isNotBlank() } ?: activity.contentResolver.getType(uri) ?: "*/*"
            val i = Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                activity.startActivity(Intent.createChooser(i, d.name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                invoke.resolve()
            } catch (e: ActivityNotFoundException) {
                invoke.reject("noapp")
            }
        }
    }

    @Command
    fun downloadsFolder(invoke: Invoke) {
        onMain(invoke) {
            try {
                activity.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (_: Exception) {}
            invoke.resolve()
        }
    }
}
