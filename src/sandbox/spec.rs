use std::collections::HashMap;
use std::path::Path;

use oci_spec::runtime::*;

use crate::sandbox::ResourceLimits;

/// The OCI spec version used for container configuration.
/// Change this constant if you need to target a different OCI runtime spec version.
const OCI_SPEC_VERSION: &str = "1.0.2-dev";

pub fn build_spec(
    cmd: &str,
    env: &HashMap<String, String>,
    rootfs: &Path,
    cwd: &str,
    limits: ResourceLimits,
    network_enabled: bool,
) -> Spec {
    let mut namespaces = vec![
        LinuxNamespaceBuilder::default()
            .typ(LinuxNamespaceType::Pid)
            .build()
            .unwrap(),
        LinuxNamespaceBuilder::default()
            .typ(LinuxNamespaceType::Mount)
            .build()
            .unwrap(),
        LinuxNamespaceBuilder::default()
            .typ(LinuxNamespaceType::Ipc)
            .build()
            .unwrap(),
        LinuxNamespaceBuilder::default()
            .typ(LinuxNamespaceType::Uts)
            .build()
            .unwrap(),
    ];

    if !network_enabled {
        namespaces.push(
            LinuxNamespaceBuilder::default()
                .typ(LinuxNamespaceType::Network)
                .build()
                .unwrap(),
        );
    }

    let process = ProcessBuilder::default()
        .args(vec!["/bin/sh".into(), "-c".into(), cmd.into()])
        .env(
            env.iter()
                .map(|(k, v)| format!("{}={}", k, v))
                .collect::<Vec<_>>(),
        )
        .cwd(cwd)
        .terminal(false)
        .build()
        .unwrap();

    let root = RootBuilder::default()
        .path(rootfs.to_path_buf())
        .readonly(false)
        .build()
        .unwrap();

    let mut linux_builder = LinuxBuilder::default().namespaces(namespaces);

    let mut resources = LinuxResources::default();
    let mut has_resources = false;
    if let Some(shares) = limits.cpu_shares {
        let cpu = LinuxCpuBuilder::default().shares(shares).build().unwrap();
        resources.set_cpu(Some(cpu));
        has_resources = true;
    }
    if let Some(memory_mb) = limits.memory_mb {
        let memory_bytes = memory_mb
            .checked_mul(1024 * 1024)
            .and_then(|bytes| i64::try_from(bytes).ok())
            .expect("memory limit exceeds OCI specification range");
        let memory = LinuxMemoryBuilder::default()
            .limit(memory_bytes)
            .build()
            .unwrap();
        resources.set_memory(Some(memory));
        has_resources = true;
    }
    if has_resources {
        linux_builder = linux_builder.resources(resources);
    }

    let linux = linux_builder.build().unwrap();

    let mounts = vec![
        MountBuilder::default()
            .destination("/proc")
            .typ("proc")
            .source("proc")
            .build()
            .unwrap(),
        MountBuilder::default()
            .destination("/dev")
            .typ("tmpfs")
            .source("tmpfs")
            .build()
            .unwrap(),
    ];

    SpecBuilder::default()
        .version(OCI_SPEC_VERSION)
        .process(process)
        .root(root)
        .linux(linux)
        .mounts(mounts)
        .build()
        .unwrap()
}

/// Builds a spec with default resource limits and working directory "/workspace".
///
/// Networking is disabled by default in this function.
pub fn build_spec_simple(cmd: &str, env: &HashMap<String, String>, rootfs: &Path) -> Spec {
    build_spec(
        cmd,
        env,
        rootfs,
        "/workspace",
        ResourceLimits::default(),
        false,
    )
}
