
// ---- PopBro (appended by CI): incognito keyboard for the UI WebView ----
// wry generates RustWebView.kt (the PopBro UI: address bar etc.). Before
// Kotlin compiles it, add an onCreateInputConnection override that sets
// IME_FLAG_NO_PERSONALIZED_LEARNING while a private tab is in front, so
// Gboard / Samsung Keyboard don't learn what is typed there.
tasks.configureEach {
    if (name.startsWith("compile") && name.endsWith("Kotlin")) {
        // Local val: the action must not capture the build script (configuration cache).
        val pbJavaDir: java.io.File = project.file("src/main/java")
        // wry's build script rewrites RustWebView.kt for every Rust target, and the
        // rustBuild* tasks run in parallel with Kotlin. Compile Kotlin after all of
        // them so the hook is not overwritten before (or while) it is compiled.
        mustRunAfter(project.tasks.matching { it.name.startsWith("rustBuild") })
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
