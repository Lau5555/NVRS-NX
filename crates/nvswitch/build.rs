//! En Horizon enlaza lo que libnx necesita y que un build de rustc (sin switch.specs de devkitA64)
//! no agrega solo: libnx (vi, nwindow, applet), newlib's `libsysbase` (los locks `__libc_lock_*`
//! que usa libc.a) y las bibliotecas de C/C++ que ya usa el backend deko3d. Es lo mismo que
//! `crates/bevy_horizon/build.rs` hace para los builds de Bevy.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("horizon") {
        return;
    }
    // Los `__wrap_*` de `compat.rs` que el target del port anterior pasaba al linker
    // (abort, exit, _exit, _stat_r). Van acá, y no en el target, porque cambiar el target recompila
    // todo el árbol.
    // Bloque 25: `mutexLock` (gira antes de dormir, `NVSW_MUTEX_GIRO_US`).
    for sym in ["abort", "exit", "_exit", "_stat_r", "mutexLock"] {
        println!("cargo:rustc-link-arg-bins=--wrap={sym}");
    }
    for dir in [
        "/opt/devkitpro/libnx/lib",
        "/opt/devkitpro/portlibs/switch/lib",
        "/opt/devkitpro/devkitA64/aarch64-none-elf/lib/pic",
        "/opt/devkitpro/devkitA64/lib/gcc/aarch64-none-elf/16.1.0/pic",
    ] {
        println!("cargo:rustc-link-search=native={dir}");
    }
    for lib in ["nx", "sysbase", "c", "m", "gcc"] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
