//! be_ai_chat.c: the bots' chat: console messages queued per chat state,
//! synonyms, random strings, match templates (which recognise what was
//! said and pull variables out of it), reply chats, and the initial chats
//! of each bot character, all read from the bot files with the
//! precompiler.
//!
//! The C's lists are `Vec`s in the C's list order: the lists the C builds
//! by inserting at the head (a chat's types and messages, a random list's
//! strings, the reply chats with their keys and messages) are in the
//! reverse of the file's order, the others in the file's order. The two
//! passes the C makes over a file to size its packed block are one pass.
//! The console message heap is a count of free messages. A chat file a bot
//! uses is `ChatState::ichatdata[idx]`: slots below MAX_CLIENTS are the
//! cache (`bot_reloadcharacters` 0), a chat loaded while it is set takes a
//! slot from MAX_CLIENTS up and is dropped with `BotFreeChatFile`.
//!
//! Found in the C, and what the port does instead:
//! - `BotLoadSynonyms` reports "missing }" through `SourceError` after
//!   `FreeSource`, reading the freed source; the port reports it before
//!   dropping the source.
//! - `StringContainsWord` steps past the string's terminator when the
//!   string ends in a word separator, and reads on past the end; the port
//!   stops there, as if the bytes after the string were zero.
//! - `StringsMatch` stores a variable's offset in a `char`, which wraps for
//!   offsets of 128 and up, and then takes `strlen` at the negative offset
//!   (before the match string); the port takes the length at the offset as
//!   an unsigned byte. (A negative offset reads as "no variable" everywhere
//!   else, as in the C.)
//! - `BotExpandChatMessage` accepts variable number 8 (`num >
//!   MAX_MATCHVARIABLES`) and negative numbers (from %ld of a huge
//!   unsigned), reading outside `variables[8]`; the port treats those as
//!   unset variables. Its copies into the 256-byte `temp` are bounded by
//!   it, and a variable is not read past the match string (only reachable
//!   when the match string overflowed, below).
//! - `BotExpandChatMessage`, when the plain text fills the 256-byte chat
//!   message, writes the terminator one past it (into the low byte of the
//!   chat state's `handle`); the port does the same.
//!   `BotConstructChatMessage` then `strcpy`s those 256 characters and the
//!   terminator into its 256-byte `srcmessage`; the port's `srcmessage` has
//!   the 257th byte the C's write lands in.
//! - `BotInitialChat` and `BotReplyChat` `strcat` the variables (and
//!   `strcpy` the message) into the 256-byte match string without a bound,
//!   as `BotLoadReplyChat` does the bot names of a key into its 256-byte
//!   name buffer; the port cuts them at 255 characters. The same for the
//!   chat message `BotLoadChatMessage` builds (a number of more digits than
//!   its length check allows for).
//! - `StringReplaceWords` and `BotReplaceReplySynonyms` grow the string in
//!   place without a bound, past the end of its buffer when the
//!   replacements add up. Every buffer they get is MAX_MESSAGE_SIZE (the
//!   chat code's, and the game's console message through
//!   BotReplaceSynonyms; the engine cuts a QVM's further at its data
//!   segment), so the port stops replacing where the result would no
//!   longer fit in the buffer (at most MAX_MESSAGE_SIZE) with its
//!   terminator.
//! - `InitConsoleMessageHeap` with "max_messages" below 1 writes outside the
//!   heap; the port allocates one message then.
//! - `BotNumInitialChats` dereferences a NULL chat when no chat file is
//!   loaded; the port returns 0.
//! - `BotLoadChatFile` frees the chat state's chat first, even when it is
//!   the cached chat `ichatdata` still points to (loading twice into one
//!   chat state, characters not reloaded), which later loads then use; the
//!   port does not free a cached chat there.
//! - `BotMatchVariable` and `BotGetChatMessage` with a size below 1 copy
//!   `(size_t)-1` bytes; the port copies nothing (and still clears the chat
//!   message).
//! - `BotShutdownChatAI` frees chat states 0..63 while handles are 1..64, so
//!   state 64 is never freed (a leak, kept).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr, CString};

use crate::be_aas_main::AAS_Time;
use crate::be_ea::EA_Command;
use crate::be_interface::BotLibState;
use crate::l_libvar::{LibVarGetValue, LibVarString, LibVarValue};
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::shared::*;
use q3shared::c_ftoi;

const MAX_CLIENTS: usize = 64;

//escape character
const ESCAPE_CHAR: c_char = 0x01; //'_'

//match piece types
const MT_VARIABLE: c_int = 1; //variable match piece
const MT_STRING: c_int = 2; //string match piece
                            //reply chat key flags
const RCKFL_AND: c_int = 1; //key must be present
const RCKFL_NOT: c_int = 2; //key must be absent
const RCKFL_NAME: c_int = 4; //name of bot must be present
const RCKFL_STRING: c_int = 8; //key is a string
const RCKFL_VARIABLES: c_int = 16; //key is a match template
const RCKFL_BOTNAMES: c_int = 32; //key is a series of botnames
const RCKFL_GENDERFEMALE: c_int = 64; //bot must be female
const RCKFL_GENDERMALE: c_int = 128; //bot must be male
const RCKFL_GENDERLESS: c_int = 256; //bot must be genderless
                                     //time to ignore a chat message after using it
const CHATMESSAGE_RECENTTIME: c_int = 20;

const MSG_SIZE: usize = MAX_MESSAGE_SIZE as usize;
const MAXVARS: usize = MAX_MATCHVARIABLES as usize;

type ChatStates = [Option<Box<bot_chatstate_t>>; MAX_CLIENTS + 1];

/// be_ai_chat.c's globals (`BotLibState::chat`)
pub struct ChatState {
    /// the chat files (`ChatIdx`): see the module doc
    pub ichatdata: Vec<Option<bot_ichatdata_t>>,
    /// the chat states, by handle (slot 0 unused)
    pub botchatstates: ChatStates,
    /// the console message heap: how many messages are free
    pub freeconsolemessages: usize,
    /// list with match strings
    pub matchtemplates: Vec<bot_matchtemplate_t>,
    /// list with synonyms
    pub synonyms: Vec<bot_synonymlist_t>,
    /// list with random strings
    pub randomstrings: Vec<bot_randomlist_t>,
    /// reply chats
    pub replychats: Vec<bot_replychat_t>,
}

impl ChatState {
    pub const fn new() -> Self {
        ChatState {
            ichatdata: Vec::new(),
            botchatstates: [const { None }; MAX_CLIENTS + 1],
            freeconsolemessages: 0,
            matchtemplates: Vec::new(),
            synonyms: Vec::new(),
            randomstrings: Vec::new(),
            replychats: Vec::new(),
        }
    }
}

/// q_shared.h's `random()`: `((rand () & 0x7fff) / ((float)0x7fff))`
#[inline]
fn random() -> f32 {
    (c_rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// the character at `i` of a string buffer, 0 past its end
#[inline]
fn g(s: &[c_char], i: usize) -> c_char {
    s.get(i).copied().unwrap_or(0)
}

/// `strlen` of a buffer (a buffer without a NUL: its length)
#[inline]
fn slen(s: &[c_char]) -> usize {
    s.iter().position(|&c| c == 0).unwrap_or(s.len())
}

/// the string in a fixed buffer, as a CString
fn name_cstr(buf: &[c_char]) -> CString {
    CString::new(bytes(&buf[..slen(buf)])).unwrap_or_default()
}

/// `strncpy(dest, src, dest.len())`: copies up to the NUL, zero-fills the rest
fn strncpy_into(dest: &mut [c_char], src: &[c_char]) {
    let n = slen(src);
    for (k, d) in dest.iter_mut().enumerate() {
        *d = if k < n { src[k] } else { 0 };
    }
}

/// strcat bounded by the 256-byte match string
fn strcat_match(dest: &mut [c_char], src: &[c_char]) {
    let l = slen(dest);
    if l < MSG_SIZE - 1 {
        strcpy_bounded(&mut dest[l..], src);
    }
}

/// strcat bounded the same for a string built in a Vec
fn strcat_vec(dest: &mut Vec<u8>, src: &[u8]) {
    let l = dest.len();
    if l < MSG_SIZE - 1 {
        let n = src.len().min(MSG_SIZE - 1 - l);
        dest.extend_from_slice(&src[..n]);
    }
}

pub(crate) fn BotChatStateFromHandle(handle: c_int, states: &mut ChatStates) -> Option<&mut bot_chatstate_t> {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "chat state handle %d out of range\n", handle);
        return None;
    }
    match states[handle as usize].as_deref_mut() {
        Some(cs) => Some(cs),
        None => {
            bprint!(PRT_FATAL, "invalid chat state %d\n", handle);
            None
        }
    }
}

/// the chat state out of its slot, for the functions that need the rest of
/// the chat state too (put it back after)
fn take_chatstate(handle: c_int, chatai: &mut ChatState) -> Option<Box<bot_chatstate_t>> {
    BotChatStateFromHandle(handle, &mut chatai.botchatstates)?;
    chatai.botchatstates[handle as usize].take()
}

/// initialize the heap with unused console messages
pub(crate) fn InitConsoleMessageHeap(chatai: &mut ChatState) {
    let mut max_messages = c_ftoi(LibVarValue(c"max_messages", c"1024"));
    // below 1 the C writes outside the heap
    if max_messages < 1 {
        max_messages = 1;
    }
    chatai.freeconsolemessages = max_messages as usize;
}

pub(crate) fn BotRemoveConsoleMessage(chatstate: c_int, handle: c_int, chatai: &mut ChatState) {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };
    if let Some(i) = cs.messages.iter().position(|m| m.handle == handle) {
        cs.messages.remove(i);
        chatai.freeconsolemessages += 1;
        cs.numconsolemessages = cs.numconsolemessages.wrapping_sub(1);
    }
}

pub(crate) fn BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: &CStr, bl: &mut BotLibState) {
    let BotLibState { chat: chatai, aas, .. } = bl;
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };

    if chatai.freeconsolemessages == 0 {
        bprint!(PRT_ERROR, "empty console message heap\n");
        return;
    }
    chatai.freeconsolemessages -= 1;
    cs.handle = cs.handle.wrapping_add(1);
    if cs.handle <= 0 || cs.handle > 8192 {
        cs.handle = 1;
    }
    let mut m = bot_consolemessage_t::default();
    m.handle = cs.handle;
    m.time = AAS_Time(aas);
    m.type_ = type_;
    strncpy_into(&mut m.message, &chars(message));
    cs.messages.push(m);
    cs.numconsolemessages = cs.numconsolemessages.wrapping_add(1);
}

pub(crate) fn BotNextConsoleMessage(chatstate: c_int, cm: &mut bot_consolemessage_t, chatai: &mut ChatState) -> c_int {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return 0;
    };
    if let Some(m) = cs.messages.first() {
        // Copy the message but not the list links (see bot_consolemessage_t)
        cm.handle = m.handle;
        cm.time = m.time;
        cm.type_ = m.type_;
        cm.message = m.message;
        return m.handle;
    }
    0
}

pub(crate) fn BotNumConsoleMessages(chatstate: c_int, chatai: &mut ChatState) -> c_int {
    match BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) {
        Some(cs) => cs.numconsolemessages,
        None => 0,
    }
}

pub(crate) fn IsWhiteSpace(c: c_char) -> c_int {
    let c = c as u8 as i8 as i32;
    let is = |x: u8| c == x as i32;
    if (c >= b'a' as i32 && c <= b'z' as i32)
        || (c >= b'A' as i32 && c <= b'Z' as i32)
        || (c >= b'0' as i32 && c <= b'9' as i32)
        || is(b'(')
        || is(b')')
        || is(b'?')
        || is(b':')
        || is(b'\'')
        || is(b'/')
        || is(b',')
        || is(b'.')
        || is(b'[')
        || is(b']')
        || is(b'-')
        || is(b'_')
        || is(b'+')
        || is(b'=')
    {
        return qfalse;
    }
    qtrue
}

pub(crate) fn BotRemoveTildes(message: &mut [c_char]) {
    //remove all tildes from the chat message
    let mut i = 0usize;
    while g(message, i) != 0 {
        if message[i] == ch(b'~') {
            let n = slen(&message[i + 1..]);
            message.copy_within(i + 1..i + 1 + n, i);
            message[i + n] = 0;
        }
        i += 1;
    }
}

/// in place, in a NUL-terminated buffer
pub(crate) fn UnifyWhiteSpaces(string: &mut [c_char], _chatai: &mut ChatState) {
    let mut ptr = 0usize;
    let mut oldptr = 0usize;
    while g(string, ptr) != 0 {
        while g(string, ptr) != 0 && IsWhiteSpace(string[ptr]) != 0 {
            ptr += 1;
        }
        if ptr > oldptr {
            //if not at the start and not at the end of the string
            //write only one space
            if oldptr > 0 && g(string, ptr) != 0 {
                string[oldptr] = ch(b' ');
                oldptr += 1;
            }
            //remove all other white spaces
            if ptr > oldptr {
                let end = ptr + slen(&string[ptr..]);
                string.copy_within(ptr..end, oldptr);
                let nl = oldptr + (end - ptr);
                if nl < string.len() {
                    string[nl] = 0;
                }
            }
        }
        while g(string, ptr) != 0 && IsWhiteSpace(string[ptr]) == 0 {
            ptr += 1;
        }
        oldptr = ptr;
    }
}

/// toupper of a (signed) char, as the C passes it (the C locale)
#[inline]
fn up(c: c_char) -> c_int {
    let c = c as c_int;
    if (b'a' as c_int..=b'z' as c_int).contains(&c) {
        c - 32
    } else {
        c
    }
}

/// StringContains on strings (NUL-terminated or ending where the slice does)
pub(crate) fn string_contains(str1: &[c_char], str2: &[c_char], casesensitive: c_int) -> c_int {
    let len = slen(str1).wrapping_sub(slen(str2)) as c_int;
    let mut index = 0;
    let mut i = 0;
    while i <= len {
        let mut j = 0usize;
        while g(str2, j) != 0 {
            let a = g(str1, i as usize + j);
            let b = g(str2, j);
            if casesensitive != 0 {
                if a != b {
                    break;
                }
            } else if up(a) != up(b) {
                break;
            }
            j += 1;
        }
        if g(str2, j) == 0 {
            return index;
        }
        i += 1;
        index += 1;
    }
    -1
}

pub(crate) fn StringContains(str1: &CStr, str2: &CStr, casesensitive: c_int, _chatai: &mut ChatState) -> c_int {
    string_contains(&chars(str1), &chars(str2), casesensitive)
}

#[inline]
fn word_end(c: c_char) -> bool {
    c == 0 || c == ch(b' ') || c == ch(b'.') || c == ch(b',') || c == ch(b'!')
}

/// the offset in `str1` of the word `str2`, looking from offset `from`
pub(crate) fn StringContainsWord(str1: &[c_char], from: usize, str2: &[c_char], casesensitive: c_int) -> Option<usize> {
    let mut p = from;
    let len = slen(str1.get(from..).unwrap_or(&[])).wrapping_sub(slen(str2)) as c_int;
    let mut i = 0;
    while i <= len {
        //if not at the start of the string
        if i != 0 {
            //skip to the start of the next word
            while g(str1, p) != 0
                && g(str1, p) != ch(b' ')
                && g(str1, p) != ch(b'.')
                && g(str1, p) != ch(b',')
                && g(str1, p) != ch(b'!')
            {
                p += 1;
            }
            if g(str1, p) == 0 {
                break;
            }
            p += 1;
        }
        //compare the word
        let mut j = 0usize;
        while g(str2, j) != 0 {
            let a = g(str1, p + j);
            let b = g(str2, j);
            if casesensitive != 0 {
                if a != b {
                    break;
                }
            } else if up(a) != up(b) {
                break;
            }
            j += 1;
        }
        //if there was a word match
        if g(str2, j) == 0 {
            //if the first string has an end of word
            if word_end(g(str1, p + j)) {
                return Some(p);
            }
        }
        i += 1;
        // at the terminator the C steps past it and reads on
        if g(str1, p) == 0 {
            break;
        }
        p += 1;
    }
    None
}

pub(crate) fn StringReplaceWords(string: &mut [c_char], synonym: &[c_char], replacement: &[c_char]) {
    // not past the buffer, nor MAX_MESSAGE_SIZE (see the module doc)
    let limit = MSG_SIZE.min(string.len());
    let synlen = slen(synonym);
    let replen = slen(replacement);
    //find the synonym in the string
    let mut str_ = StringContainsWord(string, 0, synonym, qfalse);
    //if the synonym occured in the string
    while let Some(s) = str_ {
        //if the synonym isn't part of the replacement which is already in the string
        //usefull for abreviations
        let mut str2 = StringContainsWord(string, 0, replacement, qfalse);
        while let Some(p) = str2 {
            if p <= s && s < p + replen {
                break;
            }
            str2 = StringContainsWord(string, p + 1, replacement, qfalse);
        }
        if str2.is_none() {
            if slen(string).wrapping_sub(synlen).wrapping_add(replen) >= limit {
                break;
            }
            let tail = s + synlen;
            let taillen = slen(&string[tail..]);
            string.copy_within(tail..tail + taillen, s + replen);
            string[s + replen + taillen] = 0;
            //append the synonum replacement
            string[s..s + replen].copy_from_slice(&replacement[..replen]);
        }
        //find the next synonym in the string
        str_ = StringContainsWord(string, s + replen, synonym, qfalse);
    }
}

pub(crate) fn BotLoadSynonyms(filename: &CStr, precomp: &mut Precomp) -> Vec<bot_synonymlist_t> {
    let mut contextstack: [c_ulong; 32] = [0; 32];
    let mut token = token_t::default();

    PC_SetBaseFolder(c"botfiles", precomp);
    let Some(mut source) = LoadSourceFile(filename, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", filename);
        return Vec::new();
    };
    //
    let mut context: c_ulong = 0;
    let mut contextlevel: c_int = 0;
    let mut synlist: Vec<bot_synonymlist_t> = Vec::new(); //list synonyms
                                                          //
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if token.type_ == TT_NUMBER {
            context |= token.intvalue;
            contextstack[contextlevel as usize] = token.intvalue;
            contextlevel += 1;
            if contextlevel >= 32 {
                SourceError!(&source, c"more than 32 context levels");
                return Vec::new();
            }
            if PC_ExpectTokenString(&mut source, c"{") == 0 {
                return Vec::new();
            }
        } else if token.type_ == TT_PUNCTUATION {
            if cstr(&token.string) == c"}" {
                contextlevel -= 1;
                if contextlevel < 0 {
                    SourceError!(&source, c"too many }");
                    return Vec::new();
                }
                context &= !contextstack[contextlevel as usize];
            } else if cstr(&token.string) == c"[" {
                let mut syn = bot_synonymlist_t { context, totalweight: 0.0, synonyms: Vec::new() };
                loop {
                    if PC_ExpectTokenString(&mut source, c"(") == 0
                        || PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0
                    {
                        return Vec::new();
                    }
                    StripDoubleQuotes(&mut token.string);
                    if slen(&token.string) == 0 {
                        SourceError!(&source, c"empty string");
                        return Vec::new();
                    }
                    let string = cstr(&token.string).to_owned();
                    if PC_ExpectTokenString(&mut source, c",") == 0
                        || PC_ExpectTokenType(&mut source, TT_NUMBER, 0, &mut token) == 0
                        || PC_ExpectTokenString(&mut source, c")") == 0
                    {
                        return Vec::new();
                    }
                    let weight = token.floatvalue.to_f32();
                    syn.totalweight += weight;
                    syn.synonyms.push(bot_synonym_t { string, weight });
                    if PC_CheckTokenString(&mut source, c"]") != 0 {
                        break;
                    }
                    if PC_ExpectTokenString(&mut source, c",") == 0 {
                        return Vec::new();
                    }
                }
                if syn.synonyms.len() < 2 {
                    SourceError!(&source, c"synonym must have at least two entries\n");
                    return Vec::new();
                }
                synlist.push(syn);
            } else {
                SourceError!(&source, c"unexpected %s", cstr(&token.string));
                return Vec::new();
            }
        }
    }
    //
    if contextlevel > 0 {
        SourceError!(&source, c"missing }");
        return Vec::new();
    }
    drop(source);
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    //BotDumpSynonymList(synlist);
    //
    synlist
}

/// replace all the synonyms in the string
fn replace_synonyms(string: &mut [c_char], context: c_ulong, synonyms: &[bot_synonymlist_t]) {
    for syn in synonyms {
        if syn.context & context != 0 {
            let Some((first, rest)) = syn.synonyms.split_first() else {
                continue;
            };
            for synonym in rest {
                StringReplaceWords(string, &chars(&synonym.string), &chars(&first.string));
            }
        }
    }
}

/// in place, in a NUL-terminated buffer (MAX_MESSAGE_SIZE in the game)
pub(crate) fn BotReplaceSynonyms(string: &mut [c_char], context: c_ulong, chatai: &mut ChatState) {
    replace_synonyms(string, context, &chatai.synonyms);
}

fn BotReplaceWeightedSynonyms(string: &mut [c_char], context: c_ulong, synonyms: &[bot_synonymlist_t]) {
    for syn in synonyms {
        if syn.context & context == 0 {
            continue;
        }
        //choose a weighted random replacement synonym
        let weight = random() * syn.totalweight;
        if weight == 0.0 {
            continue;
        }
        let mut curweight: f32 = 0.0;
        let mut replacement = None;
        for (i, s) in syn.synonyms.iter().enumerate() {
            curweight += s.weight;
            if weight < curweight {
                replacement = Some(i);
                break;
            }
        }
        let Some(r) = replacement else {
            continue;
        };
        //replace all synonyms with the replacement
        for (i, synonym) in syn.synonyms.iter().enumerate() {
            if i != r {
                StringReplaceWords(string, &chars(&synonym.string), &chars(&syn.synonyms[r].string));
            }
        }
    }
}

fn BotReplaceReplySynonyms(string: &mut [c_char], context: c_ulong, synonyms: &[bot_synonymlist_t]) {
    let mut str1 = 0usize;
    while g(string, str1) != 0 {
        //go to the start of the next word
        while g(string, str1) != 0 && g(string, str1) <= ch(b' ') {
            str1 += 1;
        }
        if g(string, str1) == 0 {
            break;
        }
        //
        'syn: for syn in synonyms {
            if syn.context & context == 0 {
                continue;
            }
            let Some((first, rest)) = syn.synonyms.split_first() else {
                continue;
            };
            for synonym in rest {
                let sw = chars(&synonym.string);
                //if the synonym is not at the front of the string continue
                if StringContainsWord(string, str1, &sw, qfalse) != Some(str1) {
                    continue;
                }
                //
                let replacement = chars(&first.string);
                //if the replacement IS in front of the string continue
                if StringContainsWord(string, str1, &replacement, qfalse) == Some(str1) {
                    continue;
                }
                // not past the buffer (see the module doc)
                let newlen = slen(string).wrapping_sub(sw.len()).wrapping_add(replacement.len());
                if newlen >= string.len() {
                    return;
                }
                //
                let tail = str1 + sw.len();
                let taillen = slen(&string[tail..]);
                string.copy_within(tail..tail + taillen, str1 + replacement.len());
                string[str1 + replacement.len() + taillen] = 0;
                //append the synonum replacement
                string[str1..str1 + replacement.len()].copy_from_slice(&replacement);
                //
                //if a synonym has been replaced
                break 'syn;
            }
        }
        //skip over this word
        while g(string, str1) != 0 && g(string, str1) > ch(b' ') {
            str1 += 1;
        }
        if g(string, str1) == 0 {
            break;
        }
    }
}

fn BotLoadChatMessage(source: &mut source_t) -> Option<CString> {
    let mut token = token_t::default();
    let mut ptr: Vec<u8> = Vec::new();
    //
    loop {
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return None;
        }
        //fixed string
        if token.type_ == TT_STRING {
            StripDoubleQuotes(&mut token.string);
            let tc = cstr(&token.string);
            let t = tc.to_bytes();
            if ptr.len() + t.len() + 1 > MSG_SIZE {
                SourceError!(&*source, c"chat message too long\n");
                return None;
            }
            ptr.extend_from_slice(t);
        }
        //variable string
        else if token.type_ == TT_NUMBER && (token.subtype & TT_INTEGER) != 0 {
            if ptr.len() + 7 > MSG_SIZE {
                SourceError!(&*source, c"chat message too long\n");
                return None;
            }
            ptr.push(ESCAPE_CHAR as u8);
            ptr.push(b'v');
            ptr.extend_from_slice((token.intvalue as c_long).to_string().as_bytes());
            ptr.push(ESCAPE_CHAR as u8);
            ptr.truncate(MSG_SIZE - 1);
        }
        //random string
        else if token.type_ == TT_NAME {
            if ptr.len() + 7 > MSG_SIZE {
                SourceError!(&*source, c"chat message too long\n");
                return None;
            }
            ptr.push(ESCAPE_CHAR as u8);
            ptr.push(b'r');
            ptr.extend_from_slice(cstr(&token.string).to_bytes());
            ptr.push(ESCAPE_CHAR as u8);
            ptr.truncate(MSG_SIZE - 1);
        } else {
            SourceError!(&*source, c"unknown message component %s\n", cstr(&token.string));
            return None;
        }
        if PC_CheckTokenString(source, c";") != 0 {
            break;
        }
        if PC_ExpectTokenString(source, c",") == 0 {
            return None;
        }
    }
    //
    CString::new(ptr).ok()
}

pub(crate) fn BotLoadRandomStrings(filename: &CStr, precomp: &mut Precomp) -> Vec<bot_randomlist_t> {
    let mut token = token_t::default();

    PC_SetBaseFolder(c"botfiles", precomp);
    let Some(mut source) = LoadSourceFile(filename, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", filename);
        return Vec::new();
    };
    //
    let mut randomlist: Vec<bot_randomlist_t> = Vec::new(); //list
                                                            //
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if token.type_ != TT_NAME {
            SourceError!(&source, c"unknown random %s", cstr(&token.string));
            return Vec::new();
        }
        let mut random = bot_randomlist_t { string: cstr(&token.string).to_owned(), numstrings: 0, strings: Vec::new() };
        if PC_ExpectTokenString(&mut source, c"=") == 0 || PC_ExpectTokenString(&mut source, c"{") == 0 {
            return Vec::new();
        }
        while PC_CheckTokenString(&mut source, c"}") == 0 {
            let Some(chatmessage) = BotLoadChatMessage(&mut source) else {
                return Vec::new();
            };
            random.numstrings = random.numstrings.wrapping_add(1);
            random.strings.push(chatmessage);
        }
        // the C puts each string at the head of the list
        random.strings.reverse();
        randomlist.push(random);
    }
    drop(source);
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    randomlist
}

pub(crate) fn RandomString<'a>(name: &CStr, randomstrings: &'a [bot_randomlist_t]) -> Option<&'a CStr> {
    for random in randomstrings {
        if random.string.as_c_str() == name {
            let i = c_ftoi(self::random() * random.numstrings as f32);
            if let Some(rs) = random.strings.get(i.max(0) as usize) {
                return Some(rs.as_c_str());
            }
        }
    }
    None
}

fn BotLoadMatchPieces(source: &mut source_t, endtoken: &CStr) -> Vec<bot_matchpiece_t> {
    let mut token = token_t::default();
    let mut pieces: Vec<bot_matchpiece_t> = Vec::new();
    //
    let mut lastwasvariable = qfalse;
    //
    while PC_ReadToken(source, &mut token) != 0 {
        if token.type_ == TT_NUMBER && (token.subtype & TT_INTEGER) != 0 {
            // (token.intvalue < 0 is never true: it is unsigned)
            if token.intvalue >= MAX_MATCHVARIABLES as c_ulong {
                SourceError!(&*source, c"can't have more than %d match variables\n", MAX_MATCHVARIABLES);
                return Vec::new();
            }
            if lastwasvariable != 0 {
                SourceError!(&*source, c"not allowed to have adjacent variables\n");
                return Vec::new();
            }
            lastwasvariable = qtrue;
            //
            pieces.push(bot_matchpiece_t {
                type_: MT_VARIABLE,
                strings: Vec::new(),
                variable: token.intvalue as c_int,
            });
        } else if token.type_ == TT_STRING {
            //
            let mut strings: Vec<CString> = Vec::new();
            let mut emptystring = qfalse;
            //
            loop {
                if !strings.is_empty() && PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                    return Vec::new();
                }
                StripDoubleQuotes(&mut token.string);
                if slen(&token.string) == 0 {
                    emptystring = qtrue;
                }
                strings.push(cstr(&token.string).to_owned());
                if PC_CheckTokenString(source, c"|") == 0 {
                    break;
                }
            }
            pieces.push(bot_matchpiece_t { type_: MT_STRING, strings, variable: 0 });
            //if there was no empty string found
            if emptystring == 0 {
                lastwasvariable = qfalse;
            }
        } else {
            SourceError!(&*source, c"invalid token %s\n", cstr(&token.string));
            return Vec::new();
        }
        if PC_CheckTokenString(source, endtoken) != 0 {
            break;
        }
        if PC_ExpectTokenString(source, c",") == 0 {
            return Vec::new();
        }
    }
    pieces
}

pub(crate) fn BotLoadMatchTemplates(matchfile: &CStr, precomp: &mut Precomp) -> Vec<bot_matchtemplate_t> {
    let mut token = token_t::default();

    PC_SetBaseFolder(c"botfiles", precomp);
    let Some(mut source) = LoadSourceFile(matchfile, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", matchfile);
        return Vec::new();
    };
    //
    let mut matches: Vec<bot_matchtemplate_t> = Vec::new(); //list with matches

    while PC_ReadToken(&mut source, &mut token) != 0 {
        if token.type_ != TT_NUMBER || (token.subtype & TT_INTEGER) == 0 {
            SourceError!(&source, c"expected integer, found %s\n", cstr(&token.string));
            return Vec::new();
        }
        //the context
        let context: c_ulong = token.intvalue;
        //
        if PC_ExpectTokenString(&mut source, c"{") == 0 {
            return Vec::new();
        }
        //
        while PC_ReadToken(&mut source, &mut token) != 0 {
            if cstr(&token.string) == c"}" {
                break;
            }
            //
            PC_UnreadLastToken(&mut source);
            //load the match template
            let pieces = BotLoadMatchPieces(&mut source, c"=");
            if pieces.is_empty() {
                return Vec::new();
            }
            //read the match type
            if PC_ExpectTokenString(&mut source, c"(") == 0
                || PC_ExpectTokenType(&mut source, TT_NUMBER, TT_INTEGER, &mut token) == 0
            {
                return Vec::new();
            }
            let type_ = token.intvalue as c_int;
            //read the match subtype
            if PC_ExpectTokenString(&mut source, c",") == 0
                || PC_ExpectTokenType(&mut source, TT_NUMBER, TT_INTEGER, &mut token) == 0
            {
                return Vec::new();
            }
            let subtype = token.intvalue as c_int;
            //read trailing punctuations
            if PC_ExpectTokenString(&mut source, c")") == 0 || PC_ExpectTokenString(&mut source, c";") == 0 {
                return Vec::new();
            }
            //add the match template to the list
            matches.push(bot_matchtemplate_t { context, type_, subtype, pieces });
        }
    }
    //free the source
    drop(source);
    bprint!(PRT_MESSAGE, "loaded %s\n", matchfile);
    //
    matches
}

pub(crate) fn StringsMatch(pieces: &[bot_matchpiece_t], match_: &mut bot_match_t) -> c_int {
    //no last variable
    let mut lastvariable: c_int = -1;
    //offset in the match string to compare the match string with
    let mut strptr = 0usize;
    //compare the string with the current match string
    for mp in pieces {
        //if it is a piece of string
        if mp.type_ == MT_STRING {
            let mut newstrptr: Option<usize> = None;
            let mut matchedlen = 0usize;
            for ms in &mp.strings {
                let msb = chars(ms);
                if msb.is_empty() {
                    newstrptr = Some(strptr);
                    matchedlen = 0;
                    break;
                }
                let index = string_contains(match_.string.get(strptr..).unwrap_or(&[]), &msb, qfalse);
                if index >= 0 {
                    newstrptr = Some(strptr + index as usize);
                    matchedlen = msb.len();
                    if lastvariable >= 0 {
                        let v = &mut match_.variables[lastvariable as usize];
                        v.length = ((strptr + index as usize) as c_long - v.offset as c_long) as c_int;
                        lastvariable = -1;
                        break;
                    } else if index == 0 {
                        break;
                    }
                    newstrptr = None;
                }
            }
            let Some(n) = newstrptr else {
                return qfalse;
            };
            strptr = n + matchedlen;
        }
        //if it is a variable piece of string
        else if mp.type_ == MT_VARIABLE {
            match_.variables[mp.variable as usize].offset = strptr as c_char;
            lastvariable = mp.variable;
        }
    }
    //if a match was found
    if lastvariable >= 0 || g(&match_.string, strptr) == 0 {
        //if the last piece was a variable string
        if lastvariable >= 0 {
            let v = &mut match_.variables[lastvariable as usize];
            // a char offset: the C indexes with it negative from 128 up
            v.length = slen(&match_.string[v.offset as u8 as usize..]) as c_int;
        }
        return qtrue;
    }
    qfalse
}

pub(crate) fn BotFindMatch(str_: &CStr, match_: &mut bot_match_t, context: c_ulong, chatai: &mut ChatState) -> c_int {
    strncpy_into(&mut match_.string, &chars(str_));
    //remove any trailing enters
    while slen(&match_.string) != 0 && match_.string[slen(&match_.string) - 1] == ch(b'\n') {
        let l = slen(&match_.string);
        match_.string[l - 1] = 0;
    }
    //compare the string with all the match strings
    for ms in &chatai.matchtemplates {
        if ms.context & context != 0 {
            //reset the match variable offsets
            for i in 0..MAXVARS {
                match_.variables[i].offset = -1;
            }
            //
            if StringsMatch(&ms.pieces, match_) != 0 {
                match_.type_ = ms.type_;
                match_.subtype = ms.subtype;
                return qtrue;
            }
        }
    }
    qfalse
}

/// size = buf.len()
pub(crate) fn BotMatchVariable(match_: &bot_match_t, variable: c_int, buf: &mut [c_char], _chatai: &mut ChatState) {
    if !(0..MAX_MATCHVARIABLES).contains(&variable) {
        bprint!(PRT_FATAL, "BotMatchVariable: variable out of range\n");
        if let Some(b) = buf.first_mut() {
            *b = 0;
        }
        return;
    }

    let v = match_.variables[variable as usize];
    if v.offset >= 0 {
        let mut size = buf.len() as c_int;
        if v.length < size {
            size = v.length.wrapping_add(1);
        }
        // a size below 1: the C copies (size_t)-1 bytes
        if size < 1 {
            return;
        }
        let n = (size - 1) as usize;
        strncpy_into(&mut buf[..n], match_.string.get(v.offset as usize..).unwrap_or(&[]));
        buf[n] = 0;
    } else if let Some(b) = buf.first_mut() {
        *b = 0;
    }
}

fn BotCheckChatMessageIntegrety(message: &CStr, stringlist: &mut Vec<CString>, randomstrings: &[bot_randomlist_t]) {
    let msg = chars(message);
    let mut msgptr = 0usize;
    //
    while g(&msg, msgptr) != 0 {
        if g(&msg, msgptr) == ESCAPE_CHAR {
            msgptr += 1;
            match g(&msg, msgptr) as u8 {
                b'v' => {
                    //variable
                    //step over the 'v'
                    msgptr += 1;
                    while g(&msg, msgptr) != 0 && g(&msg, msgptr) != ESCAPE_CHAR {
                        msgptr += 1;
                    }
                    //step over the trailing escape char
                    if g(&msg, msgptr) != 0 {
                        msgptr += 1;
                    }
                }
                b'r' => {
                    //random
                    //step over the 'r'
                    msgptr += 1;
                    let mut temp: Vec<u8> = Vec::new();
                    while g(&msg, msgptr) != 0 && g(&msg, msgptr) != ESCAPE_CHAR {
                        // (chat messages are shorter than temp)
                        if temp.len() < MSG_SIZE - 1 {
                            temp.push(g(&msg, msgptr) as u8);
                        }
                        msgptr += 1;
                    }
                    //step over the trailing escape char
                    if g(&msg, msgptr) != 0 {
                        msgptr += 1;
                    }
                    //find the random keyword
                    let temp = CString::new(temp).unwrap_or_default();
                    if RandomString(&temp, randomstrings).is_none() && !stringlist.contains(&temp) {
                        Log_Write!(c"%s = {\"%s\"} //MISSING RANDOM\r\n", temp, temp);
                        stringlist.push(temp);
                    }
                }
                _ => {
                    bprint!(PRT_FATAL, "BotCheckChatMessageIntegrety: message \"%s\" invalid escape char\n", message);
                }
            }
        } else {
            msgptr += 1;
        }
    }
}

fn BotCheckInitialChatIntegrety(chat: &bot_chat_t, randomstrings: &[bot_randomlist_t]) {
    let mut stringlist: Vec<CString> = Vec::new();
    for t in &chat.types {
        for cm in &t.messages {
            BotCheckChatMessageIntegrety(&cm.chatmessage, &mut stringlist, randomstrings);
        }
    }
}

fn BotCheckReplyChatIntegrety(replychat: &[bot_replychat_t], randomstrings: &[bot_randomlist_t]) {
    let mut stringlist: Vec<CString> = Vec::new();
    for rp in replychat {
        for cm in &rp.messages {
            BotCheckChatMessageIntegrety(&cm.chatmessage, &mut stringlist, randomstrings);
        }
    }
}

fn BotCheckValidReplyChatKeySet(source: &source_t, keys: &[bot_replychatkey_t]) {
    // StringContains of two keys' strings (-1 for a NULL one)
    let contains = |a: Option<&CStr>, b: Option<&CStr>| -> c_int {
        match (a, b) {
            (Some(a), Some(b)) => string_contains(&chars(a), &chars(b), qfalse),
            _ => -1,
        }
    };
    //
    let mut allprefixed = qtrue;
    let mut hasvariableskey = qfalse;
    let mut hasstringkey = qfalse;
    for (ki, key) in keys.iter().enumerate() {
        let keystr: &CStr = key.string.as_deref().unwrap_or(c"");
        if key.flags & (RCKFL_AND | RCKFL_NOT) == 0 {
            allprefixed = qfalse;
            if key.flags & RCKFL_VARIABLES != 0 {
                for m in &key.match_ {
                    if m.type_ == MT_VARIABLE {
                        hasvariableskey = qtrue;
                    }
                }
            } else if key.flags & RCKFL_STRING != 0 {
                hasstringkey = qtrue;
            }
        } else if key.flags & RCKFL_AND != 0 && key.flags & RCKFL_STRING != 0 {
            for (k2i, key2) in keys.iter().enumerate() {
                if k2i != ki && key2.flags & RCKFL_NOT == 0 && key2.flags & RCKFL_VARIABLES != 0 {
                    let mut found = false;
                    for m in &key2.match_ {
                        if m.type_ == MT_STRING {
                            if m.strings.iter().any(|ms| contains(Some(ms.as_c_str()), key.string.as_deref()) != -1) {
                                found = true;
                                break;
                            }
                        } else if m.type_ == MT_VARIABLE {
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        SourceWarning!(
                            source,
                            c"one of the match templates does not leave space for the key %s with the & prefix",
                            keystr,
                        );
                    }
                }
            }
        }
        if key.flags & RCKFL_NOT != 0 && key.flags & RCKFL_STRING != 0 {
            for (k2i, key2) in keys.iter().enumerate() {
                if k2i != ki && key2.flags & RCKFL_NOT == 0 {
                    if key2.flags & RCKFL_STRING != 0 {
                        if contains(key2.string.as_deref(), key.string.as_deref()) != -1 {
                            SourceWarning!(
                                source,
                                c"the key %s with prefix ! is inside the key %s",
                                keystr,
                                key2.string.as_deref().unwrap_or(c""),
                            );
                        }
                    } else if key2.flags & RCKFL_VARIABLES != 0 {
                        for m in &key2.match_ {
                            if m.type_ == MT_STRING {
                                for ms in &m.strings {
                                    if contains(Some(ms.as_c_str()), key.string.as_deref()) != -1 {
                                        SourceWarning!(
                                            source,
                                            c"the key %s with prefix ! is inside the match template string %s",
                                            keystr,
                                            ms.as_c_str(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if allprefixed != 0 {
        SourceWarning!(source, c"all keys have a & or ! prefix");
    }
    if hasvariableskey != 0 && hasstringkey != 0 {
        SourceWarning!(
            source,
            c"variables from the match template(s) could be invalid when outputting one of the chat messages",
        );
    }
}

pub(crate) fn BotLoadReplyChat(
    filename: &CStr,
    precomp: &mut Precomp,
    randomstrings: &[bot_randomlist_t],
) -> Vec<bot_replychat_t> {
    let mut token = token_t::default();

    PC_SetBaseFolder(c"botfiles", precomp);
    let Some(mut source) = LoadSourceFile(filename, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", filename);
        return Vec::new();
    };
    //
    let mut replychatlist: Vec<bot_replychat_t> = Vec::new();
    //
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if cstr(&token.string) != c"[" {
            SourceError!(&source, c"expected [, found %s", cstr(&token.string));
            return Vec::new();
        }
        //
        let mut keys: Vec<bot_replychatkey_t> = Vec::new();
        //read the keys, there must be at least one key
        loop {
            //allocate a key
            let mut key = bot_replychatkey_t { flags: 0, string: None, match_: Vec::new() };
            //check for MUST BE PRESENT and MUST BE ABSENT keys
            if PC_CheckTokenString(&mut source, c"&") != 0 {
                key.flags |= RCKFL_AND;
            } else if PC_CheckTokenString(&mut source, c"!") != 0 {
                key.flags |= RCKFL_NOT;
            }
            //special keys
            if PC_CheckTokenString(&mut source, c"name") != 0 {
                key.flags |= RCKFL_NAME;
            } else if PC_CheckTokenString(&mut source, c"female") != 0 {
                key.flags |= RCKFL_GENDERFEMALE;
            } else if PC_CheckTokenString(&mut source, c"male") != 0 {
                key.flags |= RCKFL_GENDERMALE;
            } else if PC_CheckTokenString(&mut source, c"it") != 0 {
                key.flags |= RCKFL_GENDERLESS;
            } else if PC_CheckTokenString(&mut source, c"(") != 0 {
                //match key
                key.flags |= RCKFL_VARIABLES;
                key.match_ = BotLoadMatchPieces(&mut source, c")");
                if key.match_.is_empty() {
                    return Vec::new();
                }
            } else if PC_CheckTokenString(&mut source, c"<") != 0 {
                //bot names
                key.flags |= RCKFL_BOTNAMES;
                let mut namebuffer: Vec<u8> = Vec::new();
                loop {
                    if PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0 {
                        return Vec::new();
                    }
                    StripDoubleQuotes(&mut token.string);
                    if !namebuffer.is_empty() {
                        strcat_vec(&mut namebuffer, b"\\");
                    }
                    strcat_vec(&mut namebuffer, cstr(&token.string).to_bytes());
                    if PC_CheckTokenString(&mut source, c",") == 0 {
                        break;
                    }
                }
                if PC_ExpectTokenString(&mut source, c">") == 0 {
                    return Vec::new();
                }
                key.string = CString::new(namebuffer).ok();
            } else {
                //normal string key
                key.flags |= RCKFL_STRING;
                if PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0 {
                    return Vec::new();
                }
                StripDoubleQuotes(&mut token.string);
                key.string = Some(cstr(&token.string).to_owned());
            }
            keys.push(key);
            //
            PC_CheckTokenString(&mut source, c",");
            if PC_CheckTokenString(&mut source, c"]") != 0 {
                break;
            }
        }
        // the C's list has the last key first
        keys.reverse();
        //
        BotCheckValidReplyChatKeySet(&source, &keys);
        //read the = sign and the priority
        if PC_ExpectTokenString(&mut source, c"=") == 0
            || PC_ExpectTokenType(&mut source, TT_NUMBER, 0, &mut token) == 0
        {
            return Vec::new();
        }
        let priority = token.floatvalue.to_f32();
        //read the leading {
        if PC_ExpectTokenString(&mut source, c"{") == 0 {
            return Vec::new();
        }
        let mut messages: Vec<bot_chatmessage_t> = Vec::new();
        //while the trailing } is not found
        while PC_CheckTokenString(&mut source, c"}") == 0 {
            let Some(chatmessage) = BotLoadChatMessage(&mut source) else {
                return Vec::new();
            };
            messages.push(bot_chatmessage_t { chatmessage, time: (-2 * CHATMESSAGE_RECENTTIME) as f32 });
        }
        // the C puts each chat message and each reply chat at the head of its list
        messages.reverse();
        replychatlist.push(bot_replychat_t { keys, priority, numchatmessages: messages.len() as c_int, messages });
    }
    drop(source);
    replychatlist.reverse();
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    if bot_developer() != 0 {
        BotCheckReplyChatIntegrety(&replychatlist, randomstrings);
    }
    //
    if replychatlist.is_empty() {
        bprint!(PRT_MESSAGE, "no rchats\n");
    }
    //
    replychatlist
}

fn BotLoadInitialChat(
    chatfile: &CStr,
    chatname: &CStr,
    precomp: &mut Precomp,
    randomstrings: &[bot_randomlist_t],
) -> Option<bot_chat_t> {
    let mut token = token_t::default();
    let mut chat = bot_chat_t::default();
    //
    let mut foundchat = qfalse;
    //load the source file
    PC_SetBaseFolder(c"botfiles", precomp);
    let Some(mut source) = LoadSourceFile(chatfile, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", chatfile);
        return None;
    };
    //
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if cstr(&token.string) == c"chat" {
            if PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0 {
                return None;
            }
            StripDoubleQuotes(&mut token.string);
            //after the chat name we expect a opening brace
            if PC_ExpectTokenString(&mut source, c"{") == 0 {
                return None;
            }
            //if the chat name is found
            if Q_stricmp(&cstr(&token.string), chatname) == 0 {
                foundchat = qtrue;
                //read the chat types
                loop {
                    if PC_ExpectAnyToken(&mut source, &mut token) == 0 {
                        return None;
                    }
                    if cstr(&token.string) == c"}" {
                        break;
                    }
                    if cstr(&token.string) != c"type" {
                        SourceError!(&source, c"expected type found %s\n", cstr(&token.string));
                        return None;
                    }
                    //expect the chat type name
                    if PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0
                        || PC_ExpectTokenString(&mut source, c"{") == 0
                    {
                        return None;
                    }
                    StripDoubleQuotes(&mut token.string);
                    let mut chattype = bot_chattype_t {
                        name: [0; MAX_CHATTYPE_NAME as usize],
                        numchatmessages: 0,
                        messages: Vec::new(),
                    };
                    strncpy_into(&mut chattype.name, &token.string);
                    //read the chat messages
                    while PC_CheckTokenString(&mut source, c"}") == 0 {
                        let Some(chatmessage) = BotLoadChatMessage(&mut source) else {
                            return None;
                        };
                        chattype.messages.push(bot_chatmessage_t { chatmessage, time: (-2 * CHATMESSAGE_RECENTTIME) as f32 });
                        //the number of chat messages increased
                        chattype.numchatmessages = chattype.numchatmessages.wrapping_add(1);
                    }
                    // the C puts each at the head of its list
                    chattype.messages.reverse();
                    chat.types.push(chattype);
                }
            } else {
                //skip the bot chat
                let mut indent = 1;
                while indent != 0 {
                    if PC_ExpectAnyToken(&mut source, &mut token) == 0 {
                        return None;
                    }
                    if cstr(&token.string) == c"{" {
                        indent += 1;
                    } else if cstr(&token.string) == c"}" {
                        indent -= 1;
                    }
                }
            }
        } else {
            SourceError!(&source, c"unknown definition %s\n", cstr(&token.string));
            return None;
        }
    }
    //free the source
    drop(source);
    //if the requested character is not found
    if foundchat == 0 {
        bprint!(PRT_ERROR, "couldn't find chat %s in %s\n", chatname, chatfile);
        return None;
    }
    chat.types.reverse();
    //
    bprint!(PRT_MESSAGE, "loaded %s from %s\n", chatname, chatfile);
    //
    if bot_developer() != 0 {
        BotCheckInitialChatIntegrety(&chat, randomstrings);
    }
    //character was read succesfully
    Some(chat)
}

/// drop the chat state's chat (a cached one stays, see the module doc)
fn free_chat_file(cs: &mut bot_chatstate_t, ichatdata: &mut Vec<Option<bot_ichatdata_t>>) {
    if let Some(idx) = cs.chat {
        if idx >= MAX_CLIENTS {
            if let Some(slot) = ichatdata.get_mut(idx) {
                *slot = None;
            }
            while ichatdata.len() > MAX_CLIENTS && ichatdata.last().is_some_and(|d| d.is_none()) {
                ichatdata.pop();
            }
        }
    }
    cs.chat = None;
}

pub(crate) fn BotFreeChatFile(chatstate: c_int, chatai: &mut ChatState) {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };
    free_chat_file(cs, &mut chatai.ichatdata);
}

pub(crate) fn BotLoadChatFile(chatstate: c_int, chatfile: &CStr, chatname: &CStr, bl: &mut BotLibState) -> c_int {
    let BotLibState { chat: chatai, precomp, .. } = bl;
    let ChatState { ichatdata, botchatstates, randomstrings, .. } = chatai;
    let Some(cs) = BotChatStateFromHandle(chatstate, botchatstates) else {
        return BLERR_CANNOTLOADICHAT;
    };
    free_chat_file(cs, ichatdata);
    if ichatdata.len() < MAX_CLIENTS {
        ichatdata.resize_with(MAX_CLIENTS, || None);
    }

    let mut avail: c_int = 0;
    let caching = LibVarGetValue(c"bot_reloadcharacters") == 0.0;
    if caching {
        avail = -1;
        for n in 0..MAX_CLIENTS {
            let Some(d) = &ichatdata[n] else {
                if avail == -1 {
                    avail = n as c_int;
                }
                continue;
            };
            if *chatfile != *cstr(&d.filename) {
                continue;
            }
            if *chatname != *cstr(&d.chatname) {
                continue;
            }
            cs.chat = Some(n);
            return BLERR_NOERROR;
        }

        if avail == -1 {
            bprint!(PRT_FATAL, "ichatdata table full; couldn't load chat %s from %s\n", chatname, chatfile);
            return BLERR_CANNOTLOADICHAT;
        }
    }

    let Some(chat) = BotLoadInitialChat(chatfile, chatname, precomp, randomstrings) else {
        bprint!(PRT_FATAL, "couldn't load chat %s from %s\n", chatname, chatfile);
        return BLERR_CANNOTLOADICHAT;
    };
    let mut d = bot_ichatdata_t { chat, filename: [0; MAX_QPATH], chatname: [0; MAX_QPATH] };
    let slot = if caching {
        Q_strncpyz(&mut d.chatname, chatname);
        Q_strncpyz(&mut d.filename, chatfile);
        avail as usize
    } else {
        match ichatdata[MAX_CLIENTS..].iter().position(|s| s.is_none()) {
            Some(i) => MAX_CLIENTS + i,
            None => {
                ichatdata.push(None);
                ichatdata.len() - 1
            }
        }
    };
    ichatdata[slot] = Some(d);
    cs.chat = Some(slot);

    BLERR_NOERROR
}

/// Expands the message into the chat state's chat message. Returns whether a
/// random string was expanded.
fn BotExpandChatMessage(
    cs: &mut bot_chatstate_t,
    message: &CStr,
    mcontext: c_ulong,
    match_: &bot_match_t,
    vcontext: c_ulong,
    reply: c_int,
    chatai: &ChatState,
) -> c_int {
    let mut temp = [0 as c_char; MSG_SIZE];

    let mut expansion = qfalse;
    let msg = chars(message);
    let mut msgptr = 0usize;
    let mut len: usize = 0;
    //
    while g(&msg, msgptr) != 0 {
        if g(&msg, msgptr) == ESCAPE_CHAR {
            msgptr += 1;
            match g(&msg, msgptr) as u8 {
                b'v' => {
                    //variable
                    msgptr += 1;
                    let mut num: c_int = 0;
                    while g(&msg, msgptr) != 0 && g(&msg, msgptr) != ESCAPE_CHAR {
                        num = num.wrapping_mul(10).wrapping_add(g(&msg, msgptr) as c_int).wrapping_sub(b'0' as c_int);
                        msgptr += 1;
                    }
                    //step over the trailing escape char
                    if g(&msg, msgptr) != 0 {
                        msgptr += 1;
                    }
                    if num > MAX_MATCHVARIABLES {
                        bprint!(PRT_ERROR, "BotConstructChat: message %s variable %d out of range\n", message, num);
                        return qfalse;
                    }
                    // 8 and negative numbers: outside variables[] in the C
                    if num < 0 || num >= MAX_MATCHVARIABLES {
                        continue;
                    }
                    let v = match_.variables[num as usize];
                    if v.offset >= 0 {
                        let off = v.offset as usize;
                        // not past the match string, nor temp (see the module doc)
                        let room = (MSG_SIZE - off).min(MSG_SIZE - 1);
                        let mut i = 0usize;
                        while (i as c_int) < v.length && i < room {
                            temp[i] = match_.string[off + i];
                            i += 1;
                        }
                        temp[i] = 0;
                        //if it's a reply message
                        if reply != 0 {
                            //replace the reply synonyms in the variables
                            BotReplaceReplySynonyms(&mut temp, vcontext, &chatai.synonyms);
                        } else {
                            //replace synonyms in the variable context
                            replace_synonyms(&mut temp, vcontext, &chatai.synonyms);
                        }
                        //
                        let tl = slen(&temp);
                        if len + tl >= MSG_SIZE {
                            bprint!(PRT_ERROR, "BotConstructChat: message %s too long\n", message);
                            return qfalse;
                        }
                        cs.chatmessage[len..len + tl].copy_from_slice(&temp[..tl]);
                        cs.chatmessage[len + tl] = 0;
                        len += tl;
                    }
                }
                b'r' => {
                    //random
                    msgptr += 1;
                    let mut i = 0usize;
                    while g(&msg, msgptr) != 0 && g(&msg, msgptr) != ESCAPE_CHAR {
                        // (the messages are shorter than temp)
                        if i < MSG_SIZE - 1 {
                            temp[i] = g(&msg, msgptr);
                            i += 1;
                        }
                        msgptr += 1;
                    }
                    temp[i] = 0;
                    //step over the trailing escape char
                    if g(&msg, msgptr) != 0 {
                        msgptr += 1;
                    }
                    //find the random keyword
                    let Some(ptr) = RandomString(&cstr(&temp), &chatai.randomstrings) else {
                        bprint!(PRT_ERROR, "BotConstructChat: unknown random string %s\n", cstr(&temp));
                        return qfalse;
                    };
                    let p = chars(ptr);
                    if len + p.len() >= MSG_SIZE {
                        bprint!(PRT_ERROR, "BotConstructChat: message \"%s\" too long\n", message);
                        return qfalse;
                    }
                    cs.chatmessage[len..len + p.len()].copy_from_slice(&p);
                    cs.chatmessage[len + p.len()] = 0;
                    len += p.len();
                    expansion = qtrue;
                }
                _ => {
                    bprint!(PRT_FATAL, "BotConstructChat: message \"%s\" invalid escape char\n", message);
                }
            }
        } else {
            cs.chatmessage[len] = g(&msg, msgptr);
            len += 1;
            msgptr += 1;
            if len >= MSG_SIZE {
                bprint!(PRT_ERROR, "BotConstructChat: message \"%s\" too long\n", message);
                break;
            }
        }
    }
    if len < MSG_SIZE {
        cs.chatmessage[len] = 0;
    } else {
        // one past the chat message: the low byte of the handle after it, as the C writes it
        cs.handle &= !0xff;
    }
    //replace synonyms weighted in the message context
    BotReplaceWeightedSynonyms(&mut cs.chatmessage, mcontext, &chatai.synonyms);
    //return true if a random was expanded
    expansion
}

fn BotConstructChatMessage(
    cs: &mut bot_chatstate_t,
    message: &CStr,
    mcontext: c_ulong,
    match_: &bot_match_t,
    vcontext: c_ulong,
    reply: c_int,
    chatai: &ChatState,
) {
    // one more byte than the C's: its strcpy below can write 257 (module doc)
    let mut srcmessage = [0 as c_char; MSG_SIZE + 1];

    strcpy_bounded(&mut srcmessage, &chars(message));
    let mut i = 0;
    while i < 10 {
        if BotExpandChatMessage(cs, &cstr(&srcmessage), mcontext, match_, vcontext, reply, chatai) == 0 {
            break;
        }
        // the chat message ends at 256 characters (the handle's low byte is 0 then)
        strcpy_bounded(&mut srcmessage, &cs.chatmessage);
        i += 1;
    }
    if i >= 10 {
        bprint!(PRT_WARNING, "too many expansions in chat message\n");
        bprint!(PRT_WARNING, "%s\n", cstr(&cs.chatmessage));
    }
}

/// randomly chooses one of the chat message of the given type
fn BotChooseInitialChatMessage(
    chat: ChatIdx,
    type_: &CStr,
    now: f32,
    ichatdata: &mut [Option<bot_ichatdata_t>],
) -> Option<CString> {
    let chat = &mut ichatdata.get_mut(chat)?.as_mut()?.chat;
    for t in chat.types.iter_mut() {
        if Q_stricmp(&name_cstr(&t.name), type_) == 0 {
            let mut numchatmessages: c_int = 0;
            for m in &t.messages {
                // the C: if (m->time > AAS_Time()) continue;
                if !(m.time > now) {
                    numchatmessages += 1;
                }
            }
            //if all chat messages have been used recently
            if numchatmessages <= 0 {
                let mut besttime: f32 = 0.0;
                let mut bestchatmessage = None;
                for m in &t.messages {
                    if besttime == 0.0 || m.time < besttime {
                        bestchatmessage = Some(m);
                        besttime = m.time;
                    }
                }
                if let Some(m) = bestchatmessage {
                    return Some(m.chatmessage.clone());
                }
            } else {
                //choose a chat message randomly
                let mut n = c_ftoi(random() * numchatmessages as f32);
                for m in t.messages.iter_mut() {
                    // the C: if (m->time > AAS_Time()) continue;
                    if !(m.time > now) {
                        n = n.wrapping_sub(1);
                        if n < 0 {
                            m.time = now + CHATMESSAGE_RECENTTIME as f32;
                            return Some(m.chatmessage.clone());
                        }
                    }
                }
            }
            return None;
        }
    }
    None
}

pub(crate) fn BotNumInitialChats(chatstate: c_int, type_: &CStr, chatai: &mut ChatState) -> c_int {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return 0;
    };
    // no chat loaded: NULL in the C
    let Some(d) = cs.chat.and_then(|idx| chatai.ichatdata.get(idx)).and_then(|d| d.as_ref()) else {
        return 0;
    };

    for t in &d.chat.types {
        if Q_stricmp(&name_cstr(&t.name), type_) == 0 {
            if LibVarGetValue(c"bot_testichat") != 0.0 {
                bprint!(PRT_MESSAGE, "%s has %d chat lines\n", type_, t.numchatmessages);
                bprint!(PRT_MESSAGE, "-------------------\n");
            }
            return t.numchatmessages;
        }
    }
    0
}

/// The C's `if( varN ) { strcat(...); offset = index; length = strlen;
/// index += strlen; }` for each of the eight variables.
fn add_match_vars(match_: &mut bot_match_t, mut index: c_int, vars: [Option<&CStr>; 8]) {
    for (n, var) in vars.into_iter().enumerate() {
        if let Some(var) = var {
            strcat_match(&mut match_.string, &chars(var));
            match_.variables[n].offset = index as c_char;
            match_.variables[n].length = var.to_bytes().len() as c_int;
            index = index.wrapping_add(var.to_bytes().len() as c_int);
        }
    }
}

/// a var NULL in the C: None
pub(crate) fn BotInitialChat(
    chatstate: c_int,
    type_: &CStr,
    mcontext: c_int,
    var0: Option<&CStr>,
    var1: Option<&CStr>,
    var2: Option<&CStr>,
    var3: Option<&CStr>,
    var4: Option<&CStr>,
    var5: Option<&CStr>,
    var6: Option<&CStr>,
    var7: Option<&CStr>,
    bl: &mut BotLibState,
) {
    let BotLibState { chat: chatai, aas, .. } = bl;
    let Some(mut cs) = take_chatstate(chatstate, chatai) else {
        return;
    };
    //if a chat file is loaded
    if let Some(chat) = cs.chat {
        //choose a chat message randomly of the given type
        let now = AAS_Time(aas);
        //if there's a message of the given type
        if let Some(message) = BotChooseInitialChatMessage(chat, type_, now, &mut chatai.ichatdata) {
            //
            let mut match_ = bot_match_t::default();
            add_match_vars(&mut match_, 0, [var0, var1, var2, var3, var4, var5, var6, var7]);
            //
            BotConstructChatMessage(&mut cs, &message, mcontext as c_long as c_ulong, &match_, 0, qfalse, chatai);
        }
    }
    chatai.botchatstates[chatstate as usize] = Some(cs);
}

/// a var NULL in the C: None
pub(crate) fn BotReplyChat(
    chatstate: c_int,
    message: &CStr,
    mcontext: c_int,
    vcontext: c_int,
    var0: Option<&CStr>,
    var1: Option<&CStr>,
    var2: Option<&CStr>,
    var3: Option<&CStr>,
    var4: Option<&CStr>,
    var5: Option<&CStr>,
    var6: Option<&CStr>,
    var7: Option<&CStr>,
    bl: &mut BotLibState,
) -> c_int {
    let BotLibState { chat: chatai, aas, .. } = bl;
    let Some(mut cs) = take_chatstate(chatstate, chatai) else {
        return qfalse;
    };
    let now = AAS_Time(aas);
    let vars = [var0, var1, var2, var3, var4, var5, var6, var7];
    let r = reply_chat(&mut cs, message, mcontext, vcontext, vars, now, chatai);
    chatai.botchatstates[chatstate as usize] = Some(cs);
    r
}

fn reply_chat(
    cs: &mut bot_chatstate_t,
    message: &CStr,
    mcontext: c_int,
    vcontext: c_int,
    vars: [Option<&CStr>; 8],
    now: f32,
    chatai: &mut ChatState,
) -> c_int {
    let mut match_ = bot_match_t::default();
    let mut bestmatch = bot_match_t::default();
    // a strcpy into the 256-byte match string in the C
    strcpy_bounded(&mut match_.string, &chars(message));
    let mut bestpriority: c_int = -1;
    let mut best: Option<(usize, usize)> = None;
    //go through all the reply chats
    for (ri, rchat) in chatai.replychats.iter().enumerate() {
        let mut found = qfalse;
        for key in &rchat.keys {
            let f = key.flags;
            let mut res = qfalse;
            let keystr = key.string.as_deref().map(chars);
            //get the match result
            if f & RCKFL_NAME != 0 {
                res = (string_contains(&chars(message), &cs.name, qfalse) != -1) as c_int;
            } else if f & RCKFL_BOTNAMES != 0 {
                res = keystr.is_some_and(|k| string_contains(&k, &cs.name, qfalse) != -1) as c_int;
            } else if f & RCKFL_GENDERFEMALE != 0 {
                res = (cs.gender == CHAT_GENDERFEMALE) as c_int;
            } else if f & RCKFL_GENDERMALE != 0 {
                res = (cs.gender == CHAT_GENDERMALE) as c_int;
            } else if f & RCKFL_GENDERLESS != 0 {
                res = (cs.gender == CHAT_GENDERLESS) as c_int;
            } else if f & RCKFL_VARIABLES != 0 {
                res = StringsMatch(&key.match_, &mut match_);
            } else if f & RCKFL_STRING != 0 {
                res = keystr.is_some_and(|k| StringContainsWord(&chars(message), 0, &k, qfalse).is_some()) as c_int;
            }
            //if the key must be present
            if f & RCKFL_AND != 0 {
                if res == 0 {
                    found = qfalse;
                    break;
                }
            }
            //if the key must be absent
            else if f & RCKFL_NOT != 0 {
                if res != 0 {
                    found = qfalse;
                    break;
                }
            } else if res != 0 {
                found = qtrue;
            }
        }
        //
        if found != 0 && rchat.priority > bestpriority as f32 {
            let mut numchatmessages: c_int = 0;
            for m in &rchat.messages {
                // the C: if (m->time > AAS_Time()) continue;
                if !(m.time > now) {
                    numchatmessages += 1;
                }
            }
            let num = c_ftoi(random() * numchatmessages as f32);
            // (the C's loop picks the num'th message, recent or not)
            let mi = num.max(0) as usize;
            //if the reply chat has a message
            if mi < rchat.messages.len() {
                bestmatch = match_;
                best = Some((ri, mi));
                bestpriority = c_ftoi(rchat.priority);
            }
        }
    }
    if let Some((ri, mi)) = best {
        let index = slen(&bestmatch.string) as c_int;
        add_match_vars(&mut bestmatch, index, vars);
        if LibVarGetValue(c"bot_testrchat") != 0.0 {
            for m in &chatai.replychats[ri].messages {
                BotConstructChatMessage(
                    cs,
                    &m.chatmessage,
                    mcontext as c_long as c_ulong,
                    &bestmatch,
                    vcontext as c_long as c_ulong,
                    qtrue,
                    chatai,
                );
                BotRemoveTildes(&mut cs.chatmessage);
                bprint!(PRT_MESSAGE, "%s\n", cstr(&cs.chatmessage));
            }
        } else {
            let m = &mut chatai.replychats[ri].messages[mi];
            m.time = now + CHATMESSAGE_RECENTTIME as f32;
            let chatmessage = m.chatmessage.clone();
            BotConstructChatMessage(
                cs,
                &chatmessage,
                mcontext as c_long as c_ulong,
                &bestmatch,
                vcontext as c_long as c_ulong,
                qtrue,
                chatai,
            );
        }
        return qtrue;
    }
    qfalse
}

pub(crate) fn BotChatLength(chatstate: c_int, chatai: &mut ChatState) -> c_int {
    match BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) {
        Some(cs) => slen(&cs.chatmessage) as c_int,
        None => 0,
    }
}

pub(crate) fn BotEnterChat(chatstate: c_int, clientto: c_int, sendto: c_int, chatai: &mut ChatState) {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };

    if slen(&cs.chatmessage) != 0 {
        BotRemoveTildes(&mut cs.chatmessage);
        if LibVarGetValue(c"bot_testichat") != 0.0 {
            bprint!(PRT_MESSAGE, "%s\n", cstr(&cs.chatmessage));
        } else {
            match sendto {
                CHAT_TEAM => EA_Command(cs.client, &va!(c"say_team %s", cstr(&cs.chatmessage))),
                CHAT_TELL => EA_Command(cs.client, &va!(c"tell %d %s", clientto, cstr(&cs.chatmessage))),
                //CHAT_ALL
                _ => EA_Command(cs.client, &va!(c"say %s", cstr(&cs.chatmessage))),
            }
        }
        //clear the chat message from the state
        cs.chatmessage[0] = 0;
    }
}

/// size = buf.len()
pub(crate) fn BotGetChatMessage(chatstate: c_int, buf: &mut [c_char], chatai: &mut ChatState) {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };

    BotRemoveTildes(&mut cs.chatmessage);
    // a size below 1: the C copies (size_t)-1 bytes
    if let Some(n) = buf.len().checked_sub(1) {
        strncpy_into(&mut buf[..n], &cs.chatmessage);
        buf[n] = 0;
    }
    //clear the chat message from the state
    cs.chatmessage[0] = 0;
}

pub(crate) fn BotSetChatGender(chatstate: c_int, gender: c_int, chatai: &mut ChatState) {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };
    cs.gender = match gender {
        CHAT_GENDERFEMALE => CHAT_GENDERFEMALE,
        CHAT_GENDERMALE => CHAT_GENDERMALE,
        _ => CHAT_GENDERLESS,
    };
}

pub(crate) fn BotSetChatName(chatstate: c_int, name: &CStr, client: c_int, chatai: &mut ChatState) {
    let Some(cs) = BotChatStateFromHandle(chatstate, &mut chatai.botchatstates) else {
        return;
    };
    cs.client = client;
    cs.name = [0; 32];
    strncpy_into(&mut cs.name, &chars(name));
    cs.name[31] = 0;
}

pub(crate) fn BotAllocChatState(chatai: &mut ChatState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if chatai.botchatstates[i].is_none() {
            chatai.botchatstates[i] = Some(Box::new(bot_chatstate_t {
                gender: 0,
                client: 0,
                name: [0; 32],
                chatmessage: [0; MSG_SIZE],
                handle: 0,
                messages: Vec::new(),
                numconsolemessages: 0,
                chat: None,
            }));
            return i as c_int;
        }
    }
    0
}

pub(crate) fn BotFreeChatState(handle: c_int, chatai: &mut ChatState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "chat state handle %d out of range\n", handle);
        return;
    }
    let Some(cs) = chatai.botchatstates[handle as usize].as_deref_mut() else {
        bprint!(PRT_FATAL, "invalid chat state %d\n", handle);
        return;
    };
    if LibVarGetValue(c"bot_reloadcharacters") != 0.0 {
        free_chat_file(cs, &mut chatai.ichatdata);
    }
    //free all the console messages left in the chat state
    chatai.freeconsolemessages += cs.messages.len();
    chatai.botchatstates[handle as usize] = None;
}

pub(crate) fn BotSetupChatAI(bl: &mut BotLibState) -> c_int {
    let BotLibState { chat: chatai, precomp, .. } = bl;
    let mut file = LibVarString(c"synfile", c"syn.c");
    chatai.synonyms = BotLoadSynonyms(&file, precomp);
    file = LibVarString(c"rndfile", c"rnd.c");
    chatai.randomstrings = BotLoadRandomStrings(&file, precomp);
    file = LibVarString(c"matchfile", c"match.c");
    chatai.matchtemplates = BotLoadMatchTemplates(&file, precomp);
    //
    if LibVarValue(c"nochat", c"0") == 0.0 {
        file = LibVarString(c"rchatfile", c"rchat.c");
        chatai.replychats = BotLoadReplyChat(&file, precomp, &chatai.randomstrings);
    }

    InitConsoleMessageHeap(chatai);

    BLERR_NOERROR
}

pub(crate) fn BotShutdownChatAI(chatai: &mut ChatState) {
    //free all remaining chat states
    for i in 0..MAX_CLIENTS {
        if chatai.botchatstates[i].is_some() {
            BotFreeChatState(i as c_int, chatai);
        }
    }
    //free all cached chats
    for d in chatai.ichatdata.iter_mut().take(MAX_CLIENTS) {
        *d = None;
    }
    chatai.freeconsolemessages = 0;
    chatai.matchtemplates = Vec::new();
    chatai.randomstrings = Vec::new();
    chatai.synonyms = Vec::new();
    chatai.replychats = Vec::new();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A replacement that would take the string past MAX_MESSAGE_SIZE is not
    /// made (the C writes past the buffer); the ones before it are.
    #[test]
    fn replace_words_stops_at_the_message_size() {
        let mut buf = [0x55 as c_char; 2 * MSG_SIZE];
        let words = "a ".repeat(100);
        for (d, s) in buf.iter_mut().zip(words.bytes().chain([0])) {
            *d = s as c_char;
        }
        let syn = b"a\0".map(|b| b as c_char);
        let rep = b"abcd\0".map(|b| b as c_char);
        StringReplaceWords(&mut buf, &syn, &rep);
        let len = slen(&buf);
        assert!(len < MSG_SIZE, "{len}");
        // 100 words of 2 bytes, each 3 longer once replaced: 18 fit
        assert_eq!(len, 200 + 3 * 18);
        assert!(buf[MSG_SIZE..].iter().all(|&b| b == 0x55));
    }
}
