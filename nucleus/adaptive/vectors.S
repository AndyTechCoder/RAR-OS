// Fixed virt/cortex-a57, one CPU, no EL2. 128 KiB guarded EL1 boot stack.
.section .entry,"ax"
.global _start
_start:
    msr daifset, #15
    mrs x0, CurrentEL
    cmp x0, #4
    b.ne parked
    ldr x0, =0x40920000
    mov sp, x0
    mov x0, #(3 << 20)
    msr cpacr_el1, x0
    msr cntkctl_el1, xzr
    adr x0, vectors
    msr vbar_el1, x0
    isb
    bl rust_entry
parked:
    wfi
    b parked

.section .text.vectors,"ax"
.balign 2048
vectors:
.rept 8
    b abort_el1
    .balign 128
.endr
    // Lower EL, AArch64 sync and IRQ. Never trust a user stack for saving.
    sub sp, sp, #816
    stp x0,x1,[sp]
    mov x0,#0
    b save
    .balign 128
    sub sp, sp, #816
    stp x0,x1,[sp]
    mov x0,#1
    b save
    .balign 128
.rept 6
    b abort_el1
    .balign 128
.endr

abort_el1:
    msr daifset,#15
    ldr x0, =0x40960000
    mov sp,x0
    bl bad_vector
    b parked

save:
    stp x2,x3,[sp,#16]
    stp x4,x5,[sp,#32]
    stp x6,x7,[sp,#48]
    stp x8,x9,[sp,#64]
    stp x10,x11,[sp,#80]
    stp x12,x13,[sp,#96]
    stp x14,x15,[sp,#112]
    stp x16,x17,[sp,#128]
    stp x18,x19,[sp,#144]
    stp x20,x21,[sp,#160]
    stp x22,x23,[sp,#176]
    stp x24,x25,[sp,#192]
    stp x26,x27,[sp,#208]
    stp x28,x29,[sp,#224]
    mrs x2, sp_el0
    stp x30,x2,[sp,#240]
    mrs x2, elr_el1
    mrs x3, spsr_el1
    stp x2,x3,[sp,#256]
    mrs x2, fpcr
    mrs x3, fpsr
    stp x2,x3,[sp,#272]
    mrs x2, tpidr_el0
    stp x2,xzr,[sp,#288]
    msr fpcr,xzr
    msr fpsr,xzr
    msr tpidr_el0,xzr
    stp q0,q1,[sp,#304]
    stp q2,q3,[sp,#336]
    stp q4,q5,[sp,#368]
    stp q6,q7,[sp,#400]
    stp q8,q9,[sp,#432]
    stp q10,q11,[sp,#464]
    stp q12,q13,[sp,#496]
    stp q14,q15,[sp,#528]
    stp q16,q17,[sp,#560]
    stp q18,q19,[sp,#592]
    stp q20,q21,[sp,#624]
    stp q22,q23,[sp,#656]
    stp q24,q25,[sp,#688]
    stp q26,q27,[sp,#720]
    stp q28,q29,[sp,#752]
    stp q30,q31,[sp,#784]
    mov x1,sp
    bl dispatch
.global first
first:
    mov sp,x0
    ldp q0,q1,[sp,#304]
    ldp q2,q3,[sp,#336]
    ldp q4,q5,[sp,#368]
    ldp q6,q7,[sp,#400]
    ldp q8,q9,[sp,#432]
    ldp q10,q11,[sp,#464]
    ldp q12,q13,[sp,#496]
    ldp q14,q15,[sp,#528]
    ldp q16,q17,[sp,#560]
    ldp q18,q19,[sp,#592]
    ldp q20,q21,[sp,#624]
    ldp q22,q23,[sp,#656]
    ldp q24,q25,[sp,#688]
    ldp q26,q27,[sp,#720]
    ldp q28,q29,[sp,#752]
    ldp q30,q31,[sp,#784]
    ldr x2,[sp,#288]
    msr tpidr_el0,x2
    ldp x2,x3,[sp,#272]
    msr fpcr,x2
    msr fpsr,x3
    ldp x2,x3,[sp,#256]
    msr elr_el1,x2
    msr spsr_el1,x3
    ldp x30,x2,[sp,#240]
    msr sp_el0,x2
    ldp x0,x1,[sp,#0]
    ldp x2,x3,[sp,#16]
    ldp x4,x5,[sp,#32]
    ldp x6,x7,[sp,#48]
    ldp x8,x9,[sp,#64]
    ldp x10,x11,[sp,#80]
    ldp x12,x13,[sp,#96]
    ldp x14,x15,[sp,#112]
    ldp x16,x17,[sp,#128]
    ldp x18,x19,[sp,#144]
    ldp x20,x21,[sp,#160]
    ldp x22,x23,[sp,#176]
    ldp x24,x25,[sp,#192]
    ldp x26,x27,[sp,#208]
    ldp x28,x29,[sp,#224]
    add sp,sp,#816
    eret
