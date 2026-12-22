"""Lance une commande lourde (compilation, banc, essais) sans jamais gêner le reste du PC.

    python outils/doux.py cargo test -p declined-core

Tout ce que la commande lance est enfermé dans un « job » Windows, qui impose :
- une priorité sous la normale (un programme ne peut plus se mettre en priorité haute) ;
- certains cœurs seulement : 8 fils du processeur restent toujours libres ;
- un plafond de mémoire : au-delà, c'est la commande qui échoue, pas Windows ;
- deux commandes lourdes à la fois au plus, chacune sur ses propres cœurs ; les autres attendent ;
- l'arrêt de tous ses programmes quand elle se termine ou qu'on l'interrompt.

Réglages : DECLINED_COEURS (masque hexadécimal), DECLINED_MEMOIRE_GO.
"""

import ctypes
import os
import shutil
import subprocess
import sys
import time
from ctypes import wintypes as w

K = ctypes.WinDLL("kernel32", use_last_error=True)
K.CreateJobObjectW.restype = w.HANDLE
K.CreateJobObjectW.argtypes = [ctypes.c_void_p, w.LPCWSTR]
K.SetInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD]
K.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
K.GetCurrentProcess.restype = w.HANDLE
K.CreateMutexW.restype = w.HANDLE
K.CreateMutexW.argtypes = [ctypes.c_void_p, w.BOOL, w.LPCWSTR]
K.WaitForMultipleObjects.argtypes = [w.DWORD, ctypes.POINTER(w.HANDLE), w.BOOL, w.DWORD]
K.WaitForMultipleObjects.restype = w.DWORD
K.ReleaseMutex.argtypes = [w.HANDLE]

BELOW_NORMAL = 0x4000
LIMITS = 0x10 | 0x20 | 0x200 | 0x2000  # cœurs, priorité, mémoire du job, tout arrêter à la fin


class Basic(ctypes.Structure):
    _fields_ = [
        ("PerProcessUserTimeLimit", ctypes.c_int64),
        ("PerJobUserTimeLimit", ctypes.c_int64),
        ("LimitFlags", w.DWORD),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", w.DWORD),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", w.DWORD),
        ("SchedulingClass", w.DWORD),
    ]


class Extended(ctypes.Structure):
    _fields_ = [
        ("Basic", Basic),
        ("Io", ctypes.c_uint64 * 6),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]


def check(ok):
    if not ok:
        raise ctypes.WinError(ctypes.get_last_error())


def cores(lane):
    """Moitié `lane` des fils permis : tous sauf les 8 premiers (cœurs rapides, laissés à l'utilisateur).
    Répartis par paires (les deux fils d'un même cœur vont ensemble)."""
    if os.environ.get("DECLINED_COEURS"):
        return int(os.environ["DECLINED_COEURS"], 16)
    n = os.cpu_count() or 1
    free = 8 if n >= 16 else n // 2
    return sum(1 << i for i in range(free, n) if i // 2 % 2 == lane)


def main(cmd):
    if not cmd:
        sys.exit(__doc__)
    # Deux places. La première garde l'ancien nom : elle compte aussi les commandes lancées avant ce partage.
    names = ("Local\\declined-commande-lourde", "Local\\declined-commande-lourde-2")
    lanes = (w.HANDLE * 2)(*(K.CreateMutexW(None, False, n) for n in names))
    check(all(lanes))
    start = time.time()
    # Attente sans limite : relancer l'attente ferait repasser au bout de la file à chaque fois.
    # 0-1 : place obtenue ; 0x80-0x81 : le précédent a été coupé sans la rendre, elle est à nous aussi.
    got = K.WaitForMultipleObjects(2, lanes, False, 0xFFFFFFFF)
    check(got in (0, 1, 0x80, 0x81))
    lane = got & 1
    if time.time() - start > 3:
        print(f"[doux] a attendu son tour {time.time() - start:.0f} s", file=sys.stderr, flush=True)

    mask = cores(lane)
    info = Extended()
    info.Basic.LimitFlags = LIMITS
    info.Basic.Affinity = mask
    info.Basic.PriorityClass = BELOW_NORMAL
    info.JobMemoryLimit = int(float(os.environ.get("DECLINED_MEMOIRE_GO", "6")) * (1 << 30))
    job = K.CreateJobObjectW(None, None)
    check(job)
    check(K.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info)))
    check(K.AssignProcessToJobObject(job, K.GetCurrentProcess()))

    env = dict(os.environ)
    count = bin(mask).count("1")
    threads = str(max(1, count // 2))
    env.setdefault("CARGO_BUILD_JOBS", str(max(1, count // 2)))
    env.setdefault("RUST_TEST_THREADS", threads)
    env.setdefault("OMP_NUM_THREADS", "1")
    exe = shutil.which(cmd[0]) or cmd[0]
    code = subprocess.call([exe, *cmd[1:]], env=env)
    K.ReleaseMutex(lanes[lane])
    sys.exit(code)


if __name__ == "__main__":
    main(sys.argv[1:])
