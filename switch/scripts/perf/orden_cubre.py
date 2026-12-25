#!/usr/bin/env python3
"""¿La lista de funciones calientes se aplicó a este ELF?  orden_cubre.py ELF [LISTA]

El enlazador ignora sin avisar los nombres que no existen. Cambiar una opción del compilador cambia la marca de cada paquete en
todos los nombres (pasó en la b256: 165 de 8.680). Sale con error si queda menos de la mitad.
"""
import pathlib
import subprocess
import sys

lista = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else pathlib.Path(__file__).parents[2] / "config/orden-funciones.txt"
nm = subprocess.run(["nm", "--defined-only", sys.argv[1]], capture_output=True, text=True, check=True).stdout
hay = {linea.split(" ", 2)[-1] for linea in nm.splitlines()}
quiere = list(dict.fromkeys(lista.read_text().split()))
van = sum(n in hay for n in quiere)
print(f"orden de funciones: {van} de {len(quiere)}; de las 300 más usadas, {sum(n in hay for n in quiere[:300])}")
sys.exit(van * 2 < len(quiere))
