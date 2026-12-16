# Origen

Copia de `app/thirdparty/uam` de renut-nx (banjo-nx / SwitchWakerHD sobre devkitPro/uam 1.1.0 `5a5afc2`),
tomada el 16/12/2026 para el plan 6b (E1, `switch/PLAN-DEKO3D.md`). Sus cambios están en `PATCHES.md` y en
`docs/deko3d-shader-optimisations.md` de renut-nx.

Licencias: uam (fincs) zlib (`LICENSE`); `mesa-imported/` MIT (Mesa); los parches de SwitchWakerHD MPL-2.0; los
pases de banjo-nx MIT. Créditos: fincs (uam, deko3d), Mesa/nouveau, SwitchWakerHD, banjo-nx, renut-nx (masterspike52).

Agregado de nv-rs switch: `dkp_uam.cpp` (la API C que enlaza `crates/wgpu-dk`) y el bloque final de
`CMakeLists.txt` (`NVSW_DKP_UAM`). Se compila con `switch/scripts/build_uam_renut.sh`.
