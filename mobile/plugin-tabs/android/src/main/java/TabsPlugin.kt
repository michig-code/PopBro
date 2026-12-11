package app.popbro.tabs

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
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
        main.post { tabs.values.forEach { it.web.onResume() } }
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
            val web = WebView(activity)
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
                if (t.incognito && privateProfile != null) {
                    try { WebViewCompat.setProfile(probe, privateProfile!!) } catch (_: Exception) {}
                }
                probe.webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest): Boolean {
                        emit("open", JSObject().put("url", r.url.toString()).put("from", t.id))
                        main.post { v.destroy() }
                        return true
                    }

                    override fun onPageStarted(v: WebView, url: String, favicon: Bitmap?) {
                        if (url.startsWith("http")) {
                            emit("open", JSObject().put("url", url).put("from", t.id))
                        }
                        v.stopLoading()
                        main.post { v.destroy() }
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

        web.setDownloadListener { url, userAgent, contentDisposition, mimeType, _ ->
            try {
                val name = URLUtil.guessFileName(url, contentDisposition, mimeType)
                val req = DownloadManager.Request(Uri.parse(url))
                    .setMimeType(mimeType)
                    .addRequestHeader("User-Agent", userAgent)
                    .setTitle(name)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
                if (!t.incognito) {
                    CookieManager.getInstance().getCookie(url)?.let { req.addRequestHeader("Cookie", it) }
                }
                val dm = activity.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
                dm.enqueue(req)
                emit("download", JSObject().put("name", name))
            } catch (e: Exception) {
                emit("download", JSObject().put("error", e.message ?: "download failed"))
            }
        }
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
}
