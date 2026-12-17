"""H03 CPU reserve vectors from the Python reference `hardware.topology`.

Each case writes a synthetic sysfs tree to a temporary directory and runs the
unmodified `hardware.topology()` over it with a patched allowed-CPU set. The
files and the outcome are recorded for the native port
(`native/core/src/hardware/cpu_reserve.rs`). Synthetic topologies only: the
function also reads `/proc/cpuinfo`, which is not recorded, so no output
depends on the host.

Usage: python3 -B tools/cpu_reserve_vectors.py [--write]
"""
import json
import pathlib
import sys
import tempfile
import unittest.mock

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import hardware  # noqa: E402

FIXTURE = ROOT / "native/core/tests/fixtures/h03-cpu-reserve-vectors.json"


def smt(cores, threads, l3_groups, packages=1):
    """`cores` physical cores per package, `threads` per core (sibling of
    CPU n is n + cores * packages), cores split evenly over `l3_groups`
    L3 caches per package. Level 1 and 2 indexes precede the L3 index."""
    total = cores * packages
    files = {}
    per = cores // l3_groups
    for t in range(threads):
        for p in range(packages):
            for c in range(cores):
                cpu = t * total + p * cores + c
                base = f"cpu{cpu}"
                files[f"{base}/topology/physical_package_id"] = str(p)
                files[f"{base}/topology/die_id"] = "0"
                files[f"{base}/topology/core_id"] = str(c)
                group = c // per
                members = [tt * total + p * cores + cc for tt in range(threads)
                           for cc in range(group * per, (group + 1) * per)]
                files[f"{base}/cache/index0/level"] = "1"
                files[f"{base}/cache/index0/shared_cpu_list"] = str(cpu)
                files[f"{base}/cache/index1/level"] = "2"
                files[f"{base}/cache/index1/shared_cpu_list"] = str(cpu)
                files[f"{base}/cache/index2/level"] = "3"
                files[f"{base}/cache/index2/shared_cpu_list"] = cpu_list(members)
    return files


def cpu_list(cpus):
    cpus = sorted(cpus)
    runs, start = [], cpus[0]
    for a, b in zip(cpus, cpus[1:] + [None]):
        if b != a + 1:
            runs.append(str(start) if start == a else f"{start}-{a}")
            start = b
    return ",".join(runs)


def without(files, needle):
    return {k: v for k, v in files.items() if needle not in k}


def cases():
    big = smt(16, 2, 2)
    return [
        ("four_cores_no_smt", smt(4, 1, 1), range(4)),
        ("two_ccds_sixteen_cores_smt", big, range(32)),
        ("first_four_cpus_of_two_ccds", big, range(4)),
        ("eight_cores_smt_one_l3", smt(8, 2, 1), range(16)),
        ("twelve_cores_three_l3", smt(12, 1, 3), range(12)),
        ("affinity_subset_across_ccds", big, [0, 2, 4, 9, 11, 16, 25]),
        ("two_packages", smt(4, 2, 1, packages=2), range(16)),
        ("no_cache_information", without(smt(8, 1, 1), "/cache/"), range(8)),
        ("missing_core_ids", without(smt(4, 1, 1), "core_id"), range(4)),
        ("three_cores_minimum", smt(3, 1, 1), range(3)),
        ("two_cores_smt_refused", smt(2, 2, 1), range(4)),
        ("siblings_only_refused", big, [0, 16, 1, 17]),
    ]


def run(files, allowed):
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(tmp)
        for rel, text in files.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text + "\n", encoding="ascii")
        prefix = "/sys/devices/system/cpu/"

        def rooted(p):
            p = str(p)
            return pathlib.Path(tmp, p[len(prefix):]) if p.startswith(prefix) else pathlib.Path(p)

        # Only sysfs paths move into the tree; `/proc/cpuinfo` is read but
        # not recorded.
        with unittest.mock.patch.object(hardware, "P", rooted), \
                unittest.mock.patch.object(hardware.os, "sched_getaffinity", lambda _: set(allowed)):
            try:
                topo = hardware.topology()
            except RuntimeError:
                return None
    aff = topo["affinity"]
    return {"all": aff["all"], "physical": len(aff["physical"]), "reserved": topo["reserved"]}


def vectors():
    out = []
    for name, files, allowed in cases():
        out.append({"name": name, "allowed": sorted(allowed), "files": files,
                    "expected": run(files, allowed)})
    return {"note": "Synthetic sysfs topologies through Python hardware.topology(); not a host's CPUs.",
            "cases": out}


def render():
    return json.dumps(vectors(), indent=1, sort_keys=True) + "\n"


if __name__ == "__main__":
    if sys.argv[1:] == ["--write"]:
        FIXTURE.write_text(render(), encoding="utf-8")
    elif sys.argv[1:]:
        sys.exit(__doc__)
    else:
        sys.stdout.write(render())
