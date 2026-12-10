//! be_ai_chat.c: the bots' chat: console messages queued per chat state,
//! synonyms, random strings, match templates (which recognise what was
//! said and pull variables out of it), reply chats, and the initial chats
//! of each bot character, all read from the bot files with the
//! precompiler. Synonym, random and initial chat lists are built in two
//! passes, the second packing each struct with its string in one block
//! (`PACKED_STRLEN`, the tree's patch keeps the next struct pointer
//! aligned); the port lays them out byte for byte the same.
//!
//! Found in the C, and what the port does instead:
//! - `BotLoadSynonyms` reports "missing }" through `SourceError` after
//!   `FreeSource`, reading the freed source; the port reports it before
//!   freeing the source.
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
//!   name buffer; the port cuts them at 255 characters.
//! - `StringReplaceWords` grows the string in place without a bound, past
//!   the end of its buffer when the replacements add up. Every buffer it
//!   gets is MAX_MESSAGE_SIZE (the chat code's, and the game's console
//!   message through BotReplaceSynonyms; the engine cuts a QVM's further at
//!   its data segment), so the port stops replacing where the result would
//!   no longer fit in MAX_MESSAGE_SIZE with its terminator.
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

use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CStr};
use std::mem::{offset_of, size_of, zeroed};

use crate::l_libvar::{LibVarGetValue, LibVarString, LibVarValue};
use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetClearedMemory};
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_main::AAS_Time;
use crate::be_ea::EA_Command;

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

/// be_ai_chat.c's globals: the subsystem's state, taken from
/// [`CHATAI`] by its entry points and passed down as the last parameter.
pub struct ChatState {
    pub ichatdata: [*mut bot_ichatdata_t; MAX_CLIENTS],
    pub botchatstates: [*mut bot_chatstate_t; MAX_CLIENTS + 1],
    /// console message heap
    pub consolemessageheap: *mut bot_consolemessage_t,
    pub freeconsolemessages: *mut bot_consolemessage_t,
    /// list with match strings
    pub matchtemplates: *mut bot_matchtemplate_t,
    /// list with synonyms
    pub synonyms: *mut bot_synonymlist_t,
    /// list with random strings
    pub randomstrings: *mut bot_randomlist_t,
    /// reply chats
    pub replychats: *mut bot_replychat_t,
}

impl ChatState {
    pub const fn new() -> Self {
        ChatState {
            ichatdata: [null_mut(); MAX_CLIENTS],
            botchatstates: [null_mut(); MAX_CLIENTS + 1],
            consolemessageheap: null_mut(),
            freeconsolemessages: null_mut(),
            matchtemplates: null_mut(),
            synonyms: null_mut(),
            randomstrings: null_mut(),
            replychats: null_mut(),
        }
    }
}

pub static CHATAI: q3shared::global::Global<ChatState> = q3shared::global::Global::new(ChatState::new());

/// q_shared.h's `random()`: `((rand () & 0x7fff) / ((float)0x7fff))`
#[inline]
unsafe fn random() -> f32 {
    (rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// `PAD( strlen( s ) + 1, sizeof( void * ) )`
#[inline]
unsafe fn PACKED_STRLEN(s: *const c_char) -> usize {
    (strlen(s) + 1 + size_of::<*mut c_void>() - 1) & !(size_of::<*mut c_void>() - 1)
}

#[inline]
unsafe fn streq(a: *const c_char, b: &CStr) -> bool {
    strcmp(a, b.as_ptr()) == 0
}

/// `int += size_t`, as the C's sizes are ints
#[inline]
fn add_size(size: c_int, n: usize) -> c_int {
    (size as usize).wrapping_add(n) as c_int
}

/// strcat bounded by the 256-byte match string
unsafe fn strcat_match(dest: *mut c_char, src: *const c_char) {
    let l = strlen(dest);
    if l < MSG_SIZE - 1 {
        strcpy_bounded(dest.add(l), src, MSG_SIZE - l);
    }
}

pub(crate) unsafe fn BotChatStateFromHandle(handle: c_int, chatai: &mut ChatState) -> *mut bot_chatstate_t {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "chat state handle %d out of range\n", handle);
        return null_mut();
    }
    if chatai.botchatstates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid chat state %d\n", handle);
        return null_mut();
    }
    chatai.botchatstates[handle as usize]
}

/// initialize the heap with unused console messages
pub(crate) unsafe fn InitConsoleMessageHeap(chatai: &mut ChatState) {
    if !chatai.consolemessageheap.is_null() {
        FreeMemory(chatai.consolemessageheap as *mut c_void);
    }
    //
    let mut max_messages = c_ftoi(LibVarValue(cs!("max_messages"), cs!("1024")));
    // below 1 the C writes outside the heap
    if max_messages < 1 {
        max_messages = 1;
    }
    let max = max_messages as usize;
    chatai.consolemessageheap =
        GetClearedHunkMemory((max_messages as c_ulong).wrapping_mul(size_of::<bot_consolemessage_t>() as c_ulong))
            as *mut bot_consolemessage_t;
    let heap = chatai.consolemessageheap;
    (*heap).prev = null_mut();
    (*heap).next = heap.wrapping_add(1);
    for i in 1..max.saturating_sub(1) {
        (*heap.add(i)).prev = heap.add(i - 1);
        (*heap.add(i)).next = heap.add(i + 1);
    }
    (*heap.add(max - 1)).prev = heap.wrapping_add(max).wrapping_sub(2);
    (*heap.add(max - 1)).next = null_mut();
    //pointer to the free console messages
    chatai.freeconsolemessages = chatai.consolemessageheap;
}

/// allocate one console message from the heap
pub(crate) unsafe fn AllocConsoleMessage(chatai: &mut ChatState) -> *mut bot_consolemessage_t {
    let message = chatai.freeconsolemessages;
    if !chatai.freeconsolemessages.is_null() {
        chatai.freeconsolemessages = (*chatai.freeconsolemessages).next;
    }
    if !chatai.freeconsolemessages.is_null() {
        (*chatai.freeconsolemessages).prev = null_mut();
    }
    message
}

/// deallocate one console message from the heap
pub(crate) unsafe fn FreeConsoleMessage(message: *mut bot_consolemessage_t, chatai: &mut ChatState) {
    if !chatai.freeconsolemessages.is_null() {
        (*chatai.freeconsolemessages).prev = message;
    }
    (*message).prev = null_mut();
    (*message).next = chatai.freeconsolemessages;
    chatai.freeconsolemessages = message;
}

pub(crate) unsafe fn bot_remove_console_message(chatstate: c_int, handle: c_int, chatai: &mut ChatState) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }

    let mut m = (*cs).firstmessage;
    while !m.is_null() {
        let nextm = (*m).next;
        if (*m).handle == handle {
            if !(*m).next.is_null() {
                (*(*m).next).prev = (*m).prev;
            } else {
                (*cs).lastmessage = (*m).prev;
            }
            if !(*m).prev.is_null() {
                (*(*m).prev).next = (*m).next;
            } else {
                (*cs).firstmessage = (*m).next;
            }

            FreeConsoleMessage(m, chatai);
            (*cs).numconsolemessages = (*cs).numconsolemessages.wrapping_sub(1);
            break;
        }
        m = nextm;
    }
}

/// `bot_remove_console_message` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotRemoveConsoleMessage(chatstate: c_int, handle: c_int) {
    bot_remove_console_message(chatstate, handle, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_queue_console_message(
    chatstate: c_int,
    type_: c_int,
    message: *mut c_char,
    chatai: &mut ChatState,
) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }

    let m = AllocConsoleMessage(chatai);
    if m.is_null() {
        bprint!(PRT_ERROR, "empty console message heap\n");
        return;
    }
    (*cs).handle = (*cs).handle.wrapping_add(1);
    if (*cs).handle <= 0 || (*cs).handle > 8192 {
        (*cs).handle = 1;
    }
    (*m).handle = (*cs).handle;
    (*m).time = AAS_Time();
    (*m).type_ = type_;
    strncpy((*m).message.as_mut_ptr(), message, MSG_SIZE);
    (*m).next = null_mut();
    if !(*cs).lastmessage.is_null() {
        (*(*cs).lastmessage).next = m;
        (*m).prev = (*cs).lastmessage;
        (*cs).lastmessage = m;
    } else {
        (*cs).lastmessage = m;
        (*cs).firstmessage = m;
        (*m).prev = null_mut();
    }
    (*cs).numconsolemessages = (*cs).numconsolemessages.wrapping_add(1);
}

/// `bot_queue_console_message` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: *mut c_char) {
    bot_queue_console_message(chatstate, type_, message, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_next_console_message(
    chatstate: c_int,
    cm: *mut bot_consolemessage_t,
    chatai: &mut ChatState,
) -> c_int {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return 0;
    }
    if !(*cs).firstmessage.is_null() {
        // Copy the message but not the list links: cm is in the game
        // module's memory, and in a 32-bit QVM its pointers are 4 bytes, so
        // the engine's view of the struct is longer than the QVM's. The QVM
        // also only aligns cm to 4, so copy bytes rather than members.
        std::ptr::copy_nonoverlapping(
            (*cs).firstmessage as *const u8,
            cm as *mut u8,
            offset_of!(bot_consolemessage_t, message) + MSG_SIZE,
        );
        return (*(*cs).firstmessage).handle;
    }
    0
}

/// `bot_next_console_message` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotNextConsoleMessage(chatstate: c_int, cm: *mut bot_consolemessage_t) -> c_int {
    bot_next_console_message(chatstate, cm, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_num_console_messages(chatstate: c_int, chatai: &mut ChatState) -> c_int {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return 0;
    }
    (*cs).numconsolemessages
}

/// `bot_num_console_messages` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotNumConsoleMessages(chatstate: c_int) -> c_int {
    bot_num_console_messages(chatstate, crate::be_ai_chat::CHATAI.get())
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

pub(crate) unsafe fn BotRemoveTildes(message: *mut c_char) {
    //remove all tildes from the chat message
    let mut i = 0usize;
    while *message.add(i) != 0 {
        if *message.add(i) == ch(b'~') {
            memmove(message.add(i) as *mut c_void, message.add(i + 1) as *const c_void, strlen(message.add(i + 1)) + 1);
        }
        i += 1;
    }
}

pub(crate) unsafe fn UnifyWhiteSpaces(string: *mut c_char) {
    let mut ptr = string;
    let mut oldptr = string;
    while *ptr != 0 {
        while *ptr != 0 && IsWhiteSpace(*ptr) != 0 {
            ptr = ptr.add(1);
        }
        if ptr > oldptr {
            //if not at the start and not at the end of the string
            //write only one space
            if oldptr > string && *ptr != 0 {
                *oldptr = ch(b' ');
                oldptr = oldptr.add(1);
            }
            //remove all other white spaces
            if ptr > oldptr {
                memmove(oldptr as *mut c_void, ptr as *const c_void, strlen(ptr) + 1);
            }
        }
        while *ptr != 0 && IsWhiteSpace(*ptr) == 0 {
            ptr = ptr.add(1);
        }
        oldptr = ptr;
    }
}

/// toupper of a (signed) char, as the C passes it
#[inline]
unsafe fn up(c: c_char) -> c_int {
    toupper(c as c_int)
}

pub(crate) unsafe fn StringContains(mut str1: *mut c_char, str2: *mut c_char, casesensitive: c_int) -> c_int {
    if str1.is_null() || str2.is_null() {
        return -1;
    }

    let len = strlen(str1).wrapping_sub(strlen(str2)) as c_int;
    let mut index = 0;
    let mut i = 0;
    while i <= len {
        let mut j = 0usize;
        while *str2.add(j) != 0 {
            if casesensitive != 0 {
                if *str1.add(j) != *str2.add(j) {
                    break;
                }
            } else if up(*str1.add(j)) != up(*str2.add(j)) {
                break;
            }
            j += 1;
        }
        if *str2.add(j) == 0 {
            return index;
        }
        i += 1;
        str1 = str1.add(1);
        index += 1;
    }
    -1
}

#[inline]
fn word_end(c: c_char) -> bool {
    c == 0 || c == ch(b' ') || c == ch(b'.') || c == ch(b',') || c == ch(b'!')
}

pub(crate) unsafe fn StringContainsWord(mut str1: *mut c_char, str2: *mut c_char, casesensitive: c_int) -> *mut c_char {
    let len = strlen(str1).wrapping_sub(strlen(str2)) as c_int;
    let mut i = 0;
    while i <= len {
        //if not at the start of the string
        if i != 0 {
            //skip to the start of the next word
            while *str1 != 0 && *str1 != ch(b' ') && *str1 != ch(b'.') && *str1 != ch(b',') && *str1 != ch(b'!') {
                str1 = str1.add(1);
            }
            if *str1 == 0 {
                break;
            }
            str1 = str1.add(1);
        }
        //compare the word
        let mut j = 0usize;
        while *str2.add(j) != 0 {
            if casesensitive != 0 {
                if *str1.add(j) != *str2.add(j) {
                    break;
                }
            } else if up(*str1.add(j)) != up(*str2.add(j)) {
                break;
            }
            j += 1;
        }
        //if there was a word match
        if *str2.add(j) == 0 {
            //if the first string has an end of word
            if word_end(*str1.add(j)) {
                return str1;
            }
        }
        i += 1;
        // at the terminator the C steps past it and reads on
        if *str1 == 0 {
            break;
        }
        str1 = str1.add(1);
    }
    null_mut()
}

pub(crate) unsafe fn StringReplaceWords(string: *mut c_char, synonym: *mut c_char, replacement: *mut c_char) {
    //find the synonym in the string
    let mut str_ = StringContainsWord(string, synonym, qfalse);
    //if the synonym occured in the string
    while !str_.is_null() {
        //if the synonym isn't part of the replacement which is already in the string
        //usefull for abreviations
        let mut str2 = StringContainsWord(string, replacement, qfalse);
        while !str2.is_null() {
            if str2 <= str_ && str_ < str2.add(strlen(replacement)) {
                break;
            }
            str2 = StringContainsWord(str2.add(1), replacement, qfalse);
        }
        if str2.is_null() {
            // not past the MAX_MESSAGE_SIZE buffer (see the module doc)
            if strlen(string) - strlen(synonym) + strlen(replacement) >= MSG_SIZE {
                break;
            }
            memmove(
                str_.add(strlen(replacement)) as *mut c_void,
                str_.add(strlen(synonym)) as *const c_void,
                strlen(str_.add(strlen(synonym))) + 1,
            );
            //append the synonum replacement
            std::ptr::copy_nonoverlapping(replacement, str_, strlen(replacement));
        }
        //find the next synonym in the string
        str_ = StringContainsWord(str_.add(strlen(replacement)), synonym, qfalse);
    }
}

pub(crate) unsafe fn BotLoadSynonyms(filename: *mut c_char) -> *mut bot_synonymlist_t {
    let mut contextlevel: c_int;
    let mut numsynonyms: c_int;
    let mut context: c_ulong;
    let mut contextstack: [c_ulong; 32] = [0; 32];
    let mut ptr: *mut c_char = null_mut();
    let mut source: *mut source_t;
    let mut token: token_t = zeroed();
    let mut synlist: *mut bot_synonymlist_t;
    let mut lastsyn: *mut bot_synonymlist_t;
    let mut syn: *mut bot_synonymlist_t;
    let mut synonym: *mut bot_synonym_t;
    let mut lastsynonym: *mut bot_synonym_t;

    let mut size: c_int = 0;
    synlist = null_mut(); //make compiler happy
    syn = null_mut(); //make compiler happy
    synonym = null_mut(); //make compiler happy
                          //the synonyms are parsed in two phases
    for pass in 0..2 {
        //
        if pass != 0 && size != 0 {
            ptr = GetClearedHunkMemory(size as c_ulong) as *mut c_char;
        }
        //
        PC_SetBaseFolder(BOTFILESBASEFOLDER.as_ptr() as *mut c_char);
        source = LoadSourceFile(filename);
        if source.is_null() {
            bprint!(PRT_ERROR, "counldn't load %s\n", filename);
            return null_mut();
        }
        //
        context = 0;
        contextlevel = 0;
        synlist = null_mut(); //list synonyms
        lastsyn = null_mut(); //last synonym in the list
                              //
        while PC_ReadToken(source, &mut token) != 0 {
            if token.type_ == TT_NUMBER {
                context |= token.intvalue;
                contextstack[contextlevel as usize] = token.intvalue;
                contextlevel += 1;
                if contextlevel >= 32 {
                    SourceError!(source, c"more than 32 context levels".as_ptr());
                    FreeSource(source);
                    return null_mut();
                }
                if PC_ExpectTokenString(source, cs!("{")) == 0 {
                    FreeSource(source);
                    return null_mut();
                }
            } else if token.type_ == TT_PUNCTUATION {
                if streq(token.string.as_ptr(), c"}") {
                    contextlevel -= 1;
                    if contextlevel < 0 {
                        SourceError!(source, c"too many }".as_ptr());
                        FreeSource(source);
                        return null_mut();
                    }
                    context &= !contextstack[contextlevel as usize];
                } else if streq(token.string.as_ptr(), c"[") {
                    size = add_size(size, size_of::<bot_synonymlist_t>());
                    if pass != 0 {
                        syn = ptr as *mut bot_synonymlist_t;
                        ptr = ptr.add(size_of::<bot_synonymlist_t>());
                        (*syn).context = context;
                        (*syn).firstsynonym = null_mut();
                        (*syn).next = null_mut();
                        if !lastsyn.is_null() {
                            (*lastsyn).next = syn;
                        } else {
                            synlist = syn;
                        }
                        lastsyn = syn;
                    }
                    numsynonyms = 0;
                    lastsynonym = null_mut();
                    loop {
                        if PC_ExpectTokenString(source, cs!("(")) == 0
                            || PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0
                        {
                            FreeSource(source);
                            return null_mut();
                        }
                        StripDoubleQuotes(token.string.as_mut_ptr());
                        if strlen(token.string.as_ptr()) == 0 {
                            SourceError!(source, c"empty string".as_ptr(), token.string.as_ptr());
                            FreeSource(source);
                            return null_mut();
                        }
                        size = add_size(size, size_of::<bot_synonym_t>() + PACKED_STRLEN(token.string.as_ptr()));
                        if pass != 0 {
                            synonym = ptr as *mut bot_synonym_t;
                            ptr = ptr.add(size_of::<bot_synonym_t>());
                            (*synonym).string = ptr;
                            ptr = ptr.add(PACKED_STRLEN(token.string.as_ptr()));
                            strcpy((*synonym).string, token.string.as_ptr());
                            //
                            if !lastsynonym.is_null() {
                                (*lastsynonym).next = synonym;
                            } else {
                                (*syn).firstsynonym = synonym;
                            }
                            lastsynonym = synonym;
                        }
                        numsynonyms += 1;
                        if PC_ExpectTokenString(source, cs!(",")) == 0
                            || PC_ExpectTokenType(source, TT_NUMBER, 0, &mut token) == 0
                            || PC_ExpectTokenString(source, cs!(")")) == 0
                        {
                            FreeSource(source);
                            return null_mut();
                        }
                        if pass != 0 {
                            (*synonym).weight = token.floatvalue.to_f32();
                            (*syn).totalweight += (*synonym).weight;
                        }
                        if PC_CheckTokenString(source, cs!("]")) != 0 {
                            break;
                        }
                        if PC_ExpectTokenString(source, cs!(",")) == 0 {
                            FreeSource(source);
                            return null_mut();
                        }
                    }
                    if numsynonyms < 2 {
                        SourceError!(source, c"synonym must have at least two entries\n".as_ptr());
                        FreeSource(source);
                        return null_mut();
                    }
                } else {
                    SourceError!(source, c"unexpected %s".as_ptr(), token.string.as_ptr());
                    FreeSource(source);
                    return null_mut();
                }
            }
        }
        //
        // the C reports this after FreeSource, from the freed source
        if contextlevel > 0 {
            SourceError!(source, c"missing }".as_ptr());
            FreeSource(source);
            return null_mut();
        }
        FreeSource(source);
    }
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    //BotDumpSynonymList(synlist);
    //
    synlist
}

/// replace all the synonyms in the string
pub(crate) unsafe fn bot_replace_synonyms(string: *mut c_char, context: c_ulong, chatai: &mut ChatState) {
    let mut syn = chatai.synonyms;
    while !syn.is_null() {
        if (*syn).context & context != 0 {
            let mut synonym = (*(*syn).firstsynonym).next;
            while !synonym.is_null() {
                StringReplaceWords(string, (*synonym).string, (*(*syn).firstsynonym).string);
                synonym = (*synonym).next;
            }
        }
        syn = (*syn).next;
    }
}

/// `bot_replace_synonyms` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotReplaceSynonyms(string: *mut c_char, context: c_ulong) {
    bot_replace_synonyms(string, context, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn BotReplaceWeightedSynonyms(string: *mut c_char, context: c_ulong, chatai: &mut ChatState) {
    let mut syn = chatai.synonyms;
    while !syn.is_null() {
        'next: {
            if (*syn).context & context == 0 {
                break 'next;
            }
            //choose a weighted random replacement synonym
            let weight = random() * (*syn).totalweight;
            if weight == 0.0 {
                break 'next;
            }
            let mut curweight: f32 = 0.0;
            let mut replacement = (*syn).firstsynonym;
            while !replacement.is_null() {
                curweight += (*replacement).weight;
                if weight < curweight {
                    break;
                }
                replacement = (*replacement).next;
            }
            if replacement.is_null() {
                break 'next;
            }
            //replace all synonyms with the replacement
            let mut synonym = (*syn).firstsynonym;
            while !synonym.is_null() {
                if synonym != replacement {
                    StringReplaceWords(string, (*synonym).string, (*replacement).string);
                }
                synonym = (*synonym).next;
            }
        }
        syn = (*syn).next;
    }
}

pub(crate) unsafe fn BotReplaceReplySynonyms(string: *mut c_char, context: c_ulong, chatai: &mut ChatState) {
    let mut str1 = string;
    while *str1 != 0 {
        //go to the start of the next word
        while *str1 != 0 && *str1 <= ch(b' ') {
            str1 = str1.add(1);
        }
        if *str1 == 0 {
            break;
        }
        //
        let mut syn = chatai.synonyms;
        while !syn.is_null() {
            if (*syn).context & context == 0 {
                syn = (*syn).next;
                continue;
            }
            let mut synonym = (*(*syn).firstsynonym).next;
            while !synonym.is_null() {
                //if the synonym is not at the front of the string continue
                let str2 = StringContainsWord(str1, (*synonym).string, qfalse);
                if str2.is_null() || str2 != str1 {
                    synonym = (*synonym).next;
                    continue;
                }
                //
                let replacement = (*(*syn).firstsynonym).string;
                //if the replacement IS in front of the string continue
                let str2 = StringContainsWord(str1, replacement, qfalse);
                if !str2.is_null() && str2 == str1 {
                    synonym = (*synonym).next;
                    continue;
                }
                //
                memmove(
                    str1.add(strlen(replacement)) as *mut c_void,
                    str1.add(strlen((*synonym).string)) as *const c_void,
                    strlen(str1.add(strlen((*synonym).string))) + 1,
                );
                //append the synonum replacement
                std::ptr::copy_nonoverlapping(replacement, str1, strlen(replacement));
                //
                break;
            }
            //if a synonym has been replaced
            if !synonym.is_null() {
                break;
            }
            syn = (*syn).next;
        }
        //skip over this word
        while *str1 != 0 && *str1 > ch(b' ') {
            str1 = str1.add(1);
        }
        if *str1 == 0 {
            break;
        }
    }
}

pub(crate) unsafe fn BotLoadChatMessage(source: *mut source_t, chatmessagestring: *mut c_char) -> c_int {
    let mut token: token_t = zeroed();

    let ptr = chatmessagestring;
    *ptr = 0;
    //
    loop {
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return qfalse;
        }
        //fixed string
        if token.type_ == TT_STRING {
            StripDoubleQuotes(token.string.as_mut_ptr());
            if strlen(ptr) + strlen(token.string.as_ptr()) + 1 > MSG_SIZE {
                SourceError!(source, c"chat message too long\n".as_ptr());
                return qfalse;
            }
            strcat(ptr, token.string.as_ptr());
        }
        //variable string
        else if token.type_ == TT_NUMBER && (token.subtype & TT_INTEGER) != 0 {
            if strlen(ptr) + 7 > MSG_SIZE {
                SourceError!(source, c"chat message too long\n".as_ptr());
                return qfalse;
            }
            sprintf(
                ptr.add(strlen(ptr)),
                c"%cv%ld%c".as_ptr(),
                ESCAPE_CHAR as c_int,
                token.intvalue as c_long,
                ESCAPE_CHAR as c_int,
            );
        }
        //random string
        else if token.type_ == TT_NAME {
            if strlen(ptr) + 7 > MSG_SIZE {
                SourceError!(source, c"chat message too long\n".as_ptr());
                return qfalse;
            }
            sprintf(
                ptr.add(strlen(ptr)),
                c"%cr%s%c".as_ptr(),
                ESCAPE_CHAR as c_int,
                token.string.as_ptr(),
                ESCAPE_CHAR as c_int,
            );
        } else {
            SourceError!(source, c"unknown message component %s\n".as_ptr(), token.string.as_ptr());
            return qfalse;
        }
        if PC_CheckTokenString(source, cs!(";")) != 0 {
            break;
        }
        if PC_ExpectTokenString(source, cs!(",")) == 0 {
            return qfalse;
        }
    }
    //
    qtrue
}

pub(crate) unsafe fn BotLoadRandomStrings(filename: *mut c_char) -> *mut bot_randomlist_t {
    let mut ptr: *mut c_char = null_mut();
    let mut chatmessagestring = [0 as c_char; MSG_SIZE];
    let mut source: *mut source_t;
    let mut token: token_t = zeroed();
    let mut randomlist: *mut bot_randomlist_t;
    let mut lastrandom: *mut bot_randomlist_t;
    let mut random: *mut bot_randomlist_t;
    let mut randomstring: *mut bot_randomstring_t;

    let mut size: c_int = 0;
    randomlist = null_mut();
    random = null_mut();
    //the synonyms are parsed in two phases
    for pass in 0..2 {
        //
        if pass != 0 && size != 0 {
            ptr = GetClearedHunkMemory(size as c_ulong) as *mut c_char;
        }
        //
        PC_SetBaseFolder(BOTFILESBASEFOLDER.as_ptr() as *mut c_char);
        source = LoadSourceFile(filename);
        if source.is_null() {
            bprint!(PRT_ERROR, "counldn't load %s\n", filename);
            return null_mut();
        }
        //
        randomlist = null_mut(); //list
        lastrandom = null_mut(); //last
                                 //
        while PC_ReadToken(source, &mut token) != 0 {
            if token.type_ != TT_NAME {
                SourceError!(source, c"unknown random %s".as_ptr(), token.string.as_ptr());
                FreeSource(source);
                return null_mut();
            }
            size = add_size(size, size_of::<bot_randomlist_t>() + PACKED_STRLEN(token.string.as_ptr()));
            if pass != 0 {
                random = ptr as *mut bot_randomlist_t;
                ptr = ptr.add(size_of::<bot_randomlist_t>());
                (*random).string = ptr;
                ptr = ptr.add(PACKED_STRLEN(token.string.as_ptr()));
                strcpy((*random).string, token.string.as_ptr());
                (*random).firstrandomstring = null_mut();
                (*random).numstrings = 0;
                //
                if !lastrandom.is_null() {
                    (*lastrandom).next = random;
                } else {
                    randomlist = random;
                }
                lastrandom = random;
            }
            if PC_ExpectTokenString(source, cs!("=")) == 0 || PC_ExpectTokenString(source, cs!("{")) == 0 {
                FreeSource(source);
                return null_mut();
            }
            while PC_CheckTokenString(source, cs!("}")) == 0 {
                if BotLoadChatMessage(source, chatmessagestring.as_mut_ptr()) == 0 {
                    FreeSource(source);
                    return null_mut();
                }
                size = add_size(size, size_of::<bot_randomstring_t>() + PACKED_STRLEN(chatmessagestring.as_ptr()));
                if pass != 0 {
                    randomstring = ptr as *mut bot_randomstring_t;
                    ptr = ptr.add(size_of::<bot_randomstring_t>());
                    (*randomstring).string = ptr;
                    ptr = ptr.add(PACKED_STRLEN(chatmessagestring.as_ptr()));
                    strcpy((*randomstring).string, chatmessagestring.as_ptr());
                    //
                    (*random).numstrings = (*random).numstrings.wrapping_add(1);
                    (*randomstring).next = (*random).firstrandomstring;
                    (*random).firstrandomstring = randomstring;
                }
            }
        }
        //free the source after one pass
        FreeSource(source);
    }
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    randomlist
}

pub(crate) unsafe fn RandomString(name: *mut c_char, chatai: &mut ChatState) -> *mut c_char {
    let mut random = chatai.randomstrings;
    while !random.is_null() {
        if strcmp((*random).string, name) == 0 {
            let mut i = c_ftoi(self::random() * (*random).numstrings as f32);
            let mut rs = (*random).firstrandomstring;
            while !rs.is_null() {
                i = i.wrapping_sub(1);
                if i < 0 {
                    break;
                }
                rs = (*rs).next;
            }
            if !rs.is_null() {
                return (*rs).string;
            }
        }
        random = (*random).next;
    }
    null_mut()
}

pub(crate) unsafe fn BotFreeMatchPieces(matchpieces: *mut bot_matchpiece_t) {
    let mut mp = matchpieces;
    while !mp.is_null() {
        let nextmp = (*mp).next;
        if (*mp).type_ == MT_STRING {
            let mut ms = (*mp).firststring;
            while !ms.is_null() {
                let nextms = (*ms).next;
                FreeMemory(ms as *mut c_void);
                ms = nextms;
            }
        }
        FreeMemory(mp as *mut c_void);
        mp = nextmp;
    }
}

pub(crate) unsafe fn BotLoadMatchPieces(source: *mut source_t, endtoken: *mut c_char) -> *mut bot_matchpiece_t {
    let mut token: token_t = zeroed();
    let mut matchpiece: *mut bot_matchpiece_t;
    let mut firstpiece: *mut bot_matchpiece_t = null_mut();
    let mut lastpiece: *mut bot_matchpiece_t = null_mut();
    let mut matchstring: *mut bot_matchstring_t;
    let mut lastmatchstring: *mut bot_matchstring_t;
    let mut emptystring: c_int;
    //
    let mut lastwasvariable = qfalse;
    //
    while PC_ReadToken(source, &mut token) != 0 {
        if token.type_ == TT_NUMBER && (token.subtype & TT_INTEGER) != 0 {
            // (token.intvalue < 0 is never true: it is unsigned)
            if token.intvalue >= MAX_MATCHVARIABLES as c_ulong {
                SourceError!(source, c"can't have more than %d match variables\n".as_ptr(), MAX_MATCHVARIABLES);
                FreeSource(source);
                BotFreeMatchPieces(firstpiece);
                return null_mut();
            }
            if lastwasvariable != 0 {
                SourceError!(source, c"not allowed to have adjacent variables\n".as_ptr());
                FreeSource(source);
                BotFreeMatchPieces(firstpiece);
                return null_mut();
            }
            lastwasvariable = qtrue;
            //
            matchpiece = GetClearedHunkMemory(size_of::<bot_matchpiece_t>() as c_ulong) as *mut bot_matchpiece_t;
            (*matchpiece).type_ = MT_VARIABLE;
            (*matchpiece).variable = token.intvalue as c_int;
            (*matchpiece).next = null_mut();
            if !lastpiece.is_null() {
                (*lastpiece).next = matchpiece;
            } else {
                firstpiece = matchpiece;
            }
            lastpiece = matchpiece;
        } else if token.type_ == TT_STRING {
            //
            matchpiece = GetClearedHunkMemory(size_of::<bot_matchpiece_t>() as c_ulong) as *mut bot_matchpiece_t;
            (*matchpiece).firststring = null_mut();
            (*matchpiece).type_ = MT_STRING;
            (*matchpiece).variable = 0;
            (*matchpiece).next = null_mut();
            if !lastpiece.is_null() {
                (*lastpiece).next = matchpiece;
            } else {
                firstpiece = matchpiece;
            }
            lastpiece = matchpiece;
            //
            lastmatchstring = null_mut();
            emptystring = qfalse;
            //
            loop {
                if !(*matchpiece).firststring.is_null() && PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                    FreeSource(source);
                    BotFreeMatchPieces(firstpiece);
                    return null_mut();
                }
                StripDoubleQuotes(token.string.as_mut_ptr());
                matchstring = GetClearedHunkMemory(
                    (size_of::<bot_matchstring_t>() + strlen(token.string.as_ptr()) + 1) as c_ulong,
                ) as *mut bot_matchstring_t;
                (*matchstring).string = (matchstring as *mut c_char).add(size_of::<bot_matchstring_t>());
                strcpy((*matchstring).string, token.string.as_ptr());
                if strlen(token.string.as_ptr()) == 0 {
                    emptystring = qtrue;
                }
                (*matchstring).next = null_mut();
                if !lastmatchstring.is_null() {
                    (*lastmatchstring).next = matchstring;
                } else {
                    (*matchpiece).firststring = matchstring;
                }
                lastmatchstring = matchstring;
                if PC_CheckTokenString(source, cs!("|")) == 0 {
                    break;
                }
            }
            //if there was no empty string found
            if emptystring == 0 {
                lastwasvariable = qfalse;
            }
        } else {
            SourceError!(source, c"invalid token %s\n".as_ptr(), token.string.as_ptr());
            FreeSource(source);
            BotFreeMatchPieces(firstpiece);
            return null_mut();
        }
        if PC_CheckTokenString(source, endtoken) != 0 {
            break;
        }
        if PC_ExpectTokenString(source, cs!(",")) == 0 {
            FreeSource(source);
            BotFreeMatchPieces(firstpiece);
            return null_mut();
        }
    }
    firstpiece
}

pub(crate) unsafe fn BotFreeMatchTemplates(mut mt: *mut bot_matchtemplate_t) {
    while !mt.is_null() {
        let nextmt = (*mt).next;
        BotFreeMatchPieces((*mt).first);
        FreeMemory(mt as *mut c_void);
        mt = nextmt;
    }
}

pub(crate) unsafe fn BotLoadMatchTemplates(matchfile: *mut c_char) -> *mut bot_matchtemplate_t {
    let mut token: token_t = zeroed();

    PC_SetBaseFolder(BOTFILESBASEFOLDER.as_ptr() as *mut c_char);
    let source = LoadSourceFile(matchfile);
    if source.is_null() {
        bprint!(PRT_ERROR, "counldn't load %s\n", matchfile);
        return null_mut();
    }
    //
    let mut matches: *mut bot_matchtemplate_t = null_mut(); //list with matches
    let mut lastmatch: *mut bot_matchtemplate_t = null_mut(); //last match in the list

    while PC_ReadToken(source, &mut token) != 0 {
        if token.type_ != TT_NUMBER || (token.subtype & TT_INTEGER) == 0 {
            SourceError!(source, c"expected integer, found %s\n".as_ptr(), token.string.as_ptr());
            BotFreeMatchTemplates(matches);
            FreeSource(source);
            return null_mut();
        }
        //the context
        let context: c_ulong = token.intvalue;
        //
        if PC_ExpectTokenString(source, cs!("{")) == 0 {
            BotFreeMatchTemplates(matches);
            FreeSource(source);
            return null_mut();
        }
        //
        while PC_ReadToken(source, &mut token) != 0 {
            if streq(token.string.as_ptr(), c"}") {
                break;
            }
            //
            PC_UnreadLastToken(source);
            //
            let matchtemplate =
                GetClearedHunkMemory(size_of::<bot_matchtemplate_t>() as c_ulong) as *mut bot_matchtemplate_t;
            (*matchtemplate).context = context;
            (*matchtemplate).next = null_mut();
            //add the match template to the list
            if !lastmatch.is_null() {
                (*lastmatch).next = matchtemplate;
            } else {
                matches = matchtemplate;
            }
            lastmatch = matchtemplate;
            //load the match template
            (*matchtemplate).first = BotLoadMatchPieces(source, cs!("="));
            if (*matchtemplate).first.is_null() {
                BotFreeMatchTemplates(matches);
                return null_mut();
            }
            //read the match type
            if PC_ExpectTokenString(source, cs!("(")) == 0
                || PC_ExpectTokenType(source, TT_NUMBER, TT_INTEGER, &mut token) == 0
            {
                BotFreeMatchTemplates(matches);
                FreeSource(source);
                return null_mut();
            }
            (*matchtemplate).type_ = token.intvalue as c_int;
            //read the match subtype
            if PC_ExpectTokenString(source, cs!(",")) == 0
                || PC_ExpectTokenType(source, TT_NUMBER, TT_INTEGER, &mut token) == 0
            {
                BotFreeMatchTemplates(matches);
                FreeSource(source);
                return null_mut();
            }
            (*matchtemplate).subtype = token.intvalue as c_int;
            //read trailing punctuations
            if PC_ExpectTokenString(source, cs!(")")) == 0 || PC_ExpectTokenString(source, cs!(";")) == 0 {
                BotFreeMatchTemplates(matches);
                FreeSource(source);
                return null_mut();
            }
        }
    }
    //free the source
    FreeSource(source);
    bprint!(PRT_MESSAGE, "loaded %s\n", matchfile);
    //
    matches
}

pub(crate) unsafe fn StringsMatch(pieces: *mut bot_matchpiece_t, match_: *mut bot_match_t) -> c_int {
    let base = (*match_).string.as_mut_ptr();
    //no last variable
    let mut lastvariable: c_int = -1;
    //pointer to the string to compare the match string with
    let mut strptr = base;
    //compare the string with the current match string
    let mut mp = pieces;
    while !mp.is_null() {
        //if it is a piece of string
        if (*mp).type_ == MT_STRING {
            let mut newstrptr: *mut c_char = null_mut();
            let mut ms = (*mp).firststring;
            while !ms.is_null() {
                if strlen((*ms).string) == 0 {
                    newstrptr = strptr;
                    break;
                }
                let index = StringContains(strptr, (*ms).string, qfalse);
                if index >= 0 {
                    newstrptr = strptr.offset(index as isize);
                    if lastvariable >= 0 {
                        let v = &mut (*match_).variables[lastvariable as usize];
                        v.length = (newstrptr.offset_from(base) as c_long - v.offset as c_long) as c_int;
                        lastvariable = -1;
                        break;
                    } else if index == 0 {
                        break;
                    }
                    newstrptr = null_mut();
                }
                ms = (*ms).next;
            }
            if newstrptr.is_null() {
                return qfalse;
            }
            strptr = newstrptr.add(strlen((*ms).string));
        }
        //if it is a variable piece of string
        else if (*mp).type_ == MT_VARIABLE {
            (*match_).variables[(*mp).variable as usize].offset = strptr.offset_from(base) as c_char;
            lastvariable = (*mp).variable;
        }
        mp = (*mp).next;
    }
    //if a match was found
    if mp.is_null() && (lastvariable >= 0 || strlen(strptr) == 0) {
        //if the last piece was a variable string
        if lastvariable >= 0 {
            let v = &mut (*match_).variables[lastvariable as usize];
            // a char offset: the C indexes with it negative from 128 up
            v.length = strlen(base.add(v.offset as u8 as usize)) as c_int;
        }
        return qtrue;
    }
    qfalse
}

pub(crate) unsafe fn bot_find_match(
    str_: *mut c_char,
    match_: *mut bot_match_t,
    context: c_ulong,
    chatai: &mut ChatState,
) -> c_int {
    let s = (*match_).string.as_mut_ptr();
    strncpy(s, str_, MSG_SIZE);
    //remove any trailing enters
    while strlen(s) != 0 && *s.add(strlen(s) - 1) == ch(b'\n') {
        *s.add(strlen(s) - 1) = 0;
    }
    //compare the string with all the match strings
    let mut ms = chatai.matchtemplates;
    while !ms.is_null() {
        if (*ms).context & context != 0 {
            //reset the match variable offsets
            for i in 0..MAXVARS {
                (*match_).variables[i].offset = -1;
            }
            //
            if StringsMatch((*ms).first, match_) != 0 {
                (*match_).type_ = (*ms).type_;
                (*match_).subtype = (*ms).subtype;
                return qtrue;
            }
        }
        ms = (*ms).next;
    }
    qfalse
}

/// `bot_find_match` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotFindMatch(str_: *mut c_char, match_: *mut bot_match_t, context: c_ulong) -> c_int {
    bot_find_match(str_, match_, context, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn BotMatchVariable(match_: *mut bot_match_t, variable: c_int, buf: *mut c_char, mut size: c_int) {
    if !(0..MAX_MATCHVARIABLES).contains(&variable) {
        bprint!(PRT_FATAL, "BotMatchVariable: variable out of range\n");
        *buf = 0;
        return;
    }

    let v = (*match_).variables[variable as usize];
    if v.offset >= 0 {
        if v.length < size {
            size = v.length.wrapping_add(1);
        }
        // a size below 1: the C copies (size_t)-1 bytes
        if size < 1 {
            return;
        }
        strncpy(buf, (*match_).string.as_ptr().add(v.offset as usize), (size - 1) as usize);
        *buf.add((size - 1) as usize) = 0;
    } else {
        *buf = 0;
    }
}

pub(crate) unsafe fn BotFindStringInList(list: *mut bot_stringlist_t, string: *mut c_char) -> *mut bot_stringlist_t {
    let mut s = list;
    while !s.is_null() {
        if strcmp((*s).string, string) == 0 {
            return s;
        }
        s = (*s).next;
    }
    null_mut()
}

pub(crate) unsafe fn BotCheckChatMessageIntegrety(
    message: *mut c_char,
    mut stringlist: *mut bot_stringlist_t,
    chatai: &mut ChatState,
) -> *mut bot_stringlist_t {
    let mut temp = [0 as c_char; MSG_SIZE];

    let mut msgptr = message;
    //
    while *msgptr != 0 {
        if *msgptr == ESCAPE_CHAR {
            msgptr = msgptr.add(1);
            match *msgptr as u8 {
                b'v' => {
                    //variable
                    //step over the 'v'
                    msgptr = msgptr.add(1);
                    while *msgptr != 0 && *msgptr != ESCAPE_CHAR {
                        msgptr = msgptr.add(1);
                    }
                    //step over the trailing escape char
                    if *msgptr != 0 {
                        msgptr = msgptr.add(1);
                    }
                }
                b'r' => {
                    //random
                    //step over the 'r'
                    msgptr = msgptr.add(1);
                    let mut i = 0usize;
                    while *msgptr != 0 && *msgptr != ESCAPE_CHAR {
                        // (chat messages are shorter than temp)
                        if i < MSG_SIZE - 1 {
                            temp[i] = *msgptr;
                            i += 1;
                        }
                        msgptr = msgptr.add(1);
                    }
                    temp[i] = 0;
                    //step over the trailing escape char
                    if *msgptr != 0 {
                        msgptr = msgptr.add(1);
                    }
                    //find the random keyword
                    if RandomString(temp.as_mut_ptr(), chatai).is_null()
                        && BotFindStringInList(stringlist, temp.as_mut_ptr()).is_null()
                    {
                        Log_Write!(c"%s = {\"%s\"} //MISSING RANDOM\r\n".as_ptr(), temp.as_ptr(), temp.as_ptr());
                        let s = GetClearedMemory((size_of::<bot_stringlist_t>() + strlen(temp.as_ptr()) + 1) as c_ulong)
                            as *mut bot_stringlist_t;
                        (*s).string = (s as *mut c_char).add(size_of::<bot_stringlist_t>());
                        strcpy((*s).string, temp.as_ptr());
                        (*s).next = stringlist;
                        stringlist = s;
                    }
                }
                _ => {
                    bprint!(PRT_FATAL, "BotCheckChatMessageIntegrety: message \"%s\" invalid escape char\n", message);
                }
            }
        } else {
            msgptr = msgptr.add(1);
        }
    }
    stringlist
}

unsafe fn free_stringlist(stringlist: *mut bot_stringlist_t) {
    let mut s = stringlist;
    while !s.is_null() {
        let nexts = (*s).next;
        FreeMemory(s as *mut c_void);
        s = nexts;
    }
}

pub(crate) unsafe fn BotCheckInitialChatIntegrety(chat: *mut bot_chat_t, chatai: &mut ChatState) {
    let mut stringlist: *mut bot_stringlist_t = null_mut();
    let mut t = (*chat).types;
    while !t.is_null() {
        let mut cm = (*t).firstchatmessage;
        while !cm.is_null() {
            stringlist = BotCheckChatMessageIntegrety((*cm).chatmessage, stringlist, chatai);
            cm = (*cm).next;
        }
        t = (*t).next;
    }
    free_stringlist(stringlist);
}

pub(crate) unsafe fn BotCheckReplyChatIntegrety(replychat: *mut bot_replychat_t, chatai: &mut ChatState) {
    let mut stringlist: *mut bot_stringlist_t = null_mut();
    let mut rp = replychat;
    while !rp.is_null() {
        let mut cm = (*rp).firstchatmessage;
        while !cm.is_null() {
            stringlist = BotCheckChatMessageIntegrety((*cm).chatmessage, stringlist, chatai);
            cm = (*cm).next;
        }
        rp = (*rp).next;
    }
    free_stringlist(stringlist);
}

pub(crate) unsafe fn BotFreeReplyChat(replychat: *mut bot_replychat_t) {
    let mut rp = replychat;
    while !rp.is_null() {
        let nextrp = (*rp).next;
        let mut key = (*rp).keys;
        while !key.is_null() {
            let nextkey = (*key).next;
            if !(*key).match_.is_null() {
                BotFreeMatchPieces((*key).match_);
            }
            if !(*key).string.is_null() {
                FreeMemory((*key).string as *mut c_void);
            }
            FreeMemory(key as *mut c_void);
            key = nextkey;
        }
        let mut cm = (*rp).firstchatmessage;
        while !cm.is_null() {
            let nextcm = (*cm).next;
            FreeMemory(cm as *mut c_void);
            cm = nextcm;
        }
        FreeMemory(rp as *mut c_void);
        rp = nextrp;
    }
}

pub(crate) unsafe fn BotCheckValidReplyChatKeySet(source: *mut source_t, keys: *mut bot_replychatkey_t) {
    let mut m: *mut bot_matchpiece_t;
    let mut ms: *mut bot_matchstring_t;

    //
    let mut allprefixed = qtrue;
    let mut hasvariableskey = qfalse;
    let mut hasstringkey = qfalse;
    let mut key = keys;
    while !key.is_null() {
        if (*key).flags & (RCKFL_AND | RCKFL_NOT) == 0 {
            allprefixed = qfalse;
            if (*key).flags & RCKFL_VARIABLES != 0 {
                m = (*key).match_;
                while !m.is_null() {
                    if (*m).type_ == MT_VARIABLE {
                        hasvariableskey = qtrue;
                    }
                    m = (*m).next;
                }
            } else if (*key).flags & RCKFL_STRING != 0 {
                hasstringkey = qtrue;
            }
        } else if (*key).flags & RCKFL_AND != 0 && (*key).flags & RCKFL_STRING != 0 {
            let mut key2 = keys;
            while !key2.is_null() {
                if key2 != key && (*key2).flags & RCKFL_NOT == 0 && (*key2).flags & RCKFL_VARIABLES != 0 {
                    m = (*key2).match_;
                    while !m.is_null() {
                        if (*m).type_ == MT_STRING {
                            ms = (*m).firststring;
                            while !ms.is_null() {
                                if StringContains((*ms).string, (*key).string, qfalse) != -1 {
                                    break;
                                }
                                ms = (*ms).next;
                            }
                            if !ms.is_null() {
                                break;
                            }
                        } else if (*m).type_ == MT_VARIABLE {
                            break;
                        }
                        m = (*m).next;
                    }
                    if m.is_null() {
                        SourceWarning!(
                            source,
                            c"one of the match templates does not leave space for the key %s with the & prefix"
                                .as_ptr(),
                            (*key).string,
                        );
                    }
                }
                key2 = (*key2).next;
            }
        }
        if (*key).flags & RCKFL_NOT != 0 && (*key).flags & RCKFL_STRING != 0 {
            let mut key2 = keys;
            while !key2.is_null() {
                if key2 != key && (*key2).flags & RCKFL_NOT == 0 {
                    if (*key2).flags & RCKFL_STRING != 0 {
                        if StringContains((*key2).string, (*key).string, qfalse) != -1 {
                            SourceWarning!(
                                source,
                                c"the key %s with prefix ! is inside the key %s".as_ptr(),
                                (*key).string,
                                (*key2).string,
                            );
                        }
                    } else if (*key2).flags & RCKFL_VARIABLES != 0 {
                        m = (*key2).match_;
                        while !m.is_null() {
                            if (*m).type_ == MT_STRING {
                                ms = (*m).firststring;
                                while !ms.is_null() {
                                    if StringContains((*ms).string, (*key).string, qfalse) != -1 {
                                        SourceWarning!(
                                            source,
                                            c"the key %s with prefix ! is inside the match template string %s".as_ptr(),
                                            (*key).string,
                                            (*ms).string,
                                        );
                                    }
                                    ms = (*ms).next;
                                }
                            }
                            m = (*m).next;
                        }
                    }
                }
                key2 = (*key2).next;
            }
        }
        key = (*key).next;
    }
    if allprefixed != 0 {
        SourceWarning!(source, c"all keys have a & or ! prefix".as_ptr());
    }
    if hasvariableskey != 0 && hasstringkey != 0 {
        SourceWarning!(
            source,
            c"variables from the match template(s) could be invalid when outputting one of the chat messages".as_ptr(),
        );
    }
}

pub(crate) unsafe fn BotLoadReplyChat(filename: *mut c_char, chatai: &mut ChatState) -> *mut bot_replychat_t {
    let mut chatmessagestring = [0 as c_char; MSG_SIZE];
    let mut namebuffer = [0 as c_char; MSG_SIZE];
    let mut token: token_t = zeroed();
    let mut chatmessage: *mut bot_chatmessage_t;
    let mut replychat: *mut bot_replychat_t;
    let mut key: *mut bot_replychatkey_t;

    PC_SetBaseFolder(BOTFILESBASEFOLDER.as_ptr() as *mut c_char);
    let source = LoadSourceFile(filename);
    if source.is_null() {
        bprint!(PRT_ERROR, "counldn't load %s\n", filename);
        return null_mut();
    }
    //
    let mut replychatlist: *mut bot_replychat_t = null_mut();
    //
    while PC_ReadToken(source, &mut token) != 0 {
        if !streq(token.string.as_ptr(), c"[") {
            SourceError!(source, c"expected [, found %s".as_ptr(), token.string.as_ptr());
            BotFreeReplyChat(replychatlist);
            FreeSource(source);
            return null_mut();
        }
        //
        replychat = GetClearedHunkMemory(size_of::<bot_replychat_t>() as c_ulong) as *mut bot_replychat_t;
        (*replychat).keys = null_mut();
        (*replychat).next = replychatlist;
        replychatlist = replychat;
        //read the keys, there must be at least one key
        loop {
            //allocate a key
            key = GetClearedHunkMemory(size_of::<bot_replychatkey_t>() as c_ulong) as *mut bot_replychatkey_t;
            (*key).flags = 0;
            (*key).string = null_mut();
            (*key).match_ = null_mut();
            (*key).next = (*replychat).keys;
            (*replychat).keys = key;
            //check for MUST BE PRESENT and MUST BE ABSENT keys
            if PC_CheckTokenString(source, cs!("&")) != 0 {
                (*key).flags |= RCKFL_AND;
            } else if PC_CheckTokenString(source, cs!("!")) != 0 {
                (*key).flags |= RCKFL_NOT;
            }
            //special keys
            if PC_CheckTokenString(source, cs!("name")) != 0 {
                (*key).flags |= RCKFL_NAME;
            } else if PC_CheckTokenString(source, cs!("female")) != 0 {
                (*key).flags |= RCKFL_GENDERFEMALE;
            } else if PC_CheckTokenString(source, cs!("male")) != 0 {
                (*key).flags |= RCKFL_GENDERMALE;
            } else if PC_CheckTokenString(source, cs!("it")) != 0 {
                (*key).flags |= RCKFL_GENDERLESS;
            } else if PC_CheckTokenString(source, cs!("(")) != 0 {
                //match key
                (*key).flags |= RCKFL_VARIABLES;
                (*key).match_ = BotLoadMatchPieces(source, cs!(")"));
                if (*key).match_.is_null() {
                    BotFreeReplyChat(replychatlist);
                    return null_mut();
                }
            } else if PC_CheckTokenString(source, cs!("<")) != 0 {
                //bot names
                (*key).flags |= RCKFL_BOTNAMES;
                namebuffer[0] = 0;
                loop {
                    if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                        BotFreeReplyChat(replychatlist);
                        FreeSource(source);
                        return null_mut();
                    }
                    StripDoubleQuotes(token.string.as_mut_ptr());
                    if strlen(namebuffer.as_ptr()) != 0 {
                        strcat_match(namebuffer.as_mut_ptr(), c"\\".as_ptr());
                    }
                    strcat_match(namebuffer.as_mut_ptr(), token.string.as_ptr());
                    if PC_CheckTokenString(source, cs!(",")) == 0 {
                        break;
                    }
                }
                if PC_ExpectTokenString(source, cs!(">")) == 0 {
                    BotFreeReplyChat(replychatlist);
                    FreeSource(source);
                    return null_mut();
                }
                (*key).string = GetClearedHunkMemory((strlen(namebuffer.as_ptr()) + 1) as c_ulong) as *mut c_char;
                strcpy((*key).string, namebuffer.as_ptr());
            } else {
                //normal string key
                (*key).flags |= RCKFL_STRING;
                if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                    BotFreeReplyChat(replychatlist);
                    FreeSource(source);
                    return null_mut();
                }
                StripDoubleQuotes(token.string.as_mut_ptr());
                (*key).string = GetClearedHunkMemory((strlen(token.string.as_ptr()) + 1) as c_ulong) as *mut c_char;
                strcpy((*key).string, token.string.as_ptr());
            }
            //
            PC_CheckTokenString(source, cs!(","));
            if PC_CheckTokenString(source, cs!("]")) != 0 {
                break;
            }
        }
        //
        BotCheckValidReplyChatKeySet(source, (*replychat).keys);
        //read the = sign and the priority
        if PC_ExpectTokenString(source, cs!("=")) == 0 || PC_ExpectTokenType(source, TT_NUMBER, 0, &mut token) == 0 {
            BotFreeReplyChat(replychatlist);
            FreeSource(source);
            return null_mut();
        }
        (*replychat).priority = token.floatvalue.to_f32();
        //read the leading {
        if PC_ExpectTokenString(source, cs!("{")) == 0 {
            BotFreeReplyChat(replychatlist);
            FreeSource(source);
            return null_mut();
        }
        (*replychat).numchatmessages = 0;
        //while the trailing } is not found
        while PC_CheckTokenString(source, cs!("}")) == 0 {
            if BotLoadChatMessage(source, chatmessagestring.as_mut_ptr()) == 0 {
                BotFreeReplyChat(replychatlist);
                FreeSource(source);
                return null_mut();
            }
            chatmessage = GetClearedHunkMemory(
                (size_of::<bot_chatmessage_t>() + strlen(chatmessagestring.as_ptr()) + 1) as c_ulong,
            ) as *mut bot_chatmessage_t;
            (*chatmessage).chatmessage = (chatmessage as *mut c_char).add(size_of::<bot_chatmessage_t>());
            strcpy((*chatmessage).chatmessage, chatmessagestring.as_ptr());
            (*chatmessage).time = (-2 * CHATMESSAGE_RECENTTIME) as f32;
            (*chatmessage).next = (*replychat).firstchatmessage;
            //add the chat message to the reply chat
            (*replychat).firstchatmessage = chatmessage;
            (*replychat).numchatmessages = (*replychat).numchatmessages.wrapping_add(1);
        }
    }
    FreeSource(source);
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    if bot_developer() != 0 {
        BotCheckReplyChatIntegrety(replychatlist, chatai);
    }
    //
    if replychatlist.is_null() {
        bprint!(PRT_MESSAGE, "no rchats\n");
    }
    //
    replychatlist
}

pub(crate) unsafe fn BotLoadInitialChat(
    chatfile: *mut c_char,
    chatname: *mut c_char,
    chatai: &mut ChatState,
) -> *mut bot_chat_t {
    let mut ptr: *mut c_char = null_mut();
    let mut chatmessagestring = [0 as c_char; MSG_SIZE];
    let mut source: *mut source_t;
    let mut token: token_t = zeroed();
    let mut chat: *mut bot_chat_t = null_mut();
    let mut chattype: *mut bot_chattype_t = null_mut();
    let mut chatmessage: *mut bot_chatmessage_t;
    //
    let mut size: c_int = 0;
    let mut foundchat = qfalse;
    //a bot chat is parsed in two phases
    for pass in 0..2 {
        //allocate memory
        if pass != 0 && size != 0 {
            ptr = GetClearedMemory(size as c_ulong) as *mut c_char;
        }
        //load the source file
        PC_SetBaseFolder(BOTFILESBASEFOLDER.as_ptr() as *mut c_char);
        source = LoadSourceFile(chatfile);
        if source.is_null() {
            bprint!(PRT_ERROR, "counldn't load %s\n", chatfile);
            return null_mut();
        }
        //chat structure
        if pass != 0 {
            chat = ptr as *mut bot_chat_t;
            ptr = ptr.add(size_of::<bot_chat_t>());
        }
        size = size_of::<bot_chat_t>() as c_int;
        //
        while PC_ReadToken(source, &mut token) != 0 {
            if streq(token.string.as_ptr(), c"chat") {
                if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                    FreeSource(source);
                    return null_mut();
                }
                StripDoubleQuotes(token.string.as_mut_ptr());
                //after the chat name we expect a opening brace
                if PC_ExpectTokenString(source, cs!("{")) == 0 {
                    FreeSource(source);
                    return null_mut();
                }
                //if the chat name is found
                if Q_stricmp(token.string.as_ptr(), chatname) == 0 {
                    foundchat = qtrue;
                    //read the chat types
                    loop {
                        if PC_ExpectAnyToken(source, &mut token) == 0 {
                            FreeSource(source);
                            return null_mut();
                        }
                        if streq(token.string.as_ptr(), c"}") {
                            break;
                        }
                        if !streq(token.string.as_ptr(), c"type") {
                            SourceError!(source, c"expected type found %s\n".as_ptr(), token.string.as_ptr());
                            FreeSource(source);
                            return null_mut();
                        }
                        //expect the chat type name
                        if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0
                            || PC_ExpectTokenString(source, cs!("{")) == 0
                        {
                            FreeSource(source);
                            return null_mut();
                        }
                        StripDoubleQuotes(token.string.as_mut_ptr());
                        if pass != 0 {
                            chattype = ptr as *mut bot_chattype_t;
                            strncpy((*chattype).name.as_mut_ptr(), token.string.as_ptr(), MAX_CHATTYPE_NAME as usize);
                            (*chattype).firstchatmessage = null_mut();
                            //add the chat type to the chat
                            (*chattype).next = (*chat).types;
                            (*chat).types = chattype;
                            //
                            ptr = ptr.add(size_of::<bot_chattype_t>());
                        }
                        size = add_size(size, size_of::<bot_chattype_t>());
                        //read the chat messages
                        while PC_CheckTokenString(source, cs!("}")) == 0 {
                            if BotLoadChatMessage(source, chatmessagestring.as_mut_ptr()) == 0 {
                                FreeSource(source);
                                return null_mut();
                            }
                            if pass != 0 {
                                chatmessage = ptr as *mut bot_chatmessage_t;
                                (*chatmessage).time = (-2 * CHATMESSAGE_RECENTTIME) as f32;
                                //put the chat message in the list
                                (*chatmessage).next = (*chattype).firstchatmessage;
                                (*chattype).firstchatmessage = chatmessage;
                                //store the chat message
                                ptr = ptr.add(size_of::<bot_chatmessage_t>());
                                (*chatmessage).chatmessage = ptr;
                                strcpy((*chatmessage).chatmessage, chatmessagestring.as_ptr());
                                ptr = ptr.add(PACKED_STRLEN(chatmessagestring.as_ptr()));
                                //the number of chat messages increased
                                (*chattype).numchatmessages = (*chattype).numchatmessages.wrapping_add(1);
                            }
                            size = add_size(
                                size,
                                size_of::<bot_chatmessage_t>() + PACKED_STRLEN(chatmessagestring.as_ptr()),
                            );
                        }
                    }
                } else {
                    //skip the bot chat
                    let mut indent = 1;
                    while indent != 0 {
                        if PC_ExpectAnyToken(source, &mut token) == 0 {
                            FreeSource(source);
                            return null_mut();
                        }
                        if streq(token.string.as_ptr(), c"{") {
                            indent += 1;
                        } else if streq(token.string.as_ptr(), c"}") {
                            indent -= 1;
                        }
                    }
                }
            } else {
                SourceError!(source, c"unknown definition %s\n".as_ptr(), token.string.as_ptr());
                FreeSource(source);
                return null_mut();
            }
        }
        //free the source
        FreeSource(source);
        //if the requested character is not found
        if foundchat == 0 {
            bprint!(PRT_ERROR, "couldn't find chat %s in %s\n", chatname, chatfile);
            return null_mut();
        }
    }
    //
    bprint!(PRT_MESSAGE, "loaded %s from %s\n", chatname, chatfile);
    //
    if bot_developer() != 0 {
        BotCheckInitialChatIntegrety(chat, chatai);
    }
    //character was read succesfully
    chat
}

pub(crate) unsafe fn BotFreeChatFile(chatstate: c_int, chatai: &mut ChatState) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }
    if !(*cs).chat.is_null() && !chat_is_cached((*cs).chat, chatai) {
        FreeMemory((*cs).chat as *mut c_void);
    }
    (*cs).chat = null_mut();
}

/// Whether `ichatdata` holds this chat (the C frees it anyway, see the
/// module doc).
unsafe fn chat_is_cached(chat: *mut bot_chat_t, chatai: &mut ChatState) -> bool {
    chatai.ichatdata.iter().any(|&d| !d.is_null() && (*d).chat == chat)
}

pub(crate) unsafe fn bot_load_chat_file(
    chatstate: c_int,
    chatfile: *mut c_char,
    chatname: *mut c_char,
    chatai: &mut ChatState,
) -> c_int {
    let mut avail: c_int = 0;

    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return BLERR_CANNOTLOADICHAT;
    }
    BotFreeChatFile(chatstate, chatai);

    if LibVarGetValue(cs!("bot_reloadcharacters")) == 0.0 {
        avail = -1;
        for n in 0..MAX_CLIENTS {
            let d = chatai.ichatdata[n];
            if d.is_null() {
                if avail == -1 {
                    avail = n as c_int;
                }
                continue;
            }
            if strcmp(chatfile, (*d).filename.as_ptr()) != 0 {
                continue;
            }
            if strcmp(chatname, (*d).chatname.as_ptr()) != 0 {
                continue;
            }
            (*cs).chat = (*d).chat;
            return BLERR_NOERROR;
        }

        if avail == -1 {
            bprint!(PRT_FATAL, "ichatdata table full; couldn't load chat %s from %s\n", chatname, chatfile);
            return BLERR_CANNOTLOADICHAT;
        }
    }

    (*cs).chat = BotLoadInitialChat(chatfile, chatname, chatai);
    if (*cs).chat.is_null() {
        bprint!(PRT_FATAL, "couldn't load chat %s from %s\n", chatname, chatfile);
        return BLERR_CANNOTLOADICHAT;
    }
    if LibVarGetValue(cs!("bot_reloadcharacters")) == 0.0 {
        let d = GetClearedMemory(size_of::<bot_ichatdata_t>() as c_ulong) as *mut bot_ichatdata_t;
        chatai.ichatdata[avail as usize] = d;
        (*d).chat = (*cs).chat;
        Q_strncpyz((*d).chatname.as_mut_ptr(), chatname, (*d).chatname.len() as c_int);
        Q_strncpyz((*d).filename.as_mut_ptr(), chatfile, (*d).filename.len() as c_int);
    }

    BLERR_NOERROR
}

/// `bot_load_chat_file` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotLoadChatFile(chatstate: c_int, chatfile: *mut c_char, chatname: *mut c_char) -> c_int {
    bot_load_chat_file(chatstate, chatfile, chatname, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn BotExpandChatMessage(
    outmessage: *mut c_char,
    message: *mut c_char,
    mcontext: c_ulong,
    match_: *mut bot_match_t,
    vcontext: c_ulong,
    reply: c_int,
    chatai: &mut ChatState,
) -> c_int {
    let mut temp = [0 as c_char; MSG_SIZE];

    let mut expansion = qfalse;
    let mut msgptr = message;
    let outputbuf = outmessage;
    let mut len: usize = 0;
    //
    while *msgptr != 0 {
        if *msgptr == ESCAPE_CHAR {
            msgptr = msgptr.add(1);
            match *msgptr as u8 {
                b'v' => {
                    //variable
                    msgptr = msgptr.add(1);
                    let mut num: c_int = 0;
                    while *msgptr != 0 && *msgptr != ESCAPE_CHAR {
                        num = num.wrapping_mul(10).wrapping_add(*msgptr as c_int).wrapping_sub(b'0' as c_int);
                        msgptr = msgptr.add(1);
                    }
                    //step over the trailing escape char
                    if *msgptr != 0 {
                        msgptr = msgptr.add(1);
                    }
                    if num > MAX_MATCHVARIABLES {
                        bprint!(PRT_ERROR, "BotConstructChat: message %s variable %d out of range\n", message, num);
                        return qfalse;
                    }
                    // 8 and negative numbers: outside variables[] in the C
                    if num < 0 || num >= MAX_MATCHVARIABLES {
                        continue;
                    }
                    let v = (*match_).variables[num as usize];
                    if v.offset >= 0 {
                        let ptr = (*match_).string.as_ptr().add(v.offset as usize);
                        // not past the match string, nor temp (see the module doc)
                        let room = (MSG_SIZE - v.offset as usize).min(MSG_SIZE - 1);
                        let mut i = 0usize;
                        while (i as c_int) < v.length && i < room {
                            temp[i] = *ptr.add(i);
                            i += 1;
                        }
                        temp[i] = 0;
                        //if it's a reply message
                        if reply != 0 {
                            //replace the reply synonyms in the variables
                            BotReplaceReplySynonyms(temp.as_mut_ptr(), vcontext, chatai);
                        } else {
                            //replace synonyms in the variable context
                            bot_replace_synonyms(temp.as_mut_ptr(), vcontext, chatai);
                        }
                        //
                        if len + strlen(temp.as_ptr()) >= MSG_SIZE {
                            bprint!(PRT_ERROR, "BotConstructChat: message %s too long\n", message);
                            return qfalse;
                        }
                        strcpy(outputbuf.add(len), temp.as_ptr());
                        len += strlen(temp.as_ptr());
                    }
                }
                b'r' => {
                    //random
                    msgptr = msgptr.add(1);
                    let mut i = 0usize;
                    while *msgptr != 0 && *msgptr != ESCAPE_CHAR {
                        // (the messages are shorter than temp)
                        if i < MSG_SIZE - 1 {
                            temp[i] = *msgptr;
                            i += 1;
                        }
                        msgptr = msgptr.add(1);
                    }
                    temp[i] = 0;
                    //step over the trailing escape char
                    if *msgptr != 0 {
                        msgptr = msgptr.add(1);
                    }
                    //find the random keyword
                    let ptr = RandomString(temp.as_mut_ptr(), chatai);
                    if ptr.is_null() {
                        bprint!(PRT_ERROR, "BotConstructChat: unknown random string %s\n", temp.as_ptr());
                        return qfalse;
                    }
                    if len + strlen(ptr) >= MSG_SIZE {
                        bprint!(PRT_ERROR, "BotConstructChat: message \"%s\" too long\n", message);
                        return qfalse;
                    }
                    strcpy(outputbuf.add(len), ptr);
                    len += strlen(ptr);
                    expansion = qtrue;
                }
                _ => {
                    bprint!(PRT_FATAL, "BotConstructChat: message \"%s\" invalid escape char\n", message);
                }
            }
        } else {
            *outputbuf.add(len) = *msgptr;
            len += 1;
            msgptr = msgptr.add(1);
            if len >= MSG_SIZE {
                bprint!(PRT_ERROR, "BotConstructChat: message \"%s\" too long\n", message);
                break;
            }
        }
    }
    // at MSG_SIZE: one past the chat message, as the C writes it
    *outputbuf.add(len) = 0;
    //replace synonyms weighted in the message context
    BotReplaceWeightedSynonyms(outputbuf, mcontext, chatai);
    //return true if a random was expanded
    expansion
}

pub(crate) unsafe fn BotConstructChatMessage(
    chatstate: *mut bot_chatstate_t,
    message: *mut c_char,
    mcontext: c_ulong,
    match_: *mut bot_match_t,
    vcontext: c_ulong,
    reply: c_int,
    chatai: &mut ChatState,
) {
    // one more byte than the C's: its strcpy below can write 257 (module doc)
    let mut srcmessage = [0 as c_char; MSG_SIZE + 1];
    // the chat state's chat message, with the handle after it
    let out = addr_of_mut!((*chatstate).chatmessage) as *mut c_char;

    strcpy_bounded(srcmessage.as_mut_ptr(), message, MSG_SIZE + 1);
    let mut i = 0;
    while i < 10 {
        if BotExpandChatMessage(out, srcmessage.as_mut_ptr(), mcontext, match_, vcontext, reply, chatai) == 0 {
            break;
        }
        strcpy_bounded(srcmessage.as_mut_ptr(), out, MSG_SIZE + 1);
        i += 1;
    }
    if i >= 10 {
        bprint!(PRT_WARNING, "too many expansions in chat message\n");
        bprint!(PRT_WARNING, "%s\n", out);
    }
}

/// randomly chooses one of the chat message of the given type
pub(crate) unsafe fn BotChooseInitialChatMessage(cs: *mut bot_chatstate_t, type_: *mut c_char) -> *mut c_char {
    let chat = (*cs).chat;
    let mut t = (*chat).types;
    while !t.is_null() {
        if Q_stricmp((*t).name.as_ptr(), type_) == 0 {
            let mut numchatmessages: c_int = 0;
            let mut m = (*t).firstchatmessage;
            while !m.is_null() {
                // the C: if (m->time > AAS_Time()) continue;
                if !((*m).time > AAS_Time()) {
                    numchatmessages += 1;
                }
                m = (*m).next;
            }
            //if all chat messages have been used recently
            if numchatmessages <= 0 {
                let mut besttime: f32 = 0.0;
                let mut bestchatmessage: *mut bot_chatmessage_t = null_mut();
                m = (*t).firstchatmessage;
                while !m.is_null() {
                    if besttime == 0.0 || (*m).time < besttime {
                        bestchatmessage = m;
                        besttime = (*m).time;
                    }
                    m = (*m).next;
                }
                if !bestchatmessage.is_null() {
                    return (*bestchatmessage).chatmessage;
                }
            } else {
                //choose a chat message randomly
                let mut n = c_ftoi(random() * numchatmessages as f32);
                m = (*t).firstchatmessage;
                while !m.is_null() {
                    // the C: if (m->time > AAS_Time()) continue;
                    if !((*m).time > AAS_Time()) {
                        n = n.wrapping_sub(1);
                        if n < 0 {
                            (*m).time = AAS_Time() + CHATMESSAGE_RECENTTIME as f32;
                            return (*m).chatmessage;
                        }
                    }
                    m = (*m).next;
                }
            }
            return null_mut();
        }
        t = (*t).next;
    }
    null_mut()
}

pub(crate) unsafe fn bot_num_initial_chats(chatstate: c_int, type_: *mut c_char, chatai: &mut ChatState) -> c_int {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return 0;
    }
    // no chat loaded: NULL in the C
    if (*cs).chat.is_null() {
        return 0;
    }

    let mut t = (*(*cs).chat).types;
    while !t.is_null() {
        if Q_stricmp((*t).name.as_ptr(), type_) == 0 {
            if LibVarGetValue(cs!("bot_testichat")) != 0.0 {
                bprint!(PRT_MESSAGE, "%s has %d chat lines\n", type_, (*t).numchatmessages);
                bprint!(PRT_MESSAGE, "-------------------\n");
            }
            return (*t).numchatmessages;
        }
        t = (*t).next;
    }
    0
}

/// `bot_num_initial_chats` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotNumInitialChats(chatstate: c_int, type_: *mut c_char) -> c_int {
    bot_num_initial_chats(chatstate, type_, crate::be_ai_chat::CHATAI.get())
}

/// The C's `if( varN ) { strcat(...); offset = index; length = strlen;
/// index += strlen; }` for each of the eight variables.
unsafe fn add_match_vars(match_: *mut bot_match_t, mut index: c_int, vars: [*mut c_char; 8]) {
    for (n, var) in vars.into_iter().enumerate() {
        if !var.is_null() {
            strcat_match((*match_).string.as_mut_ptr(), var);
            (*match_).variables[n].offset = index as c_char;
            (*match_).variables[n].length = strlen(var) as c_int;
            index = index.wrapping_add(strlen(var) as c_int);
        }
    }
}

pub(crate) unsafe fn bot_initial_chat(
    chatstate: c_int,
    type_: *mut c_char,
    mcontext: c_int,
    var0: *mut c_char,
    var1: *mut c_char,
    var2: *mut c_char,
    var3: *mut c_char,
    var4: *mut c_char,
    var5: *mut c_char,
    var6: *mut c_char,
    var7: *mut c_char,
    chatai: &mut ChatState,
) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }
    //if no chat file is loaded
    if (*cs).chat.is_null() {
        return;
    }
    //choose a chat message randomly of the given type
    let message = BotChooseInitialChatMessage(cs, type_);
    //if there's no message of the given type
    if message.is_null() {
        return;
    }
    //
    let mut match_: bot_match_t = zeroed();
    add_match_vars(&mut match_, 0, [var0, var1, var2, var3, var4, var5, var6, var7]);
    //
    BotConstructChatMessage(cs, message, mcontext as c_long as c_ulong, &mut match_, 0, qfalse, chatai);
}

/// `bot_initial_chat` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotInitialChat(
    chatstate: c_int,
    type_: *mut c_char,
    mcontext: c_int,
    var0: *mut c_char,
    var1: *mut c_char,
    var2: *mut c_char,
    var3: *mut c_char,
    var4: *mut c_char,
    var5: *mut c_char,
    var6: *mut c_char,
    var7: *mut c_char,
) {
    bot_initial_chat(chatstate, type_, mcontext, var0, var1, var2, var3, var4, var5, var6, var7, unsafe {
        crate::be_ai_chat::CHATAI.get()
    })
}

pub(crate) unsafe fn bot_reply_chat(
    chatstate: c_int,
    message: *mut c_char,
    mcontext: c_int,
    vcontext: c_int,
    var0: *mut c_char,
    var1: *mut c_char,
    var2: *mut c_char,
    var3: *mut c_char,
    var4: *mut c_char,
    var5: *mut c_char,
    var6: *mut c_char,
    var7: *mut c_char,
    chatai: &mut ChatState,
) -> c_int {
    let mut m: *mut bot_chatmessage_t;
    let mut match_: bot_match_t;
    let mut bestmatch: bot_match_t = zeroed();

    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return qfalse;
    }
    match_ = zeroed();
    // a strcpy into the 256-byte match string in the C
    strcpy_bounded(match_.string.as_mut_ptr(), message, MSG_SIZE);
    let mut bestpriority: c_int = -1;
    let mut bestchatmessage: *mut bot_chatmessage_t = null_mut();
    let mut bestrchat: *mut bot_replychat_t = null_mut();
    //go through all the reply chats
    let mut rchat = chatai.replychats;
    while !rchat.is_null() {
        let mut found = qfalse;
        let mut key = (*rchat).keys;
        while !key.is_null() {
            let f = (*key).flags;
            let mut res = qfalse;
            //get the match result
            if f & RCKFL_NAME != 0 {
                res = (StringContains(message, (*cs).name.as_mut_ptr(), qfalse) != -1) as c_int;
            } else if f & RCKFL_BOTNAMES != 0 {
                res = (StringContains((*key).string, (*cs).name.as_mut_ptr(), qfalse) != -1) as c_int;
            } else if f & RCKFL_GENDERFEMALE != 0 {
                res = ((*cs).gender == CHAT_GENDERFEMALE) as c_int;
            } else if f & RCKFL_GENDERMALE != 0 {
                res = ((*cs).gender == CHAT_GENDERMALE) as c_int;
            } else if f & RCKFL_GENDERLESS != 0 {
                res = ((*cs).gender == CHAT_GENDERLESS) as c_int;
            } else if f & RCKFL_VARIABLES != 0 {
                res = StringsMatch((*key).match_, &mut match_);
            } else if f & RCKFL_STRING != 0 {
                res = (!StringContainsWord(message, (*key).string, qfalse).is_null()) as c_int;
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
            key = (*key).next;
        }
        //
        if found != 0 && (*rchat).priority > bestpriority as f32 {
            let mut numchatmessages: c_int = 0;
            m = (*rchat).firstchatmessage;
            while !m.is_null() {
                // the C: if (m->time > AAS_Time()) continue;
                if !((*m).time > AAS_Time()) {
                    numchatmessages += 1;
                }
                m = (*m).next;
            }
            let mut num = c_ftoi(random() * numchatmessages as f32);
            m = (*rchat).firstchatmessage;
            while !m.is_null() {
                num = num.wrapping_sub(1);
                if num < 0 {
                    break;
                }
                // (if (m->time > AAS_Time()) continue; ends the body anyway)
                m = (*m).next;
            }
            //if the reply chat has a message
            if !m.is_null() {
                bestmatch = match_;
                bestchatmessage = m;
                bestrchat = rchat;
                bestpriority = c_ftoi((*rchat).priority);
            }
        }
        rchat = (*rchat).next;
    }
    if !bestchatmessage.is_null() {
        let index = strlen(bestmatch.string.as_ptr()) as c_int;
        add_match_vars(&mut bestmatch, index, [var0, var1, var2, var3, var4, var5, var6, var7]);
        if LibVarGetValue(cs!("bot_testrchat")) != 0.0 {
            m = (*bestrchat).firstchatmessage;
            while !m.is_null() {
                BotConstructChatMessage(
                    cs,
                    (*m).chatmessage,
                    mcontext as c_long as c_ulong,
                    &mut bestmatch,
                    vcontext as c_long as c_ulong,
                    qtrue,
                    chatai,
                );
                BotRemoveTildes((*cs).chatmessage.as_mut_ptr());
                bprint!(PRT_MESSAGE, "%s\n", (*cs).chatmessage.as_ptr());
                m = (*m).next;
            }
        } else {
            (*bestchatmessage).time = AAS_Time() + CHATMESSAGE_RECENTTIME as f32;
            BotConstructChatMessage(
                cs,
                (*bestchatmessage).chatmessage,
                mcontext as c_long as c_ulong,
                &mut bestmatch,
                vcontext as c_long as c_ulong,
                qtrue,
                chatai,
            );
        }
        return qtrue;
    }
    qfalse
}

/// `bot_reply_chat` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotReplyChat(
    chatstate: c_int,
    message: *mut c_char,
    mcontext: c_int,
    vcontext: c_int,
    var0: *mut c_char,
    var1: *mut c_char,
    var2: *mut c_char,
    var3: *mut c_char,
    var4: *mut c_char,
    var5: *mut c_char,
    var6: *mut c_char,
    var7: *mut c_char,
) -> c_int {
    bot_reply_chat(chatstate, message, mcontext, vcontext, var0, var1, var2, var3, var4, var5, var6, var7, unsafe {
        crate::be_ai_chat::CHATAI.get()
    })
}

pub(crate) unsafe fn bot_chat_length(chatstate: c_int, chatai: &mut ChatState) -> c_int {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return 0;
    }
    strlen((*cs).chatmessage.as_ptr()) as c_int
}

/// `bot_chat_length` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotChatLength(chatstate: c_int) -> c_int {
    bot_chat_length(chatstate, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_enter_chat(chatstate: c_int, clientto: c_int, sendto: c_int, chatai: &mut ChatState) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }

    if strlen((*cs).chatmessage.as_ptr()) != 0 {
        BotRemoveTildes((*cs).chatmessage.as_mut_ptr());
        if LibVarGetValue(cs!("bot_testichat")) != 0.0 {
            bprint!(PRT_MESSAGE, "%s\n", (*cs).chatmessage.as_ptr());
        } else {
            match sendto {
                CHAT_TEAM => EA_Command((*cs).client, va!(c"say_team %s".as_ptr(), (*cs).chatmessage.as_ptr())),
                CHAT_TELL => {
                    EA_Command((*cs).client, va!(c"tell %d %s".as_ptr(), clientto, (*cs).chatmessage.as_ptr()))
                }
                //CHAT_ALL
                _ => EA_Command((*cs).client, va!(c"say %s".as_ptr(), (*cs).chatmessage.as_ptr())),
            }
        }
        //clear the chat message from the state
        (*cs).chatmessage[0] = 0;
    }
}

/// `bot_enter_chat` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotEnterChat(chatstate: c_int, clientto: c_int, sendto: c_int) {
    bot_enter_chat(chatstate, clientto, sendto, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_get_chat_message(chatstate: c_int, buf: *mut c_char, size: c_int, chatai: &mut ChatState) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }

    BotRemoveTildes((*cs).chatmessage.as_mut_ptr());
    // a size below 1: the C copies (size_t)-1 bytes
    if size >= 1 {
        strncpy(buf, (*cs).chatmessage.as_ptr(), (size - 1) as usize);
        *buf.add((size - 1) as usize) = 0;
    }
    //clear the chat message from the state
    (*cs).chatmessage[0] = 0;
}

/// `bot_get_chat_message` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGetChatMessage(chatstate: c_int, buf: *mut c_char, size: c_int) {
    bot_get_chat_message(chatstate, buf, size, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_set_chat_gender(chatstate: c_int, gender: c_int, chatai: &mut ChatState) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }
    (*cs).gender = match gender {
        CHAT_GENDERFEMALE => CHAT_GENDERFEMALE,
        CHAT_GENDERMALE => CHAT_GENDERMALE,
        _ => CHAT_GENDERLESS,
    };
}

/// `bot_set_chat_gender` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetChatGender(chatstate: c_int, gender: c_int) {
    bot_set_chat_gender(chatstate, gender, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_set_chat_name(chatstate: c_int, name: *mut c_char, client: c_int, chatai: &mut ChatState) {
    let cs = BotChatStateFromHandle(chatstate, chatai);
    if cs.is_null() {
        return;
    }
    (*cs).client = client;
    (*cs).name = [0; 32];
    strncpy((*cs).name.as_mut_ptr(), name, (*cs).name.len());
    (*cs).name[31] = 0;
}

/// `bot_set_chat_name` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetChatName(chatstate: c_int, name: *mut c_char, client: c_int) {
    bot_set_chat_name(chatstate, name, client, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_alloc_chat_state(chatai: &mut ChatState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if chatai.botchatstates[i].is_null() {
            chatai.botchatstates[i] = GetClearedMemory(size_of::<bot_chatstate_t>() as c_ulong) as *mut bot_chatstate_t;
            return i as c_int;
        }
    }
    0
}

/// `bot_alloc_chat_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotAllocChatState() -> c_int {
    bot_alloc_chat_state(crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_free_chat_state(handle: c_int, chatai: &mut ChatState) {
    let mut m: bot_consolemessage_t = zeroed();

    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "chat state handle %d out of range\n", handle);
        return;
    }
    if chatai.botchatstates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid chat state %d\n", handle);
        return;
    }
    if LibVarGetValue(cs!("bot_reloadcharacters")) != 0.0 {
        BotFreeChatFile(handle, chatai);
    }
    //free all the console messages left in the chat state
    let mut h = bot_next_console_message(handle, &mut m, chatai);
    while h != 0 {
        //remove the console message
        bot_remove_console_message(handle, h, chatai);
        h = bot_next_console_message(handle, &mut m, chatai);
    }
    FreeMemory(chatai.botchatstates[handle as usize] as *mut c_void);
    chatai.botchatstates[handle as usize] = null_mut();
}

/// `bot_free_chat_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotFreeChatState(handle: c_int) {
    bot_free_chat_state(handle, crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_setup_chat_ai(chatai: &mut ChatState) -> c_int {
    let mut file = LibVarString(cs!("synfile"), cs!("syn.c"));
    chatai.synonyms = BotLoadSynonyms(file);
    file = LibVarString(cs!("rndfile"), cs!("rnd.c"));
    chatai.randomstrings = BotLoadRandomStrings(file);
    file = LibVarString(cs!("matchfile"), cs!("match.c"));
    chatai.matchtemplates = BotLoadMatchTemplates(file);
    //
    if LibVarValue(cs!("nochat"), cs!("0")) == 0.0 {
        file = LibVarString(cs!("rchatfile"), cs!("rchat.c"));
        chatai.replychats = BotLoadReplyChat(file, chatai);
    }

    InitConsoleMessageHeap(chatai);

    BLERR_NOERROR
}

/// `bot_setup_chat_ai` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetupChatAI() -> c_int {
    bot_setup_chat_ai(crate::be_ai_chat::CHATAI.get())
}

pub(crate) unsafe fn bot_shutdown_chat_ai(chatai: &mut ChatState) {
    //free all remaining chat states
    for i in 0..MAX_CLIENTS {
        if !chatai.botchatstates[i].is_null() {
            bot_free_chat_state(i as c_int, chatai);
        }
    }
    //free all cached chats
    for i in 0..MAX_CLIENTS {
        if !chatai.ichatdata[i].is_null() {
            FreeMemory((*chatai.ichatdata[i]).chat as *mut c_void);
            FreeMemory(chatai.ichatdata[i] as *mut c_void);
            chatai.ichatdata[i] = null_mut();
        }
    }
    if !chatai.consolemessageheap.is_null() {
        FreeMemory(chatai.consolemessageheap as *mut c_void);
    }
    chatai.consolemessageheap = null_mut();
    if !chatai.matchtemplates.is_null() {
        BotFreeMatchTemplates(chatai.matchtemplates);
    }
    chatai.matchtemplates = null_mut();
    if !chatai.randomstrings.is_null() {
        FreeMemory(chatai.randomstrings as *mut c_void);
    }
    chatai.randomstrings = null_mut();
    if !chatai.synonyms.is_null() {
        FreeMemory(chatai.synonyms as *mut c_void);
    }
    chatai.synonyms = null_mut();
    if !chatai.replychats.is_null() {
        BotFreeReplyChat(chatai.replychats);
    }
    chatai.replychats = null_mut();
}

/// `bot_shutdown_chat_ai` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotShutdownChatAI() {
    bot_shutdown_chat_ai(crate::be_ai_chat::CHATAI.get())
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
        let mut syn = b"a\0".map(|b| b as c_char);
        let mut rep = b"abcd\0".map(|b| b as c_char);
        unsafe { StringReplaceWords(buf.as_mut_ptr(), syn.as_mut_ptr(), rep.as_mut_ptr()) };
        let len = unsafe { strlen(buf.as_ptr()) };
        assert!(len < MSG_SIZE, "{len}");
        // 100 words of 2 bytes, each 3 longer once replaced: 18 fit
        assert_eq!(len, 200 + 3 * 18);
        assert!(buf[MSG_SIZE..].iter().all(|&b| b == 0x55));
    }
}
