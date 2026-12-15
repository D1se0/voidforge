#!/usr/bin/env python3
"""Termina todos los procesos `voidforge-helper` que queden colgados (Linux).

Uso:
    scripts/kill-helpers.py            # lista y termina (SIGTERM, luego SIGKILL)
    scripts/kill-helpers.py --dry-run  # solo lista, no mata nada
    sudo scripts/kill-helpers.py       # necesario para helpers de root (modo real)

Detecta los procesos por el ejecutable real (/proc/<pid>/exe) o, si no es legible
(procesos de root), por /proc/<pid>/comm. No usa `pgrep -f`, que coincidiría con
cualquier shell que solo mencione "voidforge-helper" en su línea de comandos.
"""
import argparse
import os
import signal
import sys
import time

NAME = "voidforge-helper"
COMM = NAME[:15]  # el kernel trunca comm a 15 caracteres


def read(path):
    try:
        with open(path, "rb") as f:
            return f.read().replace(b"\0", b" ").decode(errors="replace").strip()
    except OSError:
        return ""


def is_helper(pid):
    try:
        exe = os.path.basename(os.readlink(f"/proc/{pid}/exe").removesuffix(" (deleted)"))
    except OSError:
        exe = ""
    return exe == NAME or read(f"/proc/{pid}/comm") == COMM


def find_helpers():
    me = {os.getpid(), os.getppid()}
    found = []
    for entry in os.listdir("/proc"):
        if entry.isdigit() and int(entry) not in me and is_helper(entry):
            found.append(int(entry))
    return sorted(found)


def describe(pid):
    state = ""
    for line in read(f"/proc/{pid}/status").splitlines():
        if line.startswith("State:"):
            state = line.split(None, 1)[1].strip()
            break
    try:
        uid = os.stat(f"/proc/{pid}").st_uid
    except OSError:
        uid = "?"
    return f"pid={pid} uid={uid} estado={state or '?'} cmd={read(f'/proc/{pid}/cmdline')[:100]}"


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    # un zombi sigue en /proc pero ya no se puede matar: se limpia cuando su padre lo recoja
    return "Z" not in (read(f"/proc/{pid}/stat").rsplit(")", 1)[-1].split() or [""])[0]


def send(pid, sig):
    try:
        os.kill(pid, sig)
        return True
    except ProcessLookupError:
        return True
    except PermissionError:
        print(f"  sin permiso para {pid}: ejecuta con sudo", file=sys.stderr)
        return False


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dry-run", action="store_true", help="solo listar")
    ap.add_argument("--wait", type=float, default=3.0, help="segundos antes de pasar de SIGTERM a SIGKILL (def. 3)")
    args = ap.parse_args()

    pids = find_helpers()
    if not pids:
        print(f"No hay procesos {NAME}.")
        return 0
    print(f"{len(pids)} proceso(s) {NAME}:")
    for p in pids:
        print("  " + describe(p))
    if args.dry_run:
        return 0

    for p in pids:
        send(p, signal.SIGTERM)
    deadline = time.monotonic() + args.wait
    while time.monotonic() < deadline and any(alive(p) for p in pids):
        time.sleep(0.1)
    for p in [p for p in pids if alive(p)]:
        print(f"  {p} no terminó con SIGTERM: SIGKILL")
        send(p, signal.SIGKILL)
    time.sleep(0.3)

    left = [p for p in pids if alive(p)]
    if left:
        print(f"Siguen vivos: {left} (¿root sin sudo, o zombis esperando a su padre?)", file=sys.stderr)
        return 1
    print("Todos terminados.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
