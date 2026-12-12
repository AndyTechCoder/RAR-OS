# Proposed ADR 0044 • Independent native applications on the adaptive lab

## Context

The [M6 journey](../tasks/adaptive-m6-m9.md) exercises native Notes,
Files, Terminal and Settings on two instruction sets. They share the
trusted workspace. The [compatibility worker](0043-optional-runtime.md)
is optional. A separate native application should retain its state and
its private address space with or without that worker in the build.
The owner wants a design system that can change substantially.

## Options

Running an app inside the trusted renderer would give its logic the
renderer's device access. A shared pixel surface also couples the app to
an early toolkit and introduces a large mutable exchange. For the first
independent client, typed actions and four-word replies fit the existing
queues. They allow the same program to work on both displays without
receiving raw input, documents or display memory.

## Proposal

Build Calculator as an independent, fixed RAR executable in two additional
test configurations. One has no optional runtime. One runs native and
foreign programs within the same boot. Use one fresh task for the native
client, with one private arena and a single connection to the workspace.
Authorize neither shared memory nor any device for it. The nucleus admits
only the fixed executable for its role and enforces its executable ranges.
All native app arithmetic, precision rules, command state and errors live
in that process. The workspace is responsible for layout, text, accessibility,
trusted hit testing and the user's decision to insert a result into Notes.
A signed foreign package cannot impersonate the native client.

Implement the [private client contract](../interfaces/native-client-v0.md)
and prove it in both isolated configurations. Preserve every older build
recipe and profile. This proposal grants no activation by itself. Require
independent review of the actual code, authority and pinned launcher
before guest use under the [owner-approved lab](0042-adaptive.md).
Keep the M5 SDK and frozen public interfaces intact.

## Consequences

A native executable adds one eight MiB arena and one task slot. No extra
trap, physical device, host service or platform runtime is needed. The
message budget fits a small state machine. A new app with larger replies
would need a separately specified interface. The application roster stays
fixed at build time. There is no installer or automatic restart for a dead
native client. Keep ARM64 and x86-64 evidence separate from any future
release, persistence of process state or third-party code support.
