# Adaptive lab v0 • private, experimental

The lab runs a RAR application built from the same sources for ARM64 and x86-64.
The application is fixed at build time inside the immutable lab image. It has
no installer, persistent grants, dynamic linking or stable binary promises.
It cannot select an entry point, role, driver or hardware address at runtime.
The synthetic firmware profile is a separate development boot path. Do not
upgrade an M5 installation with it or use it for production data.

## Mapping and entry

Load ELF64 little-endian ET_EXEC for machine 183 or 62 respectively. At most
eight program headers. Page-aligned, nonoverlapping readable PT_LOAD segments
within [4,6) MiB, W^X, zeroed tails. Reject unknown execution requirements,
interpreters, dynamic linking and executable stacks. Entry must be in file-backed
RX code. Private stack [10,13) MiB, unmapped guards, no writable image aliases.
Only the trusted presentation task receives the fixed 16 MiB virtual framebuffer
base. Role 0 owns synthetic input/output and display, role 1 is an isolated
worker, role 2 is a deliberate isolation fault, role 3 is a second isolated
worker. Registers start empty except for the entry argument, return state
and stacks. The entry argument is the slot index. ELF is only an internal
static linker container here. Native software uses RAR calls.

## Traps

ARM64 SVC 0 uses x8 as operation, x0 and x1 as arguments and x0 for result.
x86-64 int 0x80 uses RAX, RDI, RSI and RAX respectively. All values are
unsigned 64-bit. Results MAX, MAX-1 and MAX-2 mean denied, try later and dead
respectively. Calls are nonblocking. Yield is voluntary. A hardware timer
preempts independently. The kernel stamps the caller from the current task.
No arbitrary user pointers cross the trap boundary.

| Number | Operation | Limits |
| --- | --- | --- |
| 0 | Yield | Choose next live task |
| 1 | Ticks | Read monotonic scheduling ticks |
| 2 | Send | Peer slot, 32-bit value. Four entries per directed channel |
| 3 | Receive | Peer slot. FIFO with implicit authenticated sender |
| 4 | Input | Role 0 only, one UART byte |
| 5 | Output | Role 0 only, one printable ASCII byte or LF, 4 KiB total |
| 6 | Display | Role 0 only, pitch in pixels and format in upper 32 bits |
| 7 | Status | Role 0 only, live task mask |
| 8 | Preemptions | Own delivered hardware timer count |
| 9 | Exit | Permanently revoke this task |

Only the fixed pairs 0↔1 and 0↔3 have channels. No handle survives task
death. Slots cannot be reused in this profile. Queues are scrubbed on exit.
No service may obtain additional permissions by changing its visible profile.

## Boot and failure

Read eight challenge digits and LF after RAR-LAB:READY. Exercise IPC, denial,
timer delivery, protected execution and fault containment before completion.
Only the lab shell can send transcript bytes. User faults retire the offending
task. A kernel fault or inconsistent trap frame stops the run. A stopped
shell cannot complete a journey. Reboot starts with fresh mappings. Use
[the adaptive lab](../../tools/rar-lab/adaptive/README.md) for reproduction.
This profile does not replace signed update, repair or M5 regression tests.

The second lab controller revision exports page-aligned text and read-only
end symbols so the ARM mapping adapter can enforce distinct EL1 permissions.
The challenge LF is followed by B (boot), W (workspace), P (persist) or
R (read back). A boot-only client may finish after the challenge. No mode
may add authority.

Boot acceptance requires an independently checked STACK-GUARD event before
READY, one echoed random challenge, IPC-OK and COMPLETE in order. Reading the
mode is mandatory for the mode-aware application. Unknown modes fail closed.

## ARM64 board binding

One emulated Cortex-A57 starts at EL1. The reviewed linker places the kernel
at 0x40080000. Text, constants and writable bytes have independent page
permissions. The stacks end at 0x40920000 and 0x40960000. From 0x41000000
four private 8 MiB allocations hold page tables, ELF pages, user stacks
and guarded exception stacks. No EL0 identity alias exists. The foreground
alone sees 640×480 XRGB8888 from 0x45000000 via its fixed virtual display
mapping. Before enabling stage 1, fw_cfg receives a single constant RAMFB
configuration. No application controls a DMA address.

The EL1 vector table saves x0–30, SP, PC, NZCV, FP state, TLS and all SIMD
registers before Rust runs. Lower-EL SVC and GICv2 physical timer PPI 30
enter with IRQ masked. Every switch flushes non-ASID translations. Unknown
kernel vectors use a separate emergency stack. Reject wrong EL, invalid
stack alignment, execution outside the image and W+X pages. A deliberate
read above one worker stack must raise a lower-EL translation fault and the
other two workers have to obtain a hardware tick and process fresh IPC.
No general board discovery or permission to flash a device follows.

## Data service • fixed synthetic disk only

Operation 10 is reserved for the document service (role 1), which cannot
access the framebuffer or input. Only roles 0 and 1 map a common 1 MiB
exchange window at 0x1a00000. Only role 1 maps a 512-byte transfer area on
the page at 0x1c00000. The kernel uses the latter address exclusively, with
no caller-selected memory, MMIO or port number. A single CPU and the private
IPC ordering transfer ownership. The service treats all exchange bytes as
untrusted and copies to private memory before parsing. No native package or
foreign worker receives an implicit disk grant.

ARM uses read, write and flush operations 0,1,2 with a sector below 16384
(zero for flush). The approved virtio MMIO block function has a private
split ring, one outstanding request and fixed descriptor addresses. The
device can DMA only through a trusted QEMU implementation. No physical
device, device passthrough or guest-provided descriptor chains are supported.
Changes of device identity, feature rejection, timeout or protocol failure
disable the adapter. x86 uses the existing bounded PIO state machine and
a fixed primary-master port adapter. Suboperations 1–9 are alternate status,
sector count, LBA low, mid and high, head, command, sector in and sector out.
No reset, DMA, slave selection, other port or other drive is available.

A P/R pair uses the same fresh, public 128-bit test fixture supplied in four
8-character lines after VOLUME-0 through VOLUME-3. It is not a real key.
Only P provisions the blank disk and writes. R mounts and checks content
without provisioning. The sector service accepts one bounded request from
the shell at a time. After the IPC probe, commands 1 and 2 provision and
mount. Subsequent commands 0x10000000 | length commit an entire verified
tree (1 MiB maximum). Responses are byte lengths or a fixed high-bit failure class. The
service stops on protocol or IO failure and never retries a write. Keys
from the P/R pair cannot authorize any other disk, boot or account.

## Scanout and idle

Operation 11 allows role 0 to select width 320 or 640 with second argument
zero. Both modes are 480 rows of packed XRGB8888. The result is operation 6's
updated geometry. Board adapters select only one of these two modes.
ARM firmware configuration uses a fixed supervisor-only descriptor and data
page, disjoint from the five disk pages. x86 selects Bochs VBE registers
only for the approved standard VGA in the lab.

Operation 12 parks the current task for 1–250 ticks, waking early on an
incoming message. It does nothing when a message already waits. Queue check
and park are atomic on the single CPU. An exit cancels pending waits.
Operation 13 returns a cumulative idle tick count to the shell only.
When all tasks are waiting the core halts until the timer fires. The ARM
core uses WFI and acknowledges the pending timer with IRQ masked. On x86
an adaptive-only ring 0 timer stub acknowledges the PIT without entering
the user context switch path. No nested Rust dispatch is permitted.
The shell may poll its non-interrupting UART on a ten millisecond deadline.
A sleeping CPU, a busy task and a suspended app are distinct states.

## One-shot virtual link

The [connected v0](connected-v0.md) profile is a separate lab experiment.
Operation 14 takes role 1 (client MAC 02:52:41:52:07:01) or 2 (service
MAC ending 02) and zero. Only the trusted shell can activate once, with
both the shell and task 3 alive. Zero retires this link. Only the network
service in task 3 can use operation 15, with a fixed 6000-tick bound and a
finite trap budget. Reconcile at authority loss, either participant's death
or deadline, including interrupt and idle returns. Close once, never
reassign. No boot path or storage operation implicitly selects a NIC.

Suboperation 0 initializes the reviewed device, including MAC validation.
On ARM only, 1 reads a frame into the sole task-3 RW/NX page at 0x1e00000
and 2 transmits 60–1514 bytes from that page. RETRY on transmit polls one
outstanding descriptor with the original length. RETRY on receive means
no packet. No caller-supplied pointer or DMA memory becomes visible to the
device. EL1 mediates two fixed split queues with dedicated pages, no
offloads or interrupts and a reset on revocation. Permanently reserve these
pages, including after a failure. This exception is limited to DMA mediation
for trusted virtio hardware in the synthetic cloud. Real bus masters require
separate IOMMU policy. Higher protocols and link ownership remain at EL0.

On x86 the application uses the existing RAR NE2000 ring service with a
1514-byte frame ceiling and broadcast enabled for DHCP and ARP. No DMA.
Suboperations 3 and 4 read an index and write a packed index plus value
in bits 8–15. Restrict indices to 0–15, CR writes to driver-used commands
and all index 15 writes to zero. Suboperations 5,6,7 read a word, write a
word, and read reset. Kernel PIO is limited to 0x300–0x30f, the data port
0x310 and reset port 0x31f. Verify PIC IRQ5 is masked. All other roles
lack both port access and packet buffers. Kernel authority is necessary
for the whole trusted service. Application tickets within it remain a
separate requirement. No compatibility principal has a driver grant.

Paired guests share only a synthetic Ethernet path. Private serial input
provides different fresh 32-byte endpoint seeds and a fresh shared 32-byte
fixture secret in acknowledged chunks. Neither endpoint selects a host
address, port, path or executable. Host data, credentials, bridges, forwarding,
passthrough and external network remain excluded.

At VA 0x1f00000 only task 0 and task 3 share four RW/NX scratch pages.
In all other roots only the supervisor can access this range to erase it
on fault, deadline or retirement, including before a device is started.
The scratch pages carry the explicitly selected document after its first successful
save, or a staged download before local commit. The scratch area is empty
outside that operation. Commands and fixed-size inputs travel separately
as bounded register messages. The shell checks length and UTF-8 of a
private copy and chooses the destination name itself. Only a successful
volume commit permits a positive application receipt. Transport loss after
commit leaves an uncertain remote outcome and never authorizes a retry.
A new reader checks the receiving volume after powering off both guests.

## Local memory operations

Adaptive freestanding images implement the four required C compiler
intrinsics locally. These are internal symbols. Callers supply ordinary
valid RAM spans of the specified size, readable at the source and
exclusively writable at the destination. They must keep both offsets
within their allocations. A zero count permits no access. Only memmove
allows source and destination overlap. Both copy functions preserve
padding and may transfer storage whose contents are uninitialized.
The fill function repeats the low byte. Comparison requires initialized
bytes, in unsigned byte order, and is unsuitable for secrets.

Access a whole 64-bit word only on aligned, complete spans. For overlapping
moves select direction by addresses and consume each word before writing.
No access beyond either end, vector register dependency, direction flag
or implicit call back into the same intrinsic. Device registers, volatile
I/O, user capability validation and physical address translation remain
separate. These routines give no authority to access device memory.
