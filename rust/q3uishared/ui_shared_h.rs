//! ui_shared.h: generated from code/ui/ui_shared.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-cgame checks
//! them against the C. C enums are `c_int` constants. Where baseq3 and
//! missionpack differ, the items carry `#[cfg(missionpack)]`.
//! The extern block declares ui_shared.c's functions (C, in missionpack).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_MENUNAME: i32 = 32;
pub const MAX_ITEMTEXT: i32 = 64;
pub const MAX_ITEMACTION: i32 = 64;
pub const MAX_MENUDEFFILE: i32 = 4096;
pub const MAX_MENUFILE: i32 = 32768;
pub const MAX_MENUS: i32 = 64;
pub const MAX_MENUITEMS: i32 = 96;
pub const MAX_COLOR_RANGES: i32 = 10;
pub const MAX_OPEN_MENUS: i32 = 16;
pub const WINDOW_MOUSEOVER: i32 = 1;
pub const WINDOW_HASFOCUS: i32 = 2;
pub const WINDOW_VISIBLE: i32 = 4;
pub const WINDOW_GREY: i32 = 8;
pub const WINDOW_DECORATION: i32 = 16;
pub const WINDOW_FADINGOUT: i32 = 32;
pub const WINDOW_FADINGIN: i32 = 64;
pub const WINDOW_MOUSEOVERTEXT: i32 = 128;
pub const WINDOW_INTRANSITION: i32 = 256;
pub const WINDOW_FORECOLORSET: i32 = 512;
pub const WINDOW_HORIZONTAL: i32 = 1024;
pub const WINDOW_LB_LEFTARROW: i32 = 2048;
pub const WINDOW_LB_RIGHTARROW: i32 = 4096;
pub const WINDOW_LB_THUMB: i32 = 8192;
pub const WINDOW_LB_PGUP: i32 = 16384;
pub const WINDOW_LB_PGDN: i32 = 32768;
pub const WINDOW_ORBITING: i32 = 65536;
pub const WINDOW_OOB_CLICK: i32 = 131072;
pub const WINDOW_WRAPPED: i32 = 262144;
pub const WINDOW_AUTOWRAPPED: i32 = 524288;
pub const WINDOW_FORCED: i32 = 1048576;
pub const WINDOW_POPUP: i32 = 2097152;
pub const WINDOW_BACKCOLORSET: i32 = 4194304;
pub const WINDOW_TIMEDVISIBLE: i32 = 8388608;
pub const CURSOR_NONE: i32 = 1;
pub const CURSOR_ARROW: i32 = 2;
pub const CURSOR_SIZER: i32 = 4;
pub const STRING_POOL_SIZE: i32 = 393216;
pub const MAX_STRING_HANDLES: i32 = 4096;
pub const MAX_SCRIPT_ARGS: i32 = 12;
pub const MAX_EDITFIELD: i32 = 256;
pub const ART_FX_BASE: &[u8; 17] = b"menu/art/fx_base\0";
pub const ART_FX_BLUE: &[u8; 17] = b"menu/art/fx_blue\0";
pub const ART_FX_CYAN: &[u8; 17] = b"menu/art/fx_cyan\0";
pub const ART_FX_GREEN: &[u8; 16] = b"menu/art/fx_grn\0";
pub const ART_FX_RED: &[u8; 16] = b"menu/art/fx_red\0";
pub const ART_FX_TEAL: &[u8; 17] = b"menu/art/fx_teal\0";
pub const ART_FX_WHITE: &[u8; 18] = b"menu/art/fx_white\0";
pub const ART_FX_YELLOW: &[u8; 16] = b"menu/art/fx_yel\0";
pub const ASSET_GRADIENTBAR: &[u8; 27] = b"ui/assets/gradientbar2.tga\0";
pub const ASSET_SCROLLBAR: &[u8; 24] = b"ui/assets/scrollbar.tga\0";
pub const ASSET_SCROLLBAR_ARROWDOWN: &[u8; 36] = b"ui/assets/scrollbar_arrow_dwn_a.tga\0";
pub const ASSET_SCROLLBAR_ARROWUP: &[u8; 35] = b"ui/assets/scrollbar_arrow_up_a.tga\0";
pub const ASSET_SCROLLBAR_ARROWLEFT: &[u8; 35] = b"ui/assets/scrollbar_arrow_left.tga\0";
pub const ASSET_SCROLLBAR_ARROWRIGHT: &[u8; 36] = b"ui/assets/scrollbar_arrow_right.tga\0";
pub const ASSET_SCROLL_THUMB: &[u8; 30] = b"ui/assets/scrollbar_thumb.tga\0";
pub const ASSET_SLIDER_BAR: &[u8; 22] = b"ui/assets/slider2.tga\0";
pub const ASSET_SLIDER_THUMB: &[u8; 27] = b"ui/assets/sliderbutt_1.tga\0";
pub const SCROLLBAR_SIZE: f64 = 16.0;
pub const SLIDER_WIDTH: f64 = 96.0;
pub const SLIDER_HEIGHT: f64 = 16.0;
pub const SLIDER_THUMB_WIDTH: f64 = 12.0;
pub const SLIDER_THUMB_HEIGHT: f64 = 20.0;
pub const MAX_LB_COLUMNS: i32 = 16;
pub const MAX_MULTI_CVARS: i32 = 32;
pub const CVAR_ENABLE: i32 = 1;
pub const CVAR_DISABLE: i32 = 2;
pub const CVAR_SHOW: i32 = 4;
pub const CVAR_HIDE: i32 = 8;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct scriptDef_t {
    pub command: *const c_char,
    pub args: [*const c_char; 12usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct rectDef_t {
    /// horiz position
    pub x: f32,
    /// vert position
    pub y: f32,
    /// width
    pub w: f32,
    /// height;
    pub h: f32,
}
pub type Rectangle = rectDef_t;
/// FIXME: do something to separate text vs window stuff
#[repr(C)]
#[derive(Copy, Clone)]
pub struct windowDef_t {
    /// client coord rectangle
    pub rect: Rectangle,
    /// screen coord rectangle
    pub rectClient: Rectangle,
    pub name: *const c_char,
    /// if it belongs to a group
    pub group: *const c_char,
    /// cinematic name
    pub cinematicName: *const c_char,
    /// cinematic handle
    pub cinematic: c_int,
    pub style: c_int,
    pub border: c_int,
    /// ownerDraw style
    pub ownerDraw: c_int,
    /// show flags for ownerdraw items
    pub ownerDrawFlags: c_int,
    pub borderSize: f32,
    /// visible, focus, mouseover, cursor
    pub flags: c_int,
    /// for various effects
    pub rectEffects: Rectangle,
    /// for various effects
    pub rectEffects2: Rectangle,
    /// time based value for various effects
    pub offsetTime: c_int,
    /// time next effect should cycle
    pub nextTime: c_int,
    /// text color
    pub foreColor: vec4_t,
    /// border color
    pub backColor: vec4_t,
    /// border color
    pub borderColor: vec4_t,
    /// border color
    pub outlineColor: vec4_t,
    /// background asset
    pub background: qhandle_t,
}
/// FIXME: do something to separate text vs window stuff
pub type Window = windowDef_t;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct colorRangeDef_t {
    pub color: vec4_t,
    pub low: f32,
    pub high: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct columnInfo_s {
    pub pos: c_int,
    pub width: c_int,
    pub maxChars: c_int,
}
pub type columnInfo_t = columnInfo_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct listBoxDef_s {
    pub startPos: c_int,
    pub endPos: c_int,
    pub drawPadding: c_int,
    pub cursorPos: c_int,
    pub elementWidth: f32,
    pub elementHeight: f32,
    pub elementStyle: c_int,
    pub numColumns: c_int,
    pub columnInfo: [columnInfo_t; 16usize],
    pub doubleClick: *const c_char,
    pub notselectable: qboolean,
}
pub type listBoxDef_t = listBoxDef_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct editFieldDef_s {
    ///	edit field limits
    pub minVal: f32,
    pub maxVal: f32,
    pub defVal: f32,
    pub range: f32,
    /// for edit fields
    pub maxChars: c_int,
    /// for edit fields
    pub maxPaintChars: c_int,
    pub paintOffset: c_int,
}
pub type editFieldDef_t = editFieldDef_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct multiDef_s {
    pub cvarList: [*const c_char; 32usize],
    pub cvarStr: [*const c_char; 32usize],
    pub cvarValue: [f32; 32usize],
    pub count: c_int,
    pub strDef: qboolean,
}
pub type multiDef_t = multiDef_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct modelDef_s {
    pub angle: c_int,
    pub origin: vec3_t,
    pub fov_x: f32,
    pub fov_y: f32,
    pub rotationSpeed: c_int,
}
pub type modelDef_t = modelDef_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct itemDef_s {
    /// common positional, border, style, layout info
    pub window: Window,
    /// rectangle the text ( if any ) consumes
    pub textRect: Rectangle,
    /// text, button, radiobutton, checkbox, textfield, listbox, combo
    pub type_: c_int,
    /// left center right
    pub alignment: c_int,
    /// ( optional ) alignment for text within rect based on text width
    pub textalignment: c_int,
    /// ( optional ) text alignment x coord
    pub textalignx: f32,
    /// ( optional ) text alignment x coord
    pub textaligny: f32,
    /// scale percentage from 72pts
    pub textscale: f32,
    /// ( optional ) style, normal and shadowed are it for now
    pub textStyle: c_int,
    /// display text
    pub text: *const c_char,
    /// menu owner
    pub parent: *mut c_void,
    /// handle to asset
    pub asset: qhandle_t,
    /// mouse enter script
    pub mouseEnterText: *const c_char,
    /// mouse exit script
    pub mouseExitText: *const c_char,
    /// mouse enter script
    pub mouseEnter: *const c_char,
    /// mouse exit script
    pub mouseExit: *const c_char,
    /// select script
    pub action: *const c_char,
    /// select script
    pub onFocus: *const c_char,
    /// select script
    pub leaveFocus: *const c_char,
    /// associated cvar
    pub cvar: *const c_char,
    /// associated cvar for enable actions
    pub cvarTest: *const c_char,
    /// enable, disable, show, or hide based on value, this can contain a list
    pub enableCvar: *const c_char,
    ///	what type of action to take on cvarenables
    pub cvarFlags: c_int,
    pub focusSound: sfxHandle_t,
    /// number of color ranges
    pub numColors: c_int,
    pub colorRanges: [colorRangeDef_t; 10usize],
    /// used for feeder id's etc.. diff per type
    pub special: f32,
    /// cursor position in characters
    pub cursorPos: c_int,
    /// type specific data ptr's
    pub typeData: *mut c_void,
}
pub type itemDef_t = itemDef_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menuDef_t {
    pub window: Window,
    /// font
    pub font: *const c_char,
    /// covers entire screen
    pub fullScreen: qboolean,
    /// number of items;
    pub itemCount: c_int,
    pub fontIndex: c_int,
    /// which item as the cursor
    pub cursorItem: c_int,
    pub fadeCycle: c_int,
    pub fadeClamp: f32,
    pub fadeAmount: f32,
    /// run when the menu is first opened
    pub onOpen: *const c_char,
    /// run when the menu is closed
    pub onClose: *const c_char,
    /// run when the menu is closed
    pub onESC: *const c_char,
    /// background loop sound for menu
    pub soundName: *const c_char,
    /// focus color for items
    pub focusColor: vec4_t,
    /// focus color for items
    pub disableColor: vec4_t,
    /// items this menu contains
    pub items: [*mut itemDef_t; 96usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct cachedAssets_t {
    pub fontStr: *const c_char,
    pub cursorStr: *const c_char,
    pub gradientStr: *const c_char,
    pub textFont: fontInfo_t,
    pub smallFont: fontInfo_t,
    pub bigFont: fontInfo_t,
    pub cursor: qhandle_t,
    pub gradientBar: qhandle_t,
    pub scrollBarArrowUp: qhandle_t,
    pub scrollBarArrowDown: qhandle_t,
    pub scrollBarArrowLeft: qhandle_t,
    pub scrollBarArrowRight: qhandle_t,
    pub scrollBar: qhandle_t,
    pub scrollBarThumb: qhandle_t,
    pub buttonMiddle: qhandle_t,
    pub buttonInside: qhandle_t,
    pub solidBox: qhandle_t,
    pub sliderBar: qhandle_t,
    pub sliderThumb: qhandle_t,
    pub menuEnterSound: sfxHandle_t,
    pub menuExitSound: sfxHandle_t,
    pub menuBuzzSound: sfxHandle_t,
    pub itemFocusSound: sfxHandle_t,
    pub fadeClamp: f32,
    pub fadeCycle: c_int,
    pub fadeAmount: f32,
    pub shadowX: f32,
    pub shadowY: f32,
    pub shadowColor: vec4_t,
    pub shadowFadeClamp: f32,
    pub fontRegistered: qboolean,
    /// player settings
    pub fxBasePic: qhandle_t,
    pub fxPic: [qhandle_t; 7usize],
    pub crosshairShader: [qhandle_t; 10usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct commandDef_t {
    pub name: *const c_char,
    pub handler: Option<
        unsafe extern "C" fn(item: *mut itemDef_t, args: *mut *mut c_char),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct displayContextDef_t {
    pub registerShaderNoMip:
        Option<unsafe extern "C" fn(p: *const c_char) -> qhandle_t>,
    pub setColor: Option<unsafe extern "C" fn(v: *const vec_t)>,
    pub drawHandlePic: Option<
        unsafe extern "C" fn(x: f32, y: f32, w: f32, h: f32, asset: qhandle_t),
    >,
    pub drawStretchPic: Option<
        unsafe extern "C" fn(
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            s1: f32,
            t1: f32,
            s2: f32,
            t2: f32,
            hShader: qhandle_t,
        ),
    >,
    pub drawText: Option<
        unsafe extern "C" fn(
            x: f32,
            y: f32,
            scale: f32,
            color: *mut vec_t,
            text: *const c_char,
            adjust: f32,
            limit: c_int,
            style: c_int,
        ),
    >,
    pub textWidth: Option<
        unsafe extern "C" fn(
            text: *const c_char,
            scale: f32,
            limit: c_int,
        ) -> c_int,
    >,
    pub textHeight: Option<
        unsafe extern "C" fn(
            text: *const c_char,
            scale: f32,
            limit: c_int,
        ) -> c_int,
    >,
    pub registerModel:
        Option<unsafe extern "C" fn(p: *const c_char) -> qhandle_t>,
    pub modelBounds: Option<
        unsafe extern "C" fn(model: qhandle_t, min: *mut vec_t, max: *mut vec_t),
    >,
    pub fillRect: Option<
        unsafe extern "C" fn(x: f32, y: f32, w: f32, h: f32, color: *const vec_t),
    >,
    pub drawRect: Option<
        unsafe extern "C" fn(x: f32, y: f32, w: f32, h: f32, size: f32, color: *const vec_t),
    >,
    pub drawSides:
        Option<unsafe extern "C" fn(x: f32, y: f32, w: f32, h: f32, size: f32)>,
    pub drawTopBottom:
        Option<unsafe extern "C" fn(x: f32, y: f32, w: f32, h: f32, size: f32)>,
    pub clearScene: Option<unsafe extern "C" fn()>,
    pub addRefEntityToScene: Option<unsafe extern "C" fn(re: *const refEntity_t)>,
    pub renderScene: Option<unsafe extern "C" fn(fd: *const refdef_t)>,
    pub registerFont: Option<
        unsafe extern "C" fn(
            pFontname: *const c_char,
            pointSize: c_int,
            font: *mut fontInfo_t,
        ),
    >,
    pub ownerDrawItem: Option<
        unsafe extern "C" fn(
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            text_x: f32,
            text_y: f32,
            ownerDraw: c_int,
            ownerDrawFlags: c_int,
            align: c_int,
            special: f32,
            scale: f32,
            color: *mut vec_t,
            shader: qhandle_t,
            textStyle: c_int,
        ),
    >,
    pub getValue: Option<unsafe extern "C" fn(ownerDraw: c_int) -> f32>,
    pub ownerDrawVisible:
        Option<unsafe extern "C" fn(flags: c_int) -> qboolean>,
    pub runScript: Option<unsafe extern "C" fn(p: *mut *mut c_char)>,
    pub getTeamColor: Option<unsafe extern "C" fn(color: *mut vec4_t)>,
    pub getCVarString: Option<
        unsafe extern "C" fn(
            cvar: *const c_char,
            buffer: *mut c_char,
            bufsize: c_int,
        ),
    >,
    pub getCVarValue:
        Option<unsafe extern "C" fn(cvar: *const c_char) -> f32>,
    pub setCVar: Option<
        unsafe extern "C" fn(cvar: *const c_char, value: *const c_char),
    >,
    pub drawTextWithCursor: Option<
        unsafe extern "C" fn(
            x: f32,
            y: f32,
            scale: f32,
            color: *mut vec_t,
            text: *const c_char,
            cursorPos: c_int,
            cursor: c_char,
            limit: c_int,
            style: c_int,
        ),
    >,
    pub setOverstrikeMode: Option<unsafe extern "C" fn(b: qboolean)>,
    pub getOverstrikeMode: Option<unsafe extern "C" fn() -> qboolean>,
    pub startLocalSound:
        Option<unsafe extern "C" fn(sfx: sfxHandle_t, channelNum: c_int)>,
    pub ownerDrawHandleKey: Option<
        unsafe extern "C" fn(
            ownerDraw: c_int,
            flags: c_int,
            special: *mut f32,
            key: c_int,
        ) -> qboolean,
    >,
    pub feederCount: Option<unsafe extern "C" fn(feederID: f32) -> c_int>,
    pub feederItemText: Option<
        unsafe extern "C" fn(
            feederID: f32,
            index: c_int,
            column: c_int,
            handle: *mut qhandle_t,
        ) -> *const c_char,
    >,
    pub feederItemImage: Option<
        unsafe extern "C" fn(feederID: f32, index: c_int) -> qhandle_t,
    >,
    pub feederSelection:
        Option<unsafe extern "C" fn(feederID: f32, index: c_int)>,
    pub keynumToStringBuf: Option<
        unsafe extern "C" fn(
            keynum: c_int,
            buf: *mut c_char,
            buflen: c_int,
        ),
    >,
    pub getBindingBuf: Option<
        unsafe extern "C" fn(
            keynum: c_int,
            buf: *mut c_char,
            buflen: c_int,
        ),
    >,
    pub setBinding: Option<
        unsafe extern "C" fn(keynum: c_int, binding: *const c_char),
    >,
    pub executeText: Option<
        unsafe extern "C" fn(exec_when: c_int, text: *const c_char),
    >,
    pub Error: Option<
        unsafe extern "C" fn(level: c_int, error: *const c_char, ...),
    >,
    pub Print: Option<unsafe extern "C" fn(msg: *const c_char, ...)>,
    pub Pause: Option<unsafe extern "C" fn(b: qboolean)>,
    pub ownerDrawWidth: Option<
        unsafe extern "C" fn(ownerDraw: c_int, scale: f32) -> c_int,
    >,
    pub registerSound: Option<
        unsafe extern "C" fn(name: *const c_char, compressed: qboolean) -> sfxHandle_t,
    >,
    pub startBackgroundTrack: Option<
        unsafe extern "C" fn(intro: *const c_char, loop_: *const c_char),
    >,
    pub stopBackgroundTrack: Option<unsafe extern "C" fn()>,
    pub playCinematic: Option<
        unsafe extern "C" fn(
            name: *const c_char,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
        ) -> c_int,
    >,
    pub stopCinematic: Option<unsafe extern "C" fn(handle: c_int)>,
    pub drawCinematic: Option<
        unsafe extern "C" fn(handle: c_int, x: f32, y: f32, w: f32, h: f32),
    >,
    pub runCinematicFrame: Option<unsafe extern "C" fn(handle: c_int)>,
    pub yscale: f32,
    pub xscale: f32,
    pub bias: f32,
    pub realTime: c_int,
    pub frameTime: c_int,
    pub cursorx: c_int,
    pub cursory: c_int,
    pub debug: qboolean,
    pub Assets: cachedAssets_t,
    pub glconfig: glconfig_t,
    pub whiteShader: qhandle_t,
    pub gradientImage: qhandle_t,
    pub cursor: qhandle_t,
    pub FPS: f32,
}

// ui_shared.c, compiled into the missionpack module as C (q3cgame-mp's
// build.rs) until it is ported
unsafe extern "C" {
    pub fn String_Alloc(p: *const c_char) -> *const c_char;
    pub fn String_Init();
    pub fn String_Report();
    pub fn Init_Display(dc: *mut displayContextDef_t);
    pub fn Menu_Init(menu: *mut menuDef_t);
    pub fn Item_Init(item: *mut itemDef_t);
    pub fn Menu_PostParse(menu: *mut menuDef_t);
    pub fn Menu_GetFocused() -> *mut menuDef_t;
    pub fn Menu_HandleKey(menu: *mut menuDef_t, key: c_int, down: qboolean);
    pub fn Menu_HandleMouseMove(menu: *mut menuDef_t, x: f32, y: f32);
    pub fn Menu_ScrollFeeder(menu: *mut menuDef_t, feeder: c_int, down: qboolean);
    pub fn Float_Parse(p: *mut *mut c_char, f: *mut f32) -> qboolean;
    pub fn Color_Parse(p: *mut *mut c_char, c: *mut vec4_t) -> qboolean;
    pub fn Int_Parse(p: *mut *mut c_char, i: *mut c_int) -> qboolean;
    pub fn Rect_Parse(p: *mut *mut c_char, r: *mut rectDef_t) -> qboolean;
    pub fn String_Parse(
        p: *mut *mut c_char,
        out: *mut *const c_char,
    ) -> qboolean;
    pub fn PC_Float_Parse(handle: c_int, f: *mut f32) -> qboolean;
    pub fn PC_Color_Parse(handle: c_int, c: *mut vec4_t) -> qboolean;
    pub fn PC_Int_Parse(handle: c_int, i: *mut c_int) -> qboolean;
    pub fn PC_Rect_Parse(handle: c_int, r: *mut rectDef_t) -> qboolean;
    pub fn PC_String_Parse(
        handle: c_int,
        out: *mut *const c_char,
    ) -> qboolean;
    pub fn PC_Script_Parse(
        handle: c_int,
        out: *mut *const c_char,
    ) -> qboolean;
    pub fn Menu_Count() -> c_int;
    pub fn Menu_New(handle: c_int);
    pub fn Menu_PaintAll();
    pub fn Menus_ActivateByName(p: *const c_char) -> *mut menuDef_t;
    pub fn Menu_Reset();
    pub fn Menus_AnyFullScreenVisible() -> qboolean;
    pub fn Menus_Activate(menu: *mut menuDef_t);
    pub fn Display_GetContext() -> *mut displayContextDef_t;
    pub fn Display_CaptureItem(x: c_int, y: c_int) -> *mut c_void;
    pub fn Display_MouseMove(
        p: *mut c_void,
        x: c_int,
        y: c_int,
    ) -> qboolean;
    pub fn Display_CursorType(x: c_int, y: c_int) -> c_int;
    pub fn Display_KeyBindPending() -> qboolean;
    pub fn Menus_OpenByName(p: *const c_char);
    pub fn Menus_FindByName(p: *const c_char) -> *mut menuDef_t;
    pub fn Menus_ShowByName(p: *const c_char);
    pub fn Menus_CloseByName(p: *const c_char);
    pub fn Display_HandleKey(
        key: c_int,
        down: qboolean,
        x: c_int,
        y: c_int,
    );
    pub fn LerpColor(a: *mut vec_t, b: *mut vec_t, c: *mut vec_t, t: f32);
    pub fn Menus_CloseAll();
    pub fn Menu_Paint(menu: *mut menuDef_t, forcePaint: qboolean);
    pub fn Menu_SetFeederSelection(
        menu: *mut menuDef_t,
        feeder: c_int,
        index: c_int,
        name: *const c_char,
    );
    pub fn Display_CacheAll();
    pub fn UI_Alloc(size: c_int) -> *mut c_void;
    pub fn UI_InitMemory();
    pub fn UI_OutOfMemory() -> qboolean;
    pub fn Controls_GetConfig();
    pub fn Controls_SetConfig(restart: qboolean);
    pub fn Controls_SetDefaults();
}
