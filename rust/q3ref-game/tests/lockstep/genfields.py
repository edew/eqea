"""Generates rust/q3ref-game/tests/lockstep/fields.rs: the game's struct
types the lockstep test walks (copied from the bindgen header modules of
q3game, with cfg(missionpack) resolved for each game), their field lists
in declaration order, and a layout check list.

usage: genfields.py <rust dir> <out file>
"""
import re, sys

rust = sys.argv[1]
headers = [f"{rust}/q3bg/q_shared_h.rs", f"{rust}/q3bg/bg_public_h.rs",
           f"{rust}/q3game/src/game/g_public_h.rs", f"{rust}/q3game/src/game/g_local_h.rs"] + \
    [f"{rust}/q3game/src/game/{h}_h.rs" for h in
     ["botlib", "be_aas", "be_ai_goal", "be_ai_move", "be_ai_chat", "be_ai_weap", "ai_main"]]
want = ["gentity_s", "entityState_s", "entityShared_t", "trajectory_t", "gclient_s", "playerState_s",
        "usercmd_s", "clientPersistant_t", "clientSession_t", "playerTeamState_t", "level_locals_t",
        "sharedEntity_t", "trace_t", "cplane_s", "vmCvar_t", "qtime_s", "gitem_s",
        # the bots: their state (ai_main.h) and what the botlib calls pass
        "bot_state_s", "bot_settings_s", "bot_goal_s", "bot_activategoal_s", "bot_waypoint_s",
        "botlib_export_s", "aas_export_s", "ea_export_s", "ai_export_s", "botlib_import_s",
        "bot_entitystate_s", "bot_initmove_s", "bot_moveresult_s", "aas_entityinfo_s", "aas_areainfo_s",
        "bot_input_s", "bot_consolemessage_s", "bot_match_s", "bot_matchvariable_s", "weaponinfo_s",
        "projectileinfo_s", "pc_token_s", "aas_predictroute_s", "aas_clientmove_s", "aas_trace_s", "aas_altroutegoal_s",
        "bsp_trace_s", "bsp_surface_s"]
# pointers to these are normalised by hand in walk.rs; to the other structs
# here, by the data object they point into
special_pointees = ["gentity_s", "gclient_s", "gitem_s"]
consts = ["STAT_WEAPONS", "STAT_HEALTH", "WP_NUM_WEAPONS", "ET_EVENTS", "ET_MOVER", "ET_PLAYER",
          "EV_OBITUARY", "EV_ITEM_PICKUP", "EV_GLOBAL_ITEM_PICKUP", "EV_FIRE_WEAPON", "EV_PLAYER_TELEPORT_IN",
          "EV_JUMP_PAD", "EV_PAIN", "EV_ITEM_RESPAWN", "EV_MISSILE_HIT", "EV_GLOBAL_TEAM_SOUND", "EV_USE_ITEM1",
          "EV_TAUNT", "EV_TAUNT_PATROL"]


def cfg_ok(attr, mp):
    if attr == "#[cfg(missionpack)]":
        return mp
    if attr == "#[cfg(not(missionpack))]":
        return not mp
    raise Exception(attr)


def items(mp):
    """name -> source text of each top-level struct / type / const, cfg resolved"""
    out = {}
    for h in headers:
        lines = open(h).read().split("\n")
        i = 0
        pending_cfg = None
        while i < len(lines):
            l = lines[i]
            if l.startswith("#[cfg("):
                pending_cfg = l.strip()
                i += 1
                continue
            if l.startswith("extern \"C\"") or l.startswith("pub unsafe fn") or l.startswith("pub fn") or \
                    l.startswith("pub const fn") or l.startswith("impl") or l.startswith("#[inline"):
                # skip a block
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
            m = re.match(r"pub struct (\w+) \{", l)
            if m:
                body = [l]
                i += 1
                fcfg = None
                while lines[i] != "}":
                    s = lines[i].strip()
                    if s.startswith("#[cfg("):
                        fcfg = s
                    elif s.startswith("///"):
                        pass
                    else:
                        if fcfg is None or cfg_ok(fcfg, mp):
                            body.append(lines[i])
                        if s.endswith(","):
                            fcfg = None
                    i += 1
                body.append("}")
                if pending_cfg is None or cfg_ok(pending_cfg, mp):
                    out[m.group(1)] = "#[repr(C)]\n#[derive(Copy, Clone)]\n" + "\n".join(body)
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
    return out


def closure(its):
    need = list(want) + consts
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


out = ["// Generated by tests/lockstep/genfields.py from the header modules of q3game (q3bg/q_shared_h.rs,",
       "// q3bg/bg_public_h.rs, q3game/src/game/g_public_h.rs, g_local_h.rs) with",
       "// cfg(missionpack) resolved for each game, and from tests/layout_*.in: the",
       "// structs the lockstep test walks, their fields in declaration order, and",
       "// (name, offset) entries checked against the C's layout table. The test",
       "// does not link q3game itself (its C defines Com_Printf, as q3ref's shims do).",
       "// Regenerate if a header changes (from rust/: python3",
       "// q3ref-game/tests/lockstep/genfields.py . q3ref-game/tests/lockstep/fields.rs).", ""]
for mod, f, mp in [("base", "layout_base.in", False), ("mp", "layout_mp.in", True)]:
    its = items(mp)
    fields = {}
    for l in open(f"{rust}/q3ref-game/tests/{f}"):
        m = re.search(r'"O:([A-Za-z_0-9]+)\.([A-Za-z_0-9]+)"', l)
        if m:
            fields.setdefault(m.group(1), []).append(m.group(2))
    out.append(f"pub mod {mod} {{")
    out.append("    #![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]")
    out.append("    use std::ffi::*;")
    out.append("    use super::{Walk, Ctx};")
    out.append("    pub type vec_t = f32;")
    out.append("    pub type vec3_t = [vec_t; 3usize];")
    for n in closure(its):
        if n in ("vec_t", "vec3_t"):
            continue
        out.append("    " + its[n].replace("\n", "\n    "))
    for s in want:
        out.append(f"    walk_struct!({s}; {', '.join(fields[s])});")
        if s not in special_pointees:
            out.append(f"    impl super::Pointee for {s} {{ fn norm(p: usize, c: &mut Ctx) -> super::V {{ c.data_ptr(p) }} }}")
    out.append("    pub const LAYOUT: &[(&str, usize)] = &[")
    for s in want:
        out.append(f"        (\"S:{s}\", core::mem::size_of::<{s}>()),")
        for fl in fields[s]:
            out.append(f"        (\"O:{s}.{fl}\", core::mem::offset_of!({s}, {fl})),")
    out.append("    ];")
    out.append("}")
open(sys.argv[2], "w").write("\n".join(out) + "\n")
