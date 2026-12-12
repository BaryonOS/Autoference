//! Local file evidence only. A loader and a GGML module can belong to
//! different installations and neither binds an executable to a device.
use super::{rocm::Presence, MAX_PATH_ENTRIES};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeFiles {
    pub platform: &'static str,
    pub truncated: bool,
    pub rows: Vec<ComputeFile>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeFile {
    pub backend: &'static str,
    pub runtime: Presence,
    pub ggml: Option<Presence>,
}

pub fn inspect() -> ComputeFiles {
    let platform = std::env::consts::OS;
    let system: Vec<PathBuf> = match platform {
        "linux" => [
            "/usr/lib",
            "/usr/lib64",
            "/usr/local/lib",
            "/lib",
            "/lib64",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/opt/intel/oneapi/compiler/latest/lib",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect(),
        "macos" => ["/usr/local/lib", "/opt/homebrew/lib"]
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        "windows" => vec![std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("System32")],
        _ => return ComputeFiles::unavailable(),
    };
    let path = std::env::var_os("PATH");
    observe(
        platform,
        path.as_deref(),
        system,
        Path::new("/System/Library/Frameworks"),
    )
}

impl ComputeFiles {
    pub fn unavailable() -> Self {
        Self {
            platform: "unknown",
            truncated: false,
            rows: Vec::new(),
        }
    }
}

fn observe(
    platform: &'static str,
    path: Option<&OsStr>,
    mut dirs: Vec<PathBuf>,
    frameworks: &Path,
) -> ComputeFiles {
    let mut truncated = false;
    if let Some(path) = path {
        let mut entries = std::env::split_paths(path);
        // Relative entries and the working directory are outside the desktop
        // scan scope. They still consume the same budget as absolute entries.
        dirs.extend(
            entries
                .by_ref()
                .take(MAX_PATH_ENTRIES)
                .filter(|dir| dir.is_absolute()),
        );
        truncated = entries.next().is_some();
    }
    dirs.sort_unstable();
    dirs.dedup();
    let files = |names: &[&str]| {
        let mut incomplete = truncated || path.is_none();
        for dir in dirs.iter() {
            if !dir.is_absolute() {
                incomplete = true;
                continue;
            }
            for name in names {
                match dir.join(name).metadata() {
                    Ok(meta) if meta.is_file() => return Presence::Found,
                    Ok(_) => (),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                    Err(_) => incomplete = true,
                }
            }
        }
        if incomplete {
            Presence::Unknown
        } else {
            Presence::NotObserved
        }
    };
    let framework = |name: &str| match frameworks
        .join(name)
        .join("Resources/Info.plist")
        .metadata()
    {
        Ok(meta) if meta.is_file() => Presence::Found,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Presence::NotObserved,
        _ => Presence::Unknown,
    };
    let module = |name: &str| match platform {
        "linux" => files(&[&format!("libggml-{name}.so")]),
        "windows" => files(&[&format!("ggml-{name}.dll")]),
        "macos" => files(&[&format!("libggml-{name}.dylib")]),
        _ => Presence::Unsupported,
    };
    if !matches!(platform, "linux" | "windows" | "macos") {
        return ComputeFiles::unavailable();
    }
    // A CUDA ABI filename alone cannot identify NVIDIA hardware or ZLUDA.
    let library = |linux: &[&str], windows: &[&str], macos: &[&str]| {
        let names = match platform {
            "linux" => linux,
            "windows" => windows,
            _ => macos,
        };
        if names.is_empty() {
            Presence::Unsupported
        } else {
            files(names)
        }
    };
    let apple = |name| {
        if platform == "macos" {
            framework(name)
        } else {
            Presence::Unsupported
        }
    };
    let rows = [
        (
            "vulkan",
            library(
                &["libvulkan.so.1", "libvulkan.so"],
                &["vulkan-1.dll"],
                &["libvulkan.1.dylib", "libvulkan.dylib"],
            ),
        ),
        ("cuda", library(&["libcuda.so.1"], &["nvcuda.dll"], &[])),
        (
            "opencl",
            if platform == "macos" {
                apple("OpenCL.framework")
            } else {
                library(&["libOpenCL.so.1", "libOpenCL.so"], &["OpenCL.dll"], &[])
            },
        ),
        ("metal", apple("Metal.framework")),
        (
            "sycl",
            library(
                &["libsycl.so", "libsycl.so.7", "libsycl.so.8", "libsycl.so.9"],
                &["sycl7.dll", "sycl8.dll", "sycl9.dll"],
                &[],
            ),
        ),
        ("tpu_xla", library(&["libtpu.so"], &[], &[])),
        ("directml", library(&[], &["DirectML.dll"], &[])),
        (
            "webgpu",
            library(
                &["libwgpu_native.so", "libwebgpu_dawn.so"],
                &["wgpu_native.dll", "webgpu_dawn.dll"],
                &["libwgpu_native.dylib", "libwebgpu_dawn.dylib"],
            ),
        ),
        (
            "llama_cpp",
            library(
                &["libllama.so", "libllama.so.0"],
                &["llama.dll"],
                &["libllama.dylib", "libllama.0.dylib"],
            ),
        ),
        (
            "ggml",
            library(
                &["libggml.so", "libggml.so.0"],
                &["ggml.dll"],
                &["libggml.dylib", "libggml.0.dylib"],
            ),
        ),
        (
            "openvino",
            library(
                &["libopenvino.so"],
                &["openvino.dll"],
                &["libopenvino.dylib"],
            ),
        ),
        (
            "onnxruntime",
            library(
                &["libonnxruntime.so", "libonnxruntime.so.1"],
                &["onnxruntime.dll"],
                &["libonnxruntime.dylib"],
            ),
        ),
        ("mlx", library(&["libmlx.so"], &[], &["libmlx.dylib"])),
        (
            "tensorrt",
            library(
                &["libnvinfer.so", "libnvinfer.so.10", "libnvinfer.so.11"],
                &["nvinfer_10.dll", "nvinfer_11.dll", "nvinfer.dll"],
                &[],
            ),
        ),
        (
            "executorch",
            library(
                &["libexecutorch.so"],
                &["executorch.dll"],
                &["libexecutorch.dylib"],
            ),
        ),
        (
            "litert",
            library(
                &["libLiteRt.so", "libtensorflowlite_c.so"],
                &["LiteRt.dll", "tensorflowlite_c.dll"],
                &["libLiteRt.dylib", "libtensorflowlite_c.dylib"],
            ),
        ),
        (
            "zluda",
            library(
                &["libzluda.so", "libzluda_ml.so"],
                &["zluda_redirect.dll", "zluda.exe"],
                &[],
            ),
        ),
        (
            "qnn",
            library(&["libQnnSystem.so"], &["QnnSystem.dll"], &[]),
        ),
        ("qnn_htp", library(&["libQnnHtp.so"], &["QnnHtp.dll"], &[])),
        (
            "openvino_npu",
            library(
                &["libopenvino_intel_npu_plugin.so"],
                &["openvino_intel_npu_plugin.dll"],
                &[],
            ),
        ),
        ("coreml", apple("CoreML.framework")),
    ]
    .into_iter()
    .map(|(backend, runtime)| ComputeFile {
        backend,
        runtime,
        ggml: match backend {
            "ggml" => Some(module("cpu")),
            "vulkan" | "cuda" | "opencl" | "metal" | "sycl" | "webgpu" | "openvino" => {
                Some(if runtime == Presence::Unsupported {
                    Presence::Unsupported
                } else {
                    module(backend)
                })
            }
            _ => None,
        },
    })
    .collect();
    ComputeFiles {
        platform,
        truncated,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn platform_files_are_independent_and_missing_evidence_stays_unknown() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "autoference-compute-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let write = |name: &str| fs::write(root.join(name), b"inert fixture").unwrap();
        let inspect = |platform, path| observe(platform, path, Vec::new(), &root);
        let path = std::env::join_paths([&root]).unwrap();
        let lookup = |files: &ComputeFiles, name| {
            let row = files.rows.iter().find(|row| row.backend == name).unwrap();
            (row.runtime, row.ggml)
        };
        use Presence::*;
        write("libcuda.so.1");
        write("libvulkan.so.1.bak");
        write("libggml-vulkan.so");
        write("libsycl.so.8");
        write("libtpu.so");
        for name in [
            "libllama.so.0",
            "libggml.so.0",
            "libggml-cpu.so",
            "libopenvino.so",
            "libggml-openvino.so",
            "libQnnHtp.so",
            "libonnxruntime.so.1",
            "libLiteRt.so",
            "libexecutorch.so",
            "libnvinfer.so.10",
            "libwgpu_native.so",
        ] {
            write(name);
        }
        fs::create_dir(root.join("libOpenCL.so.1")).unwrap();
        let linux = inspect("linux", Some(&path));
        assert_eq!(lookup(&linux, "cuda"), (Found, Some(NotObserved)));
        assert_eq!(lookup(&linux, "vulkan"), (NotObserved, Some(Found)));
        assert_eq!(lookup(&linux, "sycl"), (Found, Some(NotObserved)));
        assert_eq!(lookup(&linux, "opencl"), (NotObserved, Some(NotObserved)));
        assert_eq!(lookup(&linux, "metal"), (Unsupported, Some(Unsupported)));
        assert_eq!(lookup(&linux, "tpu_xla"), (Found, None));
        assert_eq!(linux.rows.len(), 21);
        for id in [
            "qnn_htp",
            "onnxruntime",
            "litert",
            "executorch",
            "tensorrt",
            "llama_cpp",
        ] {
            assert_eq!(lookup(&linux, id), (Found, None));
        }
        for id in ["openvino", "ggml"] {
            assert_eq!(lookup(&linux, id), (Found, Some(Found)));
        }
        for id in ["qnn", "openvino_npu", "zluda"] {
            assert_eq!(lookup(&linux, id), (NotObserved, None));
        }
        assert_eq!(lookup(&linux, "webgpu"), (Found, Some(NotObserved)));
        assert_eq!(lookup(&linux, "directml"), (Unsupported, None));
        write("DirectML.dll");
        write("zluda_redirect.dll");
        write("QnnSystem.dll");
        write("openvino_intel_npu_plugin.dll");
        write("vulkan-1.dll");
        write("OpenCL.dll");
        write("sycl8.dll");
        write("ggml-sycl.dll");
        let windows = inspect("windows", Some(&path));
        assert_eq!(lookup(&windows, "cuda"), (NotObserved, Some(NotObserved)));
        assert_eq!(lookup(&windows, "vulkan"), (Found, Some(NotObserved)));
        assert_eq!(lookup(&windows, "sycl"), (Found, Some(Found)));
        assert_eq!(lookup(&windows, "opencl"), (Found, Some(NotObserved)));
        assert_eq!(lookup(&windows, "tpu_xla"), (Unsupported, None));
        for id in ["directml", "zluda", "openvino_npu", "qnn"] {
            assert_eq!(lookup(&windows, id), (Found, None));
        }
        assert_eq!(lookup(&windows, "qnn_htp"), (NotObserved, None));
        write("libmlx.dylib");
        fs::create_dir_all(root.join("CoreML.framework/Resources")).unwrap();
        write("CoreML.framework/Resources/Info.plist");
        fs::create_dir_all(root.join("Metal.framework/Resources")).unwrap();
        write("Metal.framework/Resources/Info.plist");
        write("libggml-metal.dylib");
        let mac = inspect("macos", Some(&path));
        assert_eq!(lookup(&mac, "metal"), (Found, Some(Found)));
        assert_eq!(lookup(&mac, "mlx"), (Found, None));
        assert_eq!(lookup(&mac, "coreml"), (Found, None));
        assert_eq!(lookup(&mac, "cuda"), (Unsupported, Some(Unsupported)));
        assert_eq!(
            lookup(&inspect("linux", None), "cuda"),
            (Unknown, Some(Unknown))
        );
        let broken = observe(
            "linux",
            Some(OsStr::new("")),
            vec![PathBuf::from("invalid")],
            &root,
        );
        assert_eq!(lookup(&broken, "cuda"), (Unknown, Some(Unknown)));
        let long = std::env::join_paths(
            std::iter::once(root.as_path())
                .chain(std::iter::repeat(Path::new("relative")).take(MAX_PATH_ENTRIES)),
        )
        .unwrap();
        let limited = inspect("linux", Some(&long));
        assert!(limited.truncated);
        assert_eq!(lookup(&limited, "cuda"), (Found, Some(Unknown)));
        let relative = std::env::join_paths(["relative", ""]).unwrap();
        let excluded = inspect("linux", Some(&relative));
        assert_eq!(lookup(&excluded, "cuda"), (NotObserved, Some(NotObserved)));
        let mac_limited = inspect("macos", Some(&long));
        assert_eq!(lookup(&mac_limited, "opencl"), (NotObserved, Some(Unknown)));
        fs::remove_dir_all(root).unwrap();
    }
}
