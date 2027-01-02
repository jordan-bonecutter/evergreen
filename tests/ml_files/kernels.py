"""Writes tests/ml_kernels.evg from kernels.tpl: the weights as bytes, the taps of the
convolution, and what a recurrent layer must give, computed here in plain Python.

Run as `python3 -I tests/ml_files/kernels.py tests/ml_files/kernels.tpl tests/ml_kernels.evg`
and format the result.
"""
import struct, math, sys
def bl(vals): return "[" + ", ".join(str(b) for b in struct.pack("<%df"%len(vals), *vals)) + "]"
S,I,H,D=3,2,2,2
W=[((i*5)%9-4)/8 for i in range(D*3*H*I)]
R=[((i*7)%11-5)/8 for i in range(D*3*H*H)]
Bv=[((i*3)%7-3)/8 for i in range(D*6*H)]
H0=[0.25,-0.5,0.125,0.0]
X=[0.5,-1.0,1.5,0.25,-0.75,2.0]
sig=lambda v:1/(1+math.exp(-v))
def layer(D, new):
    Y=[0.0]*(S*D*H); last=[0.0]*(D*H)
    for d in range(D):
        w=W[d*3*H*I:(d+1)*3*H*I]; r=R[d*3*H*H:(d+1)*3*H*H]; b=Bv[d*6*H:(d+1)*6*H]
        h=H0[d*H:(d+1)*H]
        for step in range(S):
            t=step if d==0 else S-1-step
            x=X[t*I:(t+1)*I]
            gi=[b[g]+sum(w[g*I+j]*x[j] for j in range(I)) for g in range(3*H)]
            gh=[b[3*H+g]+sum(r[g*H+j]*h[j] for j in range(H)) for g in range(3*H)]
            z=[sig(gi[i]+gh[i]) for i in range(H)]
            rr=[sig(gi[H+i]+gh[H+i]) for i in range(H)]
            n=[new(gi[2*H+i]+rr[i]*gh[2*H+i]) for i in range(H)]
            h=[n[i]+z[i]*(h[i]-n[i]) for i in range(H)]
            for i in range(H): Y[(t*D+d)*H+i]=h[i]
        for i in range(H): last[d*H+i]=h[i]
    return Y,last
def lit(v):
    return f"{abs(v):.9f}"
def chk(name,i,v):
    return f"\tworst = worst.max(({name}.values[{i}] {'+' if v<0 else '-'} {lit(v)}).abs());\n"
def checks(D, new, y, last):
    Y,L=layer(D,new)
    return "".join(chk(y,i,v) for i,v in enumerate(Y))+"".join(chk(last,i,v) for i,v in enumerate(L))
taps=""
for tap in range(3):
    for across in range(3):
        add_d,take_d=(tap-1,0) if tap>=1 else (0,1)
        fr=1 if tap==0 else 0
        lr=min(2,(2-1+take_d-add_d)+1)
        add_a,take_a=(across-1,0) if across>=1 else (0,1)
        fc=1 if across==0 else 0
        lc=min(3,(3-1+take_a-add_a)+1)
        if fr<lr and fc<lc:
            taps+=f"\ttapped(1, 2, 3, 1, 1, 3, 3, {tap}, {across}, 1, {add_d}, {take_d}, {fr}, {lr}, 1, {add_a}, {take_a}, {fc}, {lc}, 2, 3)(&a, ones, &mut v);\n"
src=open(sys.argv[1]).read()
for k,v in {"@ONES9@":bl([1.0]*9),"@ONE23@":bl([1.0,2.0,3.0]),"@NONE3@":bl([0.0]*3),"@TINY@":bl([0.0]),"@ONE@":bl([1.0]),"@TWO@":bl([1.0,1.0,1.0,2.0,2.0,2.0]),"@W@":bl(W),"@R@":bl(R),"@B@":bl(Bv),"@H0@":bl(H0),"@CHECKS@":checks(2,math.tanh,"y","last"),"@PLAIN@":checks(1,lambda v:max(v,0.0),"plain","end"),"@W1@":bl(W[:3*H*I]),"@R1@":bl(R[:3*H*H]),"@B1@":bl(Bv[:6*H]),"@H1@":bl(H0[:H]),"@TAPS@":taps}.items():
    src=src.replace(k,v)
open(sys.argv[2],'w').write(src)
