# NeoGet — Licensing and source provenance

NeoGet contains original code and dependencies or assets governed by their respective owners' licenses. **No single license overrides the rights of third-party authors.**

## Original NeoGet components

Copyright (c) 2026 Neosoda. All rights reserved for original work owned by Neosoda. See [LICENSE](LICENSE).

No general permission to copy, modify, redistribute, sublicense, sell, or commercially host Neosoda's independently authored code is granted beyond what is required by GitHub's terms or specifically allowed in a separate written agreement. This does not withdraw existing valid permission granted for any previous version.

## Upstream reference projects — not part of the current repository tree

The following full-source snapshots used to be tracked in `_A INTEGRER/` for possible future evaluation. **They have been removed from the current tree** because the reviewed NeoGet frontend, Tauri/Rust build configuration, release script and Windows CI do not reference or package those directories.

- [optimizerDuck](https://github.com/itsfatduck/optimizerDuck), by fatDuck / itsfatduck — **GNU GPL v3**, per the upstream LICENSE at the previously imported revision.
- [Winhance](https://github.com/memstechtips/Winhance), by Marco du Plessis — **PolyForm Shield License 1.0.0**, per the upstream LICENSE.txt at the previously imported revision.

These works were not relicensed, and their copyright and license obligations remain intact for any use of the historical copies, derived code, or independent integrations. Removing their source snapshots from the current Git tree **does not purge them from the Git history**, which retains earlier revisions.

## Packaging and compliance

NeoGet's standard build uses `src/` (React/TypeScript), `src-tauri/` (Tauri/Rust), `package.json`, and `src-tauri/tauri.conf.json`. The `_A INTEGRER/` directory has no apparent build references in the reviewed build scripts or CI, and was already ignored by `.gitignore`. This is **a source/build-configuration review, not a forensic verification of every binary or copied code fragment**.

Before a commercial release or third-party redistribution, verify dependency and asset licenses, source provenance of any incorporated snippets, and the contents of the actual built binaries.

The original code's reserved-rights notice does **not** apply to upstream projects or to other authors' licensed material.

## Functional inspiration — Kudu (MIT)

The cleanup engine, storage analysis and backup/restore mechanism introduced in v2.4.0 are
**functionally inspired** by [Kudu](https://github.com/adventdevinc/kudu) (adventdevinc/kudu,
v3.17.0), distributed under the **MIT License**, Copyright (c) 2026 Advent Development Inc.

**No Kudu source file, JSON rule, schema or interface text was copied into NeoGet.** The
safeguards, declarative structure, cleanup receipts and reversibility model were re-implemented
natively in Rust with NeoGet's own identifiers, paths, labels and tests. The comparative analysis
is documented in [docs/audit/KUDU_BENCHMARK.md](docs/audit/KUDU_BENCHMARK.md).

This notice is kept for traceability and courtesy; it imposes no license obligation on NeoGet code.

## New components introduced in v2.4.0

| Component | Origin | Note |
|---|---|---|
| `src-tauri/resources/cleanup-rules.json` | Authored for NeoGet | Paths and identifiers rewritten for Windows 10/11, validated at load time |
| `src-tauri/src/util/sha256.rs` | Authored for NeoGet | FIPS 180-4 algorithm, verified against official test vectors |
| `src-tauri/src/cleanup/*`, `storage.rs`, `registry.rs`, `journal.rs`, `tweaks.rs` | Authored for NeoGet | No new third-party dependency |

## System tools invoked at runtime

`reg.exe`, `tasklist.exe`, `explorer.exe`, `powercfg.exe`, `schtasks.exe`, `sc.exe`, `Dism.exe`
and the native cmdlets `Clear-RecycleBin` / `Delete-DeliveryOptimizationCache` are Microsoft
Windows components, used through direct process arguments (no shell interpolation).

## NeoTech Toolkit (v3.0.0)

NeoGet 3.0 replaces [NeoTech Toolkit](https://github.com/neosoda/NeoTech-Toolkit), Copyright (c) 2026 TechSentinel - Neo Soda, by the same author. Its features were rewritten for NeoGet's Rust and PowerShell collectors. The WPF interface, console menu, BAT launchers, PS2EXE build and self-signed certificate tooling were not imported.

No Kudu code was added in v3.0.0.

Additional Windows components invoked at runtime: `powershell.exe`, `sfc.exe`, `chkdsk.exe`, `ipconfig.exe`, `netsh.exe`, `taskkill.exe` and the administration consoles listed in `src-tauri/src/system.rs`.
