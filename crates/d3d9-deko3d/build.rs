//! Compila `native/present.c` (deko3d y libnx) y enlaza la lib de deko3d del port, en Horizon.
//!
//! `scripts/build-directo.sh` monta la carpeta `deko3d/` del proyecto en `/src/deko3d` y deja su
//! ruta en `BEVY_HORIZON_UAM_LIB` (=`/src/deko3d/lib`, el nombre que ya usaba wgpu_deko3d). De ahí
//! salen las cabeceras (`../include`) y `libdeko3d_bh.a`. En la PC no hay deko3d: no se compila nada.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("horizon") {
        return;
    }
    println!("cargo:rerun-if-changed=native/present.c");
    println!("cargo:rerun-if-env-changed=BEVY_HORIZON_UAM_LIB");

    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let lib_dir = std::env::var_os("BEVY_HORIZON_UAM_LIB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
                .join("../../deko3d/lib")
        });
    let deko3d_root = lib_dir
        .parent()
        .expect("la carpeta de deko3d")
        .to_path_buf();
    let include = deko3d_root.join("include");

    // Los shaders fijos se compilan con UAM **en el build** y quedan como arreglos de bytes en
    // `shaders_compilados.h`; la consola no compila nada (carátula de la 3.2b, y la regla del
    // roadmap: los 1.809 se compilan en la PC). El `uam` de la PC se arma con bevy-horizon
    // (AGENTS.md, «Lo que no está en git»): es un ejecutable x86_64 que corre en este contenedor.
    let uam = uam_bin(&deko3d_root);
    let mut header = String::from("// Generado por build.rs: shaders compilados con UAM.\n");
    for (stage, archivo, var) in [
        ("vert", "triangulo.vert", "triangulo_vert_dksh"),
        ("frag", "triangulo.frag", "triangulo_frag_dksh"),
    ] {
        let fuente = format!("shaders/{archivo}");
        println!("cargo:rerun-if-changed={fuente}");
        let dksh = out.join(format!("{archivo}.dksh"));
        let status = std::process::Command::new(&uam)
            .args(["-s", stage, "-o"])
            .arg(&dksh)
            .arg(&fuente)
            .status()
            .unwrap_or_else(|e| panic!("correr {} (UAM de la PC): {e}", uam.display()));
        assert!(status.success(), "UAM no compiló {fuente}");
        let bytes = std::fs::read(&dksh).expect("leer el .dksh");
        header.push_str(&format!("static const unsigned char {var}[] = {{"));
        for (i, b) in bytes.iter().enumerate() {
            if i % 16 == 0 {
                header.push_str("\n    ");
            }
            header.push_str(&format!("0x{b:02x},"));
        }
        header.push_str(&format!(
            "\n}};\nconst unsigned int {var}_size = {};\n",
            bytes.len()
        ));
    }
    std::fs::write(out.join("shaders_compilados.h"), header)
        .expect("escribir shaders_compilados.h");

    let object = out.join("present.o");
    let status = std::process::Command::new("aarch64-none-elf-gcc")
        .args([
            "-march=armv8-a+crc+crypto",
            "-mtune=cortex-a57",
            "-mtp=soft",
            "-fPIE",
            "-D__SWITCH__",
            "-O2",
            "-Wall",
            "-Wextra",
        ])
        .arg(format!("-I{}", include.display()))
        .arg(format!("-I{}", out.display()))
        .arg("-I/opt/devkitpro/libnx/include")
        .arg("-c")
        .arg("native/present.c")
        .arg("-o")
        .arg(&object)
        .status()
        .expect("correr aarch64-none-elf-gcc (devkitA64)");
    assert!(
        status.success(),
        "compilar native/present.c falló (¿faltan las cabeceras de deko3d en {})",
        include.display()
    );

    let archive = out.join("libnvpresent.a");
    let _ = std::fs::remove_file(&archive);
    let status = std::process::Command::new("aarch64-none-elf-ar")
        .arg("crs")
        .arg(&archive)
        .arg(&object)
        .status()
        .expect("correr aarch64-none-elf-ar");
    assert!(status.success(), "el archivo de present.c falló");

    let deko3d_dir = deko3d_lib(&lib_dir);
    for lib in [
        deko3d_dir.as_path(),
        std::path::Path::new("/opt/devkitpro/libnx/lib"),
    ] {
        println!("cargo:rustc-link-search=native={}", lib.display());
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=nvpresent");
    println!("cargo:rustc-link-lib=static=deko3d_bh");
}

/// El UAM de la PC (`deko3d/bin/uam`), el compilador de GLSL a `.dksh` que corre en el build.
/// `DEKO3D_UAM` lo pisa; si no está, se arma con bevy-horizon como las libs.
fn uam_bin(deko3d_root: &std::path::Path) -> std::path::PathBuf {
    let uam = std::env::var_os("DEKO3D_UAM")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| deko3d_root.join("bin/uam"));
    assert!(
        uam.is_file(),
        "falta {}: el compilador de shaders de la PC (AGENTS.md, «Lo que no está en git»)",
        uam.display()
    );
    println!("cargo:rerun-if-changed={}", uam.display());
    uam
}

/// La lib de deko3d del port (la de bevy-horizon, no la de devkitPro: la de devkitPro no tiene los
/// parches de `deko3d/BUILD_INFO` que el pin espera).
fn deko3d_lib(dir: &std::path::Path) -> std::path::PathBuf {
    let lib = dir.join("libdeko3d_bh.a");
    assert!(
        lib.is_file(),
        "falta {}: copiá las libs de bevy-horizon a deko3d/lib (AGENTS.md, «Lo que no está en git»)",
        lib.display()
    );
    println!("cargo:rerun-if-changed={}", lib.display());
    dir.to_path_buf()
}
