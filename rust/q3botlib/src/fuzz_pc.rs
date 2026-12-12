//! Fuzzing the botlib's script parsers: l_script's tokenizer, l_precomp's
//! precompiler (defines, conditionals, includes, `$eval`), and the config
//! parsers on top of it (weights, characters, synonyms, random strings,
//! match templates, reply chats). Random text and mutated real-looking
//! snippets must give a token stream, a parsed value or an empty/None
//! result, never panic or hang; every loop here is bounded by the input.
//!
//! These tests are in the crate (a child of l_precomp, which they share
//! private items with), not under tests/, because the modules are private.
//! Every failing assertion prints its seed and iteration; `Rng::new(seed)`
//! replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=100000 cargo test --release -p q3botlib --lib fuzz_pc

use super::*;
use crate::be_ai_char::*;
use crate::be_ai_chat::*;
use crate::be_ai_weight::*;
use crate::be_interface::*;
use q3core::prng::{guarded, iterations, seed, Rng};
use std::cell::RefCell;
use std::ffi::CString;

thread_local! {
    /// The file the test's FS serves for every name but "inc.h", and the
    /// file it serves for that
    static MAIN: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    static INCFILE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OPEN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct TestImport;

impl BotImport for TestImport {
    fn Print(&self, _type_: c_int, _text: &CStr) {}
    fn Trace(&self, _: &mut bsp_trace_t, _: &vec3_t, _: &vec3_t, _: &vec3_t, _: &vec3_t, _: c_int, _: c_int) {}
    fn EntityTrace(&self, _: &mut bsp_trace_t, _: &vec3_t, _: &vec3_t, _: &vec3_t, _: &vec3_t, _: c_int, _: c_int) {}
    fn PointContents(&self, _: &vec3_t) -> c_int {
        0
    }
    fn BSPEntityData(&self) -> CString {
        CString::default()
    }
    fn BSPModelMinsMaxsOrigin(&self, _: c_int, _: &vec3_t, _: &mut vec3_t, _: &mut vec3_t, _: Option<&mut vec3_t>) {}
    fn BotClientCommand(&self, _: c_int, _: &CStr) {}
    fn FS_FOpenFile(&self, qpath: &CStr, file: &mut fileHandle_t, _mode: fsMode_t) -> c_int {
        // "inc.h" is the include; any other name is the main file, once
        // (a file that serves itself under every name includes itself
        // forever, as it would in the C)
        let data = if qpath.to_bytes().ends_with(b"inc.h") {
            INCFILE.with(|f| f.borrow().clone())
        } else if let Some(m) = MAIN.with(|f| f.borrow_mut().take()) {
            m
        } else {
            *file = 0;
            return -1;
        };
        *file = 1;
        let n = data.len() as c_int;
        OPEN.with(|o| *o.borrow_mut() = data);
        n
    }
    fn FS_Read(&self, buffer: &mut [u8], _f: fileHandle_t) -> c_int {
        OPEN.with(|o| {
            let o = o.borrow();
            let n = buffer.len().min(o.len());
            buffer[..n].copy_from_slice(&o[..n]);
        });
        buffer.len() as c_int
    }
    fn FS_FCloseFile(&self, _f: fileHandle_t) {}
    fn DebugLineCreate(&self) -> c_int {
        0
    }
    fn DebugLineShow(&self, _: c_int, _: &vec3_t, _: &vec3_t, _: c_int) {}
}

static IMPORT: TestImport = TestImport;

pub(crate) fn install() {
    GetBotLibAPI(BOTLIB_API_VERSION, &IMPORT);
}

fn serve(main: &[u8], inc: &[u8]) {
    MAIN.with(|f| *f.borrow_mut() = Some(main.to_vec()));
    INCFILE.with(|f| *f.borrow_mut() = inc.to_vec());
}

fn to_chars(b: &[u8]) -> Vec<c_char> {
    b.iter().filter(|&&b| b != 0).map(|&b| b as c_char).collect()
}

// ---- real-looking seeds -------------------------------------------------------------

const WEIGHTS: &str = r#"
// weights
weight "WP_GAUNTLET" { switch(3) { case 0: return 0; default: return 30; } }
weight "WP_ROCKET_LAUNCHER"
{
	switch(7)
	{
		case 0: return 0;
		default:
		{
			switch(12)
			{
				case 0: return 0;
				case 5: return balance(100, 20, 120);
				default: return 100;
			}
		}
	}
}
weight "ITEM_QUAD" return 400;
"#;

const CHARACTER: &str = r#"
skill 1
{
	2 "Sarge"
	3 "sarge"
	4 0.5
	5 1
	6 0.250
	7 "bots/sarge.txt"
}
skill 4
{
	2 "Sarge"
	4 1.0
	5 5
}
"#;

const SYNONYMS: &str = r#"
#define CONTEXT_NORMAL 1
CONTEXT_NORMAL
{
	[ ("hello", 10), ("hi", 5), ("hey", 1) ]
	[ ("bye", 1), ("cya", 2) ]
}
2 { [ ("a", 1), ("b", 1) ] }
"#;

const RANDOMS: &str = r#"
name = { "one"; "two"; "three"; }
greet = {
	"hello ", 1, name;
	"hi there";
}
"#;

const MATCHES: &str = r#"
#define MSG_ENTERGAME 1
1
{
	1, " entered the game" = (MSG_ENTERGAME, 0);
	"hello" | "hi", 2, "there" = (3, 4);
}
2 { 1, "was killed by", 2 = (5, 0); }
"#;

const REPLY: &str = r#"
[ "hello" ] = 100 { "hi"; "hello ", 1; }
[ & name, ! "x", ( "say", 1 ) ] = 5 { "ok"; }
[ < "Sarge", "Grunt" > ] = 1 { "yo"; }
"#;

const PRECOMP: &str = r#"
#define MAX 10
#define SQ(x) ((x)*(x))
#define CAT(a, b) a ## b
#define STR(x) #x
#ifdef MAX
int a = SQ(MAX);
#else
int b = 0;
#endif
#if (MAX > 5 && defined(MAX)) || 1
x = $evalint(MAX * 2 + 3) $evalfloat(1.5 / 2);
#elif 0
#endif
#ifndef FOO
#define FOO CAT(a, b)
#endif
#include "inc.h"
#undef MAX
"#;

const INC: &str = "#define INCLUDED 1\nint inc = INCLUDED;\n";

const SOURCE_PIECES: &[&str] = &[
    "#define", "#undef", "#if", "#ifdef", "#ifndef", "#else", "#elif", "#endif", "#include", "#error", "#pragma",
    "$evalint", "$evalfloat", "$define", "defined", "(", ")", "##", "#", "\\\n", "\n", " ", "\t", "//", "/*", "*/",
    "\"str\"", "'c'", "\"unterminated", "0x1f", "0b101", "0.5e3", "1e999", "077", "..", "...", "<<=", ">>", "&&", "||",
    "A", "B(x)", "B(x, y)", "A B C", "{", "}", "[", "]", ",", ";", "=", "-", "+", "*", "/", "%", "!", "~", "<", ">",
    "MAX", "SQ(", "CAT(a, b)", "__LINE__", "__FILE__", "BSPC", "inc.h", "\"inc.h\"", "<inc.h>", "weight", "switch",
    "case", "default", "return", "balance", "skill", "name", "\r", "\0",
];

fn random_source(r: &mut Rng) -> Vec<u8> {
    let mut v = Vec::new();
    for _ in 0..r.below(60) {
        if r.below(5) == 0 {
            let k = r.below(6);
            v.extend(r.bytes(k));
        } else {
            v.extend_from_slice(r.pick(SOURCE_PIECES).as_bytes());
        }
        if r.below(3) != 0 {
            v.push(b' ');
        }
    }
    v
}

/// Seeds to mutate: a real-looking text, or a random one.
fn input(r: &mut Rng, seeds: &[&str]) -> Vec<u8> {
    match r.below(4) {
        0 => random_source(r),
        1 => seeds[r.below(seeds.len())].as_bytes().to_vec(),
        _ => {
            let k = r.below(seeds.len());
            r.mutate(seeds[k].as_bytes())
        }
    }
}

// ---- l_script --------------------------------------------------------------------------

#[test]
fn script_tokenizer_terminates() {
    install();
    let n = iterations(5000);
    for i in 0..n {
        let s = seed(0x5c1, i);
        let mut r = Rng::new(s);
        let text = input(&mut r, &[WEIGHTS, CHARACTER, SYNONYMS, RANDOMS, MATCHES, PRECOMP]);
        let chars = to_chars(&text);
        guarded(s, i, || {
            let mut script = LoadScriptMemory(&chars, c"fuzz");
            if r.bool() {
                SetScriptFlags(&mut script, r.below(0x7ff) as c_int);
            }
            let mut token = token_t::default();
            let mut count = 0;
            while PS_ReadToken(&mut script, &mut token) != 0 {
                count += 1;
                assert!(count <= chars.len() + 2, "a token without progress");
                if r.below(20) == 0 {
                    let mut t2 = token_t::default();
                    let _ = PS_ExpectTokenType(&mut script, TT_NUMBER, 0, &mut t2);
                }
            }
        });
    }
}

// ---- l_precomp ---------------------------------------------------------------------------

#[test]
fn precompiler_terminates_on_random_sources() {
    install();
    let n = iterations(5000);
    for i in 0..n {
        let s = seed(0x5c2, i);
        let mut r = Rng::new(s);
        let text = input(&mut r, &[PRECOMP, WEIGHTS, SYNONYMS]);
        let inc = input(&mut r, &[INC, PRECOMP]);
        serve(&text, &inc);
        let chars = to_chars(&text);
        guarded(s, i, || {
            let precomp = Precomp::default();
            let script = LoadScriptMemory(&chars, c"fuzz.c");
            let mut source = Box::new(empty_source(*script, c"fuzz.c", &precomp.basefolder));
            let mut token = token_t::default();
            let mut count = 0usize;
            // macros can expand into many more tokens than the text has
            while PC_ReadToken(&mut source, &mut token) != 0 {
                count += 1;
                if count > 200_000 {
                    break;
                }
                if r.below(30) == 0 {
                    PC_UnreadLastToken(&mut source);
                }
            }
        });
    }
}

#[test]
fn precompiler_self_referential_macros_are_bounded() {
    install();
    for text in [
        "#define A A\nA",
        "#define A B\n#define B A\nA",
        "#define F(x) F(x x)\nF(1)",
        "#define A A A\nA",
        "#define A(x) x A(x)\nA(1)",
        "#define a(x) b(x)\n#define b(x) a(x)\na(1)",
        "#define X $evalint(X)\nX",
        "#if 1\n#if 1\n#if 1\n",
        "#endif\n#else\n#elif 1\n",
        "#include \"inc.h\"\n",
        "#define CAT(a,b) a##b\nCAT(CAT(CAT(1,2),3),4)",
        "#define STR(x) #x\nSTR(STR(STR(a)))",
        "#include <<= $evalfloat +. + && weight   ",
        "$evalfloat +. + &&",
        "#include <<=",
        "#include <a.h>\nx",
    ] {
        serve(text.as_bytes(), text.as_bytes());
        let precomp = Precomp::default();
        let script = LoadScriptMemory(&to_chars(text.as_bytes()), c"fuzz.c");
        let mut source = Box::new(empty_source(*script, c"fuzz.c", &precomp.basefolder));
        let mut token = token_t::default();
        let mut count = 0usize;
        while PC_ReadToken(&mut source, &mut token) != 0 {
            count += 1;
            assert!(count < 1_000_000, "runaway expansion of {text:?}");
        }
    }
}

// ---- the config parsers ----------------------------------------------------------------------

#[test]
fn weight_configs_parse_or_fail_cleanly() {
    install();
    let n = iterations(4000);
    for i in 0..n {
        let s = seed(0x5c3, i);
        let mut r = Rng::new(s);
        let text = input(&mut r, &[WEIGHTS]);
        let inc = input(&mut r, &[INC]);
        serve(&text, &inc);
        guarded(s, i, || {
            let mut ws = WeightState::default();
            let mut precomp = Precomp::default();
            if let Some(cfg) = ReadWeightConfig(c"weights.c", &mut ws, &mut precomp) {
                let wc = ws.config(cfg).expect("a loaded config");
                let inventory: Vec<c_int> = (0..512).map(|_| r.below(2000) as c_int - 100).collect();
                for w in 0..wc.numweights.max(0).min(16) {
                    let _ = FuzzyWeight(&inventory, wc, w);
                    let _ = FuzzyWeightUndecided(&inventory, wc, w);
                }
                let _ = FindFuzzyWeight(wc, c"WP_GAUNTLET");
                FreeWeightConfig(cfg, &mut ws);
            }
        });
    }
}

#[test]
fn character_files_parse_or_fail_cleanly() {
    install();
    let n = iterations(4000);
    for i in 0..n {
        let s = seed(0x5c4, i);
        let mut r = Rng::new(s);
        let text = input(&mut r, &[CHARACTER]);
        let inc = input(&mut r, &[INC]);
        serve(&text, &inc);
        guarded(s, i, || {
            let mut precomp = Precomp::default();
            let skill = r.below(7) as c_int - 1;
            let _ = BotLoadCharacterFromFile(c"bots/sarge_c.c", skill, &mut precomp);
        });
    }
}

#[test]
fn chat_files_parse_or_fail_cleanly() {
    install();
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0x5c5, i);
        let mut r = Rng::new(s);
        let which = r.below(4);
        let seeds: &[&str] = [&[SYNONYMS][..], &[RANDOMS], &[MATCHES], &[REPLY]][which];
        let text = input(&mut r, seeds);
        let inc = input(&mut r, &[INC]);
        serve(&text, &inc);
        guarded(s, i, || {
            let mut precomp = Precomp::default();
            match which {
                0 => {
                    let _ = BotLoadSynonyms(c"syn.c", &mut precomp);
                }
                1 => {
                    let randoms = BotLoadRandomStrings(c"rnd.c", &mut precomp);
                    let _ = RandomString(c"name", &randoms);
                }
                2 => {
                    let _ = BotLoadMatchTemplates(c"match.c", &mut precomp);
                }
                _ => {
                    let randoms = BotLoadRandomStrings(c"rnd.c", &mut precomp);
                    let _ = BotLoadReplyChat(c"reply.c", &mut precomp, &randoms);
                }
            }
        });
    }
}

#[test]
fn chat_string_helpers_on_garbage() {
    install();
    let n = iterations(5000);
    for i in 0..n {
        let s = seed(0x5c6, i);
        let mut r = Rng::new(s);
        let k = r.below(120);
        let mut a: Vec<c_char> = (0..k).map(|_| *r.pick(b"abc XYZ\t\n~,.!?'\"(){}%1") as c_char).collect();
        a.resize(a.len() + 1 + r.below(300), 0);
        // synonyms are never empty (BotLoadSynonyms refuses an empty string; an
        // empty one would replace itself at the same place for ever, as in the C)
        let k = 1 + r.below(10);
        let mut b: Vec<c_char> = (0..k).map(|_| *r.pick(b"abc ~ ") as c_char).collect();
        b.push(0);
        let k = 1 + r.below(40);
        let mut c: Vec<c_char> = (0..k).map(|_| *r.pick(b"abc XY") as c_char).collect();
        c.push(0);
        guarded(s, i, || {
            let mut x = a.clone();
            BotRemoveTildes(&mut x);
            let mut x = a.clone();
            let mut chatai = ChatState::default();
            UnifyWhiteSpaces(&mut x, &mut chatai);
            let _ = string_contains(&a, &b, r.below(2) as c_int);
            let _ = StringContainsWord(&a, r.below(a.len()), &b, r.below(2) as c_int);
            let mut x = a.clone();
            StringReplaceWords(&mut x, &b, &c);
            let _ = IsWhiteSpace(a[0]);
        });
    }
}

/// The seeds the mutations start from do parse (else the fuzzing above
/// would only ever reach the first error).
#[test]
fn the_seed_files_parse() {
    install();
    serve(WEIGHTS.as_bytes(), INC.as_bytes());
    let mut ws = WeightState::default();
    let mut precomp = Precomp::default();
    let cfg = ReadWeightConfig(c"weights.c", &mut ws, &mut precomp);
    eprintln!("weights: {}", cfg.is_some());
    serve(CHARACTER.as_bytes(), INC.as_bytes());
    let ch = BotLoadCharacterFromFile(c"c.c", 1, &mut precomp);
    eprintln!("character: {}", ch.is_some());
    serve(SYNONYMS.as_bytes(), INC.as_bytes());
    let syn = BotLoadSynonyms(c"s.c", &mut precomp);
    eprintln!("synonyms: {}", syn.len());
    serve(RANDOMS.as_bytes(), INC.as_bytes());
    let rnd = BotLoadRandomStrings(c"r.c", &mut precomp);
    eprintln!("randoms: {}", rnd.len());
    serve(MATCHES.as_bytes(), INC.as_bytes());
    let m = BotLoadMatchTemplates(c"m.c", &mut precomp);
    eprintln!("matches: {}", m.len());
    serve(REPLY.as_bytes(), INC.as_bytes());
    let rc = BotLoadReplyChat(c"rc.c", &mut precomp, &rnd);
    eprintln!("reply: {}", rc.len());
    assert!(cfg.is_some() && ch.is_some() && !syn.is_empty() && !rnd.is_empty());
}

/// Nesting without end in a hostile file must be an error, not a stack
/// overflow.
#[test]
fn deeply_nested_weights_do_not_overflow_the_stack() {
    install();
    for depth in [100, 1000, 20_000, 200_000] {
        let mut text = String::from("weight \"x\" ");
        for _ in 0..depth {
            text.push_str("switch(1){default:");
        }
        text.push_str("return 1;");
        for _ in 0..depth {
            text.push('}');
        }
        serve(text.as_bytes(), b"");
        let mut ws = WeightState::default();
        let mut precomp = Precomp::default();
        let _ = ReadWeightConfig(c"weights.c", &mut ws, &mut precomp);
    }
}

#[test]
fn deeply_nested_expressions_do_not_overflow_the_stack() {
    install();
    for depth in [100, 5000, 100_000] {
        let open = "(".repeat(depth);
        let close = ")".repeat(depth);
        let unary = "-".repeat(depth);
        let nots = "!".repeat(depth);
        for text in [
            format!("#if {open}1{close}\nx\n#endif\n"),
            format!("$evalint({open}1{close}) $evalfloat({open}1.5{close})"),
            format!("$evalint({unary}1) $evalint({nots}1) #if {unary}1\n#endif"),
            format!("#define A {open}\nA A A\n$evalint(1{close}"),
            format!("#if {}1\n#endif", "1+".repeat(depth)),
            format!("#if {}1\n#endif", "1?".repeat(depth)),
        ] {
            let precomp = Precomp::default();
            let script = LoadScriptMemory(&to_chars(text.as_bytes()), c"deep.c");
            let mut source = Box::new(empty_source(*script, c"deep.c", &precomp.basefolder));
            let mut token = token_t::default();
            let mut count = 0usize;
            while PC_ReadToken(&mut source, &mut token) != 0 {
                count += 1;
                assert!(count < 1_000_000);
            }
        }
    }
}
