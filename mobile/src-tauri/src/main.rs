// Desktop entry point only exists so `cargo check` works on a PC; the
// Android app starts through `popbro_lib::run` (mobile_entry_point).
fn main() {
    popbro_lib::run()
}
