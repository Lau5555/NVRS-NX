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
    // Bloque 34: las funciones calientes juntas al principio de `.text` (rust-lld,
    // `--symbol-ordering-file`), como el `hot_order.ld` de MKDD-NX: el `.text` mide ~130 MB y el
    // A57 tiene 48 KB de caché de instrucciones y un iTLB chico; sin orden, lo caliente queda
    // repartido por todo el binario. La lista sale del perfil del hilo principal
    // (`switch/scripts/perf/orden_funciones.py`); un símbolo que ya no existe se ignora.
    let orden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../switch/config/orden-funciones.txt");
    println!("cargo:rerun-if-changed={}", orden.display());
    println!("cargo:rerun-if-changed=build.rs");
    if orden.exists() && std::env::var("NVSW_SIN_ORDEN").is_err() {
        println!("cargo:rustc-link-arg-bins=--symbol-ordering-file={}", orden.display());
        println!("cargo:rustc-link-arg-bins=--no-warn-symbol-ordering");
    }
    // PGO, build de entrenamiento: el runtime de los contadores.
    if std::env::var_os("CARGO_CFG_NVSW_PGO").is_some() {
        let runtime = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../switch/pgo/libnvsw_profile.a");
        println!("cargo:rerun-if-changed={}", runtime.display());
        println!("cargo:rustc-link-arg-bins={}", runtime.display());
        // Que el enlazador saque las funciones sin uso con sus contadores.
        println!("cargo:rustc-link-arg-bins=-z");
        println!("cargo:rustc-link-arg-bins=start-stop-gc");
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
