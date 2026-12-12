# Container Runtime Implementation Plan

## Goal

Complete MemoBuild's existing opt-in containerd sandbox so build steps run in real, isolated containers and return their actual output and exit status. This plan targets containerd, not adding another runtime backend.

## Current state

- The `containerd` Cargo feature and `--sandbox containerd` selection already exist.
- `ContainerdSandbox::prepare` creates a temporary directory instead of preparing a container root filesystem.
- `ContainerdSandbox::execute` builds a container request but does not create/start a task or wait for its result; it returns simulated success.
- `ResourceLimits` and network configuration exist but are not fully enforced.

## Implementation steps

### 1. Define runtime behavior and configuration

- Specify which build node types the runtime executes and how non-command nodes are handled.
- Define image selection and pinning, workspace/input/output mounts, environment propagation, network policy, resource limits, and cleanup behavior.
- Make containerd socket, namespace, snapshotter, and runtime configurable while preserving sensible defaults.

### 2. Implement container and task lifecycle

- Connect to containerd and resolve or pull the configured image.
- Prepare the image root filesystem and mount the build workspace and required inputs.
- Create the container and task, attach stdout/stderr, start execution, and wait for completion.
- Return the real exit code and captured output; surface connection, image, task, and execution failures.
- Remove task, container, snapshot, and temporary workspace resources on success and failure.

### 3. Enforce isolation and resource controls

- Build a validated OCI runtime spec with the correct root filesystem and workspace paths.
- Apply CPU and memory limits from `ResourceLimits`.
- Enforce network-disabled-by-default behavior and explicitly configure the network namespace when access is allowed.
- Avoid unchecked spec construction and ensure temporary resources have safe permissions.

### 4. Integrate selection and errors

- Validate sandbox names consistently for build and worker commands.
- Report actionable errors when containerd support is not compiled in, the socket is unavailable, or required runtime configuration is invalid.
- Ensure containerd selection never silently falls back to local execution.

### 5. Add tests and CI coverage

- Unit-test OCI spec configuration, environment propagation, and supported node behavior.
- Test result handling and cleanup for successful execution, non-zero exit, and intermediate failures.
- Add an opt-in Linux integration test that runs a real command against containerd.
- Keep default builds and existing local sandbox behavior covered.

### 6. Document operation

- Document containerd installation, socket permissions, feature/build requirements, CLI configuration, network behavior, and limitations.
- Update troubleshooting guidance for common connection, image-pull, and runtime failures.

## Definition of done

- Selecting containerd runs a real build command in an isolated container.
- Output and exit status reflect the actual command result.
- Resource limits and network policy are enforced as configured.
- Runtime resources are cleaned up on every completion path.
- Focused unit tests and the containerd integration test pass, and local execution remains unchanged.

## Relevant code and documentation

- `src/sandbox/containerd.rs`
- `src/sandbox/mod.rs`
- `src/sandbox/spec.rs`
- `src/main.rs`
- `src/execution/executor.rs`
- `docs/DEVELOPMENT_SETUP.md`
- `docs/TROUBLESHOOTING.md`

---

# MemoBuild CLI Expansion Plan

## Goal

Expand the existing `memobuild` CLI with builder management, build checkpoints, command discovery, shell completion, named volumes, system maintenance, and resource inspection while preserving current command behavior.

## Current state

- The CLI is implemented as a flat Clap `Commands` enum in `src/main.rs`.
- Existing commands include `build`, `graph`, `explain-cache`, `server`, `scheduler`, `grpc`, `worker`, `pull`, `sbom`, `verify`, `attest`, `generate-ci`, and `cluster`.
- `clap_complete` is already a dependency, but no completion command is exposed.
- `docs/CLI_REFERENCE.md` describes a different command/option set from the actual CLI and should be reconciled as part of this work.

## Proposed command behavior

- `builder`: manage named local or remote builders with `create`, `list`, `inspect`, `use`, and `remove`.
- `checkpoint`: save, list, restore, and remove build-state snapshots.
- `commands`: list and describe commands from the CLI's actual command metadata rather than a separate hard-coded catalog.
- `completion`: generate shell completion scripts using Clap's command definition and `clap_complete`.
- `volume`: manage named persistent build volumes. Proposed operations: `create`, `list`, `inspect`, `remove`, and `prune`; build mounting semantics must be defined before implementation.
- `system`: provide system information, cache/volume disk usage, and safe prune/cleanup operations.
- `inspect`: inspect supported resources such as builders, checkpoints, volumes, and build/image metadata. Exact targets and output schemas should be finalized during interface design.

## Implementation steps

### 1. Stabilize CLI architecture and contracts

- Reconcile the current command tree with `docs/CLI_REFERENCE.md` and record existing flags and compatibility requirements.
- Introduce nested subcommand enums for command groups without changing existing command names or defaults.
- Define common output conventions, errors, exit codes, JSON output needs, and destructive-operation confirmation behavior.
- Establish where CLI state, builder definitions, checkpoints, and volume metadata are stored and how upgrades are handled.
- Define the checkpoint payload and restore guarantees, including how build inputs and artifacts are referenced.
- Define volume lifecycle, persistence, isolation, and how builds opt in to mounting volumes.

### 2. Add builder management

- Define builder configuration fields for driver/runtime, endpoint, status, and default selection.
- Implement `builder create|list|inspect|use|remove` with validation and clear errors for unavailable drivers or endpoints.
- Persist builder configuration safely and make the selected builder behavior consistent across `build` and worker-related commands.
- Cover default-builder behavior, invalid configuration, removal of the active builder, and unavailable remote builders.

### 3. Add checkpoint management

- Implement `checkpoint save|list|restore|remove` over the agreed build-state representation.
- Record enough metadata to identify the build inputs, builder, and associated artifacts.
- Validate compatibility and integrity before restoring; report missing or incompatible data without claiming success.
- Ensure checkpoint creation and removal are atomic and safe under interruption.

### 4. Add volume management

- Implement named-volume create/list/inspect/remove/prune operations and persistent metadata.
- Define explicit build-time attachment syntax and mount destination rules before wiring volumes into execution.
- Prevent unsafe path traversal and conflicting mounts; define cleanup and locking behavior for concurrent builds.
- Keep volume removal/pruning guarded against deleting in-use data.

### 5. Add system and inspect commands

- Implement `system info` and `system df` using real runtime, cache, checkpoint, and volume state.
- Implement `system prune` with preview/confirmation options, clear scope, and safeguards for active or referenced data.
- Implement `inspect` with typed resource targets and stable human-readable and machine-readable output.
- Reuse shared metadata/state queries so `system`, `inspect`, and resource-specific commands stay consistent.

### 6. Add command discovery and shell completion

- Implement `commands` from Clap command metadata, including descriptions and usage/help output.
- Implement `completion <shell>` using the existing `clap_complete` dependency.
- Test generated completion output for supported shells and ensure new nested commands appear automatically.

### 7. Test, document, and migrate

- Add CLI parsing and dispatch tests for every new command, required arguments, invalid combinations, and existing-command compatibility.
- Add state lifecycle tests for builder configuration, checkpoint save/restore, volume operations, and safe pruning.
- Test human-readable and JSON output where supported.
- Update `docs/CLI_REFERENCE.md` from the actual command definitions and document state locations, safety behavior, and examples.

## Suggested delivery order

1. CLI/state contracts and reference-doc correction.
2. Builder configuration and selection.
3. Checkpoint model and lifecycle.
4. Volume model and build attachment semantics.
5. System and inspect views over shared state.
6. Command discovery and shell completion.
7. End-to-end tests, migration checks, and documentation completion.

## Definition of done

- All seven command areas are available through the CLI with documented, consistent syntax.
- Existing commands retain their current behavior unless a compatibility change is explicitly documented.
- Builder, checkpoint, and volume state survives process restarts and handles invalid/corrupt state explicitly.
- Inspection and system reports reflect actual state; destructive cleanup is scoped, previewable, and guarded.
- `commands` and shell completions stay synchronized with Clap's command tree.
- Focused tests pass and the CLI reference matches the implemented behavior.

## Relevant code and documentation

- `src/main.rs`
- `Cargo.toml` (`clap` and existing `clap_complete` dependencies)
- `src/cache/`
- `src/sandbox/`
- `src/export/`
- `docs/CLI_REFERENCE.md`
- `docs/DEVELOPMENT_SETUP.md`
