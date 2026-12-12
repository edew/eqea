// ui_shared.c lines 1-1298: the file-scope globals (UiShared) and #defines, the menu
// memory pool (UI_Alloc, UI_InitMemory, UI_OutOfMemory), the string pool
// (hashForString, String_Alloc, String_Report, String_Init), the source
// error printer (PC_SourceWarning has no caller), LerpColor, the parsers (Float_Parse ...
// PC_Script_Parse), GradientBar_Paint, Window_Init, Fade,
// Window_Paint, item/menu positions, the Menu/Item lookups, the Script_*
// commands and their table COMMAND_LIST, the Menus_* show/close
// functions, and Item_RunScript.
//
// Found in the C (the nearest defined behaviour is ported instead):
// - PC_SourceError vsprintfs into a 4096-byte static with no bound:
//   vsnprintf stops at 4096.
// - String_Alloc stores through UI_Alloc's result without checking it for
//   NULL (memory pool full): the string is returned without being hashed.
// - Window_Paint reads w->rect (and in debugMode draws it) before checking
//   w for NULL: a window is never NULL here (a WinRef).
// - DC->getTeamColor is taken as set (both modules set it), so Window_Paint
//   and Script_SetTeamColor do not test it.
// - Menu_RunCloseScript runs the close script on a stack itemDef_t whose
//   fields other than parent are uninitialised: it is zeroed.
// - Item_RunScript reads command[0] when String_Parse succeeded but the
//   string pool was full (command NULL): a NULL command is not ";".

pub const SCROLL_TIME_START: c_int = 500;
pub const SCROLL_TIME_ADJUST: c_int = 150;
pub const SCROLL_TIME_ADJUSTOFFSET: c_int = 40;
pub const SCROLL_TIME_FLOOR: c_int = 20;

#[derive(Copy, Clone, Default)]
pub struct scrollInfo_s {
    pub nextScrollTime: c_int,
    pub nextAdjustTime: c_int,
    pub adjustValue: c_int,
    pub scrollKey: c_int,
    pub xStart: f32,
    pub yStart: f32,
    pub item: Option<ItemRef>,
    pub scrollDir: qboolean,
}
pub type scrollInfo_t = scrollInfo_s;

pub const DOUBLE_CLICK_DELAY: c_int = 300;

// CGAME is not defined in either module's build
pub const MEM_POOL_SIZE: c_int = 1024 * 1024;

/// ui_shared.c's file-scope (and function) statics: the parsed menus, the
/// memory and string pools they live in, the open-menu stack, the mouse
/// capture, the key bindings, and *DC's data. The host module owns one
/// and lends it through `UiHost::sh`.
pub struct UiShared {
    pub scrollInfo: scrollInfo_t,
    /// The C's `static void (*captureFunc)(void *p)` (Scroll_ListBox_AutoFunc,
    /// ...). The C's captureData was always &scrollInfo, which they read.
    pub captureFunc: Option<fn(dc: &mut dyn UiHost)>,
    pub itemCapture: Option<ItemRef>, // item that has the mouse captured ( if any )
    /// *DC's data (the ui's uiInfo.uiDC, the cgame's cgDC, without the
    /// callbacks, which are the host's `UiHost` methods)
    pub DC: displayContextDef_t,
    pub g_waitingForKey: qboolean,
    pub g_editingField: qboolean,
    pub g_bindItem: Option<ItemRef>,
    pub g_editItem: Option<ItemRef>,
    /// defined menus: MAX_MENUS of them, `menuCount` parsed
    pub Menus: Vec<menuDef_t>,
    pub menuCount: c_int, // how many
    /// the itemDef_t on the stack with only parent set that
    /// Menu_RunCloseScript, Menus_Activate and Menu_HandleKey run a script
    /// on (`ItemRef::stack(menu)`): zeroed but for its parent before each
    pub stackItem: itemDef_t,
    pub debugMode: qboolean,
    pub lastListBoxClickTime: c_int,
    /// the memory pool's use: UI_Alloc counts the bytes the C allocates
    /// (16-byte aligned) against MEM_POOL_SIZE; the values themselves are
    /// the menus' Vecs and the items' TypeData
    pub allocPoint: c_int,
    pub outOfMemory: c_int,
    pub strPoolIndex: c_int,
    /// the string pool (STRING_POOL_SIZE bytes once String_Alloc first
    /// stores a string); a `PStr` is an offset in it
    pub strPool: Vec<u8>,
    pub strHandleCount: c_int,
    /// the hash chains' heads: indices in `strDefs`
    pub strHandle: [Option<u32>; HASH_TABLE_SIZE as usize],
    /// the hash chains' nodes (the C's from UI_Alloc, counted there)
    pub strDefs: Vec<stringDef_t>,
    pub g_bindings: [bind_t; 60],
    pub g_nameBind1: [c_char; 32],
    pub g_nameBind2: [c_char; 32],
    /// Item_CorrectedTextRect's static result
    pub correctedTextRect: rectDef_t,
    /// Menu_HandleKey's static inHandleKey
    pub inHandleKey: qboolean,
    /// PC_SourceError's static buffer
    pub sourceError: [c_char; 4096],
}

impl Default for UiShared {
    fn default() -> UiShared {
        UiShared::new()
    }
}

impl UiShared {
    pub fn new() -> UiShared {
        UiShared {
            scrollInfo: scrollInfo_s::default(),
            captureFunc: None,
            itemCapture: None,
            DC: displayContextDef_t::default(),
            g_waitingForKey: qfalse,
            g_editingField: qfalse,
            g_bindItem: None,
            g_editItem: None,
            Menus: vec![menuDef_t::default(); MAX_MENUS as usize],
            menuCount: 0,
            stackItem: itemDef_t::default(),
            debugMode: qfalse,
            lastListBoxClickTime: 0,
            allocPoint: 0,
            outOfMemory: 0,
            strPoolIndex: 0,
            strPool: Vec::new(),
            strHandleCount: 0,
            strHandle: [None; HASH_TABLE_SIZE as usize],
            strDefs: Vec::new(),
            g_bindings: G_BINDINGS,
            g_nameBind1: [0; 32],
            g_nameBind2: [0; 32],
            correctedTextRect: rectDef_t::default(),
            inHandleKey: qfalse,
            sourceError: [0; 4096],
        }
    }

    /// The pool string `p` (String_Alloc's result).
    pub fn str(&self, p: PStr) -> &CStr {
        if p == PStr::EMPTY {
            return c"";
        }
        CStr::from_bytes_until_nul(&self.strPool[p.0 as usize..]).expect("a pool string ends in NUL")
    }

    /// The menu numbered `m` in Menus.
    pub fn menu(&self, m: MenuRef) -> &menuDef_t {
        &self.Menus[m]
    }

    pub fn menu_mut(&mut self, m: MenuRef) -> &mut menuDef_t {
        &mut self.Menus[m]
    }

    /// The item `r` names.
    pub fn item(&self, r: ItemRef) -> &itemDef_t {
        if r.slot == ItemRef::STACK {
            return &self.stackItem;
        }
        &self.Menus[r.menu as usize].items[r.slot as usize]
    }

    /// The window `w` names.
    pub fn win(&self, w: WinRef) -> &Window {
        match w {
            WinRef::Menu(m) => &self.menu(m).window,
            WinRef::Item(i) => &self.item(i).window,
        }
    }

    pub fn win_mut(&mut self, w: WinRef) -> &mut Window {
        match w {
            WinRef::Menu(m) => &mut self.menu_mut(m).window,
            WinRef::Item(i) => &mut self.item_mut(i).window,
        }
    }

    pub fn item_mut(&mut self, r: ItemRef) -> &mut itemDef_t {
        if r.slot == ItemRef::STACK {
            return &mut self.stackItem;
        }
        &mut self.Menus[r.menu as usize].items[r.slot as usize]
    }
}

impl ItemRef {
    /// `slot` of the scripts' stack item, `UiShared::stackItem`
    pub const STACK: u16 = u16::MAX;

    /// slot `slot` of menu `menu`
    pub fn new(menu: MenuRef, slot: usize) -> ItemRef {
        ItemRef { menu: menu as u16, slot: slot as u16 }
    }

    /// the scripts' stack item, whose parent is `menu`
    pub fn stack(menu: MenuRef) -> ItemRef {
        ItemRef { menu: menu as u16, slot: ItemRef::STACK }
    }

    /// the menu that owns the item (the C's item->parent)
    pub fn menu(self) -> MenuRef {
        self.menu as usize
    }
}

/// The pool string `p` as an owned C string (empty for none: the C's NULL).
fn a_owned(sh: &UiShared, p: Option<PStr>) -> CString {
    match p {
        Some(p) => sh.str(p).to_owned(),
        None => CString::default(),
    }
}

/// `Q_stricmp(name, s) == 0`, a NULL name never matching (the C's Q_stricmp
/// returns -1 for a NULL).
fn a_name_is(sh: &UiShared, name: Option<PStr>, s: &CStr) -> bool {
    match name {
        Some(n) => Q_stricmp(sh.str(n), s) == 0,
        None => false,
    }
}

/*
===============
UI_Alloc
===============
*/
/// Whether `size` more bytes fit in the memory pool (the C's non-NULL
/// result), counting them; the caller makes the value.
pub fn UI_Alloc(dc: &mut dyn UiHost, size: c_int) -> bool {
    let sh = dc.sh();
    if sh.allocPoint.wrapping_add(size) > MEM_POOL_SIZE {
        sh.outOfMemory = qtrue as c_int;
        dc.Print(c"UI_Alloc: Failure. Out of memory!\n");
        //DC->trap_Print(S_COLOR_YELLOW"WARNING: UI Out of Memory!\n");
        return false;
    }

    sh.allocPoint = sh.allocPoint.wrapping_add(size.wrapping_add(15) & !15);

    true
}

/*
===============
UI_InitMemory
===============
*/
pub fn UI_InitMemory(dc: &mut dyn UiHost) {
    let sh = dc.sh();
    sh.allocPoint = 0;
    sh.outOfMemory = qfalse as c_int;
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn UI_OutOfMemory(dc: &mut dyn UiHost) -> qboolean {
    dc.sh().outOfMemory as qboolean
}

pub const HASH_TABLE_SIZE: c_int = 2048;
/*
================
return a hash value for the string
================
*/
fn hashForString(str: &CStr) -> c_long {
    let mut i: c_int;
    let mut hash: c_long;
    let mut letter: c_char;

    hash = 0;
    i = 0;
    for &b in str.to_bytes() {
        // tolower in the C locale
        letter = b.to_ascii_lowercase() as c_char;
        hash = hash.wrapping_add((letter as c_long).wrapping_mul(i.wrapping_add(119) as c_long));
        i = i.wrapping_add(1);
    }
    hash &= (HASH_TABLE_SIZE - 1) as c_long;
    hash
}

/// a node of the string pool's hash chains
#[derive(Copy, Clone)]
pub struct stringDef_s {
    /// the next node in `UiShared::strDefs`
    pub next: Option<u32>,
    pub str: PStr,
}
pub type stringDef_t = stringDef_s;


pub fn String_Alloc(dc: &mut dyn UiHost, p: Option<&CStr>) -> Option<PStr> {
    let len: c_int;
    let hash: c_long;
    let mut str: Option<u32>;
    let mut last: Option<u32>;

    let p = p?;

    if p.to_bytes().is_empty() {
        return Some(PStr::EMPTY);
    }

    hash = hashForString(p);

    let sh = dc.sh();
    str = sh.strHandle[hash as usize];
    while let Some(s) = str {
        let d = sh.strDefs[s as usize];
        if sh.str(d.str) == p {
            return Some(d.str);
        }
        str = d.next;
    }

    len = p.to_bytes().len() as c_int;
    if len.wrapping_add(sh.strPoolIndex).wrapping_add(1) < STRING_POOL_SIZE {
        let ph = sh.strPoolIndex as usize;
        if sh.strPool.is_empty() {
            sh.strPool = vec![0u8; STRING_POOL_SIZE as usize];
        }
        sh.strPool[ph..ph + len as usize].copy_from_slice(p.to_bytes());
        sh.strPool[ph + len as usize] = 0;
        sh.strPoolIndex = sh.strPoolIndex.wrapping_add(len.wrapping_add(1));

        // (as in the C: with two or more entries in the chain, `last` ends
        // at the next-to-last one, so the new entry replaces the last)
        str = sh.strHandle[hash as usize];
        last = str;
        while let Some(s) = str {
            let Some(n) = sh.strDefs[s as usize].next else { break };
            last = str;
            str = Some(n);
        }

        // Found in the C: UI_Alloc's NULL (pool full) is dereferenced here.
        if !UI_Alloc(dc, 16 /* sizeof(stringDef_t) */) {
            return Some(PStr(ph as u32));
        }
        let sh = dc.sh();
        sh.strDefs.push(stringDef_t { next: None, str: PStr(ph as u32) });
        let new = (sh.strDefs.len() - 1) as u32;
        if let Some(l) = last {
            sh.strDefs[l as usize].next = Some(new);
        } else {
            sh.strHandle[hash as usize] = Some(new);
        }
        return Some(PStr(ph as u32));
    }
    None
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn String_Report(dc: &mut dyn UiHost) {
    let mut f: f32;
    dc.Print(c"Memory/String Pool Info\n");
    dc.Print(c"----------------\n");
    f = dc.sh().strPoolIndex as f32;
    f /= STRING_POOL_SIZE as f32;
    f *= 100.0;
    let msg = va!(
        c"String Pool is %.1f%% full, %i bytes out of %i used.\n",
        f as f64,
        dc.sh().strPoolIndex,
        STRING_POOL_SIZE as c_int,
    );
    dc.Print(&msg);
    f = dc.sh().allocPoint as f32;
    f /= MEM_POOL_SIZE as f32;
    f *= 100.0;
    let msg = va!(
        c"Memory Pool is %.1f%% full, %i bytes out of %i used.\n",
        f as f64,
        dc.sh().allocPoint,
        MEM_POOL_SIZE,
    );
    dc.Print(&msg);
}

/*
=================
String_Init
=================
*/
pub fn String_Init(dc: &mut dyn UiHost) {
    let sh = dc.sh();
    sh.strHandle = [None; HASH_TABLE_SIZE as usize];
    sh.strDefs.clear();
    sh.strHandleCount = 0;
    sh.strPoolIndex = 0;
    sh.menuCount = 0;
    UI_InitMemory(dc);
    if dc.has_getBindingBuf() {
        Controls_GetConfig(dc);
    }
}

/*
=================
PC_SourceError
=================
*/
/// PC_SourceError (pc_source_error!; a C variadic)
fn PC_SourceError_fmt(dc: &mut dyn UiHost, handle: c_int, text: &CStr) {
    let mut line: c_int;
    let mut filename = [0 as c_char; 128];

    // Found in the C: vsprintf, unbounded
    Q_strncpyz(&mut dc.sh().sourceError, text);

    filename[0] = 0;
    line = 0;
    dc.trap_PC_SourceFileAndLine(handle, &mut filename, &mut line);

    let msg = va!(
        c"^1ERROR: %s, line %d: %s\n",
        q3shared::q_shared::cstr(&filename),
        line,
        q3shared::q_shared::cstr(&dc.sh().sourceError)
    );
    dc.Print(&msg);
}

/*
=================
LerpColor
=================
*/
pub fn LerpColor(a: &vec4_t, b: &vec4_t, c: &mut vec4_t, t: f32) {
    let mut i: usize;

    // lerp and clamp each component
    i = 0;
    while i < 4 {
        c[i] = a[i] + t * (b[i] - a[i]);
        if c[i] < 0.0 {
            c[i] = 0.0;
        } else if c[i] > 1.0 {
            c[i] = 1.0;
        }
        i += 1;
    }
}

/*
=================
Float_Parse
=================
*/
pub fn Float_Parse(p: &mut Option<&[c_char]>, f: &mut f32) -> qboolean {
    let token = COM_ParseExt(p, false);
    if !token.to_bytes().is_empty() {
        *f = atof(&token);
        qtrue
    } else {
        qfalse
    }
}

/*
=================
PC_Float_Parse
=================
*/
pub fn PC_Float_Parse(dc: &mut dyn UiHost, handle: c_int, f: &mut f32) -> qboolean {
    let mut token: pc_token_t = pc_token_t::default();
    let mut negative: c_int = qfalse as c_int;

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] == b'-' as c_char {
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        negative = qtrue as c_int;
    }
    if token.type_ != TT_NUMBER {
        pc_source_error!(dc, handle, c"expected float but found %s\n", q3shared::q_shared::cstr(&token.string));
        return qfalse;
    }
    if negative != 0 {
        *f = -token.floatvalue;
    } else {
        *f = token.floatvalue;
    }
    qtrue
}

/*
=================
Color_Parse
=================
*/
pub fn Color_Parse(p: &mut Option<&[c_char]>, c: &mut vec4_t) -> qboolean {
    let mut i: usize;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if Float_Parse(p, &mut f) == 0 {
            return qfalse;
        }
        c[i] = f;
        i += 1;
    }
    qtrue
}

/*
=================
PC_Color_Parse
=================
*/
pub fn PC_Color_Parse(dc: &mut dyn UiHost, handle: c_int, c: &mut vec4_t) -> qboolean {
    let mut i: usize;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(dc, handle, &mut f) == 0 {
            return qfalse;
        }
        c[i] = f;
        i += 1;
    }
    qtrue
}

/*
=================
Int_Parse
=================
*/
pub fn Int_Parse(p: &mut Option<&[c_char]>, i: &mut c_int) -> qboolean {
    let token = COM_ParseExt(p, false);

    if !token.to_bytes().is_empty() {
        *i = atoi(&token);
        qtrue
    } else {
        qfalse
    }
}

/*
=================
PC_Int_Parse
=================
*/
pub fn PC_Int_Parse(dc: &mut dyn UiHost, handle: c_int, i: &mut c_int) -> qboolean {
    let mut token: pc_token_t = pc_token_t::default();
    let mut negative: c_int = qfalse as c_int;

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] == b'-' as c_char {
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        negative = qtrue as c_int;
    }
    if token.type_ != TT_NUMBER {
        pc_source_error!(dc, handle, c"expected integer but found %s\n", q3shared::q_shared::cstr(&token.string));
        return qfalse;
    }
    *i = token.intvalue;
    if negative != 0 {
        *i = (*i).wrapping_neg();
    }
    qtrue
}

/*
=================
Rect_Parse
=================
*/
pub fn Rect_Parse(p: &mut Option<&[c_char]>, r: &mut rectDef_t) -> qboolean {
    if Float_Parse(p, &mut r.x) != 0 {
        if Float_Parse(p, &mut r.y) != 0 {
            if Float_Parse(p, &mut r.w) != 0 {
                if Float_Parse(p, &mut r.h) != 0 {
                    return qtrue;
                }
            }
        }
    }
    qfalse
}

/*
=================
PC_Rect_Parse
=================
*/
pub fn PC_Rect_Parse(dc: &mut dyn UiHost, handle: c_int, r: &mut rectDef_t) -> qboolean {
    if PC_Float_Parse(dc, handle, &mut r.x) != 0 {
        if PC_Float_Parse(dc, handle, &mut r.y) != 0 {
            if PC_Float_Parse(dc, handle, &mut r.w) != 0 {
                if PC_Float_Parse(dc, handle, &mut r.h) != 0 {
                    return qtrue;
                }
            }
        }
    }
    qfalse
}

/*
=================
String_Parse
=================
*/
pub fn String_Parse(dc: &mut dyn UiHost, p: &mut Option<&[c_char]>, out: &mut Option<PStr>) -> qboolean {
    let token = COM_ParseExt(p, false);
    if !token.to_bytes().is_empty() {
        *out = String_Alloc(dc, Some(&token));
        return qtrue;
    }
    qfalse
}

/*
=================
PC_String_Parse
=================
*/
pub fn PC_String_Parse(dc: &mut dyn UiHost, handle: c_int, out: &mut Option<PStr>) -> qboolean {
    let mut token: pc_token_t = pc_token_t::default();

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }

    *out = String_Alloc(dc, Some(&q3shared::q_shared::cstr(&token.string)));
    qtrue
}

/*
=================
PC_Script_Parse
=================
*/
pub fn PC_Script_Parse(dc: &mut dyn UiHost, handle: c_int, out: &mut Option<PStr>) -> qboolean {
    let mut script = [0 as c_char; 1024];
    let mut token: pc_token_t = pc_token_t::default();

    // scripts start with { and have ; separated command lists.. commands are command, arg..
    // basically we want everything between the { } as it will be interpreted at run time

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if Q_stricmp(&q3shared::q_shared::cstr(&token.string), c"{") != 0 {
        return qfalse;
    }

    loop {
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }

        if Q_stricmp(&q3shared::q_shared::cstr(&token.string), c"}") == 0 {
            *out = String_Alloc(dc, Some(&q3shared::q_shared::cstr(&script)));
            return qtrue;
        }

        if token.string[1] != 0 {
            Q_strcat(&mut script, &va!(c"\"%s\"", q3shared::q_shared::cstr(&token.string)));
        } else {
            Q_strcat(&mut script, &q3shared::q_shared::cstr(&token.string));
        }
        Q_strcat(&mut script, c" ");
    }
}

// display, window, menu, item code
//

/*
==================
Init_Display

Initializes the display with a structure to all the drawing routines
 ==================
*/
// type and style painting

pub fn GradientBar_Paint(dc: &mut dyn UiHost, rect: &rectDef_t, color: &vec4_t) {
    // gradient bar takes two paints
    dc.setColor(Some(color));
    let bar = dc.sh().DC.Assets.gradientBar;
    dc.drawHandlePic(rect.x, rect.y, rect.w, rect.h, bar);
    dc.setColor(None);
}

/*
==================
Window_Init

Initializes a window structure ( windowDef_t ) with defaults

==================
*/
pub fn Window_Init(w: &mut Window) {
    *w = windowDef_t::default();
    w.borderSize = 1.0;
    w.foreColor[3] = 1.0;
    w.foreColor[2] = 1.0;
    w.foreColor[1] = 1.0;
    w.foreColor[0] = 1.0;
    w.cinematic = -1;
}

pub fn Fade(
    realTime: c_int,
    flags: &mut c_int,
    f: &mut f32,
    clamp: f32,
    nextTime: &mut c_int,
    offsetTime: c_int,
    bFlags: qboolean,
    fadeAmount: f32,
) {
    if *flags & (WINDOW_FADINGOUT | WINDOW_FADINGIN) != 0 {
        if realTime > *nextTime {
            *nextTime = realTime.wrapping_add(offsetTime);
            if *flags & WINDOW_FADINGOUT != 0 {
                *f -= fadeAmount;
                if bFlags != 0 && *f <= 0.0 {
                    *flags &= !(WINDOW_FADINGOUT | WINDOW_VISIBLE);
                }
            } else {
                *f += fadeAmount;
                if *f >= clamp {
                    *f = clamp;
                    if bFlags != 0 {
                        *flags &= !WINDOW_FADINGIN;
                    }
                }
            }
        }
    }
}

pub fn Window_Paint(dc: &mut dyn UiHost, w: WinRef, fadeAmount: f32, fadeClamp: f32, fadeCycle: f32) {
    // the window is painted as a copy (no callback touches it) and put back
    let mut win: Window = *dc.sh().win(w);
    a_window_paint(dc, &mut win, fadeAmount, fadeClamp, fadeCycle);
    *dc.sh().win_mut(w) = win;
}

fn a_window_paint(dc: &mut dyn UiHost, w: &mut Window, fadeAmount: f32, fadeClamp: f32, fadeCycle: f32) {
    //float bordersize = 0;
    let mut color: vec4_t = [0.0; 4];
    let mut fillRect: rectDef_t = w.rect;

    if dc.sh().debugMode != 0 {
        color[3] = 1.0;
        color[2] = 1.0;
        color[1] = 1.0;
        color[0] = 1.0;
        dc.drawRect(w.rect.x, w.rect.y, w.rect.w, w.rect.h, 1.0, &color);
    }

    if w.style == 0 && w.border == 0 {
        return;
    }

    if w.border != 0 {
        fillRect.x += w.borderSize;
        fillRect.y += w.borderSize;
        fillRect.w -= w.borderSize + 1.0;
        fillRect.h -= w.borderSize + 1.0;
    }

    if w.style == WINDOW_STYLE_FILLED {
        // box, but possible a shader that needs filled
        if w.background != 0 {
            let realTime = dc.sh().DC.realTime;
            Fade(
                realTime,
                &mut w.flags,
                &mut w.backColor[3],
                fadeClamp,
                &mut w.nextTime,
                q3shared::c_ftoi(fadeCycle),
                qtrue,
                fadeAmount,
            );
            dc.setColor(Some(&w.backColor));
            dc.drawHandlePic(fillRect.x, fillRect.y, fillRect.w, fillRect.h, w.background);
            dc.setColor(None);
        } else {
            dc.fillRect(fillRect.x, fillRect.y, fillRect.w, fillRect.h, &w.backColor);
        }
    } else if w.style == WINDOW_STYLE_GRADIENT {
        GradientBar_Paint(dc, &fillRect, &w.backColor);
        // gradient bar
    } else if w.style == WINDOW_STYLE_SHADER {
        if w.flags & WINDOW_FORECOLORSET != 0 {
            dc.setColor(Some(&w.foreColor));
        }
        dc.drawHandlePic(fillRect.x, fillRect.y, fillRect.w, fillRect.h, w.background);
        dc.setColor(None);
    } else if w.style == WINDOW_STYLE_TEAMCOLOR {
        dc.getTeamColor(&mut color);
        dc.fillRect(fillRect.x, fillRect.y, fillRect.w, fillRect.h, &color);
    } else if w.style == WINDOW_STYLE_CINEMATIC {
        if w.cinematic == -1 {
            let name = a_owned(dc.sh(), w.cinematicName);
            w.cinematic = dc.playCinematic(&name, fillRect.x, fillRect.y, fillRect.w, fillRect.h);
            if w.cinematic == -1 {
                w.cinematic = -2;
            }
        }
        if w.cinematic >= 0 {
            dc.runCinematicFrame(w.cinematic);
            dc.drawCinematic(w.cinematic, fillRect.x, fillRect.y, fillRect.w, fillRect.h);
        }
    }

    if w.border == WINDOW_BORDER_FULL {
        // full
        // HACK HACK HACK
        if w.style == WINDOW_STYLE_TEAMCOLOR {
            if color[0] > 0.0 {
                // red
                color[0] = 1.0;
                color[2] = 0.5;
                color[1] = 0.5;
            } else {
                color[2] = 1.0;
                color[1] = 0.5;
                color[0] = 0.5;
            }
            color[3] = 1.0;
            dc.drawRect(w.rect.x, w.rect.y, w.rect.w, w.rect.h, w.borderSize, &color);
        } else {
            dc.drawRect(w.rect.x, w.rect.y, w.rect.w, w.rect.h, w.borderSize, &w.borderColor);
        }
    } else if w.border == WINDOW_BORDER_HORZ {
        // top/bottom
        dc.setColor(Some(&w.borderColor));
        dc.drawTopBottom(w.rect.x, w.rect.y, w.rect.w, w.rect.h, w.borderSize);
        dc.setColor(None);
    } else if w.border == WINDOW_BORDER_VERT {
        // left right
        dc.setColor(Some(&w.borderColor));
        dc.drawSides(w.rect.x, w.rect.y, w.rect.w, w.rect.h, w.borderSize);
        dc.setColor(None);
    } else if w.border == WINDOW_BORDER_KCGRADIENT {
        // this is just two gradient bars along each horz edge
        let mut r: rectDef_t = w.rect;
        r.h = w.borderSize;
        GradientBar_Paint(dc, &r, &w.borderColor);
        r.y = w.rect.y + w.rect.h - 1.0;
        GradientBar_Paint(dc, &r, &w.borderColor);
    }
}

pub fn Item_SetScreenCoords(dc: &mut dyn UiHost, item: ItemRef, mut x: f32, mut y: f32) {
    let item = dc.sh().item_mut(item);

    if item.window.border != 0 {
        x += item.window.borderSize;
        y += item.window.borderSize;
    }

    item.window.rect.x = x + item.window.rectClient.x;
    item.window.rect.y = y + item.window.rectClient.y;
    item.window.rect.w = item.window.rectClient.w;
    item.window.rect.h = item.window.rectClient.h;

    // force the text rects to recompute
    item.textRect.w = 0.0;
    item.textRect.h = 0.0;
}

// FIXME: consolidate this with nearby stuff
pub fn Item_UpdatePosition(dc: &mut dyn UiHost, item: ItemRef) {
    let mut x: f32;
    let mut y: f32;

    let sh = dc.sh();
    let Some(menu) = sh.item(item).parent.get() else {
        return;
    };
    let menu = sh.menu(menu);

    x = menu.window.rect.x;
    y = menu.window.rect.y;

    if menu.window.border != 0 {
        x += menu.window.borderSize;
        y += menu.window.borderSize;
    }

    Item_SetScreenCoords(dc, item, x, y);
}

// menus
pub fn Menu_UpdatePosition(dc: &mut dyn UiHost, menu: MenuRef) {
    let mut i: c_int;
    let mut x: f32;
    let mut y: f32;

    let m = dc.sh().menu(menu);
    x = m.window.rect.x;
    y = m.window.rect.y;
    if m.window.border != 0 {
        x += m.window.borderSize;
        y += m.window.borderSize;
    }

    i = 0;
    while i < dc.sh().menu(menu).itemCount {
        Item_SetScreenCoords(dc, ItemRef::new(menu, i as usize), x, y);
        i += 1;
    }
}

pub fn Menu_PostParse(dc: &mut dyn UiHost, menu: MenuRef) {
    let m = dc.sh().menu_mut(menu);
    if m.fullScreen != 0 {
        m.window.rect.x = 0.0;
        m.window.rect.y = 0.0;
        m.window.rect.w = 640.0;
        m.window.rect.h = 480.0;
    }
    Menu_UpdatePosition(dc, menu);
}

pub fn Menu_ClearFocus(dc: &mut dyn UiHost, menu: MenuRef) -> Option<ItemRef> {
    let mut i: c_int;
    let mut ret: Option<ItemRef> = None;

    i = 0;
    while i < dc.sh().menu(menu).itemCount {
        let it = ItemRef::new(menu, i as usize);
        let sh = dc.sh();
        let item = sh.item_mut(it);
        if item.window.flags & WINDOW_HASFOCUS != 0 {
            ret = Some(it);
        }
        item.window.flags &= !WINDOW_HASFOCUS;
        if let Some(lf) = item.leaveFocus {
            let s = sh.str(lf).to_owned();
            Item_RunScript(dc, it, &s);
        }
        i += 1;
    }

    ret
}

pub fn IsVisible(flags: c_int) -> qboolean {
    (flags & WINDOW_VISIBLE != 0 && flags & WINDOW_FADINGOUT == 0) as qboolean
}

pub fn Rect_ContainsPoint(rect: &rectDef_t, x: f32, y: f32) -> qboolean {
    if x > rect.x && x < rect.x + rect.w && y > rect.y && y < rect.y + rect.h {
        return qtrue;
    }
    qfalse
}

pub fn Menu_ItemsMatchingGroup(dc: &mut dyn UiHost, menu: MenuRef, name: &CStr) -> c_int {
    let mut i: c_int;
    let mut count: c_int = 0;
    let sh: &UiShared = dc.sh();
    let m = sh.menu(menu);
    i = 0;
    while i < m.itemCount {
        let w = &m.items[i as usize].window;
        if a_name_is(sh, w.name, name) || a_name_is(sh, w.group, name) {
            count += 1;
        }
        i += 1;
    }
    count
}

pub fn Menu_GetMatchingItemByNumber(
    dc: &mut dyn UiHost,
    menu: MenuRef,
    index: c_int,
    name: &CStr,
) -> Option<ItemRef> {
    let mut i: c_int;
    let mut count: c_int = 0;
    let sh: &UiShared = dc.sh();
    let m = sh.menu(menu);
    i = 0;
    while i < m.itemCount {
        let w = &m.items[i as usize].window;
        if a_name_is(sh, w.name, name) || a_name_is(sh, w.group, name) {
            if count == index {
                return Some(ItemRef::new(menu, i as usize));
            }
            count += 1;
        }
        i += 1;
    }
    None
}

/// which colour of a window a script sets (backcolor, forecolor, bordercolor)
fn a_color_slot(w: &mut Window, which: u8) -> Option<&mut vec4_t> {
    match which {
        1 => Some(&mut w.backColor),
        2 => Some(&mut w.foreColor),
        3 => Some(&mut w.borderColor),
        _ => None,
    }
}

/// the colour a script's name selects: 0 none, 1 back, 2 fore, 3 border
fn a_color_which(sh: &UiShared, name: Option<PStr>) -> u8 {
    if a_name_is(sh, name, c"backcolor") {
        1
    } else if a_name_is(sh, name, c"forecolor") {
        2
    } else if a_name_is(sh, name, c"bordercolor") {
        3
    } else {
        0
    }
}

pub fn Script_SetColor(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    let mut i: usize;
    let mut f: f32 = 0.0;
    // expecting type of color to set and 4 args for the color
    if String_Parse(dc, args, &mut name) != 0 {
        let sh = dc.sh();
        let which = a_color_which(sh, name);
        let w = &mut sh.item_mut(item).window;
        if which == 1 {
            w.flags |= WINDOW_BACKCOLORSET;
        } else if which == 2 {
            w.flags |= WINDOW_FORECOLORSET;
        }

        if let Some(out) = a_color_slot(w, which) {
            i = 0;
            while i < 4 {
                if Float_Parse(args, &mut f) == 0 {
                    return;
                }
                out[i] = f;
                i += 1;
            }
        }
    }
}

pub fn Script_SetAsset(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    // expecting name to set asset to
    if String_Parse(dc, args, &mut name) != 0 {
        // check for a model
        if dc.sh().item(item).type_ == ITEM_TYPE_MODEL {}
    }
}

pub fn Script_SetBackground(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    // expecting name to set asset to
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        let shader = dc.registerShaderNoMip(&name);
        dc.sh().item_mut(item).window.background = shader;
    }
}

pub fn Menu_FindItemByName(dc: &mut dyn UiHost, menu: MenuRef, p: &CStr) -> Option<ItemRef> {
    let mut i: c_int;

    let sh: &UiShared = dc.sh();
    let m = sh.menu(menu);
    i = 0;
    while i < m.itemCount {
        if a_name_is(sh, m.items[i as usize].window.name, p) {
            return Some(ItemRef::new(menu, i as usize));
        }
        i += 1;
    }

    None
}

pub fn Script_SetTeamColor(dc: &mut dyn UiHost, item: ItemRef, _args: &mut Option<&[c_char]>) {
    // (both hosts set DC->getTeamColor)
    let mut i: usize;
    let mut color: vec4_t = [0.0; 4];
    dc.getTeamColor(&mut color);
    i = 0;
    while i < 4 {
        dc.sh().item_mut(item).window.backColor[i] = color[i];
        i += 1;
    }
}

pub fn Script_SetItemColor(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut itemname: Option<PStr> = None;
    let mut name: Option<PStr> = None;
    let mut color: vec4_t = [0.0; 4];
    let mut i: usize;
    // expecting type of color to set and 4 args for the color
    if String_Parse(dc, args, &mut itemname) != 0 && String_Parse(dc, args, &mut name) != 0 {
        let mut j: c_int;
        let itemname = a_owned(dc.sh(), itemname);
        let menu = item.menu();
        let count: c_int = Menu_ItemsMatchingGroup(dc, menu, &itemname);

        if Color_Parse(args, &mut color) == 0 {
            return;
        }

        let which = a_color_which(dc.sh(), name);
        j = 0;
        while j < count {
            if let Some(item2) = Menu_GetMatchingItemByNumber(dc, menu, j, &itemname) {
                let w = &mut dc.sh().item_mut(item2).window;
                if which == 2 {
                    w.flags |= WINDOW_FORECOLORSET;
                }
                if let Some(out) = a_color_slot(w, which) {
                    i = 0;
                    while i < 4 {
                        out[i] = color[i];
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

pub fn Menu_ShowItemByName(dc: &mut dyn UiHost, menu: MenuRef, p: &CStr, bShow: qboolean) {
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(dc, menu, p);
    i = 0;
    while i < count {
        if let Some(item) = Menu_GetMatchingItemByNumber(dc, menu, i, p) {
            let w = &mut dc.sh().item_mut(item).window;
            if bShow != 0 {
                w.flags |= WINDOW_VISIBLE;
            } else {
                w.flags &= !WINDOW_VISIBLE;
                // stop cinematics playing in the window
                if w.cinematic >= 0 {
                    let cinematic = w.cinematic;
                    dc.stopCinematic(cinematic);
                    dc.sh().item_mut(item).window.cinematic = -1;
                }
            }
        }
        i += 1;
    }
}

pub fn Menu_FadeItemByName(dc: &mut dyn UiHost, menu: MenuRef, p: &CStr, fadeOut: qboolean) {
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(dc, menu, p);
    i = 0;
    while i < count {
        if let Some(item) = Menu_GetMatchingItemByNumber(dc, menu, i, p) {
            let w = &mut dc.sh().item_mut(item).window;
            if fadeOut != 0 {
                w.flags |= WINDOW_FADINGOUT | WINDOW_VISIBLE;
                w.flags &= !WINDOW_FADINGIN;
            } else {
                w.flags |= WINDOW_VISIBLE | WINDOW_FADINGIN;
                w.flags &= !WINDOW_FADINGOUT;
            }
        }
        i += 1;
    }
}

pub fn Menus_FindByName(dc: &mut dyn UiHost, p: &CStr) -> Option<MenuRef> {
    let mut i: c_int;
    let sh: &UiShared = dc.sh();
    i = 0;
    while i < sh.menuCount {
        if a_name_is(sh, sh.Menus[i as usize].window.name, p) {
            return Some(i as usize);
        }
        i += 1;
    }
    None
}

pub fn Menus_OpenByName(dc: &mut dyn UiHost, p: &CStr) {
    Menus_ActivateByName(dc, p);
}

fn Menu_RunCloseScript(dc: &mut dyn UiHost, menu: MenuRef) {
    let sh = dc.sh();
    let m = sh.menu(menu);
    if m.window.flags & WINDOW_VISIBLE != 0 {
        if let Some(on_close) = m.onClose {
            let script = sh.str(on_close).to_owned();
            // Found in the C: every field but parent is left uninitialised;
            // zeroed here.
            sh.stackItem = itemDef_t::default();
            sh.stackItem.parent = Idx::some(menu);
            Item_RunScript(dc, ItemRef::stack(menu), &script);
        }
    }
}

pub fn Menus_CloseByName(dc: &mut dyn UiHost, p: &CStr) {
    if let Some(menu) = Menus_FindByName(dc, p) {
        Menu_RunCloseScript(dc, menu);
        dc.sh().menu_mut(menu).window.flags &= !(WINDOW_VISIBLE | WINDOW_HASFOCUS);
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn Menus_CloseAll(dc: &mut dyn UiHost) {
    let mut i: c_int;
    i = 0;
    while i < dc.sh().menuCount {
        Menu_RunCloseScript(dc, i as usize);
        dc.sh().Menus[i as usize].window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
        i += 1;
    }
}

pub fn Script_Show(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        Menu_ShowItemByName(dc, item.menu(), &name, qtrue);
    }
}

pub fn Script_Hide(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        Menu_ShowItemByName(dc, item.menu(), &name, qfalse);
    }
}

pub fn Script_FadeIn(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        Menu_FadeItemByName(dc, item.menu(), &name, qfalse);
    }
}

pub fn Script_FadeOut(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        Menu_FadeItemByName(dc, item.menu(), &name, qtrue);
    }
}

pub fn Script_Open(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        Menus_OpenByName(dc, &name);
    }
}

pub fn Script_ConditionalOpen(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut cvar: Option<PStr> = None;
    let mut name1: Option<PStr> = None;
    let mut name2: Option<PStr> = None;
    let val: f32;

    if String_Parse(dc, args, &mut cvar) != 0
        && String_Parse(dc, args, &mut name1) != 0
        && String_Parse(dc, args, &mut name2) != 0
    {
        let sh = dc.sh();
        let (cvar, name1, name2) = (a_owned(sh, cvar), a_owned(sh, name1), a_owned(sh, name2));
        val = dc.getCVarValue(&cvar);
        if val == 0.0f32 {
            Menus_OpenByName(dc, &name2);
        } else {
            Menus_OpenByName(dc, &name1);
        }
    }
}

pub fn Script_Close(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        Menus_CloseByName(dc, &name);
    }
}

pub fn Menu_TransitionItemByName(
    dc: &mut dyn UiHost,
    menu: MenuRef,
    p: &CStr,
    rectFrom: rectDef_t,
    rectTo: rectDef_t,
    time: c_int,
    amt: f32,
) {
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(dc, menu, p);
    i = 0;
    while i < count {
        if let Some(item) = Menu_GetMatchingItemByNumber(dc, menu, i, p) {
            let w = &mut dc.sh().item_mut(item).window;
            w.flags |= WINDOW_INTRANSITION | WINDOW_VISIBLE;
            w.offsetTime = time;
            w.rectClient = rectFrom;
            w.rectEffects = rectTo;
            // (the C calls int abs() on the float differences: truncated to
            // int first)
            w.rectEffects2.x = q3shared::c_ftoi(rectTo.x - rectFrom.x).wrapping_abs() as f32 / amt;
            w.rectEffects2.y = q3shared::c_ftoi(rectTo.y - rectFrom.y).wrapping_abs() as f32 / amt;
            w.rectEffects2.w = q3shared::c_ftoi(rectTo.w - rectFrom.w).wrapping_abs() as f32 / amt;
            w.rectEffects2.h = q3shared::c_ftoi(rectTo.h - rectFrom.h).wrapping_abs() as f32 / amt;
            Item_UpdatePosition(dc, item);
        }
        i += 1;
    }
}

pub fn Script_Transition(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    let mut rectFrom: rectDef_t = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut rectTo: rectDef_t = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut time: c_int = 0;
    let mut amt: f32 = 0.0;

    if String_Parse(dc, args, &mut name) != 0 {
        if Rect_Parse(args, &mut rectFrom) != 0
            && Rect_Parse(args, &mut rectTo) != 0
            && Int_Parse(args, &mut time) != 0
            && Float_Parse(args, &mut amt) != 0
        {
            let name = a_owned(dc.sh(), name);
            Menu_TransitionItemByName(dc, item.menu(), &name, rectFrom, rectTo, time, amt);
        }
    }
}

pub fn Menu_OrbitItemByName(
    dc: &mut dyn UiHost,
    menu: MenuRef,
    p: &CStr,
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    time: c_int,
) {
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(dc, menu, p);
    i = 0;
    while i < count {
        if let Some(item) = Menu_GetMatchingItemByNumber(dc, menu, i, p) {
            let w = &mut dc.sh().item_mut(item).window;
            w.flags |= WINDOW_ORBITING | WINDOW_VISIBLE;
            w.offsetTime = time;
            w.rectEffects.x = cx;
            w.rectEffects.y = cy;
            w.rectClient.x = x;
            w.rectClient.y = y;
            Item_UpdatePosition(dc, item);
        }
        i += 1;
    }
}

pub fn Script_Orbit(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    let mut cx: f32 = 0.0;
    let mut cy: f32 = 0.0;
    let mut x: f32 = 0.0;
    let mut y: f32 = 0.0;
    let mut time: c_int = 0;

    if String_Parse(dc, args, &mut name) != 0 {
        if Float_Parse(args, &mut x) != 0
            && Float_Parse(args, &mut y) != 0
            && Float_Parse(args, &mut cx) != 0
            && Float_Parse(args, &mut cy) != 0
            && Int_Parse(args, &mut time) != 0
        {
            let name = a_owned(dc.sh(), name);
            Menu_OrbitItemByName(dc, item.menu(), &name, x, y, cx, cy, time);
        }
    }
}

pub fn Script_SetFocus(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;

    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        let menu = item.menu();
        if let Some(focusItem) = Menu_FindItemByName(dc, menu, &name) {
            let flags = dc.sh().item(focusItem).window.flags;
            if flags & WINDOW_DECORATION == 0 && flags & WINDOW_HASFOCUS == 0 {
                Menu_ClearFocus(dc, menu);
                let sh = dc.sh();
                let fi = sh.item_mut(focusItem);
                fi.window.flags |= WINDOW_HASFOCUS;
                if let Some(on_focus) = fi.onFocus {
                    let s = sh.str(on_focus).to_owned();
                    Item_RunScript(dc, focusItem, &s);
                }
                let sound = dc.sh().DC.Assets.itemFocusSound;
                if sound != 0 {
                    dc.startLocalSound(sound, CHAN_LOCAL_SOUND as c_int);
                }
            }
        }
    }
}

pub fn Script_SetPlayerModel(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        dc.setCVar(c"team_model", &name);
    }
}

pub fn Script_SetPlayerHead(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut name: Option<PStr> = None;
    if String_Parse(dc, args, &mut name) != 0 {
        let name = a_owned(dc.sh(), name);
        dc.setCVar(c"team_headmodel", &name);
    }
}

pub fn Script_SetCvar(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut cvar: Option<PStr> = None;
    let mut val: Option<PStr> = None;
    if String_Parse(dc, args, &mut cvar) != 0 && String_Parse(dc, args, &mut val) != 0 {
        let sh = dc.sh();
        let (cvar, val) = (a_owned(sh, cvar), a_owned(sh, val));
        dc.setCVar(&cvar, &val);
    }
}

pub fn Script_Exec(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut val: Option<PStr> = None;
    if String_Parse(dc, args, &mut val) != 0 {
        let val = a_owned(dc.sh(), val);
        dc.executeText(EXEC_APPEND as c_int, &va!(c"%s ; ", &val));
    }
}

pub fn Script_Play(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut val: Option<PStr> = None;
    if String_Parse(dc, args, &mut val) != 0 {
        let val = a_owned(dc.sh(), val);
        let sfx = dc.registerSound(&val, qfalse);
        dc.startLocalSound(sfx, CHAN_LOCAL_SOUND as c_int);
    }
}

pub fn Script_playLooped(dc: &mut dyn UiHost, _item: ItemRef, args: &mut Option<&[c_char]>) {
    let mut val: Option<PStr> = None;
    if String_Parse(dc, args, &mut val) != 0 {
        let val = a_owned(dc.sh(), val);
        dc.stopBackgroundTrack();
        dc.startBackgroundTrack(&val, &val);
    }
}

/// Item_RunScript's commands (the C's commandList)
static COMMAND_LIST: [(&CStr, fn(dc: &mut dyn UiHost, item: ItemRef, args: &mut Option<&[c_char]>)); 21] = [
    (c"fadein", Script_FadeIn),                   // group/name
    (c"fadeout", Script_FadeOut),                 // group/name
    (c"show", Script_Show),                       // group/name
    (c"hide", Script_Hide),                       // group/name
    (c"setcolor", Script_SetColor),               // works on this
    (c"open", Script_Open),                       // menu
    (c"conditionalopen", Script_ConditionalOpen), // menu
    (c"close", Script_Close),                     // menu
    (c"setasset", Script_SetAsset),               // works on this
    (c"setbackground", Script_SetBackground),     // works on this
    (c"setitemcolor", Script_SetItemColor),       // group/name
    (c"setteamcolor", Script_SetTeamColor), // sets this background color to team color
    (c"setfocus", Script_SetFocus), // sets this background color to team color
    (c"setplayermodel", Script_SetPlayerModel), // sets this background color to team color
    (c"setplayerhead", Script_SetPlayerHead), // sets this background color to team color
    (c"transition", Script_Transition),     // group/name
    (c"setcvar", Script_SetCvar),           // group/name
    (c"exec", Script_Exec),                 // group/name
    (c"play", Script_Play),                 // group/name
    (c"playlooped", Script_playLooped),     // group/name
    (c"orbit", Script_Orbit),               // group/name
];

pub fn Item_RunScript(dc: &mut dyn UiHost, item: ItemRef, s: &CStr) {
    let mut script = [0 as c_char; 1024];
    let mut bRan: qboolean;
    if !s.to_bytes().is_empty() {
        Q_strcat(&mut script, s);
        let mut p: Option<&[c_char]> = Some(&script[..]);
        loop {
            let mut command: Option<PStr> = None;
            // expect command then arguments, ; ends command, NULL ends script
            if String_Parse(dc, &mut p, &mut command) == 0 {
                return;
            }

            // Found in the C: command is NULL when the string pool is full,
            // and is dereferenced here.
            let command = a_owned(dc.sh(), command);
            if command.to_bytes() == b";" {
                continue;
            }

            bRan = qfalse;
            for (name, handler) in &COMMAND_LIST {
                if Q_stricmp(&command, name) == 0 {
                    handler(dc, item, &mut p);
                    bRan = qtrue;
                    break;
                }
            }
            // not in our auto list, pass to handler
            if bRan == 0 {
                dc.runScript(&mut p);
            }
        }
    }
}
