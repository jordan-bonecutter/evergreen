mov x0, x27
mov x1, #0
mov x2, #1
mov x3, #65535
mov x4, #65536
mov x5, #22136
movk x5, #4660, lsl #16
mov x6, #-1
mov x7, #-100
mov x9, #65535
movk x9, #65535, lsl #16
mov x10, #-9223372036854775808
mov x11, #57072
movk x11, #39612, lsl #16
movk x11, #22136, lsl #32
movk x11, #4660, lsl #48
mov x12, #-281470681743361
mov x13, #-65536
add x0, x1, #0
add x0, x1, #5
add x2, x3, #4095
add x4, x5, #1, lsl #12
add x6, x7, #1, lsl #12
add x6, x6, #1
add x9, x10, #4095, lsl #12
add x9, x9, #4095
mov x16, #16777216
add x11, x12, x16, uxtx
sub x13, x14, #16
sub x15, x19, #1, lsl #12
sub x15, x15, #1
mov x16, #17767
movk x16, #291, lsl #16
sub x20, x21, x16, uxtx
mov x29, sp
mov sp, x29
sub sp, sp, #1, lsl #12
sub sp, sp, #32
mov x16, #16
movk x16, #256, lsl #16
sub sp, sp, x16
and x0, x1, #0xff
and x2, x3, #0xffff
and x4, x5, #0xffffffff
orr x6, x7, #0x1
eor x9, x10, #0x5555555555555555
and x11, x12, #0xfffffffffffffffe
mov x13, #72340172838076673
and x14, x15, #0x7fffffffffffffff
orr x19, x20, #0xf000000000000000
eor x21, x22, #0x8000000000000001
and x23, x24, #0xff00ff00ff00ff
and x25, x26, #0xffff00000000
orr x27, x0, #0x100
uxtb w0, w1
uxth w2, w3
mov w4, w4
mov x5, x6
sxtb x7, w9
sxth x10, w11
sxtw x12, w13
mov x14, x15
ldrb w0, [x1]
ldrb w2, [x3, #4095]
ldrh w4, [x5, #2]
ldr w6, [x7, #4]
ldr x9, [x10, #32760]
add x16, x12, #8, lsl #12
ldr x11, [x16]
ldur x13, [x29, #-8]
ldur x14, [x29, #-256]
sub x16, x29, #257
ldr x15, [x16]
ldur x19, [x20, #1]
sub x16, x29, #18, lsl #12
sub x16, x16, #837
ldr w21, [x16]
strb w0, [x1]
strh w2, [x3, #6]
str w4, [x5, #8]
str x6, [sp, #16]
stur xzr, [x29, #-24]
sub x16, x29, #1, lsl #12
strh w7, [x16]
ldr s0, [x1, #4]
ldr d1, [x2, #8]
ldr q2, [x3, #16]
ldur q29, [x29, #-16]
str s3, [x4]
str d4, [x5, #32]
stur q5, [x29, #-32]
sub x16, x29, #512
str q6, [x16]
stur q7, [x6, #8]
ldrb w0, [x1, x2]
ldrh w3, [x4, x5, lsl #1]
ldr w6, [x7, x9, lsl #2]
ldr x10, [x11, x12, lsl #3]
ldr x13, [x14, x15]
ldr q20, [x2, x14]
ldr q21, [x12, x15, lsl #4]
ldr s1, [x3, x4, lsl #2]
ldr d2, [x5, x6]
strb w0, [x1, x2]
str x10, [x11, x12, lsl #3]
str s3, [x13, x15, lsl #2]
str q22, [x19, x20]
b.eq #4
b.ne #12
b.lo #-4
b.gt #1048572
b.le #-1048576
cbz x0, #20
cbnz x27, #-12
bl #4
bl #0
bl #1004
b #4
b #-396
adr x0, #0
add x0, x0, #0, lsl #12
adr x1, #1
add x1, x1, #1, lsl #12
adr x2, #-1
sub x2, x2, #1, lsl #12
adr x3, #4095
add x3, x3, #4095, lsl #12
adr x4, #-4095
sub x4, x4, #4095, lsl #12
adr x5, #108
add x5, x5, #0, lsl #12
adr x16, #212
add x16, x16, #0, lsl #12
ldr d6, [x16]
adr x16, #312
add x16, x16, #0, lsl #12
ldr q7, [x16]
cmp x0, x1
cmp w2, w3
sxth x16, w4
cmp w16, w5, sxth
sxtb x16, w6
cmp w16, w7, sxtb
cmp x9, #0
cmp x10, #4095
cmn x11, #1
cmn x12, #4095
cset x0, eq
cset x1, ne
cset x2, hs
cset x3, lo
cset x4, mi
cset x5, hi
cset x6, ls
cset x7, ge
cset x9, lt
cset x10, gt
cset x11, le
csel x12, x13, x14, ne
mov x8, #64
svc #0
mov x8, #278
svc #0
mov x0, #42
movi v1.2d, #0000000000000000
mov x16, #4607182418800017408
fmov d2, x16
uxtb w3, w4
mov v5.16b, v6.16b
fmov x9, d10
fmov w11, s12
fmov d13, x14
fmov s15, w19
ldur x0, [x29, #-8]
ldrb w1, [x29, #16]
stur w2, [x29, #-12]
stur q3, [x29, #-48]
sub x4, x29, #64
add x5, x29, #16
ldr x6, [x7, #24]
strb w9, [x10, #3]
str xzr, [x11, #8]
mov x17, #77
str w17, [x12, #4]
mov x17, #4660
sturh w17, [x29, #-16]
mov x0, x1
add x3, x4, #24
add x5, x6, x7
add x9, x10, x11, lsl #1
add x12, x13, x14, lsl #2
add x15, x19, x20, lsl #3
mov x16, #24
madd x21, x23, x16, x22
stp x29, x30, [sp, #-16]!
mov x29, sp
mov sp, sp
stp x29, x30, [sp, #-16]!
mov x29, sp
sub sp, sp, #32
stp x29, x30, [sp, #-16]!
mov x29, sp
sub sp, sp, #1, lsl #12
sub sp, sp, #32
stp x29, x30, [sp, #-16]!
mov x29, sp
mov x16, #16
movk x16, #256, lsl #16
sub sp, sp, x16
mov sp, x29
ldp x29, x30, [sp], #16
ret
cmp x2, #0
csel x0, x1, x0, ne
cbz x3, #44
cbnz x4, #-36
ldrb w16, [x5, #8]
cbz x16, #16
ldr x16, [x6, #16]
cbnz x16, #-8
adr x28, #0
sub x28, x28, #17, lsl #12
mov x16, sp
str x16, [x28, #1024]
sub sp, sp, #16
str xzr, [sp]
bl #76
ldr x0, [sp]
mov x8, #94
svc #0
add x0, x1, x2
sub x3, x4, x5
and x6, x7, x9
orr x10, x11, x12
eor x13, x14, x15
add x0, x1, #1
sub x2, x3, #1
add x4, x5, #1, lsl #12
add x4, x4, #1
sub x9, x10, #1
add x11, x12, #1
add x13, x14, #0
and x15, x19, #0xff
orr x20, x21, #0x3
eor x22, x23, #0xffffffff
mul x0, x1, x2
umulh x3, x4, x5
cbnz x9, #8
brk #0
udiv x6, x7, x9
cbnz x12, #8
brk #0
udiv x16, x11, x12
msub x10, x16, x12, x11
cbnz x15, #8
brk #0
mov x16, x14
mov x17, x15
sdiv x13, x16, x17
cbnz x21, #8
brk #0
sxtw x16, w20
sxtw x17, w21
sdiv x19, x16, x17
msub x19, x19, x17, x16
cbnz x24, #8
brk #0
sxth x16, w23
sxth x17, w24
sdiv x22, x16, x17
cbnz x26, #8
brk #0
sxtb x16, w25
sxtb x17, w26
sdiv x25, x16, x17
msub x25, x25, x17, x16
lsl x0, x1, x2
lsl w3, w4, w5
lsr x6, x7, x9
lsr w10, w11, w12
mov x16, x14
asr x13, x16, x15
sxtb x16, w20
asr w19, w16, w21
lsr x0, x1, #0
lsl x2, x3, #1
lsl x4, x5, #63
lsl w6, w7, #31
lsl w9, w10, #1
lsr x13, x14, #63
lsr w15, w19, #3
lsr w20, w21, #0
mov x16, x23
asr x22, x16, #7
sxth x16, w25
asr w24, w16, #15
sxtw x16, w27
asr w26, w16, #8
mvn x0, x1
neg x2, x3
eor x4, x5, #0x1
cbnz x6, #24
mov x7, x9
sxtb x11, w12
sxtw x13, w14
cmp x1, x2
cset x0, lo
cmp w4, w5
cset x3, lt
sxth x16, w7
cmp w16, w9, sxth
cset x6, gt
sxtb x16, w11
cmp w16, w12, sxtb
cset x10, le
cmp x14, #9
cset x13, hi
cmn x19, #2
cset x15, lt
cmp x0, x1
b.ne #28
sxtb x16, w2
cmp w16, w3, sxtb
b.ge #-20
cmp x4, x5
b.lo #4
cbnz x6, #32
cbz x7, #-24
cmp x9, #7
b.hs #36
cmp x10, #0
b.lt #40
rbit x0, x1
clz x0, x0
orr x16, x3, #0x100
rbit x2, x16
clz x2, x2
orr x16, x5, #0x10000
rbit x4, x16
clz x4, x4
orr x16, x7, #0x100000000
rbit x6, x16
clz x6, x6
clz x9, x10
clz x11, x12
sub x11, x11, #56
clz x13, x14
sub x13, x13, #32
fadd d0, d1, d2
fsub s3, s4, s5
fmul d6, d7, d8
fdiv s9, s10, s11
fsqrt d12, d13
fsqrt s14, s15
fneg d16, d17
fabs s18, s19
fcmp d21, d22
fcsel d20, d21, d22, mi
fcmp s24, s25
fcsel s23, s24, s25, gt
fcmp d1, d2
cset x0, eq
fcmp s4, s5
cset x3, ne
fcmp d7, d8
cset x6, mi
fcmp d10, d11
cset x9, ls
fcmp d13, d14
cset x12, gt
fcmp d16, d17
cset x15, ge
fcmp d0, d1
b.ne #12
fcmp d2, d3
b.eq #12
fcmp s4, s5
b.pl #-4
fcmp d6, d7
b.hi #12
fcmp d8, d9
b.le #12
fcmp d10, d11
b.lt #12
fcvtzs x0, d1
fcvtzs x2, s3
mov x16, x5
scvtf d4, x16
sxtw x16, w7
scvtf s6, x16
sxtb x16, w9
scvtf d8, x16
ucvtf d10, x11
ucvtf s12, x13
fcvt s14, d15
fcvt d16, s17
add v0.16b, v1.16b, v2.16b
add v3.8h, v4.8h, v5.8h
add v6.4s, v7.4s, v8.4s
add v9.2d, v10.2d, v11.2d
sub v12.16b, v13.16b, v14.16b
sub v15.2d, v16.2d, v17.2d
and v18.16b, v19.16b, v20.16b
orr v21.16b, v22.16b, v23.16b
eor v24.16b, v25.16b, v26.16b
mul v27.8h, v28.8h, v29.8h
dup v0.16b, w1
dup v2.8h, w3
dup v4.4s, w5
dup v6.2d, x7
fmov d8, x9
mov v8.d[1], x10
fmov x11, d12
mov x13, v14.d[1]
mov v15.16b, v16.16b
uaddlp v30.8h, v1.16b
uaddlp v30.4s, v30.8h
uaddlp v0.2d, v30.4s
ushll v2.8h, v3.8b, #0
ushll2 v4.8h, v5.16b, #0
smull v30.4s, v7.4h, v8.4h
smull2 v31.4s, v7.8h, v8.8h
addp v6.4s, v30.4s, v31.4s
cmeq v30.16b, v10.16b, v11.16b
ushr v30.16b, v30.16b, #7
usra v30.8h, v30.8h, #7
usra v30.4s, v30.4s, #14
usra v30.2d, v30.2d, #28
umov w9, v30.b[0]
umov w16, v30.b[8]
orr x9, x9, x16, lsl #8
smull v30.4s, v13.4h, v14.4h
smull2 v31.4s, v13.8h, v14.8h
shrn v12.4h, v30.4s, #16
shrn2 v12.8h, v31.4s, #16
umull v30.4s, v16.4h, v17.4h
umull2 v31.4s, v16.8h, v17.8h
shrn v15.4h, v30.4s, #16
shrn2 v15.8h, v31.4s, #16
sqxtn v30.4h, v1.4s
sqxtn2 v30.8h, v2.4s
mov v0.16b, v30.16b
sqxtn v30.8b, v4.8h
sqxtn2 v30.16b, v5.8h
mov v3.16b, v30.16b
sqxtun v30.8b, v7.8h
sqxtun2 v30.16b, v8.8h
mov v6.16b, v30.16b
zip1 v9.16b, v10.16b, v11.16b
zip2 v12.16b, v13.16b, v14.16b
zip1 v15.8h, v16.8h, v17.8h
zip2 v18.4s, v19.4s, v20.4s
zip1 v21.2d, v22.2d, v23.2d
zip2 v24.2d, v25.2d, v26.2d
mov x17, #16
cmp x2, x17
csel x16, x2, x17, lo
neg x16, x16
dup v31.8h, w16
sshl v0.8h, v1.8h, v31.8h
mov x17, #32
cmp x5, x17
csel x16, x5, x17, lo
dup v31.4s, w16
ushl v3.4s, v4.4s, v31.4s
mov x17, #16
cmp x9, x17
csel x16, x9, x17, lo
neg x16, x16
dup v31.8h, w16
ushl v6.8h, v7.8h, v31.8h
sshr v0.8h, v1.8h, #3
sshr v2.4s, v3.4s, #31
shl v4.8h, v5.8h, #0
shl v6.4s, v7.4s, #31
ushr v8.8h, v9.8h, #15
ushr v10.4s, v11.4s, #1
fadd v0.4s, v1.4s, v2.4s
fsub v3.4s, v4.4s, v5.4s
fmul v6.4s, v7.4s, v8.4s
fdiv v9.4s, v10.4s, v11.4s
fmin v12.4s, v13.4s, v14.4s
fmax v15.4s, v16.4s, v17.4s
dup v18.4s, v19.s[0]
fmla v20.4s, v21.4s, v22.4s
mov v23.16b, v24.16b
fmla v23.4s, v25.4s, v26.4s
mov v30.16b, v28.16b
fmla v30.4s, v27.4s, v29.4s
mov v27.16b, v30.16b
mov v30.16b, v1.16b
fmla v30.4s, v2.4s, v0.4s
mov v0.16b, v30.16b
ext v30.16b, v4.16b, v4.16b, #8
fadd v30.4s, v30.4s, v4.4s
faddp s3, v30.2s
sub x16, x2, x3
cmp x16, #8
b.lo #28
b #16
ldr x16, [x3], #8
str x16, [x2], #8
sub x4, x4, #8
cmp x4, #8
b.hs #-16
cbz x4, #20
ldrb w16, [x3], #1
strb w16, [x2], #1
subs x4, x4, #1
b.ne #-12
mov x16, #72340172838076673
mul x16, x3, x16
b #12
str x16, [x2], #8
sub x4, x4, #8
cmp x4, #8
b.hs #-12
cbz x4, #16
strb w3, [x2], #1
subs x4, x4, #1
b.ne #-8
