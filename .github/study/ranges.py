"""Add Windows x64 exception-directory ranges as discovery seeds, including stripped modules."""
import mmap,struct
def windows_ranges(file):
    with file.open('rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as m:
        def h(p):return struct.unpack_from('<H',m,p)[0]
        def u(p):return struct.unpack_from('<I',m,p)[0]
        p=u(60)
        if m[p:p+4]!=b'PE\0\0':raise ValueError('Bad PE')
        if h(p+4)!=0x8664:return []
        start=p+24+h(p+20)
        sections=[(u(q+12),u(q+16),u(q+20),u(q+36)) for q in range(start,start+40*h(p+6),40)]
        ptr=p+24+112+3*8
        va,n=u(ptr),u(ptr+4)
        if not n:return []
        off=next(raw+va-base for base,size,raw,flags in sections if base<=va and va+n<=base+size)
        code=[(base,base+size) for base,size,raw,flags in sections if flags&0x20000000]
        return sorted({(a,b) for a,b,_ in struct.iter_unpack('<III',m[off:off+n//12*12])
                       if any(lo<=a<b<=hi for lo,hi in code)})
