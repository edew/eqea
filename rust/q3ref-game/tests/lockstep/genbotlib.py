"""Generates rust/q3ref-game/tests/lockstep/botlib.rs: the botlib calls of
the game module (BOTLIB_*), made as code/server/sv_game.c's
SV_GameSystemCalls makes them (the same export function, the arguments as
VMA / VMF / args, FloatAsInt for float results, -1 where the C breaks out
of the switch) and recorded for the comparison: ints and floats by value,
pointer arguments by what the engine reads (a string, a vector, a struct)
before the call and by what it wrote (the out-parameters, by
code/game/botlib.h's parameter names) after it.

usage, from rust/: python3 q3ref-game/tests/lockstep/genbotlib.py \\
    ../upstream/code q3ref-game/tests/lockstep/botlib.rs
"""
import re
import sys

code = sys.argv[1]
sv = open(f"{code}/server/sv_game.c").read()
public = open(f"{code}/game/g_public.h").read()
blh = open(f"{code}/game/botlib.h").read()

# call numbers
nums = {}
body = public[public.index("BOTLIB_SETUP = 200"):]
body = re.sub(r"//[^\n]*", "", body[:body.index("}")]) + ","
n = None
for m in re.finditer(r"\b(BOTLIB_\w+)\s*(=\s*(\d+))?\s*,", body):
    n = int(m.group(3)) if m.group(3) else n + 1
    nums[m.group(1)] = n

# the export functions' parameters
protos = {}
for m in re.finditer(r"(\w[\w \t\*]*?)\(\s*\*\s*(\w+)\s*\)\s*\(([^;]*?)\)\s*;", blh, re.S):
    ret, name, params = m.group(1).strip(), m.group(2), m.group(3)
    ps = []
    for p in params.replace("\n", " ").split(","):
        p = p.strip()
        if p in ("void", ""):
            continue
        pm = re.match(r"(.*?)(\w+)\s*$", p)
        ps.append((pm.group(1).strip(), pm.group(2)))
    protos[name] = (ret, ps)

# struct types -> the Rust types (fields.rs) and their names in records
STRUCTS = {
    "bot_goal_t": "bot_goal_s", "struct bot_goal_s": "bot_goal_s",
    "bot_entitystate_t": "bot_entitystate_s",
    "struct bot_initmove_s": "bot_initmove_s",
    "struct bot_moveresult_s": "bot_moveresult_s",
    "struct aas_entityinfo_s": "aas_entityinfo_s",
    "struct aas_areainfo_s": "aas_areainfo_s",
    "bot_input_t": "bot_input_s",
    "struct bot_consolemessage_s": "bot_consolemessage_s",
    "struct bot_match_s": "bot_match_s",
    "struct weaponinfo_s": "weaponinfo_s",
    "pc_token_t": "pc_token_s",
    "struct aas_predictroute_s": "aas_predictroute_s",
    "struct aas_clientmove_s": "aas_clientmove_s",
    "struct aas_altroutegoal_s": "aas_altroutegoal_s",
}

# What the engine reads and writes through each pointer argument, where the
# default (a vec3_t or a char * read, a struct * by the object it points
# into) is wrong. Kinds:
#   v  vec3_t read          V  vec3_t written
#   s  string read          S  string written      sS both
#   T  struct read          O  struct written      OR written when the call returns > 0
#      (a struct written is recorded with the bytes the call changed: the
#      rest is the module's own, uninitialised in the C at times)
#   O0 struct written when the call returns >= 0   VR vec3_t written when it returns > 0
#   a  areas written (the call returns how many)   P  vec3_t points written (as many)
#   G  aas_altroutegoal_t written (as many)
#   i  int written          f  float written       iR int written when the call returns > 0
#   inv  int inventory[MAX_ITEMS] read             ranks  float[numranks] read
#   p  the pointer only (what it points at is partly written or unknown)
KIND = {
    ("AAS_EntityInfo", "info"): "O",
    ("AAS_PresenceTypeBoundingBox", "mins"): "V",
    ("AAS_PresenceTypeBoundingBox", "maxs"): "V",
    ("AAS_TraceAreas", "areas"): "a",
    ("AAS_TraceAreas", "points"): "P",
    ("AAS_BBoxAreas", "areas"): "a",
    ("AAS_AreaInfo", "info"): "OR",
    ("AAS_ValueForBSPEpairKey", "value"): "S",
    ("AAS_VectorForBSPEpairKey", "v"): "V",
    ("AAS_FloatForBSPEpairKey", "value"): "f",
    ("AAS_IntForBSPEpairKey", "value"): "i",
    ("AAS_PredictRoute", "route"): "O",
    ("AAS_AlternativeRouteGoals", "altroutegoals"): "G",
    ("AAS_PredictClientMovement", "move"): "O",
    ("EA_GetInput", "input"): "O",
    ("Characteristic_String", "buf"): "S",
    ("BotNextConsoleMessage", "cm"): "OR",
    ("BotGetChatMessage", "buf"): "S",
    ("BotFindMatch", "match"): "OR",
    ("BotMatchVariable", "match"): "T",
    ("BotMatchVariable", "buf"): "S",
    ("UnifyWhiteSpaces", "string"): "sS",
    ("BotReplaceSynonyms", "string"): "sS",
    ("BotPushGoal", "goal"): "T",
    ("BotGoalName", "name"): "S",
    ("BotGetTopGoal", "goal"): "OR",
    ("BotGetSecondGoal", "goal"): "OR",
    ("BotChooseLTGItem", "inventory"): "inv",
    ("BotChooseNBGItem", "inventory"): "inv",
    ("BotChooseNBGItem", "ltg"): "T",
    ("BotTouchingGoal", "goal"): "T",
    ("BotItemGoalInVisButNotVisible", "goal"): "T",
    ("BotGetLevelItemGoal", "goal"): "O0",
    ("BotGetNextCampSpotGoal", "goal"): "OR",
    ("BotGetMapLocationGoal", "goal"): "OR",
    ("BotMoveToGoal", "result"): "O",
    ("BotMoveToGoal", "goal"): "T",
    ("BotMovementViewTarget", "goal"): "T",
    ("BotMovementViewTarget", "target"): "VR",
    ("BotPredictVisiblePosition", "goal"): "T",
    ("BotPredictVisiblePosition", "target"): "VR",
    ("BotInitMoveState", "initmove"): "T",
    ("BotChooseBestFightWeapon", "inventory"): "inv",
    ("BotGetWeaponInfo", "weaponinfo"): "O",
    ("GeneticParentsAndChildSelection", "ranks"): "ranks",
    ("GeneticParentsAndChildSelection", "parent1"): "iR",
    ("GeneticParentsAndChildSelection", "parent2"): "iR",
    ("GeneticParentsAndChildSelection", "child"): "iR",
    ("BotLibVarGet", "value"): "S",
    ("PC_ReadTokenHandle", "pc_token"): "OR",
    ("PC_SourceFileAndLine", "filename"): "S",
    ("PC_SourceFileAndLine", "line"): "i",
    ("BotLibUpdateEntity", "state"): "T",
}

# the calls made by hand in host.rs (engine functions, not the botlib's)
SPECIAL = {"BOTLIB_SETUP", "BOTLIB_SHUTDOWN", "BOTLIB_GET_SNAPSHOT_ENTITY",
           "BOTLIB_GET_CONSOLE_MESSAGE", "BOTLIB_USER_COMMAND"}

sec = sv[sv.index("case BOTLIB_SETUP:"):sv.index("case TRAP_MEMSET:")]
cases = re.split(r"\bcase\s+", sec)[1:]
arms = []
for c in cases:
    name, rest = c.split(":", 1)
    name = name.strip()
    if name in SPECIAL:
        continue
    text = " ".join(rest.split())
    m = re.match(r"(return\s+)?(FloatAsInt\(\s*)?botlib_export->([\w.]+)\(", text)
    if not m:
        raise Exception(f"{name}: {text}")
    path = m.group(3)
    # the arguments, to the matching parenthesis
    depth, k = 1, m.end()
    while depth:
        depth += {"(": 1, ")": -1}.get(text[k], 0)
        k += 1
    argtext = text[m.end():k - 1]
    tail = text[k:]
    if m.group(2):
        retkind = "float"
    elif m.group(1):
        retkind = "int"
    elif "break;" in tail:
        retkind = "minus1"
    else:
        retkind = "void"
    func = path.split(".")[-1]
    args = [a.strip() for a in argtext.split(",") if a.strip()]
    ret, params = protos[func]
    if len(params) != len(args):
        raise Exception(f"{name}: {len(params)} parameters, {len(args)} arguments")
    pre, call, post = [], [], []
    for (ptype, pname), arg in zip(params, args):
        am = re.match(r"(VMA|VMF)\((\d+)\)|args\[(\d+)\]", arg)
        if not am:
            raise Exception(f"{name}: argument {arg!r} of {argtext!r}")
        if am.group(1) == "VMF":
            i = am.group(2)
            pre.append(f"rargs.push(A::F(a({i}) as u32));")
            call.append(f"f32::from_bits(a({i}) as u32)")
            continue
        if am.group(3):
            i = am.group(3)
            pre.append(f"rargs.push(A::I(a({i}) as i32));")
            call.append(f"a({i}) as i32 as _")
            continue
        i = am.group(2)
        call.append(f"self.m(a({i})) as _")
        k = KIND.get((func, pname))
        if k is None:
            if ptype == "vec3_t":
                k = "v"
            elif ptype in ("char *", "const char *"):
                k = "s"
            else:
                k = "p"
        st = STRUCTS.get(ptype.rstrip("*").strip())
        size = f"std::mem::size_of::<g::{st}>()" if st else None
        tname = f'"{st}"' if st else None
        if k == "v":
            pre.append(f"rargs.push(self.v3_arg(a({i})));")
        elif k == "s":
            pre.append(f"rargs.push(self.str_arg(a({i})));")
        elif k == "sS":
            pre.append(f"rargs.push(self.str_arg(a({i})));")
            post.append(f"out.push(self.str_arg(a({i})));")
        elif k == "S":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.str_arg(a({i})));")
        elif k == "V":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.v3_arg(a({i})));")
        elif k == "T":
            pre.append(f"rargs.push(self.bytes(a({i}), {size}, {tname}));")
        elif k == "O":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            pre.append(f"let before{i} = self.snap(a({i}), {size});")
            post.append(f"out.push(self.written(a({i}), {size}, {tname}, &before{i}));")
        elif k == "VR":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"if r as i64 > 0 {{ out.push(self.v3_arg(a({i}))); }}")
        elif k == "O0":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            pre.append(f"let before{i} = self.snap(a({i}), {size});")
            post.append(f"if r as i64 >= 0 {{ out.push(self.written(a({i}), {size}, {tname}, &before{i})); }}")
        elif k == "OR":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            pre.append(f"let before{i} = self.snap(a({i}), {size});")
            post.append(f"if r as i64 > 0 {{ out.push(self.written(a({i}), {size}, {tname}, &before{i})); }}")
        elif k == "a":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.bytes(a({i}), 4 * (r as i32).max(0) as usize, \"int[]\"));")
        elif k == "P":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.bytes(a({i}), 12 * (r as i32).max(0) as usize, \"vec3_t[]\"));")
        elif k == "G":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.bytes(a({i}), {size} * (r as i32).max(0) as usize, \"aas_altroutegoal_s[]\"));")
        elif k == "i":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.bytes(a({i}), 4, \"int\"));")
        elif k == "iR":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"if r as i64 > 0 {{ out.push(self.bytes(a({i}), 4, \"int\")); }}")
        elif k == "f":
            pre.append(f"rargs.push(self.ptr_arg(a({i})));")
            post.append(f"out.push(self.bytes(a({i}), 4, \"float\"));")
        elif k == "inv":
            pre.append(f"rargs.push(self.bytes(a({i}), 4 * 256, \"inventory\"));")
        elif k == "ranks":
            pre.append(f"rargs.push(self.bytes(a({i}), 4 * (a(1) as i32).max(0) as usize, \"ranks\"));")
        elif k == "p":
            pre.append(f"rargs.push(self.ent_arg(a({i})));")
        else:
            raise Exception(k)
    callexpr = f"((*e).{path}.unwrap())({', '.join(call)})"
    lines = [f"            {nums[name]} => {{", f"                // {name}: {path}"]
    lines += [f"                {x}" for x in pre]
    lines.append("                self.set_sys_args(idx, rargs);")
    if retkind == "void" or retkind == "minus1":
        lines.append(f"                {callexpr};")
        lines.append("                let r: isize = " + ("-1;" if retkind == "minus1" else "0;"))
    elif retkind == "float":
        lines.append(f"                let r = ({callexpr}).to_bits() as i32 as isize;")
    else:
        lines.append(f"                let r = {callexpr} as isize;")
    lines += [f"                {x}" for x in post]
    lines.append("                r")
    lines.append("            }")
    arms.append("\n".join(lines))

out = ["// Generated by tests/lockstep/genbotlib.py from code/server/sv_game.c (the",
       "// BOTLIB_* cases of SV_GameSystemCalls), code/game/g_public.h and",
       "// code/game/botlib.h: the botlib calls, made and recorded. Included into",
       "// host.rs. Regenerate (from rust/): python3",
       "// q3ref-game/tests/lockstep/genbotlib.py ../upstream/code q3ref-game/tests/lockstep/botlib.rs",
       "",
       "impl Host {",
       "/// A BOTLIB_* call through the botlib's export table, as the engine makes",
       "/// it; None for a call this does not make (the engine's own, in syscall).",
       "#[allow(unused_variables, unused_mut, clippy::unnecessary_cast)]",
       "unsafe fn botlib_export_call(&mut self, num: i32, args: *mut isize, idx: usize, rargs: &mut Vec<A>, out: &mut Vec<A>) -> Option<isize> {",
       "    let a = |i: usize| *args.add(i);",
       "    let e = self.botlib_export;",
       "    if e.is_null() {",
       "        return None;",
       "    }",
       "    let r = match num {"]
out += arms
out += ["            _ => return None,",
        "        };",
        "    Some(r)",
        "}",
        "}"]
open(sys.argv[2], "w").write("\n".join(out) + "\n")
# formatted as the other files of the test
import subprocess
subprocess.run(["rustfmt", "--edition", "2021", "--config", "max_width=160", sys.argv[2]], check=True)
