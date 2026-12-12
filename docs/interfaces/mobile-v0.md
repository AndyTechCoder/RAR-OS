# RAR Mobile Services v0

Private M7 interface. The trusted system UI selects an enrolled account and
the installer supplies verified application identity and a never-reused
incarnation. These controls are not exposed through the application SDK.
The no_std broker is shared by the native and optional application adapters.
A service name or string in a foreign manifest never grants a right.

## Authority

A local account has a nonzero, private 128-bit identifier. The UI can switch
accounts, lock the device or retire a running application. A process belongs
to the current account and session. A ticket is opaque, specific to one
consent and usable only by that process. The broker binds platform namespace,
verified signer and app ID digest to a monotonic incarnation. Caller identity
comes from the trusted launch record, never the arguments of a foreign API.
Each grant has an exclusive expiry in 100 Hz ticks, a scope, an exact use
limit and a fresh identifier. Check the trusted clock before every access.
Clock rewind, terminal counter exhaustion and device lock fail closed.
Cap accounts at four, simultaneous principals at sixteen and notices at
sixteen. No persistence of pending credentials or real owner identities.

Grants never transfer when switching accounts, signing out, restarting a
process or changing signers. A new approved version of the same installed
app can inherit only the remaining, explicitly retained consent with
identical scope and a no-later expiry. Rebind it to a new incarnation with
new opaque tickets after verified atomic activation. Never transfer an
outstanding request, response, sign-in or queued notice across activation.
Declining a request means returning a stable denial in either runtime.

## Providers and delivery

- Notification grants allow an app to schedule a bounded UTF-8 title and
  body for the active account. Replace only an identical app's notice
  identifier. Recheck the grant, owner, due time and expiry before display.
  Cancel by owner. Drop pending work on revoke, lock, switch or death.
- Approximate and precise location are separate opt-ins. Require foreground
  and a fresh, monotonic, valid provider sample. Coarse replies use rounded
  tenths of a degree and a conservative accuracy floor. No background
  tracking, real GPS access or fabricated successful response when offline.
- Sign-in to a provisioned RAR service requires foreground consent. Send
  an app-specific account alias and fresh challenge inside authenticated
  transport. A service authenticates the request and signs a single response
  with a separate directional authentication key. Verify it against the
  pending request, consent and deadline before returning a pairwise subject.
  Applications never see the service secret, raw local account, another
  app's subject or a transferable bearer token. No implicit external login.
- Paired transfer is bound to the exact approved service, endpoint and
  application session. Recheck authority before dispatch and delivery.
  Charge whole frames including padding and rejected ingress. Commit an
  outbound attempt before sending it, without refund on device failure.
  Revoke by clearing all unsent work. Receiving consent to send a message
  never grants arbitrary socket creation or lower-level packet access.

## Limits

Only synthetic pairing, location and accounts in the isolated lab.
A separate trusted enrollment and credential store, audited key protection,
radio policy, real services and recovery are required before owner use.
No transmission of account identifiers or notification bodies in logs.

## Trusted optional runtime client

The shell can request a private storage key for the active account and a
verified application identity, check foreground ownership, and check the
remaining validity of a ticket without consuming a use. These checks are
available only to trusted broker clients. They do not create a grant or
substitute for consuming it at the service. Storage identity is SHA-256
of ASCII "RAR private application data v0", a NUL, the 16-byte account
identifier and the M7 package digest. It stays in the trusted store.
