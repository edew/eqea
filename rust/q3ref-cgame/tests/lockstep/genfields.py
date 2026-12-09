"""Generates rust/q3ref-cgame/tests/lockstep/fields.rs: the cgame's struct
types the lockstep test walks (copied from the bindgen header modules of
q3types, q3cgame, q3uishared and q3bg, with cfg(missionpack) resolved for each game), walk
implementations listing every field in declaration order, and a layout
check list for the structs of the cgame headers (against the C's table).

usage (from rust/): python3 q3ref-cgame/tests/lockstep/genfields.py . q3ref-cgame/tests/lockstep/fields.rs
"""
import re, sys

rust = sys.argv[1]
headers = [f"{rust}/q3types/src/q_shared_h.rs", f"{rust}/q3bg/bg_public_h.rs",
           f"{rust}/q3types/src/tr_types_h.rs", f"{rust}/q3types/src/cg_public_h.rs",
           f"{rust}/q3uishared/ui_shared_h.rs", f"{rust}/q3cgame/src/cgame/cg_local_h.rs"]
want = ["cg_t", "cgs_t", "centity_s", "weaponInfo_s", "itemInfo_t", "markPoly_s", "localEntity_s",
        "snapshot_t", "refEntity_t", "refdef_t", "polyVert_t", "glconfig_t", "vmCvar_t", "usercmd_s",
        "trace_t", "orientation_t", "fontInfo_t", "markFragment_t", "pmove_t", "gameState_t", "qtime_s",
        "pc_token_s"]
want_mp = ["displayContextDef_t", "menuDef_t", "itemDef_t"]


def cfg_ok(attr, mp):
    if attr == "#[cfg(missionpack)]":
        return mp
    if attr == "#[cfg(not(missionpack))]":
        return not mp
    raise Exception(attr)


def items(mp):
    """name -> source text of each top-level struct / type / const, cfg resolved"""
    out = {}
    fields = {}
    for h in headers:
        # q3types spells the C types out (::core::ffi::c_int)
        lines = open(h).read().replace("::core::ffi::", "").split("\n")
        i = 0
        pending_cfg = None
        while i < len(lines):
            l = lines[i]
            if l.startswith("#[cfg("):
                pending_cfg = l.strip()
                i += 1
                continue
            if l.startswith("unsafe extern \"C\"") or l.startswith("extern \"C\"") or l.startswith("pub unsafe fn") \
                    or l.startswith("pub fn") or l.startswith("pub const fn") or l.startswith("impl") \
                    or l.startswith("#[inline") or l.startswith("pub unsafe extern \"C\" fn"):
                depth = 0
                started = False
                while i < len(lines):
                    depth += lines[i].count("{") - lines[i].count("}")
                    if "{" in lines[i]:
                        started = True
                    i += 1
                    if started and depth == 0:
                        break
                    if not started and lines[i - 1].rstrip().endswith(";"):
                        break
                pending_cfg = None
                continue
            m = re.match(r"pub (struct|union) (\w+) \{", l)
            if m:
                body = [l]
                names = []
                i += 1
                fcfg = None
                cur = []
                while lines[i] != "}":
                    s = lines[i].strip()
                    if s.startswith("#[cfg("):
                        fcfg = s
                    elif s.startswith("///"):
                        pass
                    else:
                        cur.append(lines[i])
                        txt = "".join(cur).replace("->", "")
                        depth = sum(txt.count(c) for c in "(<[") - sum(txt.count(c) for c in ")>]")
                        if s.endswith(",") and depth == 0:
                            if fcfg is None or cfg_ok(fcfg, mp):
                                body.extend(cur)
                                fm = re.match(r"\s*pub (\w+):", cur[0])
                                names.append(fm.group(1))
                            cur = []
                            fcfg = None
                    i += 1
                body.append("}")
                if pending_cfg is None or cfg_ok(pending_cfg, mp):
                    out[m.group(2)] = "#[repr(C)]\n#[derive(Copy, Clone)]\n" + "\n".join(body)
                    fields[m.group(2)] = (m.group(1), names)
                pending_cfg = None
                i += 1
                continue
            m = re.match(r"pub (type|const) (\w+)", l)
            if m:
                text = [l]
                while not lines[i].rstrip().endswith(";"):
                    i += 1
                    text.append(lines[i])
                if pending_cfg is None or cfg_ok(pending_cfg, mp):
                    out[m.group(2)] = "\n".join(text)
                pending_cfg = None
                i += 1
                continue
            if not l.startswith("#[") and not l.startswith("///"):
                pending_cfg = None
            i += 1
    return out, fields


def closure(its, wanted):
    need = list(wanted)
    done = []
    while need:
        n = need.pop()
        if n in done or n not in its:
            continue
        done.append(n)
        for w in re.findall(r"\b[A-Za-z_]\w*\b", its[n]):
            if w in its and w not in done and w != n:
                need.append(w)
    return [n for n in its if n in done]


out = ["// Generated by tests/lockstep/genfields.py from the header modules of q3types, q3cgame and q3bg",
       "// with cfg(missionpack) resolved for each game, and from tests/layout_*.in: the",
       "// structs the lockstep test walks, their fields in declaration order, and",
       "// (name, offset) entries checked against the C's layout table. The test",
       "// does not link q3cgame itself (its C defines Com_Printf, as q3ref's shims do).",
       "// Regenerate if a header changes (from rust/: python3",
       "// q3ref-cgame/tests/lockstep/genfields.py . q3ref-cgame/tests/lockstep/fields.rs).", ""]
for mod, f, mp in [("base", "layout_base.in", False), ("mp", "layout_mp.in", True)]:
    its, fields = items(mp)
    cl = closure(its, want + (want_mp if mp else []))
    layout = {}
    for l in open(f"{rust}/q3ref-cgame/tests/{f}"):
        m = re.search(r'"O:([A-Za-z_0-9]+)\.([A-Za-z_0-9]+)"', l)
        if m:
            layout.setdefault(m.group(1), []).append(m.group(2))
    out.append(f"pub mod {mod} {{")
    out.append("    #![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, unused_imports)]")
    out.append("    use std::ffi::*;")
    out.append("    use super::{Walk, Ctx, Pointee, V};")
    out.append("    pub type vec_t = f32;")
    out.append("    pub type vec3_t = [vec_t; 3usize];")
    for n in cl:
        if n in ("vec_t", "vec3_t"):
            continue
        out.append("    " + its[n].replace("\n", "\n    "))
    structs = [n for n in cl if n in fields]
    for s in structs:
        kind, names = fields[s]
        if kind == "union":
            out.append(f"    impl Walk for {s} {{ unsafe fn walk(p: *const Self, c: &mut Ctx) {{ super::walk_words(p as *const u8, std::mem::size_of::<Self>(), c) }} }}")
        else:
            out.append(f"    walk_struct!({s}; {', '.join(names)});")
        out.append(f"    impl Pointee for {s} {{ fn norm(p: usize, c: &mut Ctx) -> V {{ c.data_ptr(p) }} }}")
    out.append("    pub const LAYOUT: &[(&str, usize)] = &[")
    for s in structs:
        if s not in layout:
            continue
        assert layout[s] == fields[s][1], (s, layout[s], fields[s][1])
        out.append(f"        (\"S:{s}\", core::mem::size_of::<{s}>()),")
        for fl in fields[s][1]:
            out.append(f"        (\"O:{s}.{fl}\", core::mem::offset_of!({s}, {fl})),")
    out.append("    ];")
    out.append("}")
open(sys.argv[2], "w").write("\n".join(out) + "\n")
