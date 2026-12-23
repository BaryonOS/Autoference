"""CI-only cross-language test vectors from authoritative Python functions."""
import copy
import hashlib
import json
import pathlib
import random
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / "tests")]
import autotune
import research_campaign
import scheduling
from catalog import CPU_NEUTRAL_GPU_FIELDS, baseline, draw_value, key, norm, numeric_bounds, project_configuration, space
from gguf import memory_estimate
from hardware import G
from knowledge_contract import local_exploration_key
from research_campaign import measurement_identity, legacy_measurement_identity, identity_consistent
from test_v011 import H, T
from test_qwen4exp import fixture, VERSION, CTX
from test_research_campaigns import manifest
from test_validation_scheduling import trial, measurement


def vectors():
    model = fixture()
    domain = space(H, T, model, memory_estimate(model, CTX, "q8_0", VERSION, H), 100 * G, None, CTX)
    cpu = norm(baseline(domain, T), T)
    meta = manifest("fixture")
    cases = []

    def add(name, m, c=cpu, s=domain, topo=T, objective="gen"):
        try:
            projected = project_configuration(c, s, topo)[0]
        except (RuntimeError, ValueError):
            projected = None
        try:
            key = local_exploration_key(m, c, s, topo, objective)
        except (RuntimeError, ValueError):
            key = None
        cases.append(dict(name=name, meta=copy.deepcopy(m), config=copy.deepcopy(c), space=dict(s),
                          bounds=numeric_bounds(s), topology=topo, objective=objective,
                          v2=measurement_identity(m), v1=legacy_measurement_identity(m),
                          consistent=identity_consistent(m), projected=projected, key=key))

    add("baseline", meta)
    alternate = copy.deepcopy(meta)
    alternate["hardware"]["cpuinfo"] = "model name : Synthetic CPU\ncpu MHz : 4999\nflags : b a"
    alternate["safe_gpu"] = None
    add("volatile_clock_and_policy", alternate)
    add("neutral_cpu_fields", meta, dict(cpu, **CPU_NEUTRAL_GPU_FIELDS))
    add("nonneutral_cpu_field", meta, dict(cpu, cpu_moe=True))
    add("unknown_field", meta, dict(cpu, unexpected=1))
    add("different_objective", meta, objective="prefill")
    changed = copy.deepcopy(meta)
    changed["context"] *= 2
    add("context_change", changed)
    changed = copy.deepcopy(meta)
    changed["platform_inventory"]["os_release"] = "Nederlandse test é 😀"
    add("unicode_environment", changed)
    changed = copy.deepcopy(meta)
    changed["measurement_identity"] = legacy_measurement_identity(changed)
    add("verified_legacy", changed)
    changed["measurement_identity"]["signature"] = "0" * 64
    add("tampered_legacy", changed)
    changed = copy.deepcopy(meta)
    changed.pop("initial_telemetry")
    add("missing_evidence", changed)
    card = dict(pci="0000:01:00.0", vendor="0x1002", device="0x731f", driver="amdgpu",
                vram_total=8 * G, engine_device="Vulkan1", device_local_verified=True,
                link_width="16", link_speed="16 GT/s")
    gpu_meta = copy.deepcopy(meta)
    gpu_meta["initial_telemetry"]["gpus"] = [card]
    gpu_meta["safe_gpu"] = card
    gpu_meta["discovered_gpu"] = card
    gpu_topology = {"affinity": {"all": [0, 1, 2]}}
    gpu_config = dict(affinity="all", threads=2, threads_batch=3, batch=128, ubatch=32,
                      gpu_layers=1, kv_offload=True)
    gpu_space = {k: [v] for k, v in gpu_config.items()}
    add("hybrid", gpu_meta, gpu_config, gpu_space, gpu_topology)
    changed = copy.deepcopy(gpu_meta)
    changed["safe_gpu"] = None
    add("transient_admission", changed, gpu_config, gpu_space, gpu_topology)
    changed = copy.deepcopy(gpu_meta)
    changed["discovered_gpu"] = dict(card, link_speed="2.5 GT/s")
    add("different_link", changed, gpu_config, gpu_space, gpu_topology)
    changed = copy.deepcopy(gpu_meta)
    changed["discovered_gpu"] = None
    add("missing_mapping", changed, gpu_config, gpu_space, gpu_topology)
    values = [{}, {"z": "é😀", "a": "\n\x7f"}, [None, False, True, 0, -1, 2**64-1],
              {"control": "\b\f\r\t", "quote": '"', "slash": "\\"}]
    digests = []
    for value in values:
        canonical = json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)
        digests.append(dict(value=value, canonical=canonical, sha256=hashlib.sha256(canonical.encode()).hexdigest()))
    qualification = []
    reference = trial(1, cpu, phase="final", nquality=len(scheduling.QUALITY_NAMES))
    candidate = trial(2, cpu, phase="final", nquality=len(scheduling.QUALITY_NAMES))

    def check(name, row, ref=reference):
        qualification.append(dict(name=name, candidate=copy.deepcopy(row), reference=copy.deepcopy(ref),
            quality=autotune.quality_pass(row), screen=research_campaign.valid_screen_observation(row),
            final=autotune.final_validation_pass(row, ref),
            pair=autotune.final_validation_pass(ref, ref) and autotune.final_validation_pass(row, ref)))

    check("valid_final", candidate)
    for name, change in (
        ("wrong_status", lambda r: r.update(status="unsafe")),
        ("wrong_phase", lambda r: r.update(phase="screen")),
        ("bad_key", lambda r: r.update(key="tampered")),
        ("quality_missing", lambda r: r["data"]["quality"].pop()),
        ("quality_duplicate", lambda r: r["data"]["quality"][-1].update(name=scheduling.QUALITY_NAMES[0])),
        ("quality_failed", lambda r: r["data"]["quality"][0].update(status="fail")),
        ("guard_cleanup", lambda r: r["data"]["guard"].update(cleanup_confirmed=False)),
        ("guard_returncode", lambda r: r["data"]["guard"].update(watchdog_returncode=1)),
        ("context_unverified", lambda r: r["data"]["evidence"].update(context_verified=False)),
        ("runtime_mismatch", lambda r: r["data"]["evidence"].update(runtime_mismatches=["fixture"])),
        ("token_count_wrong", lambda r: r["data"]["screen"][0].update(stream_token_count=63)),
        ("screen_repeat_missing", lambda r: r["data"]["screen"].pop()),
        ("screen_metric_tampered", lambda r: r["data"]["metrics"].update(gen=999)),
        ("long_missing", lambda r: r["data"]["long"].pop()),
        ("long_wrong_context", lambda r: r["data"]["long"].append(measurement(512))),
        ("final_metric_tampered", lambda r: r["data"]["final_metrics"].update(gen=999)),
        ("spread_tampered", lambda r: r["data"]["spread"].update(gen=[0,999])),
    ):
        changed = copy.deepcopy(candidate)
        change(changed)
        check(name, changed)
    changed = copy.deepcopy(reference)
    changed["data"]["quality"][0]["status"] = "fail"
    check("bad_reference", candidate, changed)
    changed = copy.deepcopy(reference)
    changed["data"]["guard"]["cleanup_confirmed"] = False
    check("reference_guard_failure", candidate, changed)
    return dict(cases=cases, digests=digests, qualification=qualification, resume=resume_vector(),
                normalization=normalization_vectors(domain, cpu))


def normalization_vectors(domain, cpu):
    """Raw configurations with catalog.norm's result; null where norm raises."""
    cases = []

    def add(name, config, topo=T):
        try:
            normalized = norm(config, topo)
        except (KeyError, TypeError, ValueError):
            normalized = None
        cases.append(dict(name=name, config=copy.deepcopy(config), topology=topo, normalized=normalized))

    add("canonical", cpu)
    add("threads_above_affinity", dict(cpu, affinity="ccd0", threads=8, threads_batch=8))
    add("ubatch_above_batch", dict(cpu, batch=128, ubatch=512))
    add("active_gpu_fields_on_cpu_cell", dict(cpu, kv_offload=True, cpu_moe=True, n_cpu_moe=3,
                                               moe_cache=2, host_buffer=False))
    add("gpu_cell_keeps_gpu_fields", dict(cpu, gpu_layers=1, kv_offload=True, cpu_moe=True, n_cpu_moe=3,
                                           moe_cache=2, host_buffer=False))
    add("gpu_cell_without_cpu_moe", dict(cpu, gpu_layers=1, cpu_moe=False, n_cpu_moe=3, moe_cache=2))
    add("lazy_mode_without_mmap", dict(cpu, load_mode="dio", lazy_mode="on"))
    add("inactive_draft_fields", dict(cpu, draft_max=5, draft_ubatch=64, draft_threads=4))
    add("draft_clipped", dict(cpu, speculative="draft-mtp", affinity="ccd0", threads=8, ubatch=32,
                              draft_ubatch=64, draft_threads=8))
    add("draft_threads_follow_threads", dict(cpu, speculative="draft-mtp", threads=3, draft_threads=0))
    add("core_fields_only", {k: cpu[k] for k in ("affinity", "threads", "threads_batch", "batch", "ubatch",
                                                 "gpu_layers", "kv_offload")})
    add("unknown_affinity", dict(cpu, affinity="absent"))
    # Unconditional draws over the synthetic domain, as the engine's random
    # strategy makes them before normalization. Fixed seed; no host facts.
    rng = random.Random(20261222)
    for index in range(64):
        add(f"draw_{index}", {k: draw_value(domain, k, rng, True) for k in domain})
    return cases


def resume_vector():
    """A selected run whose resume_sources were written by resume_rows, as autotune does."""
    from database import Database
    from research_session import resume_rows
    from test_research_campaigns import sample
    config = dict(affinity="all", threads=2, threads_batch=2, batch=128, ubatch=32, gpu_layers=0, kv_offload=False)
    search = {k: [v] for k, v in config.items()}
    # An older domain that also recorded the CPU-neutral GPU fields: autotune's
    # configuration projection removes them for the current domain.
    widened = dict(config, **CPU_NEUTRAL_GPU_FIELDS)

    def session(run_id, signature, mode, domain):
        meta = manifest(signature)
        space_ = {k: [v] for k, v in domain.items()}
        meta.update(session_id=run_id, mode=mode, search_space=space_, numeric_bounds=numeric_bounds(space_))
        meta["measurement_identity"] = measurement_identity(meta)
        return meta

    def observation(row_config, repeats=1):
        data = sample(dict(row_config))
        data["screen"] *= repeats
        data["physical_execution_started"] = True
        return data

    with tempfile.TemporaryDirectory() as directory:
        db = Database(pathlib.Path(directory) / "engine.sqlite3")
        current = session("selected", "d" * 64, "resume", config)
        identity = current["measurement_identity"]["signature"]
        for run_id, signature, domain in (("original", "e" * 64, config), ("widened", "f" * 64, widened)):
            db.new_run(run_id, signature, session(run_id, signature, "adaptive", domain), "campaign", identity)
            for phase, category, status, data in (
                    ("screen", "random", "ok", observation(domain)),
                    ("reference", "reference:primary", "ok", observation(domain, 2)),
                    ("screen", "exploit", "unsafe", {"reason": "synthetic veto"})):
                db.finish(db.start(run_id, signature, phase, category, key(domain), domain), status, data)
            db.end_run(run_id, "completed")
        _, provenance = resume_rows(db, {}, current, campaign_id="campaign",
                                    configuration_projection=lambda c: project_configuration(c, search, current["hardware"]))
        current["resume_sources"] = provenance
        db.new_run("selected", "d" * 64, current, "campaign", identity, "resume_campaign")
        db.end_run("selected", "completed")
        raw = db.db
        runs = {r[0]: dict(signature=r[1], status=r[2], metadata=r[3])
                for r in raw.execute("SELECT id, signature, status, metadata FROM runs")}
        rows = [dict(zip(("id", "run_id", "signature", "phase", "category", "status", "config_key", "config", "data"), r))
                for r in raw.execute("SELECT id, run_id, signature, phase, category, status, config_key, config, data "
                                     "FROM experiments ORDER BY id")]
        db.close()
    return dict(runs=runs, rows=rows)


if __name__ == "__main__":
    destination = pathlib.Path(sys.argv[1])
    with destination.open("x", encoding="utf-8") as file:
        json.dump(vectors(), file, allow_nan=False)
