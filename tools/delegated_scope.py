"""Run one command with AUTOFERENCE_TEST_CGROUP_PARENT set to a fresh, empty,
user-owned cgroup v2 directory with cpu, memory and pids delegated.

Development harness only; nothing imports it at runtime. It re-runs itself in
a transient user scope (`systemd-run --user --scope -p Delegate=yes`), moves
itself into `<scope>/sup`, creates `<scope>/work` and enables the controllers,
then runs the command. Never as root.

Usage (from native/): python3 -B ../tools/delegated_scope.py -- cargo test --locked -p autoference-storage
"""
import os
import subprocess
import sys

INSIDE = "AUTOFERENCE_DELEGATED_SCOPE_INSIDE"
CONTROLLERS = ("cpu", "memory", "pids")


def write(path, value):
    with open(path, "w", encoding="ascii") as handle:
        handle.write(value)


def main(argv):
    command = argv[1:] if argv[:1] == ["--"] else argv
    if not command:
        sys.exit(__doc__)
    if os.geteuid() == 0:
        sys.exit("refusing to run as root")
    if os.environ.get(INSIDE) != "1":
        scope = ["systemd-run", "--user", "--scope", "--quiet", "-p", "Delegate=yes"]
        env = dict(os.environ, **{INSIDE: "1"})
        return subprocess.call([*scope, "--", sys.executable, "-B", os.path.abspath(__file__), "--", *command], env=env)
    with open("/proc/self/cgroup", encoding="ascii") as handle:
        line = handle.read().strip()
    scope = "/sys/fs/cgroup" + line.split("::", 1)[1]
    sup, work = scope + "/sup", scope + "/work"
    os.umask(0o022)
    os.mkdir(sup)
    os.mkdir(work)
    try:
        write(sup + "/cgroup.procs", str(os.getpid()))
        write(scope + "/cgroup.subtree_control", " ".join("+" + c for c in CONTROLLERS))
        write(work + "/cgroup.subtree_control", " ".join("+" + c for c in CONTROLLERS))
        env = {k: v for k, v in os.environ.items() if k != INSIDE}
        env["AUTOFERENCE_TEST_CGROUP_PARENT"] = work
        return subprocess.call(command, env=env)
    finally:
        # Best effort: systemd removes the scope when its last process exits.
        for step in (
            lambda: os.rmdir(work),
            lambda: write(scope + "/cgroup.subtree_control", " ".join("-" + c for c in CONTROLLERS)),
            lambda: write(scope + "/cgroup.procs", str(os.getpid())),
            lambda: os.rmdir(sup),
        ):
            try:
                step()
            except OSError as error:
                print(f"delegated_scope: cleanup: {error}", file=sys.stderr)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
