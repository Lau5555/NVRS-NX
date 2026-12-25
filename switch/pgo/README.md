# PGO de la b257

Mismo código que la b257 (`05b3e2775`), compilado con un perfil de uso. No hace falta cambiar el CI: las opciones van en
`.cargo/config.toml` de la rama.

1. **Entrenamiento** (commit `00c198682`): `-Cprofile-generate`. El juego cuenta por dónde pasa y escribe los contadores en
   `switch/nv-rs-switch/pgo-0.profraw` y `pgo-1.profraw`, alternados, cada 4 minutos. Va más lento: no es para jugar.
2. En la PC: `llvm-profdata merge` de esos archivos (versión 11 del formato, LLVM 23).
3. **Final**: `-Cprofile-use` con el resultado. Los nombres de las funciones son iguales en las dos (cargo no mete las
   opciones en el nombre) y el CI compila siempre en `/src/nv-rs`: sin eso el perfil se descarta en silencio.

`libnvsw_profile.a` es el runtime de perfiles de compiler-rt (LLVM, Apache-2.0 con la excepción de LLVM) compilado con
devkitA64, más `plataforma.c`. El perfil sólo tiene nombres de funciones y cuentas: nada del juego ni del usuario.

**Perfil actual** (`b257.profdata`, 25/12, `merge --sparse`: sólo las funciones que se ejecutaron; las demás se compilan como siempre): una pasada de unos 15 minutos en la consola, con peleas, interiores con gente y exteriores de día y de noche.
No cubre menús, Pip-Boy, V.A.T.S. ni diálogos. Quedaron afuera a propósito, para medir: Lucky 38, el refugio y el vuelo entre celdas.
