# Reviewing a paired note • v0

Private to the [M7 lab](connected-v0.md). Each side has one preconfigured
peer and a fresh local synthetic profile. Pairing is supplied by the lab.
No user directory, real display names, radio, clipboard sharing or address
book. The trusted shell names the counterpart from the local role. The
peer can never supply names, paths, visual content for the review sheet
or control coordinates. No notification or device grant survives a run.

## Decisions and authority

1. On the sender the shell selects one immutable snapshot of Field notes
   in Journal. The receiver can listen for one offer. Both sides ask
   before reading pairing material or enabling the network adapter. Show
   the role, paired peer, one-time access and the action. The sender also
   sees the size and paired sign-in disclosure. Declining here means
   offline operation. Ignore stale display input. Cancel rather than
   proceed on ambiguity, timeout or exhausted input budget. Use the
   regular display connector. A new question retires all earlier input.
   Default keyboard focus is the negative action.
2. Addressing, discovery and the paired TLS handshake use a one-shot
   foreground authorization. No position access. The sender can offer
   only a length and digest before acceptance. Approval of a connection
   alone gives the receiver no write authority. A separate trusted prompt
   follows the authenticated offer. It identifies the intended local
   destination, size and paired source. An approval permits exactly one
   matching note. The receiver never replaces a file.
3. A positive answer authorizes the existing challenge, document and
   receipt protocol on that same TLS session. Consent to sign in covers
   only this service and one exchange. Deliver one local completion
   notification for the document after authenticated shutdown. Negative
   decisions authorize no sign-in, document, receipt or notification.
   Dispose of the channel. Never reconnect or switch protocols.
4. Fail closed on authentication, clock, input, framing or storage errors.
   A durable save may have happened even when shutdown or delivery of a
   receipt failed. Distinguish unknown outcome from cancellation, never
   report success on that path and never resend automatically. The
   receiver can reopen the journal offline from a fresh guest.
   No error, digest or ID supplied by a peer is a grant.

## Encrypted offer

The first application message after authentication in this composition
is 44 bytes. ASCII RARASK01, the unsigned big-endian u32 byte count
from 1 through 16384 and the 32-byte SHA-256 of the selected snapshot.
The response is exactly the same length and digest prefixed by RARYES01
or RARNO001. Bind both directions to one live grant and link. Ignore
TLS record boundaries. Reject a malformed message, mismatched response,
unexpected trailing input at the decision boundary, truncation and an
offer inconsistent with the transfer. A rejection is followed by mutual
authenticated closure and no further application records. Do not treat
the previously tested bare RARDROP0 stream as an alternative if any
of these checks fail. The digest is private metadata.

Use the existing 6000-tick outer lease and frame and byte budgets. Add
shorter deadlines for discovery and an unresponsive peer. Check the
clock again after local review, before passing document bytes to the
consumer and after it returns. A deadline cannot convert an ambiguous
write into a clean failure. Adapter and shell exchange a fixed set of
bounded words. The receiver copies the proposed length and digest into
its private state before approving. It checks the copy against the
actual complete private document before any mutation. Descriptions and
local state remain independent of the provisional renderer.

## Required observations

Exercise compact touch and desktop keyboard or pointer, a stale action
after docking and a stale approval from the earlier question. Check
both roles, affirmative receipt after loss and reordering, offline
decline with zero transmitted frames, rejection after authentication,
a silent peer and incorrect pairing. Exercise loss after commit without
replay. Verify that a fresh reader without a NIC sees exactly the
earlier state or the one committed document. Authoritative evidence
includes each display compared with a separately rendered reference,
the bounded wire summary, retirement of adapter access and an unchanged
disk after the read. All secrets and test media stay in the disposable
lab. This is a closed wire conformance test with public synthetic notes.
