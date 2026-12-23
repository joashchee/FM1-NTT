//! Hands the linker the C objects `web/build.sh` compiled (FM1NTT_WEB_OBJS: absolute paths, one a line), and has cargo link again when they change.
fn main() {
    println!("cargo:rerun-if-env-changed=FM1NTT_WEB_OBJS");
    let objs = std::env::var("FM1NTT_WEB_OBJS").expect("build this with web/build.sh, which compiles the C host first");
    for o in objs.lines().filter(|l| !l.is_empty()) {
        println!("cargo:rerun-if-changed={o}");
        println!("cargo:rustc-link-arg-cdylib={o}");
    }
    println!("cargo:rustc-link-arg-cdylib=-zstack-size=2097152"); // the host keeps a few buffers of tens of KiB on the stack
}
