// Registers the Kotlin library under android/ with the app's Gradle project.
fn main() {
    tauri_plugin::Builder::new(&[]).android_path("android").build();
}
