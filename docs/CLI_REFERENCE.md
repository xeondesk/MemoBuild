# MemoBuild CLI Reference

The CLI is built with Clap. Use `memobuild --help` or `<command> --help` for complete option details.

## Build and execution

```text
memobuild build [PATH] [OPTIONS]
memobuild graph [PATH] [OPTIONS]
memobuild explain-cache [PATH] [OPTIONS] [NODE]
memobuild worker [OPTIONS]
memobuild scheduler [OPTIONS]
memobuild grpc [OPTIONS]
```

`build` accepts `--file`, `--push`, `--reproducible`, `--dry-run`, `--sandbox local|containerd`, `--builder NAME`, repeatable `--volume NAME:/DESTINATION`, and `--remote-exec`. The active builder is used when `--builder` is omitted. A remote builder uses its configured endpoint as the scheduler URL. Named volume mounts require `--sandbox containerd` and an existing volume; destinations must be absolute, non-root paths outside `/proc` and `/dev`.

`graph` and `explain-cache` accept `--file`. The worker accepts `--sandbox` and `--scheduler-url`.

## Builders

```text
memobuild builder create NAME [--driver local|containerd|remote] [--endpoint ENDPOINT]
memobuild builder list
memobuild builder inspect [NAME]
memobuild builder use NAME
memobuild builder remove NAME
```

Builder configuration is persisted under the MemoBuild state directory. Remote builders require a scheduler URL endpoint; a containerd builder may specify its socket path. Removing the active builder clears the active selection.

## Checkpoints

```text
memobuild checkpoint save NAME [--path DIRECTORY]
memobuild checkpoint list
memobuild checkpoint restore NAME --path NEW_DIRECTORY
memobuild checkpoint remove NAME
```

Checkpoints snapshot directory contents. Restore requires a destination path that does not already exist, with an existing parent directory. Symlinks and special files are currently rejected.

## Volumes

```text
memobuild volume create NAME
memobuild volume list
memobuild volume inspect NAME
memobuild volume remove NAME
memobuild volume prune --force
```

Volumes are named persistent directories under the MemoBuild state directory.

Attach one or more volumes to a containerd build with `--volume NAME:/DESTINATION`, for example:

```text
memobuild build --sandbox containerd --volume cargo-cache:/root/.cargo
```

The containerd sandbox pulls the Dockerfile's first `FROM` image when it is not already available locally. The build context is mounted at `/workspace`; named volumes are read-write mounts and cannot replace `/workspace` itself. `ctr` mount paths containing commas are not supported.

## System and inspection

```text
memobuild system info
memobuild system df
memobuild system prune [--cache] [--volumes] [--checkpoints] [--dry-run] [--force]
memobuild inspect builder|build|checkpoint|image|volume NAME [--format pretty|json]
```

System prune requires at least one selected data category. `--dry-run` previews counts and byte totals without changing data; actual deletion requires `--force`. Cache pruning removes top-level `*.bin` artifacts and `index.json` from the configured cache directory. Build and image inspection use locally recorded successful build metadata.

## Other commands

```text
memobuild server [--port PORT] [--postgres] [--database-url URL]
memobuild pull IMAGE
memobuild sbom IMAGE [CONTEXT] [--file FILE] [--output FILE] [--format json|xml]
memobuild verify IMAGE [--require-signed] [--include-rekor] [--oidc-token TOKEN]
memobuild attest SOURCE_URI ARTIFACT_URI [--output FILE]
memobuild generate-ci [--provider github]
memobuild cluster [--port PORT] [--node-id ID] [--peers ADDRESSES] [--postgres] [--database-url URL]
memobuild commands
memobuild completion bash|elvish|fish|powershell|zsh
```

`commands` lists commands and their descriptions from the CLI definition. `completion` writes a shell completion script to standard output.
The CI generator currently supports GitHub Actions.

## State and environment

| Variable | Description |
| --- | --- |
| `MEMOBUILD_HOME` | CLI state directory; defaults to `$HOME/.memobuild`. |
| `MEMOBUILD_CACHE_DIR` | Local artifact cache directory; defaults to `$HOME/.memobuild/cache`. |
| `MEMOBUILD_SCHEDULER_URL` | Scheduler endpoint used with `--remote-exec`. |
| `MEMOBUILD_JSON_LOGS` | Enable JSON logging when set to a truthy value. |
| `MEMOBUILD_REGISTRY` | Registry used by image push. |
| `MEMOBUILD_REPO` | Repository used by image push. |
| `MEMOBUILD_TOKEN` | Registry authentication token. |
