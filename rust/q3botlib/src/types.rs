//! The botlib's own types and constants: those of its internal headers
//! (l_script.h, l_precomp.h, l_struct.h, be_aas_def.h, be_ai_weight.h ...)
//! and the ones each botlib .c file defines for itself, in safe form.
//! Everything the botlib shares with the engine and the game (botlib.h,
//! be_aas.h, be_ai_*.h, be_ea.h, aasfile.h, q_shared.h) is q3types',
//! re-exported here. `long double` (x87 extended) is [`LongDouble`].
//!
//! How the C's pointers came out (see also lib.rs):
//! - a GetMemory'd block is a `Vec`/`Box` owned by the pointer's owner, a
//!   `char *` string a `CString` (or a fixed `[c_char; N]` where the C had one);
//! - a singly linked list (`next`) is a `Vec` in list order; a stack (newest
//!   at the head) is a `Vec` with the newest last;
//! - a pointer into a shared table is one of the handles below.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]
#![allow(clippy::all)]

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr, CString};

pub use crate::ldouble::LongDouble;
pub use q3types::*;

// ---------------------------------------------------------------------------
// Handles: what stands for the C's pointers across files.

/// An AAS area: index into `AasWorld::areas` (and areasettings, ...); 0 is none
pub type AreaNum = c_int;
/// An AAS reachability: index into `AasWorld::reachability`; 0 is none
pub type ReachNum = c_int;
/// An AAS cluster (index into `AasWorld::clusters`), portal (`portals`), node
/// (`nodes`, negative = solid/area leaf as in the file), plane (`planes`):
/// the file's ints, as the C indexes with them
pub type ClusterNum = c_int;
/// A routing cache: index into `AasWorld::caches` (be_aas_route's slab)
pub type CacheIdx = usize;
/// An entity link: `q3shared::index::Idx` into `AasWorld::linkheap`
pub type LinkIdx = q3shared::index::Idx;
/// A botlib handle the game holds (character, goal/move/weapon/chat state,
/// source): the C's int, 1-based slot in the owning state's array
pub type Handle = c_int;
/// A weight configuration: index into `WeightState::weightFileList`
pub type WeightCfg = usize;
/// A chat file: index into `ChatState::ichatdata`
pub type ChatIdx = usize;
/// A level item: index into `GoalState::levelitemheap` (prev/next links are these)
pub type LevelItemIdx = usize;
/// An item info: index into `itemconfig_t::iteminfo`
pub type ItemInfoIdx = c_int;
/// A libvar: index into l_libvar's list (stable until LibVarDeAllocAll);
/// the C's `libvar_t *` a module keeps (`LibVar("sv_gravity", ...)`)
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LibVarRef(pub usize);

/// be_aas.h's stop event "none": q3types has qcommon.h's SE_NONE (a
/// sysEventType_t) under this name.
pub const SE_NONE: i32 = 0;

pub const MAX_TOKEN: i32 = 1024;
pub const SCFL_NOERRORS: i32 = 1;
pub const SCFL_NOWARNINGS: i32 = 2;
pub const SCFL_NOSTRINGWHITESPACES: i32 = 4;
pub const SCFL_NOSTRINGESCAPECHARS: i32 = 8;
pub const SCFL_PRIMITIVE: i32 = 16;
pub const TT_DECIMAL: i32 = 8;
pub const TT_HEX: i32 = 256;
pub const TT_OCTAL: i32 = 512;
pub const TT_BINARY: i32 = 1024;
pub const TT_FLOAT: i32 = 2048;
pub const TT_INTEGER: i32 = 4096;
pub const TT_LONG: i32 = 8192;
pub const TT_UNSIGNED: i32 = 16384;
pub const P_RSHIFT_ASSIGN: i32 = 1;
pub const P_LSHIFT_ASSIGN: i32 = 2;
pub const P_PARMS: i32 = 3;
pub const P_PRECOMPMERGE: i32 = 4;
pub const P_LOGIC_AND: i32 = 5;
pub const P_LOGIC_OR: i32 = 6;
pub const P_LOGIC_GEQ: i32 = 7;
pub const P_LOGIC_LEQ: i32 = 8;
pub const P_LOGIC_EQ: i32 = 9;
pub const P_LOGIC_UNEQ: i32 = 10;
pub const P_MUL_ASSIGN: i32 = 11;
pub const P_DIV_ASSIGN: i32 = 12;
pub const P_MOD_ASSIGN: i32 = 13;
pub const P_ADD_ASSIGN: i32 = 14;
pub const P_SUB_ASSIGN: i32 = 15;
pub const P_INC: i32 = 16;
pub const P_DEC: i32 = 17;
pub const P_BIN_AND_ASSIGN: i32 = 18;
pub const P_BIN_OR_ASSIGN: i32 = 19;
pub const P_BIN_XOR_ASSIGN: i32 = 20;
pub const P_RSHIFT: i32 = 21;
pub const P_LSHIFT: i32 = 22;
pub const P_POINTERREF: i32 = 23;
pub const P_CPP1: i32 = 24;
pub const P_CPP2: i32 = 25;
pub const P_MUL: i32 = 26;
pub const P_DIV: i32 = 27;
pub const P_MOD: i32 = 28;
pub const P_ADD: i32 = 29;
pub const P_SUB: i32 = 30;
pub const P_ASSIGN: i32 = 31;
pub const P_BIN_AND: i32 = 32;
pub const P_BIN_OR: i32 = 33;
pub const P_BIN_XOR: i32 = 34;
pub const P_BIN_NOT: i32 = 35;
pub const P_LOGIC_NOT: i32 = 36;
pub const P_LOGIC_GREATER: i32 = 37;
pub const P_LOGIC_LESS: i32 = 38;
pub const P_REF: i32 = 39;
pub const P_COMMA: i32 = 40;
pub const P_SEMICOLON: i32 = 41;
pub const P_COLON: i32 = 42;
pub const P_QUESTIONMARK: i32 = 43;
pub const P_PARENTHESESOPEN: i32 = 44;
pub const P_PARENTHESESCLOSE: i32 = 45;
pub const P_BRACEOPEN: i32 = 46;
pub const P_BRACECLOSE: i32 = 47;
pub const P_SQBRACKETOPEN: i32 = 48;
pub const P_SQBRACKETCLOSE: i32 = 49;
pub const P_BACKSLASH: i32 = 50;
pub const P_PRECOMP: i32 = 51;
pub const P_DOLLAR: i32 = 52;
pub const MAX_PATH: i32 = 64;
pub const PATHSEPERATOR_CHAR: u8 = 47u8;
pub const DEFINE_FIXED: i32 = 1;
pub const BUILTIN_LINE: i32 = 1;
pub const BUILTIN_FILE: i32 = 2;
pub const BUILTIN_DATE: i32 = 3;
pub const BUILTIN_TIME: i32 = 4;
pub const INDENT_IF: i32 = 1;
pub const INDENT_ELSE: i32 = 2;
pub const INDENT_ELIF: i32 = 4;
pub const INDENT_IFDEF: i32 = 8;
pub const INDENT_IFNDEF: i32 = 16;
pub const FT_CHAR: i32 = 1;
pub const FT_INT: i32 = 2;
pub const FT_FLOAT: i32 = 3;
pub const FT_STRING: i32 = 4;
pub const FT_STRUCT: i32 = 6;
pub const FT_TYPE: i32 = 255;
pub const FT_ARRAY: i32 = 256;
pub const FT_BOUNDED: i32 = 512;
pub const FT_UNSIGNED: i32 = 1024;
pub const CS_MODELS: i32 = 96;
pub const CS_SOUNDS: i32 = 352;
pub const CACHETYPE_PORTAL: i32 = 0;
pub const CACHETYPE_AREA: i32 = 1;
pub const MAX_EPAIRKEY: i32 = 128;
pub const WT_BALANCE: i32 = 1;
pub const MAX_WEIGHTS: i32 = 128;

// ---------------------------------------------------------------------------
// l_script.h

/// A punctuation: its string and its P_* number. The table is the static
/// `l_script::DEFAULT_PUNCTUATIONS` (longest first), which nothing changes.
#[derive(Copy, Clone)]
pub struct punctuation_t {
    pub p: &'static CStr,
    pub n: c_int,
}

/// A token. `whitespace_p`/`endwhitespace_p` were pointers into the script's
/// buffer; they are offsets into it (only their difference is ever used
/// outside l_script: PC_WhiteSpaceBeforeToken).
#[derive(Copy, Clone)]
pub struct token_t {
    pub string: [c_char; MAX_TOKEN as usize],
    pub type_: c_int,
    pub subtype: c_int,
    pub intvalue: c_ulong,
    pub floatvalue: LongDouble,
    pub whitespace_p: usize,
    pub endwhitespace_p: usize,
    pub line: c_int,
    pub linescrossed: c_int,
}
q3zero::zeroed_default!(token_t);
pub type token_s = token_t;

/// A script: its own copy of the text (`buffer`, NUL-terminated, `length`
/// bytes before the NUL) and offsets into it for the C's pointers.
#[derive(Clone)]
pub struct script_t {
    pub filename: [c_char; 1024],
    pub buffer: Vec<c_char>,
    pub script_p: usize,
    pub end_p: usize,
    pub lastscript_p: usize,
    pub whitespace_p: usize,
    pub endwhitespace_p: usize,
    pub length: c_int,
    pub line: c_int,
    pub lastline: c_int,
    pub tokenavailable: c_int,
    pub flags: c_int,
    /// the punctuations (`l_script::DEFAULT_PUNCTUATIONS` unless set)
    pub punctuations: &'static [punctuation_t],
    /// per first character, the indices into `punctuations` that start with
    /// it, longest first (PS_CreatePunctuationTable's lists); empty until built
    pub punctuationtable: Vec<Vec<u8>>,
    pub token: token_t,
}
pub type script_s = script_t;

// ---------------------------------------------------------------------------
// l_precomp.h

/// A #define. The C's hash chains (`hashnext`) are `source_t::definehash`.
#[derive(Clone)]
pub struct define_t {
    pub name: CString,
    pub flags: c_int,
    pub builtin: c_int,
    pub numparms: c_int,
    /// the parameters, in order (the C's `parms` list)
    pub parms: Vec<token_t>,
    /// the body, in order (the C's `tokens` list)
    pub tokens: Vec<token_t>,
}
pub type define_s = define_t;

/// An #if/#ifdef/#else level. `script` was the script it was opened in: the
/// depth of `source_t::scriptstack` then (its `len()`).
#[derive(Copy, Clone)]
pub struct indent_t {
    pub type_: c_int,
    pub skip: c_int,
    pub script: usize,
}
pub type indent_s = indent_t;

/// A source: the stack of scripts it reads (#include pushes), unread
/// tokens, its defines, the #if levels. Stacks have the top last.
pub struct source_t {
    pub filename: [c_char; 1024],
    pub includepath: [c_char; 1024],
    /// l_script's base folder when the source was loaded (PC_SetBaseFolder
    /// before LoadSourceFile), for its #includes
    pub basefolder: [c_char; MAX_QPATH],
    pub punctuations: &'static [punctuation_t],
    /// the scripts, the one read from last
    pub scriptstack: Vec<script_t>,
    /// unread tokens, the next to read last
    pub tokens: Vec<token_t>,
    /// DEFINEHASHSIZE chains, each with the newest define last (the C put
    /// it at the head of its chain)
    pub definehash: Vec<Vec<define_t>>,
    /// the #if levels, innermost last
    pub indentstack: Vec<indent_t>,
    pub skip: c_int,
    pub token: token_t,
}
pub type source_s = source_t;

/// The botlib's int view of MAX_QPATH
pub const MAX_QPATH: usize = 64;

// ---------------------------------------------------------------------------
// l_struct.h: a structure read field by field from a source. The C wrote
// through `offset` into raw struct memory; here each field has a setter.

/// What l_struct read for one field (one array element)
#[derive(Copy, Clone)]
pub enum FieldValue {
    Char(c_char),
    Int(c_int),
    Float(f32),
    /// the C's `strncpy(p, token, MAX_STRINGFIELD)`: all 80 bytes (zero-padded)
    String([c_char; MAX_STRINGFIELD as usize]),
}

/// A field: its name, FT_* type (FT_STRUCT is not supported: no table uses
/// it), array size and bounds, and `set(structure, array index, value)`,
/// which stores what the C stored at the field's offset (bytes and all, for
/// a field whose offset the C got from another struct).
pub struct fielddef_t<T: 'static> {
    pub name: &'static CStr,
    pub type_: c_int,
    pub maxarray: c_int,
    pub floatmin: f32,
    pub floatmax: f32,
    pub set: fn(&mut T, usize, FieldValue),
}

/// A structure's fields, in the C table's order
pub struct structdef_t<T: 'static> {
    pub fields: &'static [fielddef_t<T>],
}

// ---------------------------------------------------------------------------
// l_libvar.c

#[derive(Clone)]
pub struct libvar_t {
    pub name: CString,
    pub string: CString,
    pub flags: c_int,
    pub modified: qboolean,
    pub value: f32,
}

// ---------------------------------------------------------------------------
// be_aas_def.h

/// An entity's link into an area: in the area's list of entities and the
/// entity's list of areas. The links are indices in AasWorld::linkheap.
#[derive(Copy, Clone, Default)]
pub struct aas_link_t {
    pub entnum: c_int,
    pub areanum: c_int,
    pub next_ent: LinkIdx,
    pub prev_ent: LinkIdx,
    pub next_area: LinkIdx,
}
#[derive(Copy, Clone, Default)]
pub struct aas_entity_t {
    pub i: aas_entityinfo_t,
    /// the first link of the areas the entity is in (AasWorld::linkheap)
    pub areas: LinkIdx,
}
#[derive(Default, Copy, Clone)]
pub struct aas_settings_t {
    pub phys_gravitydirection: vec3_t,
    pub phys_friction: f32,
    pub phys_stopspeed: f32,
    pub phys_gravity: f32,
    pub phys_waterfriction: f32,
    pub phys_watergravity: f32,
    pub phys_maxvelocity: f32,
    pub phys_maxwalkvelocity: f32,
    pub phys_maxcrouchvelocity: f32,
    pub phys_maxswimvelocity: f32,
    pub phys_walkaccelerate: f32,
    pub phys_airaccelerate: f32,
    pub phys_swimaccelerate: f32,
    pub phys_maxstep: f32,
    pub phys_maxsteepness: f32,
    pub phys_maxbarrier: f32,
    pub phys_jumpvel: f32,
}
pub type aas_settings_s = aas_settings_t;
q3zero::zeroable!(aas_settings_t);
#[derive(Default, Copy, Clone)]
pub struct aas_reachabilityareas_t {
    pub firstarea: c_int,
    pub numareas: c_int,
}
pub type aas_reachabilityareas_s = aas_reachabilityareas_t;

// ---------------------------------------------------------------------------
// be_ai_weight.h

/// A fuzzy separator: a tree (`child`, then the siblings in `next`)
#[derive(Clone, Default)]
pub struct fuzzyseperator_t {
    pub index: c_int,
    pub value: c_int,
    pub type_: c_int,
    pub weight: f32,
    pub minweight: f32,
    pub maxweight: f32,
    pub child: Option<Box<fuzzyseperator_t>>,
    pub next: Option<Box<fuzzyseperator_t>>,
}
pub type fuzzyseperator_s = fuzzyseperator_t;
#[derive(Clone, Default)]
pub struct weight_t {
    /// None where the C's name was NULL
    pub name: Option<CString>,
    pub firstseperator: Option<Box<fuzzyseperator_t>>,
}
pub type weight_s = weight_t;
#[derive(Clone)]
pub struct weightconfig_t {
    pub numweights: c_int,
    /// MAX_WEIGHTS of them, as the C's array
    pub weights: Vec<weight_t>,
    pub filename: [c_char; MAX_QPATH],
}
pub type weightconfig_s = weightconfig_t;

// ---- defined in be_aas_bspq3.c

#[derive(Clone)]
pub struct bsp_epair_t {
    pub key: CString,
    pub value: CString,
}
/// An entity's epairs, in the C's list order (the last parsed first)
#[derive(Clone, Default)]
pub struct bsp_entity_t {
    pub epairs: Vec<bsp_epair_t>,
}
#[derive(Clone, Default)]
pub struct bsp_t {
    pub loaded: c_int,
    pub entdatasize: c_int,
    /// the entity string with its NUL (`entdatasize` bytes)
    pub dentdata: Vec<c_char>,
    pub numentities: c_int,
    /// the entities parsed, at most MAX_BSPENTITIES (2048)
    pub entities: Vec<bsp_entity_t>,
}
impl bsp_t {
    pub const fn new() -> Self {
        bsp_t { loaded: 0, entdatasize: 0, dentdata: Vec::new(), numentities: 0, entities: Vec::new() }
    }
}

// ---- defined in be_aas_routealt.c

#[derive(Default, Copy, Clone)]
pub struct midrangearea_t {
    pub valid: c_int,
    pub starttime: std::ffi::c_ushort,
    pub goaltime: std::ffi::c_ushort,
}

// ---- defined in be_aas_sample.c

#[derive(Default, Copy, Clone)]
pub struct aas_tracestack_t {
    pub start: vec3_t,
    pub end: vec3_t,
    pub planenum: c_int,
    pub nodenum: c_int,
}
#[derive(Default, Copy, Clone)]
pub struct aas_linkstack_t {
    pub nodenum: c_int,
}

// ---- defined in be_ai_char.c

/// A characteristic's value (the C's union with the `type` beside it)
#[derive(Clone, Default)]
pub enum cvalue {
    #[default]
    None,
    Integer(c_int),
    Float(f32),
    String(CString),
}
#[derive(Clone, Default)]
pub struct bot_characteristic_t {
    pub type_: c_char,
    pub value: cvalue,
}
#[derive(Clone)]
pub struct bot_character_t {
    pub filename: [c_char; MAX_QPATH],
    pub skill: f32,
    /// MAX_CHARACTERISTICS of them (the C's trailing array)
    pub c: Vec<bot_characteristic_t>,
}

// ---- defined in be_ai_chat.c

#[derive(Clone)]
pub struct bot_chatmessage_t {
    pub chatmessage: CString,
    pub time: f32,
}
#[derive(Clone)]
pub struct bot_chattype_t {
    pub name: [c_char; MAX_CHATTYPE_NAME as usize],
    pub numchatmessages: c_int,
    pub messages: Vec<bot_chatmessage_t>,
}
#[derive(Clone, Default)]
pub struct bot_chat_t {
    pub types: Vec<bot_chattype_t>,
}
#[derive(Clone)]
pub struct bot_randomlist_t {
    pub string: CString,
    pub numstrings: c_int,
    pub strings: Vec<CString>,
}
#[derive(Clone)]
pub struct bot_synonym_t {
    pub string: CString,
    pub weight: f32,
}
#[derive(Clone)]
pub struct bot_synonymlist_t {
    pub context: c_ulong,
    pub totalweight: f32,
    pub synonyms: Vec<bot_synonym_t>,
}
#[derive(Clone)]
pub struct bot_matchpiece_t {
    pub type_: c_int,
    pub strings: Vec<CString>,
    pub variable: c_int,
}
#[derive(Clone)]
pub struct bot_matchtemplate_t {
    pub context: c_ulong,
    pub type_: c_int,
    pub subtype: c_int,
    pub pieces: Vec<bot_matchpiece_t>,
}
#[derive(Clone)]
pub struct bot_replychatkey_t {
    pub flags: c_int,
    pub string: Option<CString>,
    pub match_: Vec<bot_matchpiece_t>,
}
#[derive(Clone)]
pub struct bot_replychat_t {
    pub keys: Vec<bot_replychatkey_t>,
    pub priority: f32,
    pub numchatmessages: c_int,
    pub messages: Vec<bot_chatmessage_t>,
}
/// A chat state. The console messages (the C's doubly linked list from a
/// shared heap) are `messages`, oldest first; the heap's free count is
/// ChatState's.
#[derive(Clone)]
pub struct bot_chatstate_t {
    pub gender: c_int,
    pub client: c_int,
    pub name: [c_char; 32],
    pub chatmessage: [c_char; MAX_MESSAGE_SIZE as usize],
    pub handle: c_int,
    pub messages: Vec<bot_consolemessage_t>,
    pub numconsolemessages: c_int,
    /// the chat file (`ChatState::ichatdata`), None before BotLoadChatFile
    pub chat: Option<ChatIdx>,
}
#[derive(Clone)]
pub struct bot_ichatdata_t {
    pub chat: bot_chat_t,
    pub filename: [c_char; MAX_QPATH],
    pub chatname: [c_char; MAX_QPATH],
}

// ---- defined in be_ai_goal.c

#[derive(Clone)]
pub struct maplocation_t {
    pub origin: vec3_t,
    pub areanum: c_int,
    pub name: [c_char; 128],
}
#[derive(Clone)]
pub struct campspot_t {
    pub origin: vec3_t,
    pub areanum: c_int,
    pub name: [c_char; 128],
    pub range: f32,
    pub weight: f32,
    pub wait: f32,
    pub random: f32,
}
/// A level item, in `GoalState::levelitemheap`; the used and free lists
/// link heap slots
#[derive(Copy, Clone, Default)]
pub struct levelitem_t {
    pub number: c_int,
    pub iteminfo: ItemInfoIdx,
    pub flags: c_int,
    pub weight: f32,
    pub origin: vec3_t,
    pub goalareanum: c_int,
    pub goalorigin: vec3_t,
    pub entitynum: c_int,
    pub timeout: f32,
    pub prev: Option<LevelItemIdx>,
    pub next: Option<LevelItemIdx>,
}
#[derive(Copy, Clone)]
pub struct iteminfo_t {
    pub classname: [c_char; 32],
    pub name: [c_char; MAX_STRINGFIELD as usize],
    pub model: [c_char; MAX_STRINGFIELD as usize],
    pub modelindex: c_int,
    pub type_: c_int,
    pub index: c_int,
    pub respawntime: f32,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub number: c_int,
}
q3zero::zeroed_default!(iteminfo_t);
#[derive(Clone, Default)]
pub struct itemconfig_t {
    pub numiteminfo: c_int,
    pub iteminfo: Vec<iteminfo_t>,
}
#[derive(Clone)]
pub struct bot_goalstate_t {
    pub itemweightconfig: Option<WeightCfg>,
    /// per item info, its weight's index in the config
    pub itemweightindex: Vec<c_int>,
    pub client: c_int,
    pub lastreachabilityarea: c_int,
    pub goalstack: [bot_goal_t; MAX_GOALSTACK as usize],
    pub goalstacktop: c_int,
    pub avoidgoals: [c_int; MAX_AVOIDGOALS as usize],
    pub avoidgoaltimes: [f32; MAX_AVOIDGOALS as usize],
}

// ---- defined in be_ai_move.c

#[derive(Copy, Clone, Default)]
pub struct bot_movestate_t {
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub viewoffset: vec3_t,
    pub entitynum: c_int,
    pub client: c_int,
    pub thinktime: f32,
    pub presencetype: c_int,
    pub viewangles: vec3_t,
    pub areanum: c_int,
    pub lastareanum: c_int,
    pub lastgoalareanum: c_int,
    pub lastreachnum: c_int,
    pub lastorigin: vec3_t,
    pub reachareanum: c_int,
    pub moveflags: c_int,
    pub jumpreach: c_int,
    pub grapplevisible_time: f32,
    pub lastgrappledist: f32,
    pub reachability_time: f32,
    pub avoidreach: [c_int; MAX_AVOIDREACH as usize],
    pub avoidreachtimes: [f32; MAX_AVOIDREACH as usize],
    pub avoidreachtries: [c_int; MAX_AVOIDREACH as usize],
    pub avoidspots: [bot_avoidspot_t; MAX_AVOIDSPOTS as usize],
    pub numavoidspots: c_int,
}

// ---- defined in be_ai_weap.c

#[derive(Clone, Default)]
pub struct weaponconfig_t {
    pub numweapons: c_int,
    pub numprojectiles: c_int,
    pub projectileinfo: Vec<projectileinfo_t>,
    pub weaponinfo: Vec<weaponinfo_t>,
}
#[derive(Clone, Default)]
pub struct bot_weaponstate_t {
    pub weaponweightconfig: Option<WeightCfg>,
    /// per weapon, its weight's index in the config
    pub weaponweightindex: Vec<c_int>,
}

// ---- defined in l_precomp.c (PC_EvaluateTokens' lists, in its local arrays)

#[derive(Copy, Clone, Default)]
pub struct operator_t {
    pub operator: c_int,
    pub priority: c_int,
    pub parentheses: c_int,
    pub prev: Option<usize>,
    pub next: Option<usize>,
}
#[derive(Copy, Clone, Default)]
pub struct value_t {
    pub intvalue: c_long,
    pub floatvalue: f64,
    pub parentheses: c_int,
    pub prev: Option<usize>,
    pub next: Option<usize>,
}
