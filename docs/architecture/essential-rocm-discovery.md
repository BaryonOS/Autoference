# Essential ROCm / HIP and local compute inventory

## Implemented scope

Essential now observes local ROCm / HIP files on Linux and Windows and exposes
their status in the Local AI view. This is native Rust discovery with a closed
TypeScript presentation contract. It does not load a library, execute a discovered
tool, install a driver, contact a service, select a GPU or authorize inference.

The existing `local_runtime_inventory` command retains
`essential-runtime-inventory-v1` and its previous fields. Its additive `rocm`
object contains the platform, inspection scope, truncation flag, HIP runtime and
llama.cpp HIP backend observations, and the closed tool IDs `rocminfo`,
`hipconfig`, and `amd_smi`. `compatibility_verified` and `execution_enabled` are
always false. Paths, environment values, runtime ordinals and device identifiers
are neither projected to the renderer nor persisted by this inspection.

The four observation states have separate meanings:

| State | Meaning |
| --- | --- |
| `found` | A regular file with an expected name was observed. It may still be unusable or incompatible. |
| `not_observed` | No matching file was observed in the completed bounded search scope. This is not proof of system-wide absence. |
| `unknown` | Missing input, an I/O failure or an exhausted bound prevents a negative observation. |
| `unsupported` | This inspection is not implemented for the current platform. |

Positive observations survive an incomplete search. The UI shows an incomplete
inspection when any observation is unknown, even when no numeric limit was hit.
Malformed or incoherent IPC objects produce unknown presentation. The renderer
rejects true compatibility/execution flags and projects only known fields.

## Locations and bounds

The public Rust `RuntimeInventory` retains its PATH-only contract. The desktop
adapter adds file observations on its blocking worker and skips these probes
on unsupported targets. A fixed macOS framework path can give a complete
negative observation even when a separate PATH scan for a GGML module is
incomplete. The accelerator worker starts only after the basic hardware
worker returns successfully. A failed or busy optional worker leaves those
observations unavailable. After two seconds of waiting, Device returns the
base report and discards late results. A kernel read can outlive that wait.
The single worker slot stays occupied until it exits. CPU topology runs
in parallel with its own separate slot and the same wait limit. No response
grants admission. Rust projects an unknown driver as null and
withholds used memory without a total before sending a device row to the UI.

- Inspect only absolute directories among the first 64 PATH entries. Empty
  and relative entries count toward the bound and are skipped, as in desktop
  runtime inventory. The app states these exclusions in both languages.
  A negative result describes the inspected locations only. A missing PATH
  or truncation prevents negative findings for PATH-dependent probes.
  Empty `HIP_PATH` and `ROCM_PATH` roots are treated as unset. Nonempty
  relative configured roots make missing observations unknown.
- On Linux, inspect `/opt/rocm`, numeric `/opt/rocm-*` installations and known
  system library directories. On Windows, inspect `ProgramFiles/AMD/ROCm` and
  numeric installation subdirectories. Canonical installation symlinks are
  allowed only as file-presence observations.
- Inspect at most 64 entries when finding version directories, at most 128
  entries in each fallback HIP library-name enumeration, and at most 1,024 file
  metadata probes. No recursive filesystem search is performed.
- Recognize the Linux names `libamdhip64.so` and numeric ABI suffixes, and the
  Windows names `amdhip64.dll` and `amdhip64_<digits>.dll`. ABI suffixes are not
  interpreted as ROCm release versions. Malformed suffixes and backup names are
  excluded. Linux backend detection accepts `libggml-hip.so` and numeric ABI
  suffixes such as `libggml-hip.so.0.9.4`. Windows retains `ggml-hip.dll`.
  Backend and HIP runtime observations are independent.
- A partial fallback library enumeration leaves missing HIP runtime and Linux
  backend observations unknown. Fixed tool observations remain independent.
  The 128-entry limit can leave an uncommon numeric soname outside the inspected
  subset of a large library directory. That deliberately remains unknown; this
  bounded inventory does not promise exhaustive installed-library discovery.

These are count limits, not a hard filesystem latency guarantee. A remote or
unresponsive filesystem can delay a metadata operation. The existing command
runs the inspection in a blocking worker, outside the UI thread.

## Additional local compute files

The same IPC command adds an independent `compute` object with schema
`essential-compute-files-v1`. Its 21 rows contain only a closed key, a runtime
file observation and an optional separate GGML module observation. All three
flags for compatibility, execution verification and execution enablement stay
false. Missing or malformed sections leave valid independent observations
visible. Conflicting platform reports invalidate both. The earlier ROCm fields
remain available to older renderers.

| File names inspected | Desktop search scope |
| --- | --- |
| Vulkan Compute, OpenCL, native WebGPU (wgpu-native or Dawn), llama.cpp, GGML, OpenVINO, ONNX Runtime, ExecuTorch, LiteRT / TensorFlow Lite C | Linux, Windows, macOS |
| CUDA ABI, Intel oneAPI / SYCL, TensorRT, ZLUDA-specific names, Qualcomm QNN System and HTP, OpenVINO Intel NPU plugin | Linux, Windows |
| MLX | Linux, macOS |
| Google TPU / XLA (`libtpu.so` only) | Linux |
| DirectML | Windows |
| Metal and Core ML | macOS |

The additional search uses fixed filenames under at most 64 PATH entries and
up to eight system directories. It does not enumerate packages, inspect Python
environments or contact devices or cloud services. On macOS, Metal, Core ML and
OpenCL use system framework metadata. The GGML observation checks a separate
dynamic module for CPU, Vulkan, HIP, CUDA, OpenCL, Metal, SYCL, WebGPU or OpenVINO.
The two files can come from unrelated builds. Bundled, static, versioned and
private installations can be missed. These limits describe the search, not a
support matrix. File names cannot identify loaded providers, operator placement,
fallbacks, model compatibility, driver versions or a specific device.

For example, [ZLUDA](https://github.com/vosen/ZLUDA) can expose CUDA names.
A CUDA file cannot identify NVIDIA hardware. A local
[ONNX Runtime](https://onnxruntime.ai/docs/execution-providers/) library does
not identify an active execution provider. A [Core ML](https://developer.apple.com/documentation/coreml/mlcomputeunits)
framework record does not establish Neural Engine use. The [GGML build options](https://github.com/ggml-org/llama.cpp/blob/master/ggml/CMakeLists.txt),
[DirectML distribution](https://learn.microsoft.com/windows/ai/directml/dml-version-history),
[LiteRT releases](https://github.com/google-ai-edge/LiteRT/releases) and
[ExecuTorch QNN guide](https://docs.pytorch.org/executorch/stable/backends-qualcomm.html)
describe upstream components only. References checked 2026-12-12.

## Device observations

On Linux the existing `hardware_inventory` worker also reads the bounded
[accelerator classes](https://docs.kernel.org/accel/introduction.html)
and DRM snapshot in `hardware::accelerator`. Device shows the reported
interfaces, recognized kernel driver and numeric module version where available.
A missing or inconsistent snapshot is unknown. An empty snapshot reports only
that no interfaces were observed. One device with both interface classes yields
a single row. The view omits PCI addresses and product codes, paths, placement
groups, unrecognized driver strings and persistent identifiers.

For the amdgpu driver the view accepts up to eight distinct, ordered
[GC IP revisions](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/amd/amdgpu/amdgpu_discovery.c)
from one observation. Missing or inconsistent revisions stay unknown.
Each [PCIe report](https://github.com/torvalds/linux/blob/master/drivers/pci/pci-sysfs.c)
pairs a link rate in MT/s per lane with its lane count. Device displays GT/s
and width separately for the reported maximum and current sample. A partial
pair or a sample exceeding either known maximum is withheld. The kernel reads
are sequential. They cannot establish sustained bandwidth. Refresh replaces
the whole view, including on failure. No GC revision or link observation
selects a runtime, changes a scientific identity or grants execution.

The reported VRAM pool and its transient usage stay separate. Unknown memory,
shared memory and zero usage have distinct implications. No capacity is inferred
from this accounting pool, or added to the independent graphics or RAM figures.
Neither kernel class order nor the presence of a runtime file identifies the
runtime device. Module version does not establish a userspace library version.
The application does not open a device for I/O, load code or grant admission here.

### Multi-device topology and sensor inputs

Device counts unordered pairs in the same or different NUMA nodes, PCI roots
and IOMMU groups. An absent endpoint fact contributes to the unknown count.
The projection requires the complete canonical sequence of pairs for the
current rows. Each set of three counts must sum to the number of pairs.
Neither group identities nor row indices leave Rust. No pairing carries over
to the next refresh or implies peer access, isolation or throughput.

The existing bounded hwmon scan counts temperature, power and energy input
channels per interface. It combines matching power input and average indices
within one directory. A missing count remains unavailable. Zero denotes an
observed absence of matching channels. These counts give no readings, safety
limits or assurance of telemetry availability during inference.

### Linux node permission observations

Device now shows three separate, transient permission checks. These cover
the [KFD and DRM render interfaces used by ROCm](https://rocm.docs.amd.com/projects/install-on-linux/en/latest/how-to/docker.html)
and the [Linux accel class](https://docs.kernel.org/accel/introduction.html).
DRM render nodes can belong to other drivers. No check binds a device to
a runtime or changes user groups, permissions, isolation or drivers.

The existing bounded class inspection samples render and accel nodes and
discards the report if membership changes. KFD uses one fixed sysfs entry.
Each check pins metadata with [O_PATH](https://man7.org/linux/man-pages/man2/open.2.html),
rejects symbolic links in device paths, requires a character node matching
the kernel device number and reads that number back. The pinned descriptor
is checked through the process's own procfs entry with
[effective credentials](https://man7.org/linux/man-pages/man2/access.2.html).
No ioctl, read, write or execution is attempted on the device.

IPC returns only a status for each class. A missing device file is distinct
from an unobserved class, denied permission, conflicting results and missing
or inconsistent evidence. Unknown kernel support or unavailable procfs
leaves the check unknown. Mixed access requires observed permission results.
A missing node alongside a present one or any unresolved node makes the
class unknown. Uniformly absent nodes report missing.
Snapshots can race hotplug and permission changes.
Even a positive result cannot establish future access, driver compatibility,
device placement, a successful runtime call or safe memory admission.

## Runtime integration remains separate

Finding HIP files is not evidence that llama.cpp loaded its ROCm backend or that
the selected GPU is supported. Upstream llama.cpp builds HIP with `GGML_HIP=ON`
and `GPU_TARGETS`; actual backend/device evidence must come from the exact
reviewed runtime build. An upstream build target is not the same as AMD's
official OS/GPU support matrix.

The current native runtime contract plans a CPU reference and does not provide
a production GPU launcher. The independent CPU reference safety policy rejects
accelerator requests. This change preserves that behavior and adds no renderer
command, launch authority, driver modification, GPU workload or collective
transmission.

The next executable ROCm integration requires the R-owned reviewed binary and
backend identity, an owned guarded runtime lifecycle, and a fresh binding of the
selected ROCm device to H's coherent local observation. H/F must establish the
selected target's dedicated/shared/unknown memory semantics; R must enforce
independent memory/thermal/pressure and containment evidence. Qualification,
controlled model identity and physical verification remain separate gates.
Missing evidence must remain unknown rather than silently selecting a fallback
GPU. Do not change `CpuReferenceSafety` to accept accelerators or treat the
inventory booleans as admission evidence.

## Verification

Local Linux software verification on 2026-12-11 passed 23 discovery tests
(including 12 ROCm fixtures), two tests of the exact native JSON projection,
TypeScript compilation and four frontend contract/status tests. Fixtures cover
numeric ABI names, version directories, symlinks, permission failures, relative
input, bounds, positive observations during truncation, platform separation,
malformed IPC and false execution claims. These tests are software evidence,
not an observed ROCm installation or GPU inference result. The existing native
workflow executes these tests on Linux, Windows and macOS; actual hosted results
must be recorded against the commit that ran them.

## Primary implementation references

- AMD. (n.d.). [ROCm compatibility matrix](https://rocm.docs.amd.com/en/latest/compatibility/compatibility-matrix.html).
- AMD. (n.d.). [Radeon and Ryzen compatibility](https://rocm.docs.amd.com/projects/radeon-ryzen/en/latest/docs/compatibility/compatibility.html).
- ggml-org. (n.d.). [llama.cpp build documentation: HIP](https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md#hip).
- ggml-org. (n.d.). [llama.cpp release workflow](https://github.com/ggml-org/llama.cpp/blob/master/.github/workflows/release.yml).

Retrieved 2026-12-11. These references explain upstream interfaces and support
claims; they are not Autoference empirical results.
