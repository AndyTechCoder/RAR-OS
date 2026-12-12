# Send a saved note to a paired RAR device

Experimental composition of [outgoing text](text-share-v0.md),
[personal documents](adaptive-documents-v0.md), the
[paired review](paired-review-v0.md) and [connected service](connected-v0.md).
No new file or wire format. The first proofs use synthetic text only.

## Separate decisions

1. A signed application asks to share text. The trusted chooser permits
   one copy in Notes. No destination device, adapter, peer identity or
   network service is available in this boot. The original remains private.
2. After shutting down that worker and the machine, start native RAR OS
   without the compatibility executable. Authenticate the document volume
   and open the saved copy. Preserve the entire disk, including the separate
   application banks. Do not mount them. Show a Share action for this note
   in a dedicated short-lived Notes session.
3. The action only starts a new review. Show the device, current note, byte
   count, sign-in and notice scope. Require a separate Share decision before
   releasing a link or enrolling either endpoint. A delayed input from
   Notes cannot confirm the review. Recheck the exact selected bytes.
4. On the receiving device connect only after its own fresh decision.
   Show the authenticated offer. Use the existing one-time approval,
   authenticated copy, durable receipt, notification and retirement path.
   Refusal must leave the receiver at its prior generation. The recipient
   always chooses the local name Field notes in Journal. No sender-provided
   name, directory, executable, attachment or display markup crosses over.
5. Cold-start a native reader with no adapter. Check the encrypted
   receiving disk independently and require it to stay unchanged.

## Native boundary

A foreground Notes session may expose a one-shot Share action when the
trusted shell offers the paired service. Bind it to the session, instance,
display generation, live document ID, revision and exact content at
presentation. Require a clean, visible, healthy, nonempty saved note.
Exclude dialogs, pending saves, conflicting versions, selection mode,
clipboard actions, inaccessible documents and recovery mounts. A failed
or expired choice consumes the invitation. No other screen may request
that review. Never infer agreement from an earlier text share.

Allow one UTF-8 document up to 16 KiB. Reject controls other than LF,
directional overrides, isolates and invisible direction marks. The
receiver repeats these checks independently before writing. A shared
note is data. It cannot launch an application or modify a grant. The
paired approval binds the length and SHA-256 independently of the
renderer's vocabulary. Retire on mismatched content or deadline. The
existing failure and uncertain-delivery rules apply.

## Lab verification

Use both directed architecture pairs. Build each of the optional source,
native sender and native receiver twice from one commit. Four independent
challenges identify four boots. Only the first boot receives the challenge
embedded in the document. The native sender obtains that text exclusively
from the original disk. It uses a fixed current-note selection in this
profile. The trusted controller never looks into that volume, mounts a
filesystem or injects the document over UART in a later boot. It checks
the complete disk digest before and after the native session.

Compare the first boot with the same host route replay used for outgoing
text. Compare both paired screens with native reference scenes. Match
full-document digests and fresh mounts against independently computed
bytes for acceptance and refusal. The short note exercises a single
record. Retain the longer paired transfer profiles to exercise loss,
reordering and retransmission. The optional boot and the last reader have
no NIC. The intervening two native guests use only the isolated relay.
This profile gives no external application network access.
