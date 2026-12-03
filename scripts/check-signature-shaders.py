"""Compile the exact production shaders using the installed Windows D3D compiler."""
import ctypes as c
from pathlib import Path

root = Path(__file__).resolve().parent.parent
out = root / '.local/shaders'
out.mkdir(parents=True, exist_ok=True)
dll = c.WinDLL('d3dcompiler_47.dll')
compile_shader = dll.D3DCompile
compile_shader.argtypes = [c.c_void_p, c.c_size_t, c.c_char_p, c.c_void_p, c.c_void_p, c.c_char_p, c.c_char_p, c.c_uint, c.c_uint, c.POINTER(c.c_void_p), c.POINTER(c.c_void_p)]
compile_shader.restype = c.c_long

def method(blob, index, restype):
    vtable = c.cast(blob, c.POINTER(c.POINTER(c.c_void_p))).contents
    return c.WINFUNCTYPE(restype, c.c_void_p)(vtable[index])

for file, entry, target, name in [('color.hlsl', b'vertex', b'vs_5_0', 'color-vertex.cso'), ('color.hlsl', b'pixel', b'ps_5_0', 'color-pixel.cso'), ('text.hlsl', b'pixel', b'ps_5_0', 'text-pixel.cso')]:
    source = (root / 'crates/platform-windows/src/capture' / file).read_bytes()
    code, errors = c.c_void_p(), c.c_void_p()
    result = compile_shader(source, len(source), None, None, None, entry, target, (1 << 15) | (1 << 18), 0, c.byref(code), c.byref(errors))
    if errors:
        print(c.string_at(method(errors, 3, c.c_void_p)(errors), method(errors, 4, c.c_size_t)(errors)).decode(errors='replace'))
        method(errors, 2, c.c_ulong)(errors)
    if result < 0:
        raise RuntimeError(f'{file}: HRESULT {result & 0xffffffff:x}')
    (out / name).write_bytes(c.string_at(method(code, 3, c.c_void_p)(code), method(code, 4, c.c_size_t)(code)))
    method(code, 2, c.c_ulong)(code)
    print(f'{name}: compiled successfully')
