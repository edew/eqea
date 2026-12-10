// ui_shared.c lines 1-1298: the file-scope globals (UiShared) and #defines, the menu
// memory pool (UI_Alloc, UI_InitMemory, UI_OutOfMemory), the string pool
// (hashForString, String_Alloc, String_Report, String_Init), the source
// error printer (PC_SourceWarning has no caller), LerpColor, the parsers (Float_Parse ...
// PC_Script_Parse), Init_Display, GradientBar_Paint, Window_Init, Fade,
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
//   w for NULL: a NULL w returns at once.
// - Window_Paint reads `color` uninitialised for a WINDOW_STYLE_TEAMCOLOR
//   window with a full border when DC->getTeamColor is NULL: it starts at
//   zeros (Script_SetTeamColor's `color` likewise).
// - Menu_RunCloseScript runs the close script on a stack itemDef_t whose
//   fields other than parent are uninitialised: it is zeroed.
// - Item_RunScript reads command[0] when String_Parse succeeded but the
//   string pool was full (command NULL): a NULL command is not ";".

pub const SCROLL_TIME_START: c_int = 500;
pub const SCROLL_TIME_ADJUST: c_int = 150;
pub const SCROLL_TIME_ADJUSTOFFSET: c_int = 40;
pub const SCROLL_TIME_FLOOR: c_int = 20;

#[repr(C)]
#[derive(Copy, Clone)]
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

/// 16 bytes of the menu memory pool (UI_Alloc's allocations are 16-byte
/// aligned, as the C's pool is).
#[derive(Copy, Clone)]
#[repr(C, align(16))]
struct PoolChunk([u8; 16]);

/// ui_shared.c's file-scope (and function) statics: the parsed menus, the
/// memory and string pools they live in, the open-menu stack, the mouse
/// capture, the key bindings. One per module that includes this file.
struct UiShared {
    scrollInfo: scrollInfo_t,
    // The C's `static void (*captureFunc)(void *p)`: the functions stored
    // here (Scroll_ListBox_AutoFunc, ...) are static, so private Rust fns.
    // The C's captureData was always &scrollInfo, which they read.
    captureFunc: Option<unsafe fn()>,
    itemCapture: Option<ItemRef>, // item that has the mouse captured ( if any )
    /// Init_Display's: the includer's display context (the ui's
    /// uiInfo.uiDC, the cgame's cgDC)
    DC: *mut displayContextDef_t,
    g_waitingForKey: qboolean,
    g_editingField: qboolean,
    g_bindItem: Option<ItemRef>,
    g_editItem: Option<ItemRef>,
    Menus: [menuDef_t; MAX_MENUS as usize], // defined menus
    menuCount: c_int,                       // how many
    debugMode: qboolean,
    lastListBoxClickTime: c_int,
    /// the menu memory pool (MEM_POOL_SIZE bytes once UI_Alloc first runs)
    memoryPool: Vec<PoolChunk>,
    allocPoint: c_int,
    outOfMemory: c_int,
    strPoolIndex: c_int,
    /// the string pool (STRING_POOL_SIZE bytes once String_Alloc first
    /// stores a string)
    strPool: Vec<c_char>,
    strHandleCount: c_int,
    strHandle: [*mut stringDef_t; HASH_TABLE_SIZE as usize],
    g_bindings: [bind_t; 60],
    g_nameBind1: [c_char; 32],
    g_nameBind2: [c_char; 32],
    /// Item_CorrectedTextRect's static result
    correctedTextRect: rectDef_t,
    /// Menu_HandleKey's static inHandleKey
    inHandleKey: qboolean,
    /// PC_SourceError's static buffer
    sourceError: [c_char; 4096],
}

impl UiShared {
    const fn new() -> UiShared {
        UiShared {
            scrollInfo: scrollInfo_s {
                nextScrollTime: 0,
                nextAdjustTime: 0,
                adjustValue: 0,
                scrollKey: 0,
                xStart: 0.0,
                yStart: 0.0,
                item: None,
                scrollDir: qfalse,
            },
            captureFunc: None,
            itemCapture: None,
            DC: null_mut(),
            g_waitingForKey: qfalse,
            g_editingField: qfalse,
            g_bindItem: None,
            g_editItem: None,
            Menus: unsafe { std::mem::zeroed() },
            menuCount: 0,
            debugMode: qfalse,
            lastListBoxClickTime: 0,
            memoryPool: Vec::new(),
            allocPoint: 0,
            outOfMemory: 0,
            strPoolIndex: 0,
            strPool: Vec::new(),
            strHandleCount: 0,
            strHandle: [null_mut(); HASH_TABLE_SIZE as usize],
            g_bindings: G_BINDINGS,
            g_nameBind1: [0; 32],
            g_nameBind2: [0; 32],
            correctedTextRect: rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            inHandleKey: qfalse,
            sourceError: [0; 4096],
        }
    }

    /// The memory pool's first byte (allocated on first use).
    fn pool(&mut self) -> *mut c_char {
        if self.memoryPool.is_empty() {
            self.memoryPool = vec![PoolChunk([0; 16]); MEM_POOL_SIZE as usize / 16];
        }
        self.memoryPool.as_mut_ptr() as *mut c_char
    }

    /// The string pool's first byte (allocated on first use).
    fn str_pool(&mut self) -> *mut c_char {
        if self.strPool.is_empty() {
            self.strPool = vec![0; STRING_POOL_SIZE as usize];
        }
        self.strPool.as_mut_ptr()
    }
}

static UI_SHARED: Global<UiShared> = Global::new(UiShared::new());

/// ui_shared.c's state. The C's code is re-entrant through the display
/// context (DC->runScript, DC->ownerDrawItem ... call back into these
/// functions), so the state is borrowed afresh at each use and no borrow is
/// held across a call (see q3shared::global).
#[inline(always)]
unsafe fn sh() -> &'static mut UiShared {
    UI_SHARED.get()
}

/// An item a menu lists (the C's pointer to it): its menu's number in
/// Menus and its slot in the menu's items.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct ItemRef {
    menu: u16,
    slot: u16,
}

/// The number in Menus of `menu`, one of them (NONE for NULL).
pub unsafe fn menu_index(menu: *const menuDef_t) -> Idx {
    if menu.is_null() {
        return Idx::NONE;
    }
    let off = (menu as usize).wrapping_sub(sh().Menus.as_ptr() as usize);
    let i = off / size_of::<menuDef_t>();
    assert!(off % size_of::<menuDef_t>() == 0 && i < MAX_MENUS as usize, "menu_index: not one of Menus");
    Idx::some(i)
}

/// The menu numbered `i` in Menus (NULL for NONE).
pub unsafe fn menu_at(i: Idx) -> *mut menuDef_t {
    match i.get() {
        Some(i) => addr_of_mut!(sh().Menus[i]),
        None => null_mut(),
    }
}

/// The menu that owns `item` (its parent; NULL for none).
unsafe fn parent_menu(item: *const itemDef_t) -> *mut menuDef_t {
    menu_at((*item).parent)
}

/// `item`, which its parent menu lists, as an ItemRef (None for NULL).
unsafe fn item_ref(item: *mut itemDef_t) -> Option<ItemRef> {
    if item.is_null() {
        return None;
    }
    let menu = (*item).parent.get().expect("item_ref: an item outside the menus");
    let m = &sh().Menus[menu];
    let slot = m.items[..m.itemCount as usize].iter().position(|&i| i == item).expect("item_ref: not listed by its menu");
    Some(ItemRef { menu: menu as u16, slot: slot as u16 })
}

/// The item `r` names (NULL for None).
unsafe fn item_at(r: Option<ItemRef>) -> *mut itemDef_t {
    match r {
        Some(r) => sh().Menus[r.menu as usize].items[r.slot as usize],
        None => null_mut(),
    }
}

/*
===============
UI_Alloc
===============
*/
pub unsafe extern "C-unwind" fn UI_Alloc(size: c_int) -> *mut c_void {
    let p: *mut c_char;

    if sh().allocPoint.wrapping_add(size) > MEM_POOL_SIZE {
        sh().outOfMemory = qtrue as c_int;
        if (*sh().DC).Print.is_some() {
            (*sh().DC).Print.unwrap()(c!("UI_Alloc: Failure. Out of memory!\n"));
        }
        //DC->trap_Print(S_COLOR_YELLOW"WARNING: UI Out of Memory!\n");
        return null_mut();
    }

    p = sh().pool().wrapping_offset(sh().allocPoint as isize);

    sh().allocPoint = sh().allocPoint.wrapping_add(size.wrapping_add(15) & !15);

    p as *mut c_void
}

/*
===============
UI_InitMemory
===============
*/
pub unsafe extern "C-unwind" fn UI_InitMemory() {
    sh().allocPoint = 0;
    sh().outOfMemory = qfalse as c_int;
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn UI_OutOfMemory() -> qboolean {
    sh().outOfMemory as qboolean
}

pub const HASH_TABLE_SIZE: c_int = 2048;
/*
================
return a hash value for the string
================
*/
unsafe fn hashForString(str: *const c_char) -> c_long {
    let mut i: c_int;
    let mut hash: c_long;
    let mut letter: c_char;

    hash = 0;
    i = 0;
    while *str.offset(i as isize) != 0 {
        letter = tolower(*str.offset(i as isize) as c_int) as c_char;
        hash = hash.wrapping_add((letter as c_long).wrapping_mul(i.wrapping_add(119) as c_long));
        i = i.wrapping_add(1);
    }
    hash &= (HASH_TABLE_SIZE - 1) as c_long;
    hash
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct stringDef_s {
    pub next: *mut stringDef_s,
    pub str: *const c_char,
}
pub type stringDef_t = stringDef_s;


pub unsafe extern "C-unwind" fn String_Alloc(p: *const c_char) -> *const c_char {
    let len: c_int;
    let hash: c_long;
    let mut str: *mut stringDef_t;
    let mut last: *mut stringDef_t;

    if p.is_null() {
        return null();
    }

    if *p == 0 {
        return c!("");
    }

    hash = hashForString(p);

    str = sh().strHandle[hash as usize];
    while !str.is_null() {
        if strcmp(p, (*str).str) == 0 {
            return (*str).str;
        }
        str = (*str).next;
    }

    len = strlen(p) as c_int;
    if len.wrapping_add(sh().strPoolIndex).wrapping_add(1) < STRING_POOL_SIZE {
        let ph = sh().strPoolIndex;
        let pool = sh().str_pool();
        strcpy(pool.offset(sh().strPoolIndex as isize), p);
        sh().strPoolIndex = sh().strPoolIndex.wrapping_add(len.wrapping_add(1));

        // (as in the C: with two or more entries in the chain, `last` ends
        // at the next-to-last one, so the new entry replaces the last)
        str = sh().strHandle[hash as usize];
        last = str;
        while !str.is_null() && !(*str).next.is_null() {
            last = str;
            str = (*str).next;
        }

        str = UI_Alloc(std::mem::size_of::<stringDef_t>() as c_int) as *mut stringDef_t;
        // Found in the C: UI_Alloc's NULL (pool full) is dereferenced here.
        if str.is_null() {
            return pool.offset(ph as isize);
        }
        (*str).next = null_mut();
        (*str).str = pool.offset(ph as isize);
        if !last.is_null() {
            (*last).next = str;
        } else {
            sh().strHandle[hash as usize] = str;
        }
        return pool.offset(ph as isize);
    }
    null()
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn String_Report() {
    let mut f: f32;
    com_printf!(c!("Memory/String Pool Info\n"));
    com_printf!(c!("----------------\n"));
    f = sh().strPoolIndex as f32;
    f /= STRING_POOL_SIZE as f32;
    f *= 100.0;
    com_printf!(
        c!("String Pool is %.1f%% full, %i bytes out of %i used.\n"),
        f as f64,
        sh().strPoolIndex,
        STRING_POOL_SIZE as c_int,
    );
    f = sh().allocPoint as f32;
    f /= MEM_POOL_SIZE as f32;
    f *= 100.0;
    com_printf!(
        c!("Memory Pool is %.1f%% full, %i bytes out of %i used.\n"),
        f as f64,
        sh().allocPoint,
        MEM_POOL_SIZE,
    );
}

/*
=================
String_Init
=================
*/
pub unsafe extern "C-unwind" fn String_Init() {
    let mut i: c_int = 0;
    while i < HASH_TABLE_SIZE {
        sh().strHandle[i as usize] = null_mut();
        i += 1;
    }
    sh().strHandleCount = 0;
    sh().strPoolIndex = 0;
    sh().menuCount = 0;
    UI_InitMemory();
    if !sh().DC.is_null() && (*sh().DC).getBindingBuf.is_some() {
        Controls_GetConfig();
    }
}

/*
=================
PC_SourceError
=================
*/
/// PC_SourceError (pc_source_error!; a C variadic)
unsafe fn PC_SourceError_fmt(handle: c_int, f: Fmt) {
    let mut line: c_int;
    let mut filename = [0 as c_char; 128];

    // Found in the C: vsprintf, unbounded
    f(sh().sourceError.as_mut_ptr(), 4096);

    filename[0] = 0;
    line = 0;
    trap_PC_SourceFileAndLine(handle, filename.as_mut_ptr(), &mut line);

    com_printf!(
        c!("^1ERROR: %s, line %d: %s\n"),
        filename.as_ptr(),
        line,
        sh().sourceError.as_ptr(),
    );
}

/*
=================
LerpColor
=================
*/
pub unsafe extern "C-unwind" fn LerpColor(a: *mut vec_t, b: *mut vec_t, c: *mut vec_t, t: f32) {
    let mut i: isize;

    // lerp and clamp each component
    i = 0;
    while i < 4 {
        *c.offset(i) = *a.offset(i) + t * (*b.offset(i) - *a.offset(i));
        if *c.offset(i) < 0.0 {
            *c.offset(i) = 0.0;
        } else if *c.offset(i) > 1.0 {
            *c.offset(i) = 1.0;
        }
        i += 1;
    }
}

/*
=================
Float_Parse
=================
*/
pub unsafe extern "C-unwind" fn Float_Parse(p: *mut *mut c_char, f: *mut f32) -> qboolean {
    let token: *mut c_char;
    token = COM_ParseExt(p, qfalse);
    if !token.is_null() && *token != 0 {
        *f = atof(token) as f32;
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
pub unsafe extern "C-unwind" fn PC_Float_Parse(handle: c_int, f: *mut f32) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut negative: c_int = qfalse as c_int;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] == b'-' as c_char {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        negative = qtrue as c_int;
    }
    if token.type_ != TT_NUMBER {
        pc_source_error!(handle, c!("expected float but found %s\n"), token.string.as_ptr());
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
pub unsafe extern "C-unwind" fn Color_Parse(p: *mut *mut c_char, c: *mut vec4_t) -> qboolean {
    let mut i: usize;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if Float_Parse(p, &mut f) == 0 {
            return qfalse;
        }
        (*c)[i] = f;
        i += 1;
    }
    qtrue
}

/*
=================
PC_Color_Parse
=================
*/
pub unsafe extern "C-unwind" fn PC_Color_Parse(handle: c_int, c: *mut vec4_t) -> qboolean {
    let mut i: usize;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*c)[i] = f;
        i += 1;
    }
    qtrue
}

/*
=================
Int_Parse
=================
*/
pub unsafe extern "C-unwind" fn Int_Parse(p: *mut *mut c_char, i: *mut c_int) -> qboolean {
    let token: *mut c_char;
    token = COM_ParseExt(p, qfalse);

    if !token.is_null() && *token != 0 {
        *i = atoi(token);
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
pub unsafe extern "C-unwind" fn PC_Int_Parse(handle: c_int, i: *mut c_int) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut negative: c_int = qfalse as c_int;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] == b'-' as c_char {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        negative = qtrue as c_int;
    }
    if token.type_ != TT_NUMBER {
        pc_source_error!(handle, c!("expected integer but found %s\n"), token.string.as_ptr());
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
pub unsafe extern "C-unwind" fn Rect_Parse(p: *mut *mut c_char, r: *mut rectDef_t) -> qboolean {
    if Float_Parse(p, addr_of_mut!((*r).x)) != 0 {
        if Float_Parse(p, addr_of_mut!((*r).y)) != 0 {
            if Float_Parse(p, addr_of_mut!((*r).w)) != 0 {
                if Float_Parse(p, addr_of_mut!((*r).h)) != 0 {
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
pub unsafe extern "C-unwind" fn PC_Rect_Parse(handle: c_int, r: *mut rectDef_t) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*r).x)) != 0 {
        if PC_Float_Parse(handle, addr_of_mut!((*r).y)) != 0 {
            if PC_Float_Parse(handle, addr_of_mut!((*r).w)) != 0 {
                if PC_Float_Parse(handle, addr_of_mut!((*r).h)) != 0 {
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
pub unsafe extern "C-unwind" fn String_Parse(p: *mut *mut c_char, out: *mut *const c_char) -> qboolean {
    let token: *mut c_char;

    token = COM_ParseExt(p, qfalse);
    if !token.is_null() && *token != 0 {
        *out = String_Alloc(token);
        return qtrue;
    }
    qfalse
}

/*
=================
PC_String_Parse
=================
*/
pub unsafe extern "C-unwind" fn PC_String_Parse(handle: c_int, out: *mut *const c_char) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }

    *out = String_Alloc(token.string.as_ptr());
    qtrue
}

/*
=================
PC_Script_Parse
=================
*/
pub unsafe extern "C-unwind" fn PC_Script_Parse(handle: c_int, out: *mut *const c_char) -> qboolean {
    let mut script = [0 as c_char; 1024];
    let mut token: pc_token_t = std::mem::zeroed();

    memset(script.as_mut_ptr() as *mut c_void, 0, std::mem::size_of_val(&script));
    // scripts start with { and have ; separated command lists.. commands are command, arg..
    // basically we want everything between the { } as it will be interpreted at run time

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if Q_stricmp(token.string.as_ptr(), c!("{")) != 0 {
        return qfalse;
    }

    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }

        if Q_stricmp(token.string.as_ptr(), c!("}")) == 0 {
            *out = String_Alloc(script.as_ptr());
            return qtrue;
        }

        if token.string[1] != 0 {
            Q_strcat(script.as_mut_ptr(), 1024, va!(c!("\"%s\""), token.string.as_ptr()));
        } else {
            Q_strcat(script.as_mut_ptr(), 1024, token.string.as_ptr());
        }
        Q_strcat(script.as_mut_ptr(), 1024, c!(" "));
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
pub unsafe extern "C-unwind" fn Init_Display(dc: *mut displayContextDef_t) {
    sh().DC = dc;
}

// type and style painting

pub unsafe extern "C-unwind" fn GradientBar_Paint(rect: *mut rectDef_t, color: *mut vec_t) {
    // gradient bar takes two paints
    (*sh().DC).setColor.unwrap()(color);
    (*sh().DC).drawHandlePic.unwrap()((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*sh().DC).Assets.gradientBar);
    (*sh().DC).setColor.unwrap()(null());
}

/*
==================
Window_Init

Initializes a window structure ( windowDef_t ) with defaults

==================
*/
pub unsafe extern "C-unwind" fn Window_Init(w: *mut Window) {
    memset(w as *mut c_void, 0, std::mem::size_of::<windowDef_t>());
    (*w).borderSize = 1.0;
    (*w).foreColor[3] = 1.0;
    (*w).foreColor[2] = 1.0;
    (*w).foreColor[1] = 1.0;
    (*w).foreColor[0] = 1.0;
    (*w).cinematic = -1;
}

pub unsafe extern "C-unwind" fn Fade(
    flags: *mut c_int,
    f: *mut f32,
    clamp: f32,
    nextTime: *mut c_int,
    offsetTime: c_int,
    bFlags: qboolean,
    fadeAmount: f32,
) {
    if *flags & (WINDOW_FADINGOUT | WINDOW_FADINGIN) != 0 {
        if (*sh().DC).realTime > *nextTime {
            *nextTime = (*sh().DC).realTime.wrapping_add(offsetTime);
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

pub unsafe extern "C-unwind" fn Window_Paint(w: *mut Window, fadeAmount: f32, fadeClamp: f32, fadeCycle: f32) {
    //float bordersize = 0;
    // Found in the C: color is read uninitialised for a team-colour window
    // with a full border when DC->getTeamColor is NULL; zeros here.
    let mut color: vec4_t = [0.0; 4];
    // Found in the C: w->rect is read (and drawn in debugMode) before the
    // NULL check below.
    if w.is_null() {
        return;
    }
    let mut fillRect: rectDef_t = (*w).rect;

    if sh().debugMode != 0 {
        color[3] = 1.0;
        color[2] = 1.0;
        color[1] = 1.0;
        color[0] = 1.0;
        (*sh().DC).drawRect.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, 1.0, color.as_ptr());
    }

    if w.is_null() || ((*w).style == 0 && (*w).border == 0) {
        return;
    }

    if (*w).border != 0 {
        fillRect.x += (*w).borderSize;
        fillRect.y += (*w).borderSize;
        fillRect.w -= (*w).borderSize + 1.0;
        fillRect.h -= (*w).borderSize + 1.0;
    }

    if (*w).style == WINDOW_STYLE_FILLED {
        // box, but possible a shader that needs filled
        if (*w).background != 0 {
            Fade(
                addr_of_mut!((*w).flags),
                addr_of_mut!((*w).backColor[3]),
                fadeClamp,
                addr_of_mut!((*w).nextTime),
                c_ftoi(fadeCycle),
                qtrue,
                fadeAmount,
            );
            (*sh().DC).setColor.unwrap()((*w).backColor.as_ptr());
            (*sh().DC).drawHandlePic.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, (*w).background);
            (*sh().DC).setColor.unwrap()(null());
        } else {
            (*sh().DC).fillRect.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, (*w).backColor.as_ptr());
        }
    } else if (*w).style == WINDOW_STYLE_GRADIENT {
        GradientBar_Paint(&mut fillRect, (*w).backColor.as_mut_ptr());
        // gradient bar
    } else if (*w).style == WINDOW_STYLE_SHADER {
        if (*w).flags & WINDOW_FORECOLORSET != 0 {
            (*sh().DC).setColor.unwrap()((*w).foreColor.as_ptr());
        }
        (*sh().DC).drawHandlePic.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, (*w).background);
        (*sh().DC).setColor.unwrap()(null());
    } else if (*w).style == WINDOW_STYLE_TEAMCOLOR {
        if (*sh().DC).getTeamColor.is_some() {
            (*sh().DC).getTeamColor.unwrap()(&mut color);
            (*sh().DC).fillRect.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, color.as_ptr());
        }
    } else if (*w).style == WINDOW_STYLE_CINEMATIC {
        if (*w).cinematic == -1 {
            (*w).cinematic =
                (*sh().DC).playCinematic.unwrap()((*w).cinematicName, fillRect.x, fillRect.y, fillRect.w, fillRect.h);
            if (*w).cinematic == -1 {
                (*w).cinematic = -2;
            }
        }
        if (*w).cinematic >= 0 {
            (*sh().DC).runCinematicFrame.unwrap()((*w).cinematic);
            (*sh().DC).drawCinematic.unwrap()((*w).cinematic, fillRect.x, fillRect.y, fillRect.w, fillRect.h);
        }
    }

    if (*w).border == WINDOW_BORDER_FULL {
        // full
        // HACK HACK HACK
        if (*w).style == WINDOW_STYLE_TEAMCOLOR {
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
            (*sh().DC).drawRect.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, (*w).borderSize, color.as_ptr());
        } else {
            (*sh().DC).drawRect.unwrap()(
                (*w).rect.x,
                (*w).rect.y,
                (*w).rect.w,
                (*w).rect.h,
                (*w).borderSize,
                (*w).borderColor.as_ptr(),
            );
        }
    } else if (*w).border == WINDOW_BORDER_HORZ {
        // top/bottom
        (*sh().DC).setColor.unwrap()((*w).borderColor.as_ptr());
        (*sh().DC).drawTopBottom.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, (*w).borderSize);
        (*sh().DC).setColor.unwrap()(null());
    } else if (*w).border == WINDOW_BORDER_VERT {
        // left right
        (*sh().DC).setColor.unwrap()((*w).borderColor.as_ptr());
        (*sh().DC).drawSides.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, (*w).borderSize);
        (*sh().DC).setColor.unwrap()(null());
    } else if (*w).border == WINDOW_BORDER_KCGRADIENT {
        // this is just two gradient bars along each horz edge
        let mut r: rectDef_t = (*w).rect;
        r.h = (*w).borderSize;
        GradientBar_Paint(&mut r, (*w).borderColor.as_mut_ptr());
        r.y = (*w).rect.y + (*w).rect.h - 1.0;
        GradientBar_Paint(&mut r, (*w).borderColor.as_mut_ptr());
    }
}

pub unsafe extern "C-unwind" fn Item_SetScreenCoords(item: *mut itemDef_t, mut x: f32, mut y: f32) {
    if item.is_null() {
        return;
    }

    if (*item).window.border != 0 {
        x += (*item).window.borderSize;
        y += (*item).window.borderSize;
    }

    (*item).window.rect.x = x + (*item).window.rectClient.x;
    (*item).window.rect.y = y + (*item).window.rectClient.y;
    (*item).window.rect.w = (*item).window.rectClient.w;
    (*item).window.rect.h = (*item).window.rectClient.h;

    // force the text rects to recompute
    (*item).textRect.w = 0.0;
    (*item).textRect.h = 0.0;
}

// FIXME: consolidate this with nearby stuff
pub unsafe extern "C-unwind" fn Item_UpdatePosition(item: *mut itemDef_t) {
    let mut x: f32;
    let mut y: f32;
    let menu: *mut menuDef_t;

    if item.is_null() || (*item).parent.is_none() {
        return;
    }

    menu = parent_menu(item);

    x = (*menu).window.rect.x;
    y = (*menu).window.rect.y;

    if (*menu).window.border != 0 {
        x += (*menu).window.borderSize;
        y += (*menu).window.borderSize;
    }

    Item_SetScreenCoords(item, x, y);
}

// menus
pub unsafe extern "C-unwind" fn Menu_UpdatePosition(menu: *mut menuDef_t) {
    let mut i: c_int;
    let mut x: f32;
    let mut y: f32;

    if menu.is_null() {
        return;
    }

    x = (*menu).window.rect.x;
    y = (*menu).window.rect.y;
    if (*menu).window.border != 0 {
        x += (*menu).window.borderSize;
        y += (*menu).window.borderSize;
    }

    i = 0;
    while i < (*menu).itemCount {
        Item_SetScreenCoords((*menu).items[i as usize], x, y);
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Menu_PostParse(menu: *mut menuDef_t) {
    if menu.is_null() {
        return;
    }
    if (*menu).fullScreen != 0 {
        (*menu).window.rect.x = 0.0;
        (*menu).window.rect.y = 0.0;
        (*menu).window.rect.w = 640.0;
        (*menu).window.rect.h = 480.0;
    }
    Menu_UpdatePosition(menu);
}

pub unsafe extern "C-unwind" fn Menu_ClearFocus(menu: *mut menuDef_t) -> *mut itemDef_t {
    let mut i: c_int;
    let mut ret: *mut itemDef_t = null_mut();

    if menu.is_null() {
        return null_mut();
    }

    i = 0;
    while i < (*menu).itemCount {
        let it = (*menu).items[i as usize];
        if (*it).window.flags & WINDOW_HASFOCUS != 0 {
            ret = it;
        }
        (*it).window.flags &= !WINDOW_HASFOCUS;
        if !(*it).leaveFocus.is_null() {
            Item_RunScript(it, (*it).leaveFocus);
        }
        i += 1;
    }

    ret
}

pub unsafe extern "C-unwind" fn IsVisible(flags: c_int) -> qboolean {
    (flags & WINDOW_VISIBLE != 0 && flags & WINDOW_FADINGOUT == 0) as qboolean
}

pub unsafe extern "C-unwind" fn Rect_ContainsPoint(rect: *mut rectDef_t, x: f32, y: f32) -> qboolean {
    if !rect.is_null() {
        if x > (*rect).x && x < (*rect).x + (*rect).w && y > (*rect).y && y < (*rect).y + (*rect).h {
            return qtrue;
        }
    }
    qfalse
}

pub unsafe extern "C-unwind" fn Menu_ItemsMatchingGroup(menu: *mut menuDef_t, name: *const c_char) -> c_int {
    let mut i: c_int;
    let mut count: c_int = 0;
    i = 0;
    while i < (*menu).itemCount {
        let it = (*menu).items[i as usize];
        if Q_stricmp((*it).window.name, name) == 0
            || (!(*it).window.group.is_null() && Q_stricmp((*it).window.group, name) == 0)
        {
            count += 1;
        }
        i += 1;
    }
    count
}

pub unsafe extern "C-unwind" fn Menu_GetMatchingItemByNumber(
    menu: *mut menuDef_t,
    index: c_int,
    name: *const c_char,
) -> *mut itemDef_t {
    let mut i: c_int;
    let mut count: c_int = 0;
    i = 0;
    while i < (*menu).itemCount {
        let it = (*menu).items[i as usize];
        if Q_stricmp((*it).window.name, name) == 0
            || (!(*it).window.group.is_null() && Q_stricmp((*it).window.group, name) == 0)
        {
            if count == index {
                return it;
            }
            count += 1;
        }
        i += 1;
    }
    null_mut()
}

pub unsafe extern "C-unwind" fn Script_SetColor(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let mut i: usize;
    let mut f: f32 = 0.0;
    let mut out: *mut vec4_t;
    // expecting type of color to set and 4 args for the color
    if String_Parse(args, &mut name) != 0 {
        out = null_mut();
        if Q_stricmp(name, c!("backcolor")) == 0 {
            out = addr_of_mut!((*item).window.backColor);
            (*item).window.flags |= WINDOW_BACKCOLORSET;
        } else if Q_stricmp(name, c!("forecolor")) == 0 {
            out = addr_of_mut!((*item).window.foreColor);
            (*item).window.flags |= WINDOW_FORECOLORSET;
        } else if Q_stricmp(name, c!("bordercolor")) == 0 {
            out = addr_of_mut!((*item).window.borderColor);
        }

        if !out.is_null() {
            i = 0;
            while i < 4 {
                if Float_Parse(args, &mut f) == 0 {
                    return;
                }
                (*out)[i] = f;
                i += 1;
            }
        }
    }
}

pub unsafe extern "C-unwind" fn Script_SetAsset(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    // expecting name to set asset to
    if String_Parse(args, &mut name) != 0 {
        // check for a model
        if (*item).type_ == ITEM_TYPE_MODEL {}
    }
}

pub unsafe extern "C-unwind" fn Script_SetBackground(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    // expecting name to set asset to
    if String_Parse(args, &mut name) != 0 {
        (*item).window.background = (*sh().DC).registerShaderNoMip.unwrap()(name);
    }
}

pub unsafe extern "C-unwind" fn Menu_FindItemByName(menu: *mut menuDef_t, p: *const c_char) -> *mut itemDef_t {
    let mut i: c_int;
    if menu.is_null() || p.is_null() {
        return null_mut();
    }

    i = 0;
    while i < (*menu).itemCount {
        if Q_stricmp(p, (*(*menu).items[i as usize]).window.name) == 0 {
            return (*menu).items[i as usize];
        }
        i += 1;
    }

    null_mut()
}

pub unsafe extern "C-unwind" fn Script_SetTeamColor(item: *mut itemDef_t, _args: *mut *mut c_char) {
    if (*sh().DC).getTeamColor.is_some() {
        let mut i: usize;
        let mut color: vec4_t = [0.0; 4];
        (*sh().DC).getTeamColor.unwrap()(&mut color);
        i = 0;
        while i < 4 {
            (*item).window.backColor[i] = color[i];
            i += 1;
        }
    }
}

pub unsafe extern "C-unwind" fn Script_SetItemColor(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut itemname: *const c_char = null();
    let mut name: *const c_char = null();
    let mut color: vec4_t = [0.0; 4];
    let mut i: usize;
    let mut out: *mut vec4_t;
    // expecting type of color to set and 4 args for the color
    if String_Parse(args, &mut itemname) != 0 && String_Parse(args, &mut name) != 0 {
        let mut item2: *mut itemDef_t;
        let mut j: c_int;
        let count: c_int = Menu_ItemsMatchingGroup(parent_menu(item), itemname);

        if Color_Parse(args, &mut color) == 0 {
            return;
        }

        j = 0;
        while j < count {
            item2 = Menu_GetMatchingItemByNumber(parent_menu(item), j, itemname);
            if !item2.is_null() {
                out = null_mut();
                if Q_stricmp(name, c!("backcolor")) == 0 {
                    out = addr_of_mut!((*item2).window.backColor);
                } else if Q_stricmp(name, c!("forecolor")) == 0 {
                    out = addr_of_mut!((*item2).window.foreColor);
                    (*item2).window.flags |= WINDOW_FORECOLORSET;
                } else if Q_stricmp(name, c!("bordercolor")) == 0 {
                    out = addr_of_mut!((*item2).window.borderColor);
                }

                if !out.is_null() {
                    i = 0;
                    while i < 4 {
                        (*out)[i] = color[i];
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

pub unsafe extern "C-unwind" fn Menu_ShowItemByName(menu: *mut menuDef_t, p: *const c_char, bShow: qboolean) {
    let mut item: *mut itemDef_t;
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(menu, p);
    i = 0;
    while i < count {
        item = Menu_GetMatchingItemByNumber(menu, i, p);
        if !item.is_null() {
            if bShow != 0 {
                (*item).window.flags |= WINDOW_VISIBLE;
            } else {
                (*item).window.flags &= !WINDOW_VISIBLE;
                // stop cinematics playing in the window
                if (*item).window.cinematic >= 0 {
                    (*sh().DC).stopCinematic.unwrap()((*item).window.cinematic);
                    (*item).window.cinematic = -1;
                }
            }
        }
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Menu_FadeItemByName(menu: *mut menuDef_t, p: *const c_char, fadeOut: qboolean) {
    let mut item: *mut itemDef_t;
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(menu, p);
    i = 0;
    while i < count {
        item = Menu_GetMatchingItemByNumber(menu, i, p);
        if !item.is_null() {
            if fadeOut != 0 {
                (*item).window.flags |= WINDOW_FADINGOUT | WINDOW_VISIBLE;
                (*item).window.flags &= !WINDOW_FADINGIN;
            } else {
                (*item).window.flags |= WINDOW_VISIBLE | WINDOW_FADINGIN;
                (*item).window.flags &= !WINDOW_FADINGOUT;
            }
        }
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Menus_FindByName(p: *const c_char) -> *mut menuDef_t {
    let mut i: c_int;
    i = 0;
    while i < sh().menuCount {
        if Q_stricmp(sh().Menus[i as usize].window.name, p) == 0 {
            return addr_of_mut!(sh().Menus[i as usize]);
        }
        i += 1;
    }
    null_mut()
}

pub unsafe extern "C-unwind" fn Menus_OpenByName(p: *const c_char) {
    Menus_ActivateByName(p);
}

unsafe fn Menu_RunCloseScript(menu: *mut menuDef_t) {
    if !menu.is_null() && (*menu).window.flags & WINDOW_VISIBLE != 0 && !(*menu).onClose.is_null() {
        // Found in the C: every field but parent is left uninitialised;
        // zeroed here.
        let mut item: itemDef_t = std::mem::zeroed();
        item.parent = menu_index(menu);
        Item_RunScript(&mut item, (*menu).onClose);
    }
}

pub unsafe extern "C-unwind" fn Menus_CloseByName(p: *const c_char) {
    let menu: *mut menuDef_t = Menus_FindByName(p);
    if !menu.is_null() {
        Menu_RunCloseScript(menu);
        (*menu).window.flags &= !(WINDOW_VISIBLE | WINDOW_HASFOCUS);
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn Menus_CloseAll() {
    let mut i: c_int;
    i = 0;
    while i < sh().menuCount {
        Menu_RunCloseScript(addr_of_mut!(sh().Menus[i as usize]));
        sh().Menus[i as usize].window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Script_Show(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_ShowItemByName(parent_menu(item), name, qtrue);
    }
}

pub unsafe extern "C-unwind" fn Script_Hide(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_ShowItemByName(parent_menu(item), name, qfalse);
    }
}

pub unsafe extern "C-unwind" fn Script_FadeIn(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_FadeItemByName(parent_menu(item), name, qfalse);
    }
}

pub unsafe extern "C-unwind" fn Script_FadeOut(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_FadeItemByName(parent_menu(item), name, qtrue);
    }
}

pub unsafe extern "C-unwind" fn Script_Open(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menus_OpenByName(name);
    }
}

pub unsafe extern "C-unwind" fn Script_ConditionalOpen(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut cvar: *const c_char = null();
    let mut name1: *const c_char = null();
    let mut name2: *const c_char = null();
    let val: f32;

    if String_Parse(args, &mut cvar) != 0
        && String_Parse(args, &mut name1) != 0
        && String_Parse(args, &mut name2) != 0
    {
        val = (*sh().DC).getCVarValue.unwrap()(cvar);
        if val == 0.0f32 {
            Menus_OpenByName(name2);
        } else {
            Menus_OpenByName(name1);
        }
    }
}

pub unsafe extern "C-unwind" fn Script_Close(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menus_CloseByName(name);
    }
}

pub unsafe extern "C-unwind" fn Menu_TransitionItemByName(
    menu: *mut menuDef_t,
    p: *const c_char,
    rectFrom: rectDef_t,
    rectTo: rectDef_t,
    time: c_int,
    amt: f32,
) {
    let mut item: *mut itemDef_t;
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(menu, p);
    i = 0;
    while i < count {
        item = Menu_GetMatchingItemByNumber(menu, i, p);
        if !item.is_null() {
            (*item).window.flags |= WINDOW_INTRANSITION | WINDOW_VISIBLE;
            (*item).window.offsetTime = time;
            (*item).window.rectClient = rectFrom;
            (*item).window.rectEffects = rectTo;
            // (the C calls int abs() on the float differences: truncated to
            // int first)
            (*item).window.rectEffects2.x = c_ftoi(rectTo.x - rectFrom.x).wrapping_abs() as f32 / amt;
            (*item).window.rectEffects2.y = c_ftoi(rectTo.y - rectFrom.y).wrapping_abs() as f32 / amt;
            (*item).window.rectEffects2.w = c_ftoi(rectTo.w - rectFrom.w).wrapping_abs() as f32 / amt;
            (*item).window.rectEffects2.h = c_ftoi(rectTo.h - rectFrom.h).wrapping_abs() as f32 / amt;
            Item_UpdatePosition(item);
        }
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Script_Transition(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let mut rectFrom: rectDef_t = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut rectTo: rectDef_t = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut time: c_int = 0;
    let mut amt: f32 = 0.0;

    if String_Parse(args, &mut name) != 0 {
        if Rect_Parse(args, &mut rectFrom) != 0
            && Rect_Parse(args, &mut rectTo) != 0
            && Int_Parse(args, &mut time) != 0
            && Float_Parse(args, &mut amt) != 0
        {
            Menu_TransitionItemByName(parent_menu(item), name, rectFrom, rectTo, time, amt);
        }
    }
}

pub unsafe extern "C-unwind" fn Menu_OrbitItemByName(
    menu: *mut menuDef_t,
    p: *const c_char,
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    time: c_int,
) {
    let mut item: *mut itemDef_t;
    let mut i: c_int;
    let count: c_int = Menu_ItemsMatchingGroup(menu, p);
    i = 0;
    while i < count {
        item = Menu_GetMatchingItemByNumber(menu, i, p);
        if !item.is_null() {
            (*item).window.flags |= WINDOW_ORBITING | WINDOW_VISIBLE;
            (*item).window.offsetTime = time;
            (*item).window.rectEffects.x = cx;
            (*item).window.rectEffects.y = cy;
            (*item).window.rectClient.x = x;
            (*item).window.rectClient.y = y;
            Item_UpdatePosition(item);
        }
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Script_Orbit(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let mut cx: f32 = 0.0;
    let mut cy: f32 = 0.0;
    let mut x: f32 = 0.0;
    let mut y: f32 = 0.0;
    let mut time: c_int = 0;

    if String_Parse(args, &mut name) != 0 {
        if Float_Parse(args, &mut x) != 0
            && Float_Parse(args, &mut y) != 0
            && Float_Parse(args, &mut cx) != 0
            && Float_Parse(args, &mut cy) != 0
            && Int_Parse(args, &mut time) != 0
        {
            Menu_OrbitItemByName(parent_menu(item), name, x, y, cx, cy, time);
        }
    }
}

pub unsafe extern "C-unwind" fn Script_SetFocus(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let focusItem: *mut itemDef_t;

    if String_Parse(args, &mut name) != 0 {
        focusItem = Menu_FindItemByName(parent_menu(item), name);
        if !focusItem.is_null()
            && (*focusItem).window.flags & WINDOW_DECORATION == 0
            && (*focusItem).window.flags & WINDOW_HASFOCUS == 0
        {
            Menu_ClearFocus(parent_menu(item));
            (*focusItem).window.flags |= WINDOW_HASFOCUS;
            if !(*focusItem).onFocus.is_null() {
                Item_RunScript(focusItem, (*focusItem).onFocus);
            }
            if (*sh().DC).Assets.itemFocusSound != 0 {
                (*sh().DC).startLocalSound.unwrap()((*sh().DC).Assets.itemFocusSound, CHAN_LOCAL_SOUND as c_int);
            }
        }
    }
}

pub unsafe extern "C-unwind" fn Script_SetPlayerModel(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        (*sh().DC).setCVar.unwrap()(c!("team_model"), name);
    }
}

pub unsafe extern "C-unwind" fn Script_SetPlayerHead(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        (*sh().DC).setCVar.unwrap()(c!("team_headmodel"), name);
    }
}

pub unsafe extern "C-unwind" fn Script_SetCvar(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut cvar: *const c_char = null();
    let mut val: *const c_char = null();
    if String_Parse(args, &mut cvar) != 0 && String_Parse(args, &mut val) != 0 {
        (*sh().DC).setCVar.unwrap()(cvar, val);
    }
}

pub unsafe extern "C-unwind" fn Script_Exec(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut val: *const c_char = null();
    if String_Parse(args, &mut val) != 0 {
        (*sh().DC).executeText.unwrap()(EXEC_APPEND as c_int, va!(c!("%s ; "), val));
    }
}

pub unsafe extern "C-unwind" fn Script_Play(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut val: *const c_char = null();
    if String_Parse(args, &mut val) != 0 {
        (*sh().DC).startLocalSound.unwrap()((*sh().DC).registerSound.unwrap()(val, qfalse), CHAN_LOCAL_SOUND as c_int);
    }
}

pub unsafe extern "C-unwind" fn Script_playLooped(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut val: *const c_char = null();
    if String_Parse(args, &mut val) != 0 {
        (*sh().DC).stopBackgroundTrack.unwrap()();
        (*sh().DC).startBackgroundTrack.unwrap()(val, val);
    }
}

/// Item_RunScript's commands (the C's commandList)
static COMMAND_LIST: [(&CStr, unsafe extern "C-unwind" fn(item: *mut itemDef_t, args: *mut *mut c_char)); 21] = [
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

pub unsafe extern "C-unwind" fn Item_RunScript(item: *mut itemDef_t, s: *const c_char) {
    let mut script = [0 as c_char; 1024];
    let mut p: *mut c_char;
    let mut bRan: qboolean;
    memset(script.as_mut_ptr() as *mut c_void, 0, std::mem::size_of_val(&script));
    if !item.is_null() && !s.is_null() && *s != 0 {
        Q_strcat(script.as_mut_ptr(), 1024, s);
        p = script.as_mut_ptr();
        loop {
            let mut command: *const c_char = null();
            // expect command then arguments, ; ends command, NULL ends script
            if String_Parse(&mut p, &mut command) == 0 {
                return;
            }

            // Found in the C: command is NULL when the string pool is full,
            // and is dereferenced here.
            if !command.is_null() && *command == b';' as c_char && *command.offset(1) == 0 {
                continue;
            }

            bRan = qfalse;
            for (name, handler) in &COMMAND_LIST {
                if Q_stricmp(command, name.as_ptr()) == 0 {
                    handler(item, &mut p);
                    bRan = qtrue;
                    break;
                }
            }
            // not in our auto list, pass to handler
            if bRan == 0 {
                (*sh().DC).runScript.unwrap()(&mut p);
            }
        }
    }
}
