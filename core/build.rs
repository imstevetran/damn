// Windows starts a program's main thread with 1 MB of stack (macOS and Linux
// give 8 MB), and checking a program recurses deeper than that: `elysium
// check hello.ely` overflowed it. The elysium program asks for 16 MB there.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") {
        if target.ends_with("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:16777216");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,16777216");
        }
    }
}
