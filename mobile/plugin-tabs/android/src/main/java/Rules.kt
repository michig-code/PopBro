package app.popbro.tabs

/**
 * JNI bridge into the Rust core (libpopbro_lib.so, already loaded by Tauri).
 * The tracker list and the script-guard heuristics are the same Rust code as
 * on Windows (blocker_rules.rs / scriptguard_rules.rs).
 */
object Rules {
    /** true = block this subresource request (tracker). */
    @JvmStatic external fun blockRequest(url: String, pageUrl: String): Boolean

    /** Heuristic score of a top-level navigation URL; JSON {score, reasons:[...]} */
    @JvmStatic external fun checkUrl(url: String): String

    /** Script scan; JSON {level:"clean"|"suspicious"|"malicious", score, findings:[...]} */
    @JvmStatic external fun scanScript(src: String, scriptUrl: String, pageUrl: String): String
}
