# Compiled resources for the optional application runtime

This is a private M8 and M9 extension to [the package contract](universal-formats-v0.md)
and [two-activity behavior](activity-result-v0.md). The independent read-only
specification role supplied these requirements on 2026-12-12 before the
writer began implementation. The sources are public interface knowledge
and local RAR documents. No platform implementation or toolchain-generated
platform assets are inputs. The fixtures are original RAR test applications.

Reference points include Android Developers on app resources, layout, ID
and string resources, configuration changes and qualifier selection,
the API 28 Activity, Context, View, OnClickListener, TextView, LinearLayout,
Configuration, TypedValue and android.R.attr contracts, DEX 035, Dalvik
instruction format 21c and APK Signature Scheme v2. These establish
observable behavior. The binary subset below is a conservative classic
encoding. Public flags, ID markers, special indices and implicit version
qualifiers can differ across packaging tools. No general packager
conformance claim follows from these fixtures.

## Signed input

Keep the existing 16 KiB board source and extraction bounds. Resolve and
validate all signed entries including dormant code and all configuration
variants before granting rights or running an instruction. Bound total work
and storage. Preserve the original bytes throughout the invocation.
One stored, four-byte-aligned resources.arsc describes lower-case private
names. Every layout names an exact signed res/layout/name.xml or
res/layout-land/name.xml. Reject duplicates, unreferenced layout files,
missing defaults and conflicting definitions. Exclude external packages,
overlays, styles, aliases, dynamic references and path indirection.
A valid unsupported feature and malformed data both stop admission.
Neither can trigger an automatic switch to the original route.

## Table

Use little-endian fields. Each aligned chunk begins with a u16 type, u16
header size and u32 inclusive size. Check nonoverlap and parent bounds and
consume each container completely. Offsets in this section are bytes.

- Table 0x0002 has a 12-byte header with one package at +8, then the global
  value pool and one package chunk.
- Package 0x0200 has a 288-byte header. Require ID 0x7f at +8, the manifest
  package name NUL-padded to 128 UTF-16LE units at +12, distinct actual
  type and key pool offsets relative to the package at +268 and +276 and
  zero typeIdOffset at +284. Last-public indices at +272 and +280 confer
  no authority.
- A pool 0x0001 has a 28-byte header. Read counts at +8 and +12, flags
  at +16 and pool-relative starts at +20 and +24. Require no styles,
  zero style start and UTF-8 flag 0x100 or UTF-16LE flag zero. Each u32
  string offset is relative to the string area. Validate both UTF-16
  unit and byte counts on UTF-8 strings, one or two byte lengths, one
  or two u16 lengths for UTF-16, terminated contents, padding and encoding.
  Each XML, key, type and global value pool has its own index space.
- An ID 0xPPTTEEEE names package 0x7f, type-pool index TT minus one and
  entry EEEE. Resolve id, layout and string by name independently of order.
- TypeSpec 0x0202 has a 16-byte header, type byte at +8, three reserved
  zero bytes and u32 count at +12 followed by that many u32 variation
  masks. Orientation uses bit 0x80. Masks describe possible variation.
- Type 0x0201 repeats this prefix with matching count. Read entriesStart
  at +16 relative to this chunk. At +20 a configuration begins with
  its inclusive u32 size 64. Require the header to end at +84. All
  configuration fields are zero for the default. Accept only orientation
  byte 2 at configuration +12 for landscape. Exclude smallest-width,
  version, density, locale and other axes.
- Classic dense u32 offsets follow the header. Each is 0xffffffff for
  absence or a displacement from entriesStart. Each present simple entry
  has u16 size 8, u16 flags 0 or 2, u32 key index, u16 value size 8,
  reserved byte zero, type byte and data u32. Reject duplicate or
  overlapping entries, sparse, compact, offset16 and complex forms.
  Enforce the same key, type and ID across variants. Require one default
  per defined ID. Strings and layouts use type 3, a global literal or
  exact path respectively. The accepted ID marker is type 0x12, data 0.

## Layout

Use an XML chunk 0x0003 with header 8, its own pool and map 0x0180 with
header 8 followed by u32 attribute IDs indexed by attribute-name string
index. Validate both spellings and IDs. Require balanced namespace
0x0100 and 0x0101 nodes with matching prefix and URI indices, and element
0x0102 and 0x0103 nodes with matching unqualified names. The Android URI
is http://schemas.android.com/apk/res/android regardless of prefix.

Node header 16 includes line and comment index. Absent indices use
0xffffffff. The start extension has namespace and name u32s, attribute
start 20 relative to this extension, stride 20, count, optional one-based
id position and zero class and style indices as u16s. Each attribute
has namespace, name and optional raw indices followed by an eight-byte
typed value. Only unique names in the Android namespace are admitted.
If raw text is present it must agree with the typed value. Compiled
@+id/name and @id/name resolve an existing ID. Type 1 references require
the correct local type. Type 3 literals are local XML strings. Never
reinterpret a literal beginning with @ as a reference.

| Name | Framework ID | Supported value |
| --- | --- | --- |
| id | 0x010100d0 | local id |
| layout_width | 0x010100f4 | −1 match_parent or −2 wrap_content |
| layout_height | 0x010100f5 | −1 match_parent or −2 wrap_content |
| orientation | 0x010100c4 | 0 horizontal or 1 vertical |
| text | 0x0101014f | literal or local string |
| hint | 0x01010150 | literal or local string on EditText |

Integers may use 0x10 or 0x11. Support one LinearLayout root with
ordered TextView, Button and EditText leaves. A supported direct-only
ProgressBar can make the entire package ineligible for adaptation.
Interactive and programmatically addressed nodes require unique IDs.
Reject unrecognized nodes, attributes, reflective handlers, custom
widgets, includes, styles, extra roots and text chunks.

## Execution

- Activity.setContentView(int) installs a complete fresh tree atomically.
  Retire previous hit targets. findViewById searches the current tree
  including its root, returns the same object for repeat queries and null
  on a miss. View.getId returns its resource ID or −1. The shell always
  generates its own action handles.
- TextView.setText(int) resolves a string on TextView and its supported
  subtypes. Preserve the distinct CharSequence overload. Context.getString
  is inherited by Activity. Missing, zero and wrong-type arguments to
  resource-consuming operations stop the unsupported exception path.
- A virtual reference can name a verified, direct Activity subclass for
  an inherited setContentView(int), setContentView(View), findViewById(int)
  returning View, or getString(int) returning String. Keep the exact DEX
  descriptor and require the current activity receiver. A declared method
  remains a program method. No missing local method can become a service
  call by approximate name or argument count.
- An unstyled XML ProgressBar has indeterminate progress. The public
  ProgressBar contract ignores setProgress in this state. Carry it as the
  original-only busy indicator with no elapsed or maximum value. The
  explicitly styled horizontal constructor retains its numeric range.
- Register, replace or clear a View.OnClickListener. Call its public
  onClick exactly once with the clicked instance. Reject hidden, detached,
  disabled, stale or wrong-activity targets. A tap on a listening field
  sends one activation that can also focus the field. Position the cursor
  only if that field remains active. Inflation cannot cause clicks.
- DEX check-cast 0x1f occupies two units. The first high byte selects
  the reference register and the second unit indexes a supported reference
  type. Require an initialized reference or null, correct preceding object
  result movement, valid instruction boundaries and safe joins. Preserve
  identity and check assignability at runtime. Button and EditText are
  TextViews. Both TextView and LinearLayout are Views. A null cast succeeds
  but null dereference fails. An incompatible runtime cast terminates.
  No catch, replay or assignment from a cast result. Charge original
  instruction and allocation costs on both execution paths.

Select landscape per ID only when the trusted logical viewport is wider
than tall. Fall back to the default where absent. Require equivalent
typed IDs and callback semantics across layouts. Direct execution keeps
supported source grouping. Adaptation maps the same controls to RAR
design tokens. Make this decision for the whole signed program before
launch. A resize invalidates old actions but retains activity and view
identities, focus, edits, explicit labels, listeners, requests and
grants. Only still-bound, unmodified content follows new resource defaults.
Do not replay callbacks or save on resize. This is RAR reflow. Android
can recreate activities on unhandled configuration changes. Fresh launch
here restores only explicitly saved state.

## Evidence required

Check signed default and landscape layouts with distinct pool indices,
nontrivial type order, UTF-8 and UTF-16 text, repeat and missing lookups,
actual clicked IDs, explicit resource replacement, valid, null and
invalid casts, retained edits, child cancellation and result, stale input
refusal and fresh reopen. Change one table string and one XML reference
in separately signed packages to establish what drives the output.
Compare callbacks, values, effects and permissions on both boards and
routes. Include a direct-only variant and independently signed negative
cases for offsets, overlap, encoding, missing defaults, package, ID, key,
type, paths, namespace, map, raw conflicts, unsupported qualifiers and
bounds. Tampering after signing must fail authentication.
