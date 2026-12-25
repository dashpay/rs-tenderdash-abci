# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Bindings for Tenderdash consensus version 4, block seeds: `ConsensusVersion::ConsensusVersion4`, `seed_required` in `ResponsePrepareProposal` and `ResponseProcessProposal`, `last_block_seed` in the matching requests and in `Block`, `ResponseInfo.last_block_seed_required`, and the `SeedShare` and `BlockSeed` messages.
- `tenderdash_abci::signatures::block_seed_sign_hash` (feature `crypto`): the digest that a block seed signs.
- `hashed_params_v2_encode` and `hashed_params_v2_hash` accept consensus version 4, which keeps the rule of version 3.

### Changed

- **Breaking:** struct literals of the messages that gained fields need the new fields (or `..Default::default()`), and an exhaustive `match` on `ConsensusVersion` needs the new variant.
- **Breaking:** the ABCI protocol version is `2.1.0`: the `info` handshake refuses Tenderdash releases without block seeds. Applications on `3.0.0-dev.1` still accept a Tenderdash that speaks `2.1.0`.
- An application that sets `seed_required` for a block has to report it as `last_block_seed_required` from `info` after a restart, and `false` for a block that ran below consensus version 4. Otherwise Tenderdash does not start. `..Default::default()` reports `false`.
- The default Tenderdash version is a commit of its block seed branch.

## [3.0.0-dev.1] - 2026-12-23

### Added

- Bindings for Tenderdash consensus version 3: `ConsensusVersion::ConsensusVersion3`, `BlockParams.max_witness_bytes` and `witness_retention`, the `HashedParamsV2` and `WitnessData` messages, and optional witness fields on `CheckTx`, `PrepareProposal`, `ProcessProposal`, `TxRecord`, `Block`, `Proposal` and `CanonicalProposal` (#240).
- Tenderdash genesis `consensus_params` JSON deserializes into `ConsensusParams` (#241).
- `tenderdash_abci::consensus_params` (feature `crypto`): `hashed_params_v2_encode` and `hashed_params_v2_hash` compute the same consensus parameters encoding and hash as Tenderdash (#241).

### Changed

- **Breaking:** `VersionParams.app_version` is removed. The application version travels only in `ResponsePrepareProposal.app_version` and `Header.Version.App` (#240).
- **Breaking:** struct literals of `BlockParams` and of the messages that gained witness fields need the new fields (or `..Default::default()`), and an exhaustive `match` on `ConsensusVersion` needs the new variant (#240).
- **Breaking:** `google.protobuf.Duration` serializes to JSON as a nanosecond string instead of a number; values outside the protobuf range or with inconsistent signs are refused (#241).
- **Breaking:** the ABCI protocol version is `2.0.0`. The `info` handshake accepts ABCI `^2.0` and rejects Tenderdash speaking any `1.x` version, including `v2.0.0`, `v2.1.0-dev.1` and development builds that report `1.6.0`. Apps built on rs-tenderdash-abci 2.x (ABCI `^1.5`) reject a Tenderdash speaking ABCI `2.0.0` (#240).
- The default Tenderdash version for generating bindings moves from `v2.1.0-dev.1` to `v3.0.0-dev.1` (#240).
- `RequestPrepareProposal.version.app` is the application version of the last committed block (zero before the first commit). `Application::prepare_proposal` implementations must set a nonzero `ResponsePrepareProposal.app_version` themselves rather than echo it (#240).

[3.0.0-dev.1]: https://github.com/dashpay/rs-tenderdash-abci/compare/v2.1.0-dev.1...v3.0.0-dev.1

## [2.1.0-dev.1] - 2026-12-17

### Added

- `ServerBuilder::with_max_message_size` configures the socket message body limit in bytes. The crate exports `DEFAULT_MAX_MESSAGE_SIZE` alongside `ServerBuilder` (#238).

### Changed

- The default Tenderdash version for generating bindings moves from `v2.0.0` to `v2.1.0-dev.1`. The ABCI definitions and protocol version (`1.5.0`) are unchanged. The `info` handshake still accepts ABCI `^1.5`.
- TCP and Unix socket servers now close the connection when a request or response body exceeds 100 MiB by default, matching Tenderdash's limit. The previous codec had no body size limit (#238).
- Before deploying the matching Tenderdash node, verify DAPI handles the changed broadcast errors `-32006`, `-32010` and `-32002` (dashpay/tenderdash#1691 and dashpay/tenderdash#1749).
- `tenderdash-abci` and `tenderdash-proto` now require `bytes` 1.11.1 or later (#238).

### Fixed

- The socket server avoids copying entire messages for tracing and skips formatting successful responses when trace logging is off (#238).

[2.1.0-dev.1]: https://github.com/dashpay/rs-tenderdash-abci/compare/v2.0.0...v2.1.0-dev.1

## [2.0.0] - 2026-11-26

### Changed

- **Default Tenderdash version bumped to `v2.0.0`** (was `v2.0.0-dev.2`), the first stable Tenderdash 2.0 release. The ABCI protocol version stays `1.5.0` and the generated types are unchanged: the protobuf definitions are identical to `v2.0.0-dev.2`. Apps built on 1.8.x (ABCI `^1.4`) still accept Tenderdash v2.0.0 at the `info` handshake; apps built on this release (ABCI `^1.5`) reject Tenderdash older than v2.0.0-dev.1.

[2.0.0]: https://github.com/dashpay/rs-tenderdash-abci/compare/v2.0.0-dev.2...v2.0.0

## [2.0.0-dev.2] - 2026-11-12

### Changed

- **Default Tenderdash version bumped to `v2.0.0-dev.2`** (was `v2.0.0-dev.1`). The ABCI protocol version stays `1.5.0` and the generated types are unchanged.

### Added

- Block verification primitives (feature `crypto`): `merkle` is a public module with `merkle_hash`, `MerkleTree` (root plus Merkle paths of selected items) and `merkle_root_from_path`, and `Header` implements `Hashable` with Tenderdash's block hash (#231).

[2.0.0-dev.2]: https://github.com/dashpay/rs-tenderdash-abci/compare/v2.0.0-dev.1...v2.0.0-dev.2

## [2.0.0-dev.1] - 2026-11-09

### Changed

- **Default Tenderdash version bumped to `v2.0.0-dev.1`** (was `v1.8.0`): protobuf definitions are generated from Tenderdash v2.0.0-dev.1 unless `TENDERDASH_COMMITISH` is set. The crate version is aligned with the targeted Tenderdash version.
- **ABCI protocol version is `1.5.0`** (was `1.4.0`). `check_version()` requires Tenderdash ABCI `^1.5`, so apps built on this release reject Tenderdash nodes older than v2.0.0-dev.1 during the `info` handshake. Apps built on 1.8.x (ABCI `^1.4`) still accept Tenderdash v2.0.0-dev.1.

### Added

- Proposer liveness from Tenderdash v2.0.0-dev.1: `version_params::ConsensusVersion::ConsensusVersion2`, `TimeoutParams.proposer_heartbeat` and `TimeoutParams.proposer_silence` (zero means the Tenderdash default), plus the `ProposerHeartbeat`, `RoundSkipVote` and `RoundSkipCertificate` types. Code that builds `TimeoutParams` without `..Default::default()` or matches `ConsensusVersion` exhaustively must handle the new fields and variant.

### Fixed

- The proto build no longer fails on Tenderdash source archives that contain symlinks (Tenderdash ships `.claude/skills/*` links since v2.0.0-dev.1). Symlinks are skipped during extraction; they are not needed for protobuf generation, and skipping them also avoids requiring symlink privileges on Windows.

[2.0.0-dev.1]: https://github.com/dashpay/rs-tenderdash-abci/compare/v1.8.1...v2.0.0-dev.1

## [1.8.1] - 2026-10-23

### Security

- Update the `zip` build dependency from 8.5 to 9.0, fixing archive extraction vulnerabilities RUSTSEC-2026-0367, RUSTSEC-2026-0368, and RUSTSEC-2026-0369 (#221).
- Require `anyhow` 1.0.104 or newer in tests, including the fix for RUSTSEC-2026-0190.
- Verify the resolved dependency graph against the current RustSec database with no vulnerabilities or warnings. Consumers with existing lockfiles should update their dependencies to pick up the compatible fixes in `ctutils`, `h2`, `rustls`, `rustls-webpki`, and `webpki-roots`.

### CI / Build

- Update `docker/build-push-action` from 7.3.0 to 7.4.0 (#215), `docker/setup-buildx-action` from 4.3.0 to 4.4.1 (#218), and `github/codeql-action` from 4.38.0 to 4.39.0 (#222).
- Remove the broken crate release workflow that invoked a nonexistent root-level release script (#223).

[1.8.1]: https://github.com/dashpay/rs-tenderdash-abci/compare/v1.8.0...v1.8.1

## [1.8.0] - 2026-09-16

### Changed

- **Default Tenderdash version bumped to `v1.8.0`** (was `v1.5.3`): protobuf definitions are generated from Tenderdash v1.8.0 unless `TENDERDASH_COMMITISH` is set. The crate version is aligned with the targeted Tenderdash version.
- **ABCI protocol version is `1.4.0`** (was `1.3.0`, unchanged in Tenderdash v1.6.x/v1.7.x). `check_version()` requires Tenderdash ABCI `^1.4`, so apps built on this release reject Tenderdash nodes older than v1.8.0 during the `info` handshake.

### Added

- `ResponseFinalizeBlock.propose_next_block_immediately` (`bool`, default `false`): tells the local Tenderdash node to skip the `create-empty-blocks-interval` wait before proposing round 0 of the next height, for example when withdrawal transactions are waiting to be signed. The field is additive, so code that builds `ResponseFinalizeBlock` with `..Default::default()` needs no changes.

### Documentation

- `ValidatorParams.voting_power_threshold` doc comments describe Tenderdash's type-aware threshold validation: an explicit override, the canonical LLMQ threshold, or a size-based floor for custom quorum types. The wire format is unchanged.

[1.8.0]: https://github.com/dashpay/rs-tenderdash-abci/compare/v1.5.1...v1.8.0

## [1.5.1] - 2026-04-24

### Changed

- **MSRV bumped to `1.88`** (was `1.85`) — required by the `zip` 8.5 build-dependency in `tenderdash-proto-compiler`. Consumers of `tenderdash-proto` must build with rustc ≥ 1.88.
- `zip` build-dependency updated from `7.0` to `8.5` in `tenderdash-proto-compiler` (#193).
- Reference Dockerfiles bumped from `rust:1.85-*` to `rust:1.88-*`.

### Fixed

- `tenderdash-proto-compiler`: actionable download-hint message and stale-archive cleanup in the Tenderdash source fetch script (#188).
- `tenderdash-abci` tests: updated `bollard` import to use `bollard::models::ContainerCreateBody` (bollard 0.20.2 dropped the re-export via `bollard::secret::*`).

### CI / Build

- `actions/upload-artifact` 6 → 7 (#183).
- `docker/setup-buildx-action` 3.12.0 → 4.0.0 (#185).
- `docker/build-push-action` 6.18.0 → 7.0.0 (#186) and 7.0.0 → 7.1.0 (#194).
- `actions/deploy-pages` 4 → 5 (#191).
- `actions/configure-pages` 5 → 6 (#192).
- `actions/upload-pages-artifact` 4 → 5 (#195).

[1.5.1]: https://github.com/dashpay/rs-tenderdash-abci/compare/v1.5.0...v1.5.1
