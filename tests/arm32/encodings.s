mov r0, r9
mov r1, #0
mov r2, #1
mov r3, #255
mov r4, #65280
movw r5, #65535
mov r6, #65536
movw r7, #22136
movt r7, #4660
mvn r8, #0
mvn r9, #99
mov r12, #-268435441
mov lr, #-2147483648
movw r10, #43981
movt r10, #4660
add r0, r1, #0
add r0, r1, #5
add r2, r3, #255
add r4, r5, #4096
movw r12, #4097
add r6, r7, r12
movw r12, #22136
movt r12, #4660
add r8, r9, r12
sub sp, sp, #16
movw r12, #4097
sub r4, r11, r12
add r11, sp, #0
add r0, r1, #7
sub r0, r1, #1
sub r2, r3, #768
add r2, r3, #256
and r4, r5, #255
bic r4, r5, #255
orr r6, r7, #-2147483648
eor r8, r9, #1020
uxtb r0, r1
uxth r2, r3
mov r4, r5
sxtb r6, r7
sxth r8, r9
mov r0, r1
uxtb r0, r1
uxth r2, r3
mov r4, r5
vorr q0, q1, q1
vmov s8, r3
vmov r4, s20
vorr q6, q7, q7
movw r0, #9029
movt r0, #1
vmov.i32 q1, #0x0
mov r12, #1065353216
vmov s8, r12
ldrb r0, [r1]
ldrb r2, [r3, #4095]
ldrh r4, [r5]
ldrh r6, [r7, #255]
add r12, r9, #256
ldrh r8, [r12]
ldr r0, [r1, #8]
add r12, r3, #4096
ldr r2, [r12]
ldr r2, [r3, #-8]
strb r0, [r1]
strh r2, [r3, #6]
str r4, [r5, #4092]
movw r12, #4464
movt r12, #1
add r12, r7, r12
str r6, [r12]
vldr s0, [r1]
vldr d2, [r2, #1020]
add r12, r3, #1024
vldr d4, [r12]
add r12, r4, #2
vldr s12, [r12]
vld1.8 {d8, d9}, [r5]
add r12, r6, #32
vld1.8 {d10, d11}, [r12]
vstr s0, [r1, #4]
vstr d2, [r2, #-8]
vst1.8 {d12, d13}, [r3]
ldr r0, [r11, #-8]
ldrb r1, [r11, #8]
sub r12, r11, #300
strh r2, [r12]
vstr d6, [r11, #-16]
sub r4, r11, #24
mov lr, #0
str lr, [r5, #4]
mov lr, #255
strb lr, [r5, #8]
movw lr, #22136
movt lr, #4660
str lr, [r11, #-12]
mov r0, r1
add r2, r3, #12
add r0, r1, r2
add r3, r4, r5, lsl #2
mov r12, #16
mla r6, r8, r12, r7
mov r12, #12
mla r0, r2, r12, r1
movw r12, #34464
movt r12, #1
mla r0, r2, r12, r1
movw r12, #64
movt r12, #0
add r12, pc, r12
ldr r0, [r12]
movw r1, #124
movt r1, #0
add r1, pc, r1
b #-4
b #12
b #-12
bl #-4
bl #-24
blx r4
cmp r0, #0
beq #4
cmp r1, #0
bne #-16
ldr r12, [r2, #4]
cmp r12, #0
beq #4
ldrb r12, [r3]
cmp r12, #0
bne #4
cmp r6, #0
movne r4, r5
cmp r0, r1
bne #4
cmp r2, r3
bhs #4
sxtb r12, r4
sxtb lr, r5
cmp r12, lr
bge #4
sxth r12, r6
sxth lr, r7
cmp r12, lr
ble #4
cmp r0, #10
bls #4
cmn r1, #1
beq #4
cmp r2, #0
bne #4
movw r3, #0
movt r3, #0
add r3, pc, r3
cmp r1, r2
mov r0, #0
moveq r0, #1
cmp r1, r2
mov r0, #0
movne r0, #1
cmp r4, r5
mov r3, #0
movlo r3, #1
cmp r4, r5
mov r3, #0
movls r3, #1
cmp r7, r8
mov r6, #0
movhi r6, #1
cmp r7, r8
mov r6, #0
movhs r6, #1
cmp r1, r2
mov r0, #0
movlt r0, #1
sxth r12, r1
sxth lr, r2
cmp r12, lr
mov r0, #0
movle r0, #1
sxtb r12, r1
sxtb lr, r2
cmp r12, lr
mov r0, #0
movgt r0, #1
cmp r1, r2
mov r0, #0
movge r0, #1
cmp r1, #0
mov r0, #0
moveq r0, #1
cmn r1, #1
mov r0, #0
movlt r0, #1
eor r0, r1, #1
push {r11, lr}
mov r11, sp
add sp, sp, #0
push {r11, lr}
mov r11, sp
sub sp, sp, #16
push {r11, lr}
mov r11, sp
sub sp, sp, #4096
push {r11, lr}
mov r11, sp
movw r12, #4464
movt r12, #1
sub sp, sp, r12
mov sp, r11
pop {r11, pc}
mov r12, r7
mov r7, #4
svc #0
mov r7, r12
mov r12, r7
movw r7, #322
svc #0
mov r7, r12
udf #0
add r0, r1, r2
sub r3, r4, r5
and r6, r7, r8
orr r9, r0, r1
eor r2, r3, r4
mul r0, r1, r2
mov r3, #0
cmp r2, #0
bne #0
udf #0
mov r12, r1
mov lr, r2
clz r7, lr
clz r0, r12
subs r7, r7, r0
mov r0, #0
bmi #24
lsl lr, lr, r7
cmp r12, lr
subhs r12, r12, lr
adc r0, r0, r0
lsr lr, lr, #1
subs r7, r7, #1
bpl #-28
cmp r5, #0
bne #0
udf #0
mov r12, r4
mov lr, r5
clz r7, lr
clz r3, r12
subs r7, r7, r3
mov r3, #0
bmi #24
lsl lr, lr, r7
cmp r12, lr
subhs r12, r12, lr
adc r3, r3, r3
lsr lr, lr, #1
subs r7, r7, #1
bpl #-28
mov r3, r12
cmp r2, #0
bne #0
udf #0
mov r12, r1
mov lr, r2
eor r6, r12, lr
cmp r12, #0
rsblt r12, r12, #0
cmp lr, #0
rsblt lr, lr, #0
clz r7, lr
clz r0, r12
subs r7, r7, r0
mov r0, #0
bmi #24
lsl lr, lr, r7
cmp r12, lr
subhs r12, r12, lr
adc r0, r0, r0
lsr lr, lr, #1
subs r7, r7, #1
bpl #-28
cmp r6, #0
rsblt r0, r0, #0
cmp r5, #0
bne #0
udf #0
sxtb r12, r4
sxtb lr, r5
mov r6, r12
cmp r12, #0
rsblt r12, r12, #0
cmp lr, #0
rsblt lr, lr, #0
clz r7, lr
clz r3, r12
subs r7, r7, r3
mov r3, #0
bmi #24
lsl lr, lr, r7
cmp r12, lr
subhs r12, r12, lr
adc r3, r3, r3
lsr lr, lr, #1
subs r7, r7, #1
bpl #-28
mov r3, r12
cmp r6, #0
rsblt r3, r3, #0
and r12, r2, #31
lsl r0, r1, r12
and r12, r5, #31
lsr r3, r4, r12
and r12, r2, #31
asr r0, r1, r12
sxth lr, r4
and r12, r5, #31
asr r3, lr, r12
lsl r0, r1, #3
lsr r2, r3, #31
mov r4, r5
mov r4, r5
asr r6, r7, #5
sxtb lr, r9
asr r8, lr, #8
mvn r0, r1
rsb r2, r3, #0
rsb r12, r2, #0
ror r0, r1, r12
ror r3, r4, r5
ror r0, r1, #24
ror r2, r3, #8
mov r4, r5
sxtb r0, r1
clz r0, r1
rbit r2, r3
clz r2, r2
orr r12, r1, #256
rbit r0, r12
clz r0, r0
orr r12, r1, #65536
rbit r0, r12
clz r0, r0
clz r2, r3
sub r2, r2, #24
clz r2, r3
sub r2, r2, #16
cmn r1, r2
adc r0, r3, r4
cmp r1, r2
sbc r0, r3, r4
umull r12, lr, r1, r2
mla lr, r1, r4, lr
mla r0, r3, r2, lr
cmp r1, r2
sbcs r12, r3, r4
mov r0, #0
movlo r0, #1
cmp r1, r2
sbcs r12, r3, r4
mov r0, #0
movlt r0, #1
cmp r3, r4
cmpeq r1, r2
mov r0, #0
moveq r0, #1
vadd.f32 s0, s4, s8
vadd.f64 d6, d8, d10
vsub.f32 s24, s28, s0
vsub.f64 d0, d2, d4
vmul.f32 s0, s4, s8
vmul.f64 d0, d2, d4
vdiv.f32 s0, s4, s8
vdiv.f64 d0, d2, d4
vabs.f32 s0, s4
vabs.f64 d0, d2
vneg.f32 s8, s12
vneg.f64 d4, d6
vsqrt.f32 s16, s20
vsqrt.f64 d8, d10
vmov.f64 d12, d14
vcmp.f32 s0, s4
vmrs APSR_nzcv, fpscr
vcmp.f64 d4, d6
vmrs APSR_nzcv, fpscr
vcmp.f64 d2, d4
vmrs APSR_nzcv, fpscr
vmov.f64 d0, d2
vmovhs.f64 d0, d4
vcmp.f32 s0, s8
vmrs APSR_nzcv, fpscr
vmovle.f32 s0, s8
vcmp.f32 s0, s8
vmrs APSR_nzcv, fpscr
vmovgt.f32 s8, s0
vcmp.f64 d2, d4
vmrs APSR_nzcv, fpscr
mov r0, #0
moveq r0, #1
vcmp.f32 s4, s8
vmrs APSR_nzcv, fpscr
mov r0, #0
movlo r0, #1
vcmp.f64 d0, d2
vmrs APSR_nzcv, fpscr
ble #4
vcvt.s32.f64 s28, d2
vmov r0, s28
vcvt.u32.f64 s28, d2
vmov r0, s28
vcvt.s32.f32 s28, s4
vmov r0, s28
vcvt.u32.f32 s28, s4
vmov r0, s28
vmov s0, r1
vcvt.f64.s32 d0, s0
vmov s0, r1
vcvt.f64.u32 d0, s0
vmov s0, r1
vcvt.f32.s32 s0, s0
vmov s0, r1
vcvt.f32.u32 s0, s0
sxtb r12, r1
vmov s0, r12
vcvt.f64.s32 d0, s0
vmov s0, r1
vcvt.f32.u32 s0, s0
vcvt.f64.f32 d0, s4
vcvt.f32.f64 s0, d2
sub r12, r2, r3
cmp r12, #4
bhs #24
cmp r9, #0
beq #12
ldrb r12, [r3], #1
strb r12, [r2], #1
subs r9, r9, #1
bne #-20
b #44
b #8
ldr r12, [r3], #4
str r12, [r2], #4
subs r9, r9, #4
cmp r9, #4
bhs #-24
cmp r9, #0
beq #12
ldrb r12, [r3], #1
strb r12, [r2], #1
subs r9, r9, #1
bne #-20
orr r12, r3, r3, lsl #8
orr r12, r12, r12, lsl #16
b #4
str r12, [r2], #4
subs r9, r9, #4
cmp r9, #4
bhs #-20
cmp r9, #0
beq #8
strb r3, [r2], #1
subs r9, r9, #1
bne #-16
dmb ish
ldrex r0, [r3]
ldrex r9, [r8]
strex r12, r2, [r3]
strex lr, r12, [r9]
umull r12, r0, r1, r2
umull r12, r9, r9, r8
ldr r0, [r1, r2, lsl #2]
str r9, [r8, r3]
ldrb r4, [r5, r6]
strb r4, [r5, r6]
ldrh r7, [r0, r1]
strh r7, [r0, r1]
