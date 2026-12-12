use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use async_trait::async_trait;
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::graph::Node;
use crate::sandbox::{ExecResult, ResourceLimits, Sandbox, SandboxEnv, SandboxVolumeMount};

pub struct ContainerdSandbox {
    pub namespace: String,
    pub socket: String,
    pub snapshotter: String,
    pub runtime: String,
    pub image: String,
    pub network_enabled: bool,
    pub limits: ResourceLimits,
    pub workspace_dir: PathBuf,
    pub volume_mounts: Vec<SandboxVolumeMount>,
    image_ready: Arc<OnceCell<()>>,
}

impl Default for ContainerdSandbox {
    fn default() -> Self {
        Self {
            namespace: "default".to_string(),
            socket: "/run/containerd/containerd.sock".to_string(),
            snapshotter: "overlayfs".to_string(),
            runtime: "io.containerd.runc.v2".to_string(),
            image: "docker.io/library/alpine:latest".to_string(),
            network_enabled: false,
            limits: ResourceLimits::default(),
            workspace_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            volume_mounts: Vec::new(),
            image_ready: Arc::new(OnceCell::new()),
        }
    }
}

impl ContainerdSandbox {
    pub fn new(namespace: &str, socket: &str) -> Self {
        Self {
            namespace: namespace.to_string(),
            socket: socket.to_string(),
            snapshotter: "overlayfs".to_string(),
            runtime: "io.containerd.runc.v2".to_string(),
            image: "docker.io/library/alpine:latest".to_string(),
            network_enabled: false,
            limits: ResourceLimits::default(),
            workspace_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            volume_mounts: Vec::new(),
            image_ready: Arc::new(OnceCell::new()),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.namespace.trim().is_empty() {
            anyhow::bail!("containerd namespace must not be empty");
        }
        if self.socket.trim().is_empty() {
            anyhow::bail!("containerd socket must not be empty");
        }
        if !std::path::Path::new(&self.socket).exists() {
            anyhow::bail!("containerd socket unavailable: {}", self.socket);
        }
        if self.snapshotter.trim().is_empty() {
            anyhow::bail!("containerd snapshotter must not be empty");
        }
        if self.runtime.trim().is_empty() {
            anyhow::bail!("containerd runtime must not be empty");
        }
        if self.image.trim().is_empty() {
            anyhow::bail!("containerd image must not be empty");
        }
        let mut destinations = HashSet::new();
        for mount in &self.volume_mounts {
            if mount.name.trim().is_empty() {
                anyhow::bail!("containerd volume name must not be empty");
            }
            if !mount.source.is_dir() {
                anyhow::bail!(
                    "volume '{}' source is not a directory: {}",
                    mount.name,
                    mount.source.display()
                );
            }
            if mount.source.to_string_lossy().contains(',') {
                anyhow::bail!(
                    "volume '{}' source path cannot contain commas for ctr mount syntax",
                    mount.name
                );
            }
            if !mount.destination.is_absolute()
                || mount.destination == Path::new("/")
                || mount.destination == Path::new("/workspace")
                || mount.destination.starts_with("/proc")
                || mount.destination.starts_with("/dev")
                || mount
                    .destination
                    .components()
                    .any(|component| component == std::path::Component::ParentDir)
            {
                anyhow::bail!(
                    "invalid volume destination for '{}': {}",
                    mount.name,
                    mount.destination.display()
                );
            }
            if mount.destination.to_string_lossy().contains(',')
                || !destinations.insert(mount.destination.clone())
            {
                anyhow::bail!(
                    "volume destination is invalid or duplicated: {}",
                    mount.destination.display()
                );
            }
        }
        Ok(())
    }

    pub fn with_image(mut self, image: impl Into<String>) -> Self {
        self.image = image.into();
        self.image_ready = Arc::new(OnceCell::new());
        self
    }

    pub fn with_network_enabled(mut self, enabled: bool) -> Self {
        self.network_enabled = enabled;
        self
    }

    pub fn with_limits(mut self, limits: ResourceLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn with_workspace_dir(mut self, workspace_dir: impl Into<PathBuf>) -> Self {
        self.workspace_dir = workspace_dir.into();
        self
    }

    pub fn with_volume_mounts(mut self, volume_mounts: Vec<SandboxVolumeMount>) -> Self {
        self.volume_mounts = volume_mounts;
        self
    }

    fn ctr_command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new("ctr");
        command
            .arg("--address")
            .arg(&self.socket)
            .arg("--namespace")
            .arg(&self.namespace);
        command
    }

    async fn ensure_image(&self) -> Result<()> {
        self.image_ready
            .get_or_try_init(|| async {
                let listed = self
                    .ctr_command()
                    .arg("images")
                    .arg("list")
                    .arg("--quiet")
                    .output()
                    .await
                    .context("failed to query containerd images")?;
                if !listed.status.success() {
                    anyhow::bail!(
                        "containerd image query failed (exit {}): {}",
                        listed.status.code().unwrap_or(1),
                        String::from_utf8_lossy(&listed.stderr).trim()
                    );
                }
                if String::from_utf8_lossy(&listed.stdout)
                    .lines()
                    .any(|image| image.trim() == self.image)
                {
                    return Ok(());
                }

                let pulled = self
                    .ctr_command()
                    .arg("images")
                    .arg("pull")
                    .arg("--snapshotter")
                    .arg(&self.snapshotter)
                    .arg(&self.image)
                    .output()
                    .await
                    .with_context(|| format!("failed to pull containerd image '{}'", self.image))?;
                if !pulled.status.success() {
                    anyhow::bail!(
                        "containerd image pull failed for '{}' (exit {}): {}",
                        self.image,
                        pulled.status.code().unwrap_or(1),
                        String::from_utf8_lossy(&pulled.stderr).trim()
                    );
                }
                Ok(())
            })
            .await?;
        Ok(())
    }
}

#[async_trait]
impl Sandbox for ContainerdSandbox {
    async fn prepare(&self, node: &Node) -> Result<SandboxEnv> {
        if !self.workspace_dir.exists() {
            std::fs::create_dir_all(&self.workspace_dir)?;
        }
        self.validate()?;
        Ok(SandboxEnv {
            workspace_dir: self.workspace_dir.canonicalize()?,
            env_vars: node.env.clone(),
        })
    }

    async fn execute(&self, env: &SandboxEnv, node: &Node) -> Result<ExecResult> {
        self.validate()?;

        let cmd = match &node.kind {
            crate::graph::NodeKind::Run => node.content.clone(),
            crate::graph::NodeKind::RunExtend { command, .. } => command.clone(),
            crate::graph::NodeKind::CustomHook { hook_name, params } => {
                format!("{} {}", hook_name, params.join(" "))
            }
            crate::graph::NodeKind::CopyExtend { src, dst, .. } => {
                let src_path = env.workspace_dir.join(src);
                let dst_path = env.workspace_dir.join(dst);
                if let Some(parent) = dst_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if src_path.is_dir() {
                    copy_dir_all(&src_path, &dst_path)?;
                } else {
                    std::fs::copy(&src_path, &dst_path)?;
                }
                return Ok(ExecResult {
                    exit_code: 0,
                    stdout: format!("Copied {} to {}", src.display(), dst.display()).into_bytes(),
                    stderr: Vec::new(),
                });
            }
            _ => {
                return Ok(ExecResult {
                    exit_code: 0,
                    stdout: format!("Mock artifact for {}", node.name).into_bytes(),
                    stderr: Vec::new(),
                });
            }
        };

        self.ensure_image().await?;

        let container_id = format!("memobuild-{}", Uuid::new_v4().simple());
        let workspace_dir = env.workspace_dir.canonicalize()?;
        if workspace_dir.to_string_lossy().contains(',') {
            anyhow::bail!("build workspace paths cannot contain commas for ctr mount syntax");
        }
        let mut command = self.ctr_command();
        command
            .arg("run")
            .arg("--rm")
            .arg("--snapshotter")
            .arg(&self.snapshotter)
            .arg("--runtime")
            .arg(&self.runtime)
            .arg("--cwd")
            .arg("/workspace")
            .arg("--mount")
            .arg(bind_mount_argument(
                &workspace_dir,
                Path::new("/workspace"),
            )?);

        for mount in &self.volume_mounts {
            let source = mount.source.canonicalize()?;
            command
                .arg("--mount")
                .arg(bind_mount_argument(&source, &mount.destination)?);
        }

        for (key, value) in &env.env_vars {
            command.arg("--env").arg(format!("{}={}", key, value));
        }

        if let Some(shares) = self.limits.cpu_shares {
            command.arg("--cpu-shares").arg(shares.to_string());
        }
        if let Some(memory_mb) = self.limits.memory_mb {
            command
                .arg("--memory-limit")
                .arg((memory_mb * 1024 * 1024).to_string());
        }
        if self.network_enabled {
            command.arg("--net-host");
        }

        command
            .arg(&self.image)
            .arg(&container_id)
            .arg("/bin/sh")
            .arg("-c")
            .arg(&cmd);

        command.stdout(std::process::Stdio::piped());
        command.stderr(std::process::Stdio::piped());

        let output = command
            .output()
            .await
            .context("failed to execute containerd via ctr")?;

        Ok(ExecResult {
            exit_code: output.status.code().unwrap_or(1),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }

    async fn cleanup(&self, _env: &SandboxEnv) -> Result<()> {
        Ok(())
    }
}

fn bind_mount_argument(source: &Path, destination: &Path) -> Result<String> {
    if source.to_string_lossy().contains(',') || destination.to_string_lossy().contains(',') {
        anyhow::bail!("ctr bind mount paths cannot contain commas");
    }
    Ok(format!(
        "type=bind,src={},dst={},options=rbind:rw",
        source.display(),
        destination.display()
    ))
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctr_mount_spec_is_read_write_recursive_bind() {
        let mount = bind_mount_argument(
            Path::new("/var/lib/memobuild/volumes/cache"),
            Path::new("/workspace/cache"),
        )
        .unwrap();
        assert_eq!(
            mount,
            "type=bind,src=/var/lib/memobuild/volumes/cache,dst=/workspace/cache,options=rbind:rw"
        );
    }

    #[test]
    fn ctr_mount_spec_rejects_delimiter_in_paths() {
        assert!(bind_mount_argument(
            Path::new("/tmp/volume,other"),
            Path::new("/workspace/cache")
        )
        .is_err());
    }
}
