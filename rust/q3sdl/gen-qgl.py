#!/usr/bin/env python3
"""Generates the port of code/unix/linux_qgl.c (as the x64 build compiles
it: USE_SDL, no __FX__) and the C reference's accessor file.

linux_qgl.c is 4182 lines of four tables: the qgl* function pointers the
renderer calls, the dll* pointers to the driver's functions, a log* wrapper
per function (prints the call to gl.log, then calls the dll* one), and the
assignments in QGL_Shutdown, QGL_Init and QGL_EnableLogging. This script
reads the C and writes each table entry in the C's order, so the Rust is
the C line for line; the few hand-written lines (function heads, the
logging set-up) are templates below, ported from the C by hand.

Writes:
  src/linux_qgl.rs                         the port
  ../q3ref-platform/src/linux_qgl_ref.c   linux_qgl.c with a table of its
                                           qgl/dll pointers for the tests

usage: python3 gen-qgl.py   (from rust/q3sdl)
"""
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
# The C: upstream/code/unix/linux_qgl.c with upstream-patches/platform/04
# applied, given as the argument: the copy rust/q3ref-platform builds, under
# its OUT_DIR, or code/unix/linux_qgl.c in what `cargo run -p q3headers --
# DIR --all` writes.
if len(sys.argv) < 2:
    sys.exit("usage: gen-qgl.py PATCHED_LINUX_QGL_C")
C = Path(sys.argv[1])

GL_TYPES = {
    "GLenum": "u32", "GLboolean": "u8", "GLbitfield": "u32", "GLbyte": "i8",
    "GLshort": "i16", "GLint": "i32", "GLsizei": "i32", "GLubyte": "u8",
    "GLushort": "u16", "GLuint": "u32", "GLfloat": "f32", "GLclampf": "f32",
    "GLdouble": "f64", "GLclampd": "f64", "GLvoid": "c_void",
}
BASE = dict(GL_TYPES, int="c_int", void="c_void")
# what a variadic argument of each type is promoted to
PROMOTE = {"GLfloat": "f64", "GLclampf": "f64", "GLbyte": "c_int", "GLubyte": "c_int",
           "GLshort": "c_int", "GLushort": "c_int", "GLboolean": "c_int"}
RUST_KEYWORDS = {"ref", "type", "in", "mod", "fn", "loop", "move", "box", "match", "use", "where", "self"}


class CType:
    def __init__(self, s):
        toks = re.findall(r"const|\*|\[\]|\w+", s)
        self.const_base = False
        self.base = None
        self.stars = 0
        for t in toks:
            if t == "const":
                if self.base is None:
                    self.const_base = True
            elif t in ("*", "[]"):
                self.stars += 1
            elif self.base is None:
                self.base = t
            else:
                raise ValueError(f"unexpected token {t!r} in {s!r}")
        if self.base not in BASE:
            raise ValueError(f"unknown type {self.base!r} in {s!r}")

    def rust(self):
        name = self.base if self.base in GL_TYPES else BASE[self.base]
        if self.base in ("void", "GLvoid") and self.stars:
            name = "GLvoid" if self.base == "GLvoid" else "c_void"
        t = name
        for i in range(self.stars):
            t = f"*{'const' if i == 0 and self.const_base else 'mut'} {t}"
        return t

    def is_void(self):
        return self.base == "void" and self.stars == 0


def parse_params(s):
    s = s.strip()
    if s in ("", "void"):
        return []
    out = []
    for p in s.split(","):
        p = p.strip()
        toks = re.findall(r"const|\*|\[\]|\w+", p)
        name = None
        words = [t for t in toks if t not in ("const", "*", "[]")]
        if len(words) >= 2 and words[-1] not in BASE:
            name = words[-1]
            # drop the name (the last occurrence), keep array brackets
            idx = p.rfind(name)
            p = p[:idx] + p[idx + len(name):]
        out.append((name, CType(p)))
    return out


DECL = re.compile(r"^(?P<static>static\s+)?(?P<ret>[\w\s\*]+?)\s*\(\s*APIENTRY\s*\*\s*(?P<name>\w+)\s*\)\s*\((?P<params>[^)]*)\)\s*;")
LOGHEAD = re.compile(r"^static\s+(?P<ret>[\w\s\*]+?)\s*APIENTRY\s+(?P<name>log\w+)\s*\((?P<params>[^)]*)\)\s*$")


def rname(n):
    return n + "_" if n in RUST_KEYWORDS else n


def fn_type(ret, params):
    args = ", ".join(t.rust() for _, t in params)
    r = "" if ret.is_void() else f" -> {ret.rust()}"
    return f"Option<unsafe extern \"C\" fn({args}){r}>"


def main():
    lines = C.read_text(encoding="latin-1").split("\n")

    # the USE_SDL view: drop `#ifndef USE_SDL` and `#if defined(__FX__)` blocks
    # and the #else branches of `#ifdef USE_SDL`
    view = []  # (lineno, text)
    stack = []  # True = keep
    for i, l in enumerate(lines, 1):
        s = l.strip()
        if s.startswith("#ifndef USE_SDL"):
            stack.append(False)
            continue
        if s.startswith("#ifdef USE_SDL"):
            stack.append(True)
            continue
        if s.startswith("#if defined(__FX__)"):
            stack.append(False)
            continue
        if s.startswith("#if ") or s.startswith("#ifdef") or s.startswith("#ifndef"):
            stack.append(True)
            continue
        if s.startswith("#else"):
            stack[-1] = not stack[-1]
            continue
        if s.startswith("#endif"):
            stack.pop()
            continue
        if all(stack):
            view.append((i, l))

    decls = []  # (name, ret, params, static)
    logs = []  # (name, ret, params, body statements)
    shutdown, init, init_zero, enable_log, enable_dll = [], [], [], [], []
    section = None
    i = 0
    while i < len(view):
        n, l = view[i]
        s = l.strip()
        m = DECL.match(s)
        if m and section is None:
            ret = CType(m.group("ret"))
            decls.append((m.group("name"), ret, parse_params(m.group("params")), bool(m.group("static"))))
            i += 1
            continue
        m = LOGHEAD.match(s)
        if m:
            body = []
            assert view[i + 1][1].strip() == "{", view[i + 1]
            j = i + 2
            while view[j][1].strip() != "}":
                body.append(view[j][1].strip())
                j += 1
            logs.append((m.group("name"), CType(m.group("ret")), parse_params(m.group("params")), body))
            i = j + 1
            continue
        if s.startswith("void QGL_Shutdown"):
            section = "shutdown"
        elif s.startswith("qboolean QGL_Init"):
            section = "init"
        elif s.startswith("void QGL_EnableLogging"):
            section = "enable_log"
        elif s == "else" and section == "enable_log":
            section = "enable_dll"
        elif s.startswith("void GLimp_LogNewFrame"):
            section = None
        a = re.match(r"^(qgl\w+)\s*=\s*(\w+)\s*;$", s)
        g = re.match(r"^(qgl\w+)\s*=\s*(dll\w+)\s*=\s*GPA\(\s*\"(\w+)\"\s*\)\s*;$", s)
        if section == "shutdown" and a and a.group(2) == "NULL":
            shutdown.append(a.group(1))
        elif section == "init" and g:
            init.append((g.group(1), g.group(2), g.group(3)))
        elif section == "init" and a and a.group(2) == "0":
            init_zero.append(a.group(1))
        elif section == "enable_log" and a:
            assert a.group(2).startswith("log"), s
            enable_log.append((a.group(1), a.group(2)))
        elif section == "enable_dll" and a:
            assert a.group(2).startswith("dll"), s
            enable_dll.append((a.group(1), a.group(2)))
        elif section and (a or g):
            raise SystemExit(f"line {n}: unexpected assignment in {section}: {s}")
        i += 1

    by_name = {d[0]: d for d in decls}
    qgl = [d for d in decls if d[0].startswith("qgl")]
    dll = [d for d in decls if d[0].startswith("dll")]
    print(f"{len(qgl)} qgl, {len(dll)} dll, {len(logs)} log, {len(shutdown)} shutdown, {len(init)} init, "
          f"{len(init_zero)} zeroed, {len(enable_log)} log on, {len(enable_dll)} log off", file=sys.stderr)

    o = []
    w = o.append
    w(HEADER)
    w("// the qgl* function pointers the renderer calls\n")
    for name, ret, params, static in qgl:
        w(f"#[no_mangle]\npub static mut {name}: {fn_type(ret, params)} = None;\n")
    w("\n// the driver's (q3vk's) functions; the C's are static but for these\n")
    w("// (dllAreTexturesResident, dllGenLists, ...), which it declares without `static`\n")
    for name, ret, params, static in dll:
        if not static:
            w("#[no_mangle]\n")
        w(f"pub static mut {name}: {fn_type(ret, params)} = None;\n")

    w("\n// the log* wrappers: print the call to gl.log, then make it\n")
    for name, ret, params, body in logs:
        ptypes = {pn: t for pn, t in params}
        args = ", ".join(f"{rname(pn)}: {t.rust()}" for pn, t in params)
        r = "" if ret.is_void() else f" -> {ret.rust()}"
        w(f"\nunsafe extern \"C\" fn {name}({args}){r} {{\n")
        for st in body:
            sig = re.match(r'^SIG\s*\(\s*"([^"]*)"\s*\)\s*;$', st)
            fp = re.match(r'^fprintf\(\s*glw_state\.log_fp,\s*"([^"]*)"\s*((?:,\s*[^,]+?\s*)*)\);$', st)
            call = re.match(r"^(return\s+)?(dll\w+)\(\s*(.*?)\s*\);$", st)
            if st == "":
                w("\n")
            elif sig:
                w(f"    fprintf(glw_state.log_fp, c\"{sig.group(1)}\\n\".as_ptr());\n")
            elif fp:
                fargs = [x.strip() for x in fp.group(2).split(",") if x.strip()]
                rargs = []
                for x in fargs:
                    ix = re.match(r"^(\w+)\[(\d+)\]$", x)
                    if ix:
                        t = ptypes[ix.group(1)]
                        expr = f"*{rname(ix.group(1))}.add({ix.group(2)})"
                    else:
                        t = ptypes[x]
                        expr = rname(x)
                    p = PROMOTE.get(t.base) if (t.stars == 0 or ix) else None
                    rargs.append(f"{expr} as {p}" if p else expr)
                extra = "".join(", " + a for a in rargs)
                w(f"    fprintf(glw_state.log_fp, c\"{fp.group(1)}\".as_ptr(){extra});\n")
            elif call:
                cargs = [x.strip() for x in call.group(3).split(",") if x.strip()]
                dparams = by_name[call.group(2)][2]
                assert len(dparams) == len(cargs), (name, st)
                conv = []
                for x, (_, dt) in zip(cargs, dparams):
                    # the C converts implicitly where the types differ
                    # (logColor4ub passes GLubyte to dllColor4b's GLbyte)
                    if ptypes[x].rust() != dt.rust():
                        conv.append(f"{rname(x)} as {dt.rust()}")
                    else:
                        conv.append(rname(x))
                cargs = ", ".join(conv)
                w(f"    {'' if call.group(1) else ''}({call.group(2)}.unwrap())({cargs}){'' if call.group(1) else ';'}\n")
            else:
                raise SystemExit(f"{name}: cannot port {st!r}")
        w("}\n")

    w(SHUTDOWN_HEAD)
    for q in shutdown:
        w(f"    {q} = None;\n")
    w("}\n")
    w(GPA_AND_INIT_HEAD)
    for q, d, gl in init:
        w(f"    {d} = transmute(GPA(c\"{gl}\".as_ptr())); {q} = {d};\n")
    w("\n")
    for q in init_zero:
        w(f"    {q} = None;\n")
    w("\n    qtrue\n}\n")
    w(ENABLE_HEAD)
    for q, l in enable_log:
        w(f"        {q} = Some({l});\n")
    w("    } else {\n")
    for q, d in enable_dll:
        w(f"        {q} = {d};\n")
    w("    }\n}\n")
    w(TAIL)

    # the table the tests compare: every qgl pointer, with its dll pointer
    w("\n/// Every qgl* pointer with its dll* one (NULL for the extensions, which\n")
    w("/// have none), in the C's order: the tests compare them with the C's.\n")
    w(f"pub const QGL_COUNT: usize = {len(qgl)};\n")
    w("pub unsafe fn qgl_table() -> [(&'static str, *const c_void, *const c_void); QGL_COUNT] {\n    [\n")
    for name, *_ in qgl:
        d = "dll" + name[3:]
        dv = f"transmute::<_, *const c_void>({d})" if d in by_name else "null()"
        w(f"        (\"{name}\", transmute::<_, *const c_void>({name}), {dv}),\n")
    w("    ]\n}\n")
    (HERE / "src/linux_qgl.rs").write_text("".join(o))

    # the C reference's accessor file
    c = [REF_HEAD]
    c.append("static const struct { const char *name; void **q; void **dll; } ref_qgl_tab[] = {\n")
    for name, *_ in qgl:
        d = "dll" + name[3:]
        dv = f"(void **)&{d}" if d in by_name else "NULL"
        c.append(f"\t{{ \"{name}\", (void **)&{name}, {dv} }},\n")
    c.append("};\n\n")
    c.append(REF_TAIL)
    (HERE / "../q3ref-platform/src/linux_qgl_ref.c").write_text("".join(c))


HEADER = '''\
//! linux_qgl.c: the qgl* function pointers the renderer calls, bound by
//! QGL_Init to the GL functions of the Vulkan backend (rust/q3vk, through
//! `qvk_get_proc_address`, the C's `GPA` under USE_SDL), and the GL call
//! log (r_logFile: QGL_EnableLogging points them at log* wrappers).
//!
//! GENERATED by gen-qgl.py from code/unix/linux_qgl.c, in the C's order:
//! the declarations, the log* wrappers and the QGL_Shutdown, QGL_Init and
//! QGL_EnableLogging assignments are the C's tables, entry for entry; the
//! function heads and the logging set-up are ported by hand (in gen-qgl.py).
//! Built as quake3 builds the C: USE_SDL (no GLX, no dlopen), no __FX__.
//!
//! Found in the C (undefined behaviour, stopped here): a log* wrapper calls
//! its dll* pointer unchecked, and QGL_Init leaves NULL the functions q3vk
//! does not implement; calling one is a NULL call in the C, a panic (abort)
//! here.
#![allow(clippy::all, unused_unsafe)]

use std::ffi::{c_char, c_int, c_void};
use std::mem::transmute;
use std::ptr::null;

use crate::engine::*;
use crate::sdl_glimp::glw_state;

pub type GLenum = u32;
pub type GLboolean = u8;
pub type GLbitfield = u32;
pub type GLbyte = i8;
pub type GLshort = i16;
pub type GLint = i32;
pub type GLsizei = i32;
pub type GLubyte = u8;
pub type GLushort = u16;
pub type GLuint = u32;
pub type GLfloat = f32;
pub type GLclampf = f32;
pub type GLdouble = f64;
pub type GLclampd = f64;
pub type GLvoid = c_void;

extern "C" {
    fn fprintf(stream: *mut libc::FILE, format: *const c_char, ...) -> c_int;
    fn asctime(tm: *const libc::tm) -> *mut c_char;
}

'''

SHUTDOWN_HEAD = '''
/// QGL_Shutdown
///
/// Unloads the specified DLL then nulls out all the proc pointers.
#[no_mangle]
pub unsafe extern "C" fn QGL_Shutdown() {
    if !glw_state.OpenGLLib.is_null() {
        // nothing to unload: q3vk is in the executable
        glw_state.OpenGLLib = std::ptr::null_mut();
    }

    glw_state.OpenGLLib = std::ptr::null_mut();

'''

GPA_AND_INIT_HEAD = '''
/// the Vulkan backend resolves the GL names it implements
#[allow(non_snake_case)]
unsafe fn GPA(a: *const c_char) -> *const c_void {
    qvk_get_proc_address(a)
}

#[no_mangle]
pub unsafe extern "C" fn qwglGetProcAddress(symbol: *mut c_char) -> *mut c_void {
    if !glw_state.OpenGLLib.is_null() {
        return GPA(symbol) as *mut c_void;
    }
    std::ptr::null_mut()
}

/// QGL_Init
///
/// This is responsible for binding our qgl function pointers to
/// the appropriate GL stuff.  In Windows this means doing a
/// LoadLibrary and a bunch of calls to GetProcAddress.  On other
/// operating systems we need to do the right thing, whatever that
/// might be.
#[no_mangle]
pub unsafe extern "C" fn QGL_Init(dllname: *const c_char) -> c_int {
    // only the Vulkan backend (rust/q3vk), whose GL functions are in the
    // executable; the device comes later, with the window
    if Q_stricmp(dllname, QVK_DRIVER_NAME.as_ptr()) != 0 {
        (ri.Printf.unwrap())(PRINT_ALL, c"QGL_Init: no OpenGL in this build, only %s\\n".as_ptr(), QVK_DRIVER_NAME.as_ptr());
        return qfalse;
    }
    glw_state.OpenGLLib = 1 as *mut c_void;

'''

ENABLE_HEAD = '''
static mut isEnabled: c_int = 0; // init

#[no_mangle]
pub unsafe extern "C" fn QGL_EnableLogging(mut enable: c_int) {
    // bk001205 - fixed for new countdown

    // return if we're already active
    if isEnabled != 0 && enable != 0 {
        // decrement log counter and stop if it has reached 0
        (ri.Cvar_Set.unwrap())(c"r_logFile".as_ptr(), va(c"%d".as_ptr(), (*r_logFile).integer.wrapping_sub(1)));
        if (*r_logFile).integer != 0 {
            return;
        }
        enable = qfalse;
    }

    // return if we're already disabled
    if enable == 0 && isEnabled == 0 {
        return;
    }

    isEnabled = enable;

    // bk001205 - old code starts here
    if enable != 0 {
        if glw_state.log_fp.is_null() {
            let newtime: *mut libc::tm;
            let mut aclock: libc::time_t = 0;
            let mut buffer = [0 as c_char; 1024];
            let basedir: *mut cvar_t;

            libc::time(&mut aclock);
            newtime = libc::localtime(&aclock);

            asctime(newtime);

            basedir = (ri.Cvar_Get.unwrap())(c"fs_basepath".as_ptr(), c"".as_ptr(), 0); // FIXME: userdir?
            c_assert(!basedir.is_null(), "basedir");
            Com_sprintf(buffer.as_mut_ptr(), 1024, c"%s/gl.log".as_ptr(), (*basedir).string);
            glw_state.log_fp = libc::fopen(buffer.as_ptr(), c"wt".as_ptr());
            c_assert(!glw_state.log_fp.is_null(), "glw_state.log_fp");
            (ri.Printf.unwrap())(
                PRINT_ALL,
                c"QGL_EnableLogging(%d): writing %s\\n".as_ptr(),
                (*r_logFile).integer,
                buffer.as_ptr(),
            );

            fprintf(glw_state.log_fp, c"%s\\n".as_ptr(), asctime(newtime));
        }

'''

TAIL = '''
#[no_mangle]
pub unsafe extern "C" fn GLimp_LogNewFrame() {
    fprintf(glw_state.log_fp, c"*** R_BeginFrame ***\\n".as_ptr());
}
'''

REF_HEAD = '''/* linux_qgl.c, with a table of its qgl and dll pointers for the tests.
   GENERATED by rust/q3sdl/gen-qgl.py. */
#include "unix/linux_qgl.c"

'''

REF_TAIL = '''int ref_qgl_count( void ) {
	return sizeof( ref_qgl_tab ) / sizeof( ref_qgl_tab[0] );
}

const char *ref_qgl_name( int i ) {
	return ref_qgl_tab[i].name;
}

void *ref_qgl_q( int i ) {
	return *ref_qgl_tab[i].q;
}

void *ref_qgl_dll( int i ) {
	return ref_qgl_tab[i].dll ? *ref_qgl_tab[i].dll : NULL;
}
'''

if __name__ == "__main__":
    main()
