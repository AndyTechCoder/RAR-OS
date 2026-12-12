# RAR OS on the two virtual boards

These are complete guest displays at 320 × 480 or 640 × 480. The artwork,
font, icons, text layout and controls come from RAR OS. The lab supplies
synthetic inputs. Short hexadecimal strings identify individual exercises.
The different studies below ran at the revisions listed in the
[validation ledger](../README.md).

## One draft across displays

The [virtual input study](../seat.json) starts with touch input on ARM64.
Connecting the dock keeps the same unsaved draft. A virtual keyboard extends
the first line and selects its last character. After unplugging the dock,
one more edit triggers autosave. A fresh process opens the same disk in
read-only mode.

| Touch | After reboot |
| --- | --- |
| ![An unsaved Coast path note with a cursor after Desk](notes.png) | ![The saved note contains text typed in both modes](return.png) |

![The desktop has the same draft with keyboard selection and edit commands](docked.png)

## A native application

[Calculator](../clients.json) runs in its own address space on the x86-64
board. The shell draws the controls. Only **To Notes** can send a completed
result into the current note. The compact view later uses the dark Ink theme
and larger type.

![A multiplication result with the To Notes action on the desktop](desktop.png)

| Large text | App selection |
| --- | --- |
| ![Calculator showing 18 with large numbers and a compact dock](calculator.png) | ![RAR launcher with four native shortcuts above the application collection](apps.png) |

## RAR controls for an Android application

[Postcard](../postcard-selection.json) loads an XML layout and strings from
a signed package. The registered adaptation renders editable text and
actions with RAR components. On the right, a different app asks to send
a copy. [Pocket card](../sends.json) has no direct access to Notes. The
system identifies the sender and the scope of the new document.

| Editing a private draft | Reviewing a separate copy |
| --- | --- |
| ![Postcard editor with an illustrated paper plane, a text field, Preview and Save draft](postcard.png) | ![Notes asks before copying text into a shared local workspace](copy.png) |

[Lookout](../location.json) requests a reading while the app is in the
foreground. The first control state keeps **Allow once** disabled. Selecting
a precision still requires confirmation. A change of display invalidates
the old input coordinates. **Decline** and closing the panel have distinct
callback results. All readings come from the synthetic provider.

| No choice yet | A different app after consent |
| --- | --- |
| ![Lookout location prompt with neither precision selected](permission.png) | ![Trail log uses a native layout and reports approximate access](trail.png) |

![The docked RAR permission sheet with Precise selected and the pointer over that row](check.png)

## Linux application input and graphics

[Field journal and Coast](../density-apps.json) run x86-64 program bytes on
the ARM64 board. The first uses the RAR text-entry surface. Coast uses the
original execution path with its own virtual framebuffer. RAR owns the
surrounding window and navigation.

![Field journal with a touch keyboard and an unsubmitted line](journal.png)

![Coast painting a night sky and moon on its private framebuffer](coast.png)

## A checklist and its original terminal

[The same signed x86-64 program on ARM64](../packing.json) runs on two
successive boots. The first edit writes a new label through the program.
After the upgrade and restart the original terminal shows both checks
and the saved label. The program accepts further commands there. Reopening
the native checklist on the desktop shows the result.

| Touch rename | After Save | Terminal after reboot |
| --- | --- | --- |
| ![Renaming the second item](rename.png) | ![One item packed and the new name saved](pack.png) | ![Original program showing the saved second name](original.png) |

![All three checked after an edit in the original program](ready.png)

At this revision the terminal wrapped right padding onto an extra line.
The subsequent presentation change is documented in the
[application ledger](../applications.md).

## Sharing a saved note

The [transfer study](../forwarding.json) starts with a card saved in
Notes. After a restart without the optional application service, the
sender picks Share on ARM64. The x86-64 receiver checks the source and
size before saving. The same accented text and run identifier are visible
on both devices.

| Sender | Receiver after saving |
| --- | --- |
| ![Saved card in Notes with Share available](selected.png) | ![Same text saved as Field notes in Journal](arrived.png) |

![The paired receiver asks whether to save a 14-byte copy](receive.png)

## How to check these images

In the isolated lab, run
`python3 -I -B tools/rar-lab/adaptive/pictures.py`. It prints each
filename, evidence set, source prefix, board, profile, one-based boot and
frame numbers, then the hash of the original guest image. It reads only
the committed figures and ledgers. It checks the PNG framing, CRCs,
dimensions and exact RGB bytes against the recorded PPM SHA-256. Anyone
with a trusted copy of the same ledger can check that correspondence.
It does not independently prove how a guest produced those pixels.

The optional `--export` form requires the original disposable cloud records.
It verifies each complete launch-output digest before extracting the
specified QMP screen, checks its original PPM digest and proves lossless
round-trip conversion. It never overwrites existing images. The images are
documentation only and are absent from the guest build inputs.
