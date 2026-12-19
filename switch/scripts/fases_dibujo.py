"""Comparar dos NVSW_SETUP_LOG de escena fija en microsegundos por dibujo."""

import argparse
from pathlib import Path
from statistics import median


def resumen(path, ventanas):
    lineas = path.read_text().splitlines()
    grupos = []
    for titulo in ("by phase", "the constants by part"):
        prefijo = f"NV_SETUP_TIME: {titulo} (ms a second, us a draw): "
        filas = []
        for linea in lineas:
            if linea.startswith(prefijo):
                fila = {}
                for campo in linea[len(prefijo):].split("; "):
                    nombre, _, barra, valor = campo.rsplit(" ", 3)
                    if barra != "/" or nombre in fila:
                        raise ValueError(f"{path}: campo inválido {campo}")
                    fila[nombre] = float(valor)
                if len(fila) != 8 or (filas and fila.keys() != filas[0].keys()):
                    raise ValueError(f"{path}: fases incompletas o distintas")
                filas.append(fila)
        if len(filas) < ventanas:
            raise ValueError(f"{path}: faltan ventanas de {titulo}")
        grupos.append(filas)
    if len(grupos[0]) != len(grupos[1]):
        raise ValueError(f"{path}: registro truncado")
    return [{k: median(f[k] for f in filas[-ventanas:]) for k in filas[0]}
            for filas in grupos]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("control", type=Path)
    parser.add_argument("prueba", type=Path)
    parser.add_argument("-n", type=int, default=8, help="últimas ventanas de 5 s")
    args = parser.parse_args()
    if args.n < 1:
        parser.error("se necesita al menos una ventana")
    a, b = (resumen(p, args.n) for p in (args.control, args.prueba))
    for titulo, x, y in zip(("Fases", "Dentro de constantes"), a, b):
        if x.keys() != y.keys():
            parser.error("las versiones tienen fases distintas")
        print(f"{titulo} (medianas en µs/dibujo)")
        print("control   prueba    delta")
        for k in sorted(x, key=x.get, reverse=True):
            print(f"{x[k]:7.2f}  {y[k]:7.2f}  {y[k]-x[k]:+7.2f}  {k}")


if __name__ == "__main__":
    main()
