// ui_shared.c lines 1-1298: the file-scope globals and #defines, the menu
// memory pool (UI_Alloc, UI_InitMemory, UI_OutOfMemory), the string pool
// (hashForString, String_Alloc, String_Report, String_Init), the source
// warning/error printers, LerpColor, the parsers (Float_Parse ...
// PC_Script_Parse), Init_Display, GradientBar_Paint, Window_Init, Fade,
// Window_Paint, item/menu positions, the Menu/Item lookups, the Script_*
// commands, commandList[] and scriptCommandCount, the Menus_* show/close
// functions, and Item_RunScript.
//
// Found in the C (the nearest defined behaviour is ported instead):
// - PC_SourceWarning / PC_SourceError vsprintf into a 4096-byte static with
//   no bound: vsnprintf stops at 4096.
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
    pub item: *mut itemDef_t,
    pub scrollDir: qboolean,
}
pub type scrollInfo_t = scrollInfo_s;

static mut scrollInfo: scrollInfo_t = scrollInfo_s {
    nextScrollTime: 0,
    nextAdjustTime: 0,
    adjustValue: 0,
    scrollKey: 0,
    xStart: 0.0,
    yStart: 0.0,
    item: null_mut(),
    scrollDir: qfalse,
};

// The C's `static void (*captureFunc)(void *p)`: the functions stored here
// (Scroll_ListBox_AutoFunc, ...) are static, so private Rust fns.
static mut captureFunc: Option<unsafe fn(p: *mut c_void)> = None;
static mut captureData: *mut c_void = null_mut();
static mut itemCapture: *mut itemDef_t = null_mut(); // item that has the mouse captured ( if any )

#[no_mangle]
pub static mut DC: *mut displayContextDef_t = null_mut();

#[used]

static mut g_waitingForKey: qboolean = qfalse;
#[used]
static mut g_editingField: qboolean = qfalse;

static mut g_bindItem: *mut itemDef_t = null_mut();
static mut g_editItem: *mut itemDef_t = null_mut();

#[no_mangle]
pub static mut Menus: [menuDef_t; MAX_MENUS as usize] = unsafe { std::mem::zeroed() }; // defined menus
#[no_mangle]
pub static mut menuCount: c_int = 0; // how many

#[no_mangle]
pub static mut menuStack: [*mut menuDef_t; MAX_OPEN_MENUS as usize] = [null_mut(); MAX_OPEN_MENUS as usize];
#[no_mangle]
pub static mut openMenuCount: c_int = 0;

static mut debugMode: qboolean = qfalse;

pub const DOUBLE_CLICK_DELAY: c_int = 300;
static mut lastListBoxClickTime: c_int = 0;

// CGAME is not defined in either module's build
pub const MEM_POOL_SIZE: c_int = 1024 * 1024;

#[repr(C, align(16))]
pub struct MemoryPool(pub [c_char; MEM_POOL_SIZE as usize]);

static mut memoryPool: MemoryPool = MemoryPool([0; MEM_POOL_SIZE as usize]);
static mut allocPoint: c_int = 0;
#[used]
static mut outOfMemory: c_int = 0;

/*
===============
UI_Alloc
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Alloc(size: c_int) -> *mut c_void {
    let p: *mut c_char;

    if allocPoint.wrapping_add(size) > MEM_POOL_SIZE {
        outOfMemory = qtrue;
        if (*DC).Print.is_some() {
            (*DC).Print.unwrap()(c!("UI_Alloc: Failure. Out of memory!\n"));
        }
        //DC->trap_Print(S_COLOR_YELLOW"WARNING: UI Out of Memory!\n");
        return null_mut();
    }

    p = (addr_of_mut!(memoryPool) as *mut c_char).wrapping_offset(allocPoint as isize);

    allocPoint = allocPoint.wrapping_add(size.wrapping_add(15) & !15);

    p as *mut c_void
}

/*
===============
UI_InitMemory
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_InitMemory() {
    allocPoint = 0;
    outOfMemory = qfalse;
}

#[no_mangle]
pub unsafe extern "C" fn UI_OutOfMemory() -> qboolean {
    outOfMemory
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

static mut strPoolIndex: c_int = 0;
static mut strPool: [c_char; STRING_POOL_SIZE as usize] = [0; STRING_POOL_SIZE as usize];

#[used]
static mut strHandleCount: c_int = 0;
static mut strHandle: [*mut stringDef_t; HASH_TABLE_SIZE as usize] = [null_mut(); HASH_TABLE_SIZE as usize];

#[no_mangle]
pub unsafe extern "C" fn String_Alloc(p: *const c_char) -> *const c_char {
    let len: c_int;
    let hash: c_long;
    let mut str: *mut stringDef_t;
    let mut last: *mut stringDef_t;
    #[used]
    static mut staticNULL: *const c_char = c!("");

    if p.is_null() {
        return null();
    }

    if *p == 0 {
        return staticNULL;
    }

    hash = hashForString(p);

    str = strHandle[hash as usize];
    while !str.is_null() {
        if strcmp(p, (*str).str) == 0 {
            return (*str).str;
        }
        str = (*str).next;
    }

    len = strlen(p) as c_int;
    if len.wrapping_add(strPoolIndex).wrapping_add(1) < STRING_POOL_SIZE {
        let ph = strPoolIndex;
        let pool = addr_of_mut!(strPool) as *mut c_char;
        strcpy(pool.offset(strPoolIndex as isize), p);
        strPoolIndex = strPoolIndex.wrapping_add(len.wrapping_add(1));

        // (as in the C: with two or more entries in the chain, `last` ends
        // at the next-to-last one, so the new entry replaces the last)
        str = strHandle[hash as usize];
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
            strHandle[hash as usize] = str;
        }
        return pool.offset(ph as isize);
    }
    null()
}

#[no_mangle]
pub unsafe extern "C" fn String_Report() {
    let mut f: f32;
    Com_Printf(c!("Memory/String Pool Info\n"));
    Com_Printf(c!("----------------\n"));
    f = strPoolIndex as f32;
    f /= STRING_POOL_SIZE as f32;
    f *= 100.0;
    Com_Printf(
        c!("String Pool is %.1f%% full, %i bytes out of %i used.\n"),
        f as f64,
        strPoolIndex,
        STRING_POOL_SIZE as c_int,
    );
    f = allocPoint as f32;
    f /= MEM_POOL_SIZE as f32;
    f *= 100.0;
    Com_Printf(
        c!("Memory Pool is %.1f%% full, %i bytes out of %i used.\n"),
        f as f64,
        allocPoint,
        MEM_POOL_SIZE,
    );
}

/*
=================
String_Init
=================
*/
#[no_mangle]
pub unsafe extern "C" fn String_Init() {
    let mut i: c_int = 0;
    while i < HASH_TABLE_SIZE {
        strHandle[i as usize] = null_mut();
        i += 1;
    }
    strHandleCount = 0;
    strPoolIndex = 0;
    menuCount = 0;
    openMenuCount = 0;
    UI_InitMemory();
    Item_SetupKeywordHash();
    Menu_SetupKeywordHash();
    if !DC.is_null() && (*DC).getBindingBuf.is_some() {
        Controls_GetConfig();
    }
}

/*
=================
PC_SourceWarning
=================
*/
unsafe extern "C" fn pc_source_warning_v(handle: c_int, format: *const c_char, argptr: VaList) {
    let mut line: c_int;
    let mut filename = [0 as c_char; 128];
    static mut string: [c_char; 4096] = [0; 4096];

    // Found in the C: vsprintf, unbounded
    vsnprintf(addr_of_mut!(string) as *mut c_char, 4096, format, argptr);

    filename[0] = 0;
    line = 0;
    trap_PC_SourceFileAndLine(handle, filename.as_mut_ptr(), &mut line);

    Com_Printf(
        c!("^3WARNING: %s, line %d: %s\n"),
        filename.as_ptr(),
        line,
        addr_of!(string) as *const c_char,
    );
}

/*
=================
PC_SourceError
=================
*/
unsafe extern "C" fn pc_source_error_v(handle: c_int, format: *const c_char, argptr: VaList) {
    let mut line: c_int;
    let mut filename = [0 as c_char; 128];
    static mut string: [c_char; 4096] = [0; 4096];

    // Found in the C: vsprintf, unbounded
    vsnprintf(addr_of_mut!(string) as *mut c_char, 4096, format, argptr);

    filename[0] = 0;
    line = 0;
    trap_PC_SourceFileAndLine(handle, filename.as_mut_ptr(), &mut line);

    Com_Printf(
        c!("^1ERROR: %s, line %d: %s\n"),
        filename.as_ptr(),
        line,
        addr_of!(string) as *const c_char,
    );
}

// The variadic entry points (C: `void PC_SourceWarning(int handle, char
// *format, ...)`), in a submodule so their Rust names stay free for the
// declarations below, through which the Rust callers call them.
mod ui_shared_variadics {
    q3shared::variadic!(PC_SourceWarning / 2 => super::pc_source_warning_v);
    q3shared::variadic!(PC_SourceError / 2 => super::pc_source_error_v);
}

unsafe extern "C" {
    pub fn PC_SourceWarning(handle: c_int, format: *const c_char, ...);
    pub fn PC_SourceError(handle: c_int, format: *const c_char, ...);
}

/*
=================
LerpColor
=================
*/
#[no_mangle]
pub unsafe extern "C" fn LerpColor(a: *mut vec_t, b: *mut vec_t, c: *mut vec_t, t: f32) {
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
#[no_mangle]
pub unsafe extern "C" fn Float_Parse(p: *mut *mut c_char, f: *mut f32) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn PC_Float_Parse(handle: c_int, f: *mut f32) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut negative: c_int = qfalse;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] == b'-' as c_char {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        negative = qtrue;
    }
    if token.type_ != TT_NUMBER {
        PC_SourceError(handle, c!("expected float but found %s\n"), token.string.as_ptr());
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
#[no_mangle]
pub unsafe extern "C" fn Color_Parse(p: *mut *mut c_char, c: *mut vec4_t) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn PC_Color_Parse(handle: c_int, c: *mut vec4_t) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn Int_Parse(p: *mut *mut c_char, i: *mut c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn PC_Int_Parse(handle: c_int, i: *mut c_int) -> qboolean {
    let mut token: pc_token_t = std::mem::zeroed();
    let mut negative: c_int = qfalse;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] == b'-' as c_char {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        negative = qtrue;
    }
    if token.type_ != TT_NUMBER {
        PC_SourceError(handle, c!("expected integer but found %s\n"), token.string.as_ptr());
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
#[no_mangle]
pub unsafe extern "C" fn Rect_Parse(p: *mut *mut c_char, r: *mut rectDef_t) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn PC_Rect_Parse(handle: c_int, r: *mut rectDef_t) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn String_Parse(p: *mut *mut c_char, out: *mut *const c_char) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn PC_String_Parse(handle: c_int, out: *mut *const c_char) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn PC_Script_Parse(handle: c_int, out: *mut *const c_char) -> qboolean {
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
            Q_strcat(script.as_mut_ptr(), 1024, va(c!("\"%s\""), token.string.as_ptr()));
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
#[no_mangle]
pub unsafe extern "C" fn Init_Display(dc: *mut displayContextDef_t) {
    DC = dc;
}

// type and style painting

#[no_mangle]
pub unsafe extern "C" fn GradientBar_Paint(rect: *mut rectDef_t, color: *mut vec_t) {
    // gradient bar takes two paints
    (*DC).setColor.unwrap()(color);
    (*DC).drawHandlePic.unwrap()((*rect).x, (*rect).y, (*rect).w, (*rect).h, (*DC).Assets.gradientBar);
    (*DC).setColor.unwrap()(null());
}

/*
==================
Window_Init

Initializes a window structure ( windowDef_t ) with defaults

==================
*/
#[no_mangle]
pub unsafe extern "C" fn Window_Init(w: *mut Window) {
    memset(w as *mut c_void, 0, std::mem::size_of::<windowDef_t>());
    (*w).borderSize = 1.0;
    (*w).foreColor[3] = 1.0;
    (*w).foreColor[2] = 1.0;
    (*w).foreColor[1] = 1.0;
    (*w).foreColor[0] = 1.0;
    (*w).cinematic = -1;
}

#[no_mangle]
pub unsafe extern "C" fn Fade(
    flags: *mut c_int,
    f: *mut f32,
    clamp: f32,
    nextTime: *mut c_int,
    offsetTime: c_int,
    bFlags: qboolean,
    fadeAmount: f32,
) {
    if *flags & (WINDOW_FADINGOUT | WINDOW_FADINGIN) != 0 {
        if (*DC).realTime > *nextTime {
            *nextTime = (*DC).realTime.wrapping_add(offsetTime);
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

#[no_mangle]
pub unsafe extern "C" fn Window_Paint(w: *mut Window, fadeAmount: f32, fadeClamp: f32, fadeCycle: f32) {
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

    if debugMode != 0 {
        color[3] = 1.0;
        color[2] = 1.0;
        color[1] = 1.0;
        color[0] = 1.0;
        (*DC).drawRect.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, 1.0, color.as_ptr());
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
            (*DC).setColor.unwrap()((*w).backColor.as_ptr());
            (*DC).drawHandlePic.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, (*w).background);
            (*DC).setColor.unwrap()(null());
        } else {
            (*DC).fillRect.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, (*w).backColor.as_ptr());
        }
    } else if (*w).style == WINDOW_STYLE_GRADIENT {
        GradientBar_Paint(&mut fillRect, (*w).backColor.as_mut_ptr());
        // gradient bar
    } else if (*w).style == WINDOW_STYLE_SHADER {
        if (*w).flags & WINDOW_FORECOLORSET != 0 {
            (*DC).setColor.unwrap()((*w).foreColor.as_ptr());
        }
        (*DC).drawHandlePic.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, (*w).background);
        (*DC).setColor.unwrap()(null());
    } else if (*w).style == WINDOW_STYLE_TEAMCOLOR {
        if (*DC).getTeamColor.is_some() {
            (*DC).getTeamColor.unwrap()(&mut color);
            (*DC).fillRect.unwrap()(fillRect.x, fillRect.y, fillRect.w, fillRect.h, color.as_ptr());
        }
    } else if (*w).style == WINDOW_STYLE_CINEMATIC {
        if (*w).cinematic == -1 {
            (*w).cinematic =
                (*DC).playCinematic.unwrap()((*w).cinematicName, fillRect.x, fillRect.y, fillRect.w, fillRect.h);
            if (*w).cinematic == -1 {
                (*w).cinematic = -2;
            }
        }
        if (*w).cinematic >= 0 {
            (*DC).runCinematicFrame.unwrap()((*w).cinematic);
            (*DC).drawCinematic.unwrap()((*w).cinematic, fillRect.x, fillRect.y, fillRect.w, fillRect.h);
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
            (*DC).drawRect.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, (*w).borderSize, color.as_ptr());
        } else {
            (*DC).drawRect.unwrap()(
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
        (*DC).setColor.unwrap()((*w).borderColor.as_ptr());
        (*DC).drawTopBottom.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, (*w).borderSize);
        (*DC).setColor.unwrap()(null());
    } else if (*w).border == WINDOW_BORDER_VERT {
        // left right
        (*DC).setColor.unwrap()((*w).borderColor.as_ptr());
        (*DC).drawSides.unwrap()((*w).rect.x, (*w).rect.y, (*w).rect.w, (*w).rect.h, (*w).borderSize);
        (*DC).setColor.unwrap()(null());
    } else if (*w).border == WINDOW_BORDER_KCGRADIENT {
        // this is just two gradient bars along each horz edge
        let mut r: rectDef_t = (*w).rect;
        r.h = (*w).borderSize;
        GradientBar_Paint(&mut r, (*w).borderColor.as_mut_ptr());
        r.y = (*w).rect.y + (*w).rect.h - 1.0;
        GradientBar_Paint(&mut r, (*w).borderColor.as_mut_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn Item_SetScreenCoords(item: *mut itemDef_t, mut x: f32, mut y: f32) {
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
#[no_mangle]
pub unsafe extern "C" fn Item_UpdatePosition(item: *mut itemDef_t) {
    let mut x: f32;
    let mut y: f32;
    let menu: *mut menuDef_t;

    if item.is_null() || (*item).parent.is_null() {
        return;
    }

    menu = (*item).parent as *mut menuDef_t;

    x = (*menu).window.rect.x;
    y = (*menu).window.rect.y;

    if (*menu).window.border != 0 {
        x += (*menu).window.borderSize;
        y += (*menu).window.borderSize;
    }

    Item_SetScreenCoords(item, x, y);
}

// menus
#[no_mangle]
pub unsafe extern "C" fn Menu_UpdatePosition(menu: *mut menuDef_t) {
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

#[no_mangle]
pub unsafe extern "C" fn Menu_PostParse(menu: *mut menuDef_t) {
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

#[no_mangle]
pub unsafe extern "C" fn Menu_ClearFocus(menu: *mut menuDef_t) -> *mut itemDef_t {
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

#[no_mangle]
pub unsafe extern "C" fn IsVisible(flags: c_int) -> qboolean {
    (flags & WINDOW_VISIBLE != 0 && flags & WINDOW_FADINGOUT == 0) as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn Rect_ContainsPoint(rect: *mut rectDef_t, x: f32, y: f32) -> qboolean {
    if !rect.is_null() {
        if x > (*rect).x && x < (*rect).x + (*rect).w && y > (*rect).y && y < (*rect).y + (*rect).h {
            return qtrue;
        }
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn Menu_ItemsMatchingGroup(menu: *mut menuDef_t, name: *const c_char) -> c_int {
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

#[no_mangle]
pub unsafe extern "C" fn Menu_GetMatchingItemByNumber(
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

#[no_mangle]
pub unsafe extern "C" fn Script_SetColor(item: *mut itemDef_t, args: *mut *mut c_char) {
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

#[no_mangle]
pub unsafe extern "C" fn Script_SetAsset(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    // expecting name to set asset to
    if String_Parse(args, &mut name) != 0 {
        // check for a model
        if (*item).type_ == ITEM_TYPE_MODEL {}
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_SetBackground(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    // expecting name to set asset to
    if String_Parse(args, &mut name) != 0 {
        (*item).window.background = (*DC).registerShaderNoMip.unwrap()(name);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menu_FindItemByName(menu: *mut menuDef_t, p: *const c_char) -> *mut itemDef_t {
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

#[no_mangle]
pub unsafe extern "C" fn Script_SetTeamColor(item: *mut itemDef_t, _args: *mut *mut c_char) {
    if (*DC).getTeamColor.is_some() {
        let mut i: usize;
        let mut color: vec4_t = [0.0; 4];
        (*DC).getTeamColor.unwrap()(&mut color);
        i = 0;
        while i < 4 {
            (*item).window.backColor[i] = color[i];
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_SetItemColor(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut itemname: *const c_char = null();
    let mut name: *const c_char = null();
    let mut color: vec4_t = [0.0; 4];
    let mut i: usize;
    let mut out: *mut vec4_t;
    // expecting type of color to set and 4 args for the color
    if String_Parse(args, &mut itemname) != 0 && String_Parse(args, &mut name) != 0 {
        let mut item2: *mut itemDef_t;
        let mut j: c_int;
        let count: c_int = Menu_ItemsMatchingGroup((*item).parent as *mut menuDef_t, itemname);

        if Color_Parse(args, &mut color) == 0 {
            return;
        }

        j = 0;
        while j < count {
            item2 = Menu_GetMatchingItemByNumber((*item).parent as *mut menuDef_t, j, itemname);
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

#[no_mangle]
pub unsafe extern "C" fn Menu_ShowItemByName(menu: *mut menuDef_t, p: *const c_char, bShow: qboolean) {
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
                    (*DC).stopCinematic.unwrap()((*item).window.cinematic);
                    (*item).window.cinematic = -1;
                }
            }
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menu_FadeItemByName(menu: *mut menuDef_t, p: *const c_char, fadeOut: qboolean) {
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

#[no_mangle]
pub unsafe extern "C" fn Menus_FindByName(p: *const c_char) -> *mut menuDef_t {
    let mut i: c_int;
    i = 0;
    while i < menuCount {
        if Q_stricmp(Menus[i as usize].window.name, p) == 0 {
            return addr_of_mut!(Menus[i as usize]);
        }
        i += 1;
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn Menus_ShowByName(p: *const c_char) {
    let menu: *mut menuDef_t = Menus_FindByName(p);
    if !menu.is_null() {
        Menus_Activate(menu);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menus_OpenByName(p: *const c_char) {
    Menus_ActivateByName(p);
}

unsafe fn Menu_RunCloseScript(menu: *mut menuDef_t) {
    if !menu.is_null() && (*menu).window.flags & WINDOW_VISIBLE != 0 && !(*menu).onClose.is_null() {
        // Found in the C: every field but parent is left uninitialised;
        // zeroed here.
        let mut item: itemDef_t = std::mem::zeroed();
        item.parent = menu as *mut c_void;
        Item_RunScript(&mut item, (*menu).onClose);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menus_CloseByName(p: *const c_char) {
    let menu: *mut menuDef_t = Menus_FindByName(p);
    if !menu.is_null() {
        Menu_RunCloseScript(menu);
        (*menu).window.flags &= !(WINDOW_VISIBLE | WINDOW_HASFOCUS);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menus_CloseAll() {
    let mut i: c_int;
    i = 0;
    while i < menuCount {
        Menu_RunCloseScript(addr_of_mut!(Menus[i as usize]));
        Menus[i as usize].window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_Show(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_ShowItemByName((*item).parent as *mut menuDef_t, name, qtrue);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_Hide(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_ShowItemByName((*item).parent as *mut menuDef_t, name, qfalse);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_FadeIn(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_FadeItemByName((*item).parent as *mut menuDef_t, name, qfalse);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_FadeOut(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menu_FadeItemByName((*item).parent as *mut menuDef_t, name, qtrue);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_Open(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menus_OpenByName(name);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_ConditionalOpen(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut cvar: *const c_char = null();
    let mut name1: *const c_char = null();
    let mut name2: *const c_char = null();
    let val: f32;

    if String_Parse(args, &mut cvar) != 0
        && String_Parse(args, &mut name1) != 0
        && String_Parse(args, &mut name2) != 0
    {
        val = (*DC).getCVarValue.unwrap()(cvar);
        if val == 0.0f32 {
            Menus_OpenByName(name2);
        } else {
            Menus_OpenByName(name1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_Close(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        Menus_CloseByName(name);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menu_TransitionItemByName(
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

#[no_mangle]
pub unsafe extern "C" fn Script_Transition(item: *mut itemDef_t, args: *mut *mut c_char) {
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
            Menu_TransitionItemByName((*item).parent as *mut menuDef_t, name, rectFrom, rectTo, time, amt);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menu_OrbitItemByName(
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

#[no_mangle]
pub unsafe extern "C" fn Script_Orbit(item: *mut itemDef_t, args: *mut *mut c_char) {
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
            Menu_OrbitItemByName((*item).parent as *mut menuDef_t, name, x, y, cx, cy, time);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_SetFocus(item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    let focusItem: *mut itemDef_t;

    if String_Parse(args, &mut name) != 0 {
        focusItem = Menu_FindItemByName((*item).parent as *mut menuDef_t, name);
        if !focusItem.is_null()
            && (*focusItem).window.flags & WINDOW_DECORATION == 0
            && (*focusItem).window.flags & WINDOW_HASFOCUS == 0
        {
            Menu_ClearFocus((*item).parent as *mut menuDef_t);
            (*focusItem).window.flags |= WINDOW_HASFOCUS;
            if !(*focusItem).onFocus.is_null() {
                Item_RunScript(focusItem, (*focusItem).onFocus);
            }
            if (*DC).Assets.itemFocusSound != 0 {
                (*DC).startLocalSound.unwrap()((*DC).Assets.itemFocusSound, CHAN_LOCAL_SOUND);
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_SetPlayerModel(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        (*DC).setCVar.unwrap()(c!("team_model"), name);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_SetPlayerHead(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut name: *const c_char = null();
    if String_Parse(args, &mut name) != 0 {
        (*DC).setCVar.unwrap()(c!("team_headmodel"), name);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_SetCvar(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut cvar: *const c_char = null();
    let mut val: *const c_char = null();
    if String_Parse(args, &mut cvar) != 0 && String_Parse(args, &mut val) != 0 {
        (*DC).setCVar.unwrap()(cvar, val);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_Exec(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut val: *const c_char = null();
    if String_Parse(args, &mut val) != 0 {
        (*DC).executeText.unwrap()(EXEC_APPEND, va(c!("%s ; "), val));
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_Play(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut val: *const c_char = null();
    if String_Parse(args, &mut val) != 0 {
        (*DC).startLocalSound.unwrap()((*DC).registerSound.unwrap()(val, qfalse), CHAN_LOCAL_SOUND);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Script_playLooped(_item: *mut itemDef_t, args: *mut *mut c_char) {
    let mut val: *const c_char = null();
    if String_Parse(args, &mut val) != 0 {
        (*DC).stopBackgroundTrack.unwrap()();
        (*DC).startBackgroundTrack.unwrap()(val, val);
    }
}

#[no_mangle]
pub static mut commandList: [commandDef_t; 21] = [
    commandDef_t { name: c!("fadein"), handler: Some(Script_FadeIn) },                   // group/name
    commandDef_t { name: c!("fadeout"), handler: Some(Script_FadeOut) },                 // group/name
    commandDef_t { name: c!("show"), handler: Some(Script_Show) },                       // group/name
    commandDef_t { name: c!("hide"), handler: Some(Script_Hide) },                       // group/name
    commandDef_t { name: c!("setcolor"), handler: Some(Script_SetColor) },               // works on this
    commandDef_t { name: c!("open"), handler: Some(Script_Open) },                       // menu
    commandDef_t { name: c!("conditionalopen"), handler: Some(Script_ConditionalOpen) }, // menu
    commandDef_t { name: c!("close"), handler: Some(Script_Close) },                     // menu
    commandDef_t { name: c!("setasset"), handler: Some(Script_SetAsset) },               // works on this
    commandDef_t { name: c!("setbackground"), handler: Some(Script_SetBackground) },     // works on this
    commandDef_t { name: c!("setitemcolor"), handler: Some(Script_SetItemColor) },       // group/name
    commandDef_t { name: c!("setteamcolor"), handler: Some(Script_SetTeamColor) }, // sets this background color to team color
    commandDef_t { name: c!("setfocus"), handler: Some(Script_SetFocus) }, // sets this background color to team color
    commandDef_t { name: c!("setplayermodel"), handler: Some(Script_SetPlayerModel) }, // sets this background color to team color
    commandDef_t { name: c!("setplayerhead"), handler: Some(Script_SetPlayerHead) }, // sets this background color to team color
    commandDef_t { name: c!("transition"), handler: Some(Script_Transition) },     // group/name
    commandDef_t { name: c!("setcvar"), handler: Some(Script_SetCvar) },           // group/name
    commandDef_t { name: c!("exec"), handler: Some(Script_Exec) },                 // group/name
    commandDef_t { name: c!("play"), handler: Some(Script_Play) },                 // group/name
    commandDef_t { name: c!("playlooped"), handler: Some(Script_playLooped) },     // group/name
    commandDef_t { name: c!("orbit"), handler: Some(Script_Orbit) },               // group/name
];

#[no_mangle]
pub static mut scriptCommandCount: c_int =
    (std::mem::size_of::<[commandDef_t; 21]>() / std::mem::size_of::<commandDef_t>()) as c_int;

#[no_mangle]
pub unsafe extern "C" fn Item_RunScript(item: *mut itemDef_t, s: *const c_char) {
    let mut script = [0 as c_char; 1024];
    let mut p: *mut c_char;
    let mut i: c_int;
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
            i = 0;
            while i < scriptCommandCount {
                // (the count is commandList's length, so i stays in bounds)
                let cmd = (addr_of!(commandList) as *const commandDef_t).offset(i as isize);
                if Q_stricmp(command, (*cmd).name) == 0 {
                    (*cmd).handler.unwrap()(item, &mut p);
                    bRan = qtrue;
                    break;
                }
                i += 1;
            }
            // not in our auto list, pass to handler
            if bRan == 0 {
                (*DC).runScript.unwrap()(&mut p);
            }
        }
    }
}
