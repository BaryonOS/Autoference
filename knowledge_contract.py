"""ADR-002 first local/offline exploration contract.

Read-only view over existing SQLite records and engine compatibility, not
a second corpus, export schema, profile promotion gate or scheduler.
"""
import time
from catalog import CPU_NEUTRAL_GPU_FIELDS, cpu_configuration, project_configuration
from research_campaign import digest, identity_consistent, observed_gpu_identity
from research_session import resume_rows

EXPLORATION_SCHEMA = "local-exploration-v1"
OBJECTIVES = frozenset(("gen", "prefill", "combined"))


def local_exploration_key(manifest, config, space, topology, objective):
    """Key for a comparable v6 cold screening cell, not a participant.

    Only reviewed, explicitly projected settings are accepted. Existing
    measurement identities are local-only, not privacy-approved exports.
    """
    if objective not in OBJECTIVES:
        raise ValueError("Unsupported local exploration objective")
    identity = identity_consistent(manifest)
    if identity is None:
        raise ValueError("Verified measurement identity required")
    effective, _ = project_configuration(config, space, topology)
    if cpu_configuration(effective):
        for name in CPU_NEUTRAL_GPU_FIELDS:
            effective.pop(name, None)
        execution = {"kind": "cpu"}
    elif type(effective.get("gpu_layers")) is int and effective["gpu_layers"] > 0:
        gpu, link = observed_gpu_identity(manifest)
        if gpu is None or link is None:
            raise ValueError("Verified GPU mapping and link required")
        execution = {"kind": "gpu", "mapping": gpu, "link": link}
    else:
        raise ValueError("Unknown effective execution class")
    return EXPLORATION_SCHEMA + ":" + digest({
        "schema": EXPLORATION_SCHEMA,
        "measurement": identity["signature"],
        "execution": execution,
        "objective": objective,
        "workload": "v6-cold-screen-512-64",
        "effective": effective,
    })


def completed_exploration_index(db, manifest, space, topology, objective, *,
                                run_id=None, campaign_id=None, deadline=None):
    """Return local completed screen-cell keys and original evidence IDs.

    Use explicit resume and its validation/provenance rules. Read only:
    no recovery, migration, automatic reuse, claim or execution. Known
    synthetic labels are excluded. This assumes trusted local execution
    records; it is not an ingestion or qualification interface.
    """
    if bool(run_id) == bool(campaign_id):
        raise ValueError("Explicitly select exactly one run or campaign")
    if deadline is None:
        raise ValueError("Bounded lookup deadline required")
    if objective not in OBJECTIVES:
        raise ValueError("Unsupported local exploration objective")
    rows, _ = resume_rows(
        db, {}, manifest, requested=run_id, campaign_id=campaign_id,
        configuration_projection=lambda c: project_configuration(c, space, topology),
        deadline=deadline,
    )
    result = {}
    for row in rows:
        if time.monotonic() >= deadline:
            raise RuntimeError("Local knowledge lookup deadline expired")
        if row["phase"] != "screen" or row["status"] != "ok":
            continue
        meta = db.run(row["run_id"])["metadata"]
        if any(record.get("synthetic") is not None and record["synthetic"] is not False
               for record in (meta, row, row["data"])):
            continue
        key = local_exploration_key(manifest, row["config"], space, topology, objective)
        result.setdefault(key, []).append(row["id"])
    return {key: tuple(ids) for key, ids in result.items()}
