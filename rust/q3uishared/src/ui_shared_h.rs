//! ui_shared.h: generated from code/ui/ui_shared.h with bindgen 0.73 (once, then
//! kept here as source), the pointers since made safe: strings are `PStr`s
//! into ui_shared's string pool, a menu's items are its own `Vec`, an
//! item's type data an enum, and the display context's callbacks the
//! `UiHost` trait. Used by q3cgame (both) and q3ui-mp. C enums are `c_int`
//! constants. ui_shared.c's functions and globals are the port in
//! ui_shared.rs (missionpack only).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.
#![allow(dead_code)]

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
pub const SCROLLBAR_SIZE: f32 = 16.0;
pub const SLIDER_WIDTH: f32 = 96.0;
pub const SLIDER_HEIGHT: f32 = 16.0;
pub const SLIDER_THUMB_WIDTH: f32 = 12.0;
pub const SLIDER_THUMB_HEIGHT: f32 = 20.0;
pub const MAX_LB_COLUMNS: i32 = 16;
pub const MAX_MULTI_CVARS: i32 = 32;
pub const CVAR_ENABLE: i32 = 1;
pub const CVAR_DISABLE: i32 = 2;
pub const CVAR_SHOW: i32 = 4;
pub const CVAR_HIDE: i32 = 8;
/// A string in ui_shared's string pool (String_Alloc's result, the C's
/// `const char *` into strPool): its offset there. `PStr::EMPTY` is
/// String_Alloc's static "" (not in the pool). `UiShared::str` reads it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PStr(pub u32);

impl PStr {
    /// String_Alloc("")'s result, the C's static ""
    pub const EMPTY: PStr = PStr(u32::MAX);
}

/// An item a menu lists (the C's `itemDef_t *`): its menu's number in
/// `UiShared::Menus` and its slot in that menu's `items`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct ItemRef {
    pub menu: u16,
    pub slot: u16,
}

/// A menu (the C's `menuDef_t *`): its number in `UiShared::Menus`.
pub type MenuRef = usize;

/// The owner of a `windowDef_t` (the C's `windowDef_t *`, always the
/// window of a menu or of an item).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum WinRef {
    Menu(MenuRef),
    Item(ItemRef),
}

#[derive(Copy, Clone, Default)]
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
#[derive(Copy, Clone, Default)]
pub struct windowDef_t {
    /// client coord rectangle
    pub rect: Rectangle,
    /// screen coord rectangle
    pub rectClient: Rectangle,
    pub name: Option<PStr>,
    /// if it belongs to a group
    pub group: Option<PStr>,
    /// cinematic name
    pub cinematicName: Option<PStr>,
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
#[derive(Copy, Clone, Default)]
pub struct colorRangeDef_t {
    pub color: vec4_t,
    pub low: f32,
    pub high: f32,
}
#[derive(Copy, Clone, Default)]
pub struct columnInfo_s {
    pub pos: c_int,
    pub width: c_int,
    pub maxChars: c_int,
}
pub type columnInfo_t = columnInfo_s;
#[derive(Copy, Clone, Default)]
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
    pub doubleClick: Option<PStr>,
    pub notselectable: qboolean,
}
pub type listBoxDef_t = listBoxDef_s;
#[derive(Copy, Clone, Default)]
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
#[derive(Copy, Clone, Default)]
pub struct multiDef_s {
    pub cvarList: [Option<PStr>; 32usize],
    pub cvarStr: [Option<PStr>; 32usize],
    pub cvarValue: [f32; 32usize],
    pub count: c_int,
    pub strDef: qboolean,
}
pub type multiDef_t = multiDef_s;
#[derive(Copy, Clone, Default)]
pub struct modelDef_s {
    pub angle: c_int,
    pub origin: vec3_t,
    pub fov_x: f32,
    pub fov_y: f32,
    pub rotationSpeed: c_int,
}
pub type modelDef_t = modelDef_s;
/// An item's type specific data (the C's `void *typeData`, allocated by
/// Item_ValidateTypeData for the item's type). The C reads and writes it as
/// whichever struct the parser or painter expects; here a mismatch is
/// handled where it happens (as the C's NULL typeData is, the nearest).
#[derive(Copy, Clone, Default)]
pub enum TypeData {
    #[default]
    None,
    /// ITEM_TYPE_LISTBOX
    ListBox(listBoxDef_t),
    /// ITEM_TYPE_EDITFIELD, NUMERICFIELD, YESNO, BIND, SLIDER, TEXT
    EditField(editFieldDef_t),
    /// ITEM_TYPE_MULTI
    Multi(multiDef_t),
    /// ITEM_TYPE_MODEL
    Model(modelDef_t),
}
#[derive(Copy, Clone, Default)]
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
    pub text: Option<PStr>,
    /// menu owner: its number in ui_shared's Menus
    pub parent: Idx,
    /// handle to asset
    pub asset: qhandle_t,
    /// mouse enter script
    pub mouseEnterText: Option<PStr>,
    /// mouse exit script
    pub mouseExitText: Option<PStr>,
    /// mouse enter script
    pub mouseEnter: Option<PStr>,
    /// mouse exit script
    pub mouseExit: Option<PStr>,
    /// select script
    pub action: Option<PStr>,
    /// select script
    pub onFocus: Option<PStr>,
    /// select script
    pub leaveFocus: Option<PStr>,
    /// associated cvar
    pub cvar: Option<PStr>,
    /// associated cvar for enable actions
    pub cvarTest: Option<PStr>,
    /// enable, disable, show, or hide based on value, this can contain a list
    pub enableCvar: Option<PStr>,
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
    pub typeData: TypeData,
}
pub type itemDef_t = itemDef_s;
#[derive(Clone, Default)]
pub struct menuDef_t {
    pub window: Window,
    /// font
    pub font: Option<PStr>,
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
    pub onOpen: Option<PStr>,
    /// run when the menu is closed
    pub onClose: Option<PStr>,
    /// run when the menu is closed
    pub onESC: Option<PStr>,
    /// background loop sound for menu
    pub soundName: Option<PStr>,
    /// focus color for items
    pub focusColor: vec4_t,
    /// focus color for items
    pub disableColor: vec4_t,
    /// items this menu contains (the C's `itemDef_t *items[MAX_MENUITEMS]`,
    /// each allocated from the memory pool): `itemCount` of them, at most
    /// MAX_MENUITEMS
    pub items: Vec<itemDef_t>,
}
#[derive(Copy, Clone, Default)]
pub struct cachedAssets_t {
    pub fontStr: Option<PStr>,
    pub cursorStr: Option<PStr>,
    pub gradientStr: Option<PStr>,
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

/// displayContextDef_t's data: what the host sets (scale, time, cursor,
/// assets) and ui_shared reads. Kept in `UiShared::DC`; the C's function
/// pointers are the `UiHost` methods.
#[derive(Copy, Clone, Default)]
pub struct displayContextDef_t {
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

/// The module that runs ui_shared (the ui's UiState, the cgame's CgState):
/// it owns the `UiShared` state, and its methods are the C's
/// displayContextDef_t callbacks (same names) and the trap_* calls
/// ui_shared.c makes. ui_shared's functions take it as `dc: &mut dyn UiHost`
/// and borrow the state through `dc.sh()` afresh around each callback, so
/// a callback may re-enter ui_shared with `self` (runScript opening a menu).
/// A callback the C host leaves NULL is a method that does nothing (returns
/// 0); `has_getBindingBuf` says whether getBindingBuf is one (the cgame's).
pub trait UiHost {
    /// the module's ui_shared state (the C's statics and *DC's data)
    fn sh(&mut self) -> &mut crate::ui_shared::UiShared;

    fn registerShaderNoMip(&mut self, p: &CStr) -> qhandle_t;
    fn setColor(&mut self, v: Option<&vec4_t>);
    fn drawHandlePic(&mut self, x: f32, y: f32, w: f32, h: f32, asset: qhandle_t);
    fn drawStretchPic(&mut self, x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t);
    fn drawText(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        adjust: f32,
        limit: c_int,
        style: c_int,
    );
    fn textWidth(&mut self, text: &CStr, scale: f32, limit: c_int) -> c_int;
    fn textHeight(&mut self, text: &CStr, scale: f32, limit: c_int) -> c_int;
    fn registerModel(&mut self, p: &CStr) -> qhandle_t;
    fn modelBounds(&mut self, model: qhandle_t, min: &mut vec3_t, max: &mut vec3_t);
    fn fillRect(&mut self, x: f32, y: f32, w: f32, h: f32, color: &vec4_t);
    fn drawRect(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32, color: &vec4_t);
    fn drawSides(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32);
    fn drawTopBottom(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32);
    fn clearScene(&mut self);
    fn addRefEntityToScene(&mut self, re: &refEntity_t);
    fn renderScene(&mut self, fd: &refdef_t);
    fn registerFont(&mut self, pFontname: &CStr, pointSize: c_int, font: &mut fontInfo_t);
    fn ownerDrawItem(
        &mut self,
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
        color: &vec4_t,
        shader: qhandle_t,
        textStyle: c_int,
    );
    fn getValue(&mut self, ownerDraw: c_int) -> f32;
    fn ownerDrawVisible(&mut self, flags: c_int) -> qboolean;
    /// a menu script's command the shared code does not know (the cursor
    /// is just after the command's name)
    fn runScript(&mut self, p: &mut Option<&[c_char]>);
    fn getTeamColor(&mut self, color: &mut vec4_t);
    fn getCVarString(&mut self, cvar: &CStr, buffer: &mut [c_char]);
    fn getCVarValue(&mut self, cvar: &CStr) -> f32;
    fn setCVar(&mut self, cvar: &CStr, value: &CStr);
    fn drawTextWithCursor(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        cursorPos: c_int,
        cursor: c_char,
        limit: c_int,
        style: c_int,
    );
    fn setOverstrikeMode(&mut self, b: qboolean);
    fn getOverstrikeMode(&mut self) -> qboolean;
    fn startLocalSound(&mut self, sfx: sfxHandle_t, channelNum: c_int);
    fn ownerDrawHandleKey(&mut self, ownerDraw: c_int, flags: c_int, special: &mut f32, key: c_int) -> qboolean;
    fn feederCount(&mut self, feederID: f32) -> c_int;
    /// the text (the C's pointer into the host's buffers, copied)
    fn feederItemText(&mut self, feederID: f32, index: c_int, column: c_int, handle: &mut qhandle_t) -> CString;
    fn feederItemImage(&mut self, feederID: f32, index: c_int) -> qhandle_t;
    fn feederSelection(&mut self, feederID: f32, index: c_int);
    fn keynumToStringBuf(&mut self, keynum: c_int, buf: &mut [c_char]);
    /// whether getBindingBuf is set (the C's `DC->getBindingBuf != NULL`)
    fn has_getBindingBuf(&self) -> bool {
        true
    }
    fn getBindingBuf(&mut self, keynum: c_int, buf: &mut [c_char]);
    fn setBinding(&mut self, keynum: c_int, binding: &CStr);
    fn executeText(&mut self, exec_when: c_int, text: &CStr);
    // the C's `void (*Error)(int level, const char *error, ...)` and
    // `void (*Print)(const char *msg, ...)` (Com_Error and Com_Printf),
    // here with the message formatted
    fn Error(&mut self, level: c_int, error: &CStr) -> !;
    fn Print(&mut self, msg: &CStr);
    fn Pause(&mut self, b: qboolean);
    fn ownerDrawWidth(&mut self, ownerDraw: c_int, scale: f32) -> c_int;
    fn registerSound(&mut self, name: &CStr, compressed: qboolean) -> sfxHandle_t;
    fn startBackgroundTrack(&mut self, intro: &CStr, loop_: &CStr);
    fn stopBackgroundTrack(&mut self);
    fn playCinematic(&mut self, name: &CStr, x: f32, y: f32, w: f32, h: f32) -> c_int;
    fn stopCinematic(&mut self, handle: c_int);
    fn drawCinematic(&mut self, handle: c_int, x: f32, y: f32, w: f32, h: f32);
    fn runCinematicFrame(&mut self, handle: c_int);

    // the traps ui_shared.c calls
    fn trap_PC_ReadToken(&mut self, handle: c_int, pc_token: &mut pc_token_t) -> c_int;
    fn trap_PC_SourceFileAndLine(&mut self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> c_int;
}
