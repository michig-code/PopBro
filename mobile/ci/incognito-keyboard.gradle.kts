
// ---- PopBro (appended by CI): incognito keyboard for the UI WebView ----
// wry generates RustWebView.kt (the PopBro UI: address bar etc.). Before
// Kotlin compiles it, add an onCreateInputConnection override that sets
// IME_FLAG_NO_PERSONALIZED_LEARNING while a private tab is in front, so
// Gboard / Samsung Keyboard don't learn what is typed there.
val pbJavaDir = file("src/main/java")
tasks.configureEach {
    if (name.startsWith("compile") && name.endsWith("Kotlin")) {
        doFirst {
            val f = pbJavaDir.walkTopDown().firstOrNull { it.name == "RustWebView.kt" }
            if (f != null) {
                val t = f.readText()
                if (!t.contains("PrivateKeyboard")) {
                    val hook = """
    override fun onCreateInputConnection(outAttrs: android.view.inputmethod.EditorInfo): android.view.inputmethod.InputConnection? {
        val ic = super.onCreateInputConnection(outAttrs)
        if (app.popbro.tabs.PrivateKeyboard.active) app.popbro.tabs.PrivateKeyboard.apply(outAttrs)
        return ic
    }
"""
                    val i = t.lastIndexOf('}')
                    f.writeText(t.substring(0, i) + hook + "}\n")
                    println("PopBro: incognito keyboard hook added to ${f.name}")
                }
            }
        }
    }
}
