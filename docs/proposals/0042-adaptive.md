# Proposed ADR 0042 • Portable services and compatibility on the development branch

## Context

The owner commissioned M6–M9 on 2026-12-11. M5 exercises two fixed presentation
profiles on x86. Its SDK, interrupt path and drivers assume that architecture.
The new design needs to accommodate a major visual redesign and new devices.

## Decision drivers

Keep native work fast and independent, isolate failure, preserve data and
make cross-architecture behavior observable. Preserve M1–M5, ADR 0032 and the
host prohibitions except for the narrow cloud controller selection below.

## Considered options

- Fork each service per architecture. This makes permission and recovery
  behavior drift and doubles the application test surface.
- Put foreign OS behavior in the kernel. This makes optional compatibility a
  permanent privileged dependency.
- Keep processor-specific traps and devices behind small adapters. Share
  policy, semantics and tests. Put foreign formats in removable, constrained
  components. This adds translation and versioning work but preserves isolation.

## Decision

Propose the third option for the experimental profiles. Applications retain
logical state independently of pixels, scale and input. The presentation
service owns geometry and style. Screen changes never transfer authority.
Native interfaces remain primary. Every compatibility backend receives at
most the invoking application's authority. Foreign services need a supported
mapping, explicit policy and attributable user identity.

### Cloud testing authority

On 2026-12-11 the owner explicitly approved an independently reviewed,
commit-pinned launcher from `codex/rar-os-development` in the disposable Codex
Linux cloud for M6–M9. This changes the source of the trusted launcher for
this experiment only. No branch name, moving tag or candidate-selected command
is an execution pin. Record the reviewed controller commit separately from
the source under test. Changes to trusted code require fresh review.

The two distinct immutable OCI images use pinned tool inputs. Only the build
container consumes source. The launch container receives bounded, hashed test
artifacts and fixed synthetic inputs. Both run non-root, read-only, with
bounded tmpfs, CPU, time, process, memory and output limits, no capabilities,
no credentials, no host shares, no passthrough and no external network. Allow
only isolated simulated peers. Record tool and runner identity, status,
hashes, logs, serial and failures. No direct emulator invocation. Do not use
these results as default-branch CI, physical testing or release evidence.

## Consequences

The reviewed launcher and test oracles have to evolve independently of
candidate code. Explicit service versions and increasing contract coverage
avoid silently baking early visual choices into applications.

## Security and data impact

Synthetic disposable state only. Use separate mappings, W^X, bounded parsing,
least authority and fail-closed downgrade checks. Sensitive data and production
credentials are excluded. Review unsafe code, new devices, cryptography and
persistent formats before activation. Preserve the existing recovery chain.

## Compatibility and migration

The draft profiles have no stable binary or disk commitments. Existing app
and disk formats retain their behavior. Any future migration needs explicit
version checks, old readers, rollback and power-loss tests.

## Validation

Use the [M6–M9 acceptance journeys](../tasks/adaptive-m6-m9.md). Retain
serial, rendered frames and independently verified input/output across
reproducible builds. Separate guest proof from unit and parser coverage.

## Replacement path

Keep boot and recovery independent of compatibility. A replacement renderer
must pass input, accessibility and state-preservation tests. Reverting the
experimental profile selects the unchanged historical lab, without changing
any existing volume or release.
