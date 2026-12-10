//! ui_atoms.c: user interface building blocks and support functions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// The module's state: ui_atoms.c's `uis` and every other C global that
/// outlives a menu (the menus' own are in their states, on the stack).
pub struct Ui {
    pub uis: uiStatic_t,
    /// after a frame, so caching won't disrupt the sound
    pub entersound: qboolean,
    /// ui_qmenu.c's sounds and shaders
    pub qm: QMenu,
    /// ui_main.c's cvars
    pub cv: UiCvars,
    /// ui_gameinfo.c's arena and bot infos
    pub gi: GameInfo,
    /// ui_connect.c's
    pub connect: ConnectState,
    /// ui_players.c's
    pub players: PlayersAnim,
    /// ui_splevel.c's tiers and selection
    pub sp: SpLevel,
    /// ui_servers2.c's server lists and filters
    pub servers: Servers,
    /// the menu stack (uis.stack, uis.menusp; uis.activemenu is the top)
    pub menus: Vec<Menu>,
    /// the menus that left the stack during this call into the module
    pub popped: Vec<Menu>,
}

impl Ui {
    pub const fn new() -> Ui {
        Ui {
            uis: unsafe { std::mem::zeroed() },
            entersound: qfalse,
            qm: QMenu::new(),
            cv: UiCvars::new(),
            gi: GameInfo::new(),
            connect: ConnectState::new(),
            players: PlayersAnim::new(),
            sp: SpLevel::new(),
            servers: Servers::new(),
            menus: Vec::new(),
            popped: Vec::new(),
        }
    }
}

/// The module's state; vmMain is its one entry point.
pub static UI: Global<Ui> = Global::new(Ui::new());

// these are here so the functions in q_shared.c can link
// (#ifndef UI_HARD_LINKED): q_shared.h's Com_Error and Com_Printf, which
// the module defines for q3bg's bg_misc.c (C variadics), the module's own:
// the calls are lib.rs's com_error! and com_printf!, which format at the
// call site into these functions' buffers

/// Com_Error (com_error!, the module's): does not return (trap_Error
/// leaves vmMain)
pub unsafe fn Com_Error_fmt(_level: c_int, f: Fmt) -> ! {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    trap_Error(cstr_ptr(va!(c!("%s"), text.as_ptr())));
    std::process::abort()
}

/// Com_Printf (com_printf!, the module's)
pub unsafe fn Com_Printf_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    trap_Print(cstr_ptr(va!(c!("%s"), text.as_ptr())));
}

/*
=================
UI_ClampCvar
=================
*/
pub fn UI_ClampCvar(min: f32, max: f32, value: f32) -> f32 {
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/// `menus! { Variant(state type), ... }`: Menu, a menu on the stack owning
/// its state, and MenuState for each type (MainMenus, the state of two
/// menus, by hand)
macro_rules! menus {
    ($($v:ident($t:ty)),* $(,)?) => {
        /// A menu on the stack, owning its state (the C's file static)
        pub enum Menu {
            /// ui_menu.c's main menu and its error message screen: one state
            Main(Box<MainMenus>),
            ErrorMessage(Box<MainMenus>),
            $($v(Box<$t>),)*
        }

        impl Menu {
            /// The menu's framework (the pointer the C stacked)
            pub fn frame(&mut self) -> *mut menuframework_s {
                match self {
                    Menu::Main(s) => &mut s.main.menu,
                    Menu::ErrorMessage(s) => &mut s.error.menu,
                    $(Menu::$v(s) => &mut s.menu,)*
                }
            }

            /// Whether both are the same menu (the C compared the pointers)
            fn same(&self, o: &Menu) -> bool {
                std::mem::discriminant(self) == std::mem::discriminant(o)
            }
        }

        $(
            impl MenuState for $t {
                fn find(m: &mut Menu) -> Option<*mut Self> {
                    match m {
                        Menu::$v(s) => Some(&mut **s),
                        _ => None,
                    }
                }
            }

            impl From<Box<$t>> for Menu {
                fn from(s: Box<$t>) -> Menu {
                    Menu::$v(s)
                }
            }
        )*
    };
}

menus! {
    AddBots(addBotsMenuInfo_t),
    CdKey(cdkeyMenuInfo_t),
    Cinematics(cinematicsMenuInfo_t),
    Confirm(confirmMenu_t),
    Controls(controls_t),
    Credits(creditsmenu_t),
    Demos(demos_t),
    DisplayOptions(displayOptionsInfo_t),
    InGame(ingamemenu_t),
    Mods(mods_t),
    NetworkOptions(networkOptionsInfo_t),
    PlayerModel(playermodel_t),
    PlayerSettings(playersettings_t),
    Preferences(preferences_t),
    RemoveBots(removeBotsMenuInfo_t),
    ServerInfo(serverinfo_t),
    ArenaServers(arenaservers_t),
    Setup(setupMenuInfo_t),
    SoundOptions(soundOptionsInfo_t),
    SpecifyServer(specifyserver_t),
    SpLevel(levelMenuInfo_t),
    SpPostgame(postgameMenuInfo_t),
    SpSkill(skillMenuInfo_t),
    StartServer(startserver_t),
    ServerOptions(serveroptions_t),
    BotSelect(botSelectInfo_t),
    TeamMain(teammain_t),
    TeamOrders(teamOrdersMenuInfo_t),
    DriverInfo(driverinfo_t),
    GraphicsOptions(graphicsoptions_t),
}

impl MenuState for MainMenus {
    fn find(m: &mut Menu) -> Option<*mut Self> {
        match m {
            Menu::Main(s) | Menu::ErrorMessage(s) => Some(&mut **s),
            _ => None,
        }
    }
}

/// A menu's state, as one variant (or more) of Menu holds it
pub trait MenuState {
    fn find(m: &mut Menu) -> Option<*mut Self>;
}

impl Ui {
    /// The state of the topmost menu of type T on the stack (or popped
    /// during this call into the module: the C's static outlived it).
    /// Every caller is a menu's callback or a function the C calls with
    /// its menu up.
    pub fn menu<T: MenuState>(&mut self) -> *mut T {
        match self.find_menu::<T>() {
            Some(s) => s,
            None => panic!("UI: no {} menu on the stack", std::any::type_name::<T>()),
        }
    }

    /// The state of the topmost menu of type T, if one is on the stack
    /// (or was popped during this call)
    pub fn find_menu<T: MenuState>(&mut self) -> Option<*mut T> {
        self.menus.iter_mut().rev().chain(self.popped.iter_mut().rev()).find_map(T::find)
    }

    /// uis.activemenu: the top of the stack, or null
    pub fn activemenu(&mut self) -> *mut menuframework_s {
        match self.menus.last_mut() {
            Some(m) => m.frame(),
            None => null_mut(),
        }
    }

    /// `uis.menusp = 0`: the menus leave the stack (their states live until
    /// the call into the module returns, as the C's statics did)
    pub fn clear_menus(&mut self) {
        let m = std::mem::take(&mut self.menus);
        self.popped.extend(m);
    }

    /// The call into the module is over: the popped menus' states go.
    pub fn end_call(&mut self) {
        self.popped.clear();
    }
}

/*
=================
UI_PushMenu
=================
*/
pub unsafe fn UI_PushMenu(ui: &mut Ui, mut m: Menu) {
    let mut item: *mut menucommon_s;

    // avoid stacking menus invoked by hotkeys
    if let Some(i) = ui.menus.iter().position(|o| o.same(&m)) {
        let above = ui.menus.split_off(i);
        ui.popped.extend(above);
    } else if ui.menus.len() >= MAX_MENUDEPTH as usize {
        trap_Error(c"UI_PushMenu: menu stack overflow");
    }

    let menu = m.frame();
    ui.menus.push(m);

    // default cursor position
    (*menu).cursor = 0;
    (*menu).cursor_prev = 0;

    ui.entersound = qtrue;

    trap_Key_SetCatcher(KEYCATCH_UI);

    // force first available item to have focus
    let mut i = 0;
    while i < (*menu).nitems {
        item = (*menu).items[i as usize] as *mut menucommon_s;
        if (*item).flags & (QMF_GRAYED | QMF_MOUSEONLY | QMF_INACTIVE) == 0 {
            (*menu).cursor_prev = -1;
            Menu_SetCursor(ui, menu, i);
            break;
        }
        i += 1;
    }

    ui.uis.firstdraw = qtrue;
}

/*
=================
UI_PopMenu
=================
*/
pub fn UI_PopMenu(ui: &mut Ui) {
    trap_S_StartLocalSound(ui.qm.menu_out_sound, CHAN_LOCAL_SOUND as c_int);

    match ui.menus.pop() {
        Some(m) => ui.popped.push(m),
        None => trap_Error(c"UI_PopMenu: menu stack underflow"),
    }

    if !ui.menus.is_empty() {
        ui.uis.firstdraw = qtrue;
    } else {
        UI_ForceMenuOff(ui);
    }
}

pub fn UI_ForceMenuOff(ui: &mut Ui) {
    ui.clear_menus();

    trap_Key_SetCatcher(trap_Key_GetCatcher() & !KEYCATCH_UI);
    trap_Key_ClearStates();
    trap_Cvar_Set(c"cl_paused", c"0");
}

/*
=================
UI_LerpColor
=================
*/
pub unsafe fn UI_LerpColor(a: *mut vec_t, b: *mut vec_t, c: *mut vec_t, t: f32) {
    // lerp and clamp each component
    for i in 0..4 {
        *c.add(i) = *a.add(i) + t * (*b.add(i) - *a.add(i));
        if *c.add(i) < 0.0 {
            *c.add(i) = 0.0;
        } else if *c.add(i) > 1.0 {
            *c.add(i) = 1.0;
        }
    }
}

/*
=================
UI_DrawProportionalString2
=================
*/
#[rustfmt::skip]
static propMap: [[c_int; 3]; 128] = [
[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],

[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],
[0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1], [0, 0, -1],

[0, 0, PROP_SPACE_WIDTH],		// SPACE
[11, 122, 7],	// !
[154, 181, 14],	// "
[55, 122, 17],	// #
[79, 122, 18],	// $
[101, 122, 23],	// %
[153, 122, 18],	// &
[9, 93, 7],		// '
[207, 122, 8],	// (
[230, 122, 9],	// )
[177, 122, 18],	// *
[30, 152, 18],	// +
[85, 181, 7],	// ,
[34, 93, 11],	// -
[110, 181, 6],	// .
[130, 152, 14],	// /

[22, 64, 17],	// 0
[41, 64, 12],	// 1
[58, 64, 17],	// 2
[78, 64, 18],	// 3
[98, 64, 19],	// 4
[120, 64, 18],	// 5
[141, 64, 18],	// 6
[204, 64, 16],	// 7
[162, 64, 17],	// 8
[182, 64, 18],	// 9
[59, 181, 7],	// :
[35,181, 7],	// ;
[203, 152, 14],	// <
[56, 93, 14],	// =
[228, 152, 14],	// >
[177, 181, 18],	// ?

[28, 122, 22],	// @
[5, 4, 18],		// A
[27, 4, 18],	// B
[48, 4, 18],	// C
[69, 4, 17],	// D
[90, 4, 13],	// E
[106, 4, 13],	// F
[121, 4, 18],	// G
[143, 4, 17],	// H
[164, 4, 8],	// I
[175, 4, 16],	// J
[195, 4, 18],	// K
[216, 4, 12],	// L
[230, 4, 23],	// M
[6, 34, 18],	// N
[27, 34, 18],	// O

[48, 34, 18],	// P
[68, 34, 18],	// Q
[90, 34, 17],	// R
[110, 34, 18],	// S
[130, 34, 14],	// T
[146, 34, 18],	// U
[166, 34, 19],	// V
[185, 34, 29],	// W
[215, 34, 18],	// X
[234, 34, 18],	// Y
[5, 64, 14],	// Z
[60, 152, 7],	// [
[106, 151, 13],	// '\'
[83, 152, 7],	// ]
[128, 122, 17],	// ^
[4, 152, 21],	// _

[134, 181, 5],	// '
[5, 4, 18],		// A
[27, 4, 18],	// B
[48, 4, 18],	// C
[69, 4, 17],	// D
[90, 4, 13],	// E
[106, 4, 13],	// F
[121, 4, 18],	// G
[143, 4, 17],	// H
[164, 4, 8],	// I
[175, 4, 16],	// J
[195, 4, 18],	// K
[216, 4, 12],	// L
[230, 4, 23],	// M
[6, 34, 18],	// N
[27, 34, 18],	// O

[48, 34, 18],	// P
[68, 34, 18],	// Q
[90, 34, 17],	// R
[110, 34, 18],	// S
[130, 34, 14],	// T
[146, 34, 18],	// U
[166, 34, 19],	// V
[185, 34, 29],	// W
[215, 34, 18],	// X
[234, 34, 18],	// Y
[5, 64, 14],	// Z
[153, 152, 13],	// {
[11, 181, 5],	// |
[180, 152, 13],	// }
[79, 93, 17],	// ~
[0, 0, -1]		// DEL
];

#[rustfmt::skip]
static propMapB: [[c_int; 3]; 26] = [
[11, 12, 33],
[49, 12, 31],
[85, 12, 31],
[120, 12, 30],
[156, 12, 21],
[183, 12, 21],
[207, 12, 32],

[13, 55, 30],
[49, 55, 13],
[66, 55, 29],
[101, 55, 31],
[135, 55, 21],
[158, 55, 40],
[204, 55, 32],

[12, 97, 31],
[48, 97, 31],
[82, 97, 30],
[118, 97, 30],
[153, 97, 30],
[185, 97, 25],
[213, 97, 30],

[11, 139, 32],
[42, 139, 51],
[93, 139, 32],
[126, 139, 31],
[158, 139, 25],
];

const PROPB_GAP_WIDTH: c_int = 4;
const PROPB_SPACE_WIDTH: c_int = 12;
const PROPB_HEIGHT: c_int = 36;

// bk001205 - code below duplicated in cgame/cg_drawtools.c
// bk001205 - FIXME: does this belong in ui_shared.c?
/*
=================
UI_DrawBannerString
=================
*/
unsafe fn UI_DrawBannerString2(ui: &mut Ui, x: c_int, y: c_int, str_: *const c_char, color: *mut vec_t) {
    let mut s: *const c_char;
    let mut ch: c_uchar; // bk001204 - unsigned
    let mut ax: f32;
    let ay: f32;
    let mut aw: f32;
    let mut ah: f32;
    let mut frow: f32;
    let mut fcol: f32;
    let mut fwidth: f32;
    let mut fheight: f32;

    // draw the colored text
    trap_R_SetColor(v4(color));

    ax = x as f32 * ui.uis.scale + ui.uis.bias;
    ay = y as f32 * ui.uis.scale;

    s = str_;
    while *s != 0 {
        ch = (*s as c_int & 127) as c_uchar;
        if ch == b' ' {
            ax += (PROPB_SPACE_WIDTH as f32 + PROPB_GAP_WIDTH as f32) * ui.uis.scale;
        } else if ch >= b'A' && ch <= b'Z' {
            ch -= b'A';
            fcol = propMapB[ch as usize][0] as f32 / 256.0f32;
            frow = propMapB[ch as usize][1] as f32 / 256.0f32;
            fwidth = propMapB[ch as usize][2] as f32 / 256.0f32;
            fheight = PROPB_HEIGHT as f32 / 256.0f32;
            aw = propMapB[ch as usize][2] as f32 * ui.uis.scale;
            ah = PROPB_HEIGHT as f32 * ui.uis.scale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, ui.uis.charsetPropB);
            ax += aw + PROPB_GAP_WIDTH as f32 * ui.uis.scale;
        }
        s = s.add(1);
    }

    trap_R_SetColor(None);
}

pub unsafe fn UI_DrawBannerString(
    ui: &mut Ui,
    mut x: c_int,
    y: c_int,
    str_: *const c_char,
    style: c_int,
    color: *mut vec_t,
) {
    let mut s: *const c_char;
    let mut ch: c_int;
    let mut width: c_int;
    let mut drawcolor: vec4_t = [0.0; 4];

    // find the width of the drawn text
    s = str_;
    width = 0;
    while *s != 0 {
        ch = *s as c_int;
        if ch == b' ' as c_int {
            width += PROPB_SPACE_WIDTH;
        } else if ch >= b'A' as c_int && ch <= b'Z' as c_int {
            width += propMapB[(ch - b'A' as c_int) as usize][2] + PROPB_GAP_WIDTH;
        }
        s = s.add(1);
    }
    width -= PROPB_GAP_WIDTH;

    match style & UI_FORMATMASK {
        UI_CENTER => x -= width / 2,

        UI_RIGHT => x -= width,

        _ => {}
    }

    if style & UI_DROPSHADOW != 0 {
        drawcolor[0] = 0.0;
        drawcolor[1] = 0.0;
        drawcolor[2] = 0.0;
        drawcolor[3] = *color.add(3);
        UI_DrawBannerString2(ui, x + 2, y + 2, str_, drawcolor.as_mut_ptr());
    }

    UI_DrawBannerString2(ui, x, y, str_, color);
}

pub unsafe fn UI_ProportionalStringWidth(str_: *const c_char) -> c_int {
    let mut s: *const c_char;
    let mut ch: c_int;
    let mut charWidth: c_int;
    let mut width: c_int;

    s = str_;
    width = 0;
    while *s != 0 {
        ch = *s as c_int & 127;
        charWidth = propMap[ch as usize][2];
        if charWidth != -1 {
            width += charWidth;
            width += PROP_GAP_WIDTH;
        }
        s = s.add(1);
    }

    width -= PROP_GAP_WIDTH;
    width
}

unsafe fn UI_DrawProportionalString2(
    ui: &mut Ui,
    x: c_int,
    y: c_int,
    str_: *const c_char,
    color: *mut vec_t,
    sizeScale: f32,
    charset: qhandle_t,
) {
    let mut s: *const c_char;
    let mut ch: c_uchar; // bk001204 - unsigned
    let mut ax: f32;
    let ay: f32;
    let mut aw: f32 = 0.0; // bk001204 - init
    let mut ah: f32;
    let mut frow: f32;
    let mut fcol: f32;
    let mut fwidth: f32;
    let mut fheight: f32;

    // draw the colored text
    trap_R_SetColor(v4(color));

    ax = x as f32 * ui.uis.scale + ui.uis.bias;
    ay = y as f32 * ui.uis.scale;

    s = str_;
    while *s != 0 {
        ch = (*s as c_int & 127) as c_uchar;
        if ch == b' ' {
            aw = PROP_SPACE_WIDTH as f32 * ui.uis.scale * sizeScale;
        } else if propMap[ch as usize][2] != -1 {
            fcol = propMap[ch as usize][0] as f32 / 256.0f32;
            frow = propMap[ch as usize][1] as f32 / 256.0f32;
            fwidth = propMap[ch as usize][2] as f32 / 256.0f32;
            fheight = PROP_HEIGHT as f32 / 256.0f32;
            aw = propMap[ch as usize][2] as f32 * ui.uis.scale * sizeScale;
            ah = PROP_HEIGHT as f32 * ui.uis.scale * sizeScale;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + fwidth, frow + fheight, charset);
        }

        ax += aw + PROP_GAP_WIDTH as f32 * ui.uis.scale * sizeScale;
        s = s.add(1);
    }

    trap_R_SetColor(None);
}

/*
=================
UI_ProportionalSizeScale
=================
*/
pub fn UI_ProportionalSizeScale(style: c_int) -> f32 {
    if style & UI_SMALLFONT != 0 {
        return PROP_SMALL_SIZE_SCALE as f32;
    }

    1.00
}

/*
=================
UI_DrawProportionalString
=================
*/
pub unsafe fn UI_DrawProportionalString(
    ui: &mut Ui,
    mut x: c_int,
    y: c_int,
    str_: *const c_char,
    style: c_int,
    color: *mut vec_t,
) {
    let mut drawcolor: vec4_t = [0.0; 4];
    let width: c_int;
    let sizeScale: f32;

    sizeScale = UI_ProportionalSizeScale(style);

    match style & UI_FORMATMASK {
        UI_CENTER => {
            width = c_ftoi(UI_ProportionalStringWidth(str_) as f32 * sizeScale);
            x -= width / 2;
        }

        UI_RIGHT => {
            width = c_ftoi(UI_ProportionalStringWidth(str_) as f32 * sizeScale);
            x -= width;
        }

        _ => {}
    }

    if style & UI_DROPSHADOW != 0 {
        drawcolor[0] = 0.0;
        drawcolor[1] = 0.0;
        drawcolor[2] = 0.0;
        drawcolor[3] = *color.add(3);
        UI_DrawProportionalString2(ui, x + 2, y + 2, str_, drawcolor.as_mut_ptr(), sizeScale, ui.uis.charsetProp);
    }

    if style & UI_INVERSE != 0 {
        drawcolor[0] = (*color.add(0) as f64 * 0.7) as f32;
        drawcolor[1] = (*color.add(1) as f64 * 0.7) as f32;
        drawcolor[2] = (*color.add(2) as f64 * 0.7) as f32;
        drawcolor[3] = *color.add(3);
        UI_DrawProportionalString2(ui, x, y, str_, drawcolor.as_mut_ptr(), sizeScale, ui.uis.charsetProp);
        return;
    }

    if style & UI_PULSE != 0 {
        drawcolor[0] = (*color.add(0) as f64 * 0.7) as f32;
        drawcolor[1] = (*color.add(1) as f64 * 0.7) as f32;
        drawcolor[2] = (*color.add(2) as f64 * 0.7) as f32;
        drawcolor[3] = *color.add(3);
        UI_DrawProportionalString2(ui, x, y, str_, color, sizeScale, ui.uis.charsetProp);

        drawcolor[0] = *color.add(0);
        drawcolor[1] = *color.add(1);
        drawcolor[2] = *color.add(2);
        drawcolor[3] = (0.5 + 0.5 * ((ui.uis.realtime / PULSE_DIVISOR) as f64).sin()) as f32;
        UI_DrawProportionalString2(ui, x, y, str_, drawcolor.as_mut_ptr(), sizeScale, ui.uis.charsetPropGlow);
        return;
    }

    UI_DrawProportionalString2(ui, x, y, str_, color, sizeScale, ui.uis.charsetProp);
}

/*
=================
UI_DrawProportionalString_Wrapped
=================
*/
pub unsafe fn UI_DrawProportionalString_AutoWrapped(
    ui: &mut Ui,
    x: c_int,
    mut y: c_int,
    xmax: c_int,
    ystep: c_int,
    str_: *const c_char,
    style: c_int,
    color: *mut vec_t,
) {
    let mut width: c_int;
    let mut s1: *mut c_char;
    let mut s2: *mut c_char;
    let mut s3: *mut c_char;
    let mut c_bcp: c_char;
    let mut buf = [0 as c_char; 1024];
    let sizeScale: f32;

    if str_.is_null() || *str_ == 0 {
        return;
    }

    sizeScale = UI_ProportionalSizeScale(style);

    Q_strncpyz(buf.as_mut_ptr(), str_, buf.len() as c_int);
    s1 = buf.as_mut_ptr();
    s2 = s1;
    s3 = s1;

    loop {
        loop {
            s3 = s3.add(1);
            if !(*s3 != b' ' as c_char && *s3 != 0) {
                break;
            }
        }
        c_bcp = *s3;
        *s3 = 0;
        width = c_ftoi(UI_ProportionalStringWidth(s1) as f32 * sizeScale);
        *s3 = c_bcp;
        if width > xmax {
            if s1 == s2 {
                // fuck, don't have a clean cut, we'll overflow
                s2 = s3;
            }
            *s2 = 0;
            UI_DrawProportionalString(ui, x, y, s1, style, color);
            y += ystep;
            if c_bcp == 0 {
                // that was the last word
                // we could start a new loop, but that wouldn't be much use
                // even if the word is too long, we would overflow it (see above)
                // so just print it now if needed
                s2 = s2.add(1);
                if *s2 != 0 {
                    // if we are printing an overflowing line we have s2 == s3
                    UI_DrawProportionalString(ui, x, y, s2, style, color);
                }
                break;
            }
            s2 = s2.add(1);
            s1 = s2;
            s3 = s2;
        } else {
            s2 = s3;
            if c_bcp == 0 {
                // we reached the end
                UI_DrawProportionalString(ui, x, y, s1, style, color);
                break;
            }
        }
    }
}

/*
=================
UI_DrawString2
=================
*/
unsafe fn UI_DrawString2(
    ui: &mut Ui,
    x: c_int,
    y: c_int,
    str_: *const c_char,
    color: *mut vec_t,
    charw: c_int,
    charh: c_int,
) {
    let mut s: *const c_char;
    let mut ch: c_char;
    let forceColor: c_int = qfalse as c_int; //APSFIXME;
    let mut tempcolor: vec4_t;
    let mut ax: f32;
    let ay: f32;
    let aw: f32;
    let ah: f32;
    let mut frow: f32;
    let mut fcol: f32;

    if y < -charh {
        // offscreen
        return;
    }

    // draw the colored text
    trap_R_SetColor(v4(color));

    ax = x as f32 * ui.uis.scale + ui.uis.bias;
    ay = y as f32 * ui.uis.scale;
    aw = charw as f32 * ui.uis.scale;
    ah = charh as f32 * ui.uis.scale;

    s = str_;
    while *s != 0 {
        if Q_IsColorString(s) {
            if forceColor == 0 {
                tempcolor = g_color_table[ColorIndex(*s.add(1) as c_int) as usize];
                tempcolor[3] = *color.add(3);
                trap_R_SetColor(Some(&tempcolor));
            }
            s = s.add(2);
            continue;
        }

        ch = (*s as c_int & 255) as c_char;
        if ch != b' ' as c_char {
            frow = ((ch as c_int >> 4) as f64 * 0.0625) as f32;
            fcol = ((ch as c_int & 15) as f64 * 0.0625) as f32;
            trap_R_DrawStretchPic(
                ax,
                ay,
                aw,
                ah,
                fcol,
                frow,
                (fcol as f64 + 0.0625) as f32,
                (frow as f64 + 0.0625) as f32,
                ui.uis.charset,
            );
        }

        ax += aw;
        s = s.add(1);
    }

    trap_R_SetColor(None);
}

/*
=================
UI_DrawString
=================
*/
pub unsafe fn UI_DrawString(ui: &mut Ui, mut x: c_int, y: c_int, str_: *const c_char, style: c_int, color: *mut vec_t) {
    let len: c_int;
    let charw: c_int;
    let charh: c_int;
    let mut newcolor: vec4_t = [0.0; 4];
    let mut lowlight: vec4_t = [0.0; 4];
    let drawcolor: *mut f32;
    let mut dropcolor: vec4_t = [0.0; 4];

    if str_.is_null() {
        return;
    }

    if (style & UI_BLINK) != 0 && ((ui.uis.realtime / BLINK_DIVISOR) & 1) != 0 {
        return;
    }

    if style & UI_SMALLFONT != 0 {
        charw = SMALLCHAR_WIDTH;
        charh = SMALLCHAR_HEIGHT;
    } else if style & UI_GIANTFONT != 0 {
        charw = GIANTCHAR_WIDTH;
        charh = GIANTCHAR_HEIGHT;
    } else {
        charw = BIGCHAR_WIDTH;
        charh = BIGCHAR_HEIGHT;
    }

    if style & UI_PULSE != 0 {
        lowlight[0] = (0.8 * *color.add(0) as f64) as f32;
        lowlight[1] = (0.8 * *color.add(1) as f64) as f32;
        lowlight[2] = (0.8 * *color.add(2) as f64) as f32;
        lowlight[3] = (0.8 * *color.add(3) as f64) as f32;
        UI_LerpColor(
            color,
            lowlight.as_mut_ptr(),
            newcolor.as_mut_ptr(),
            (0.5 + 0.5 * ((ui.uis.realtime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
        drawcolor = newcolor.as_mut_ptr();
    } else {
        drawcolor = color;
    }

    match style & UI_FORMATMASK {
        UI_CENTER => {
            // center justify at x
            len = strlen(str_) as c_int;
            x = x - len * charw / 2;
        }

        UI_RIGHT => {
            // right justify at x
            len = strlen(str_) as c_int;
            x = x - len * charw;
        }

        _ => {
            // left justify at x
        }
    }

    if style & UI_DROPSHADOW != 0 {
        dropcolor[0] = 0.0;
        dropcolor[1] = 0.0;
        dropcolor[2] = 0.0;
        dropcolor[3] = *drawcolor.add(3);
        UI_DrawString2(ui, x + 2, y + 2, str_, dropcolor.as_mut_ptr(), charw, charh);
    }

    UI_DrawString2(ui, x, y, str_, drawcolor, charw, charh);
}

/*
=================
UI_DrawChar
=================
*/
pub unsafe fn UI_DrawChar(ui: &mut Ui, x: c_int, y: c_int, ch: c_int, style: c_int, color: *mut vec_t) {
    let mut buff = [0 as c_char; 2];

    buff[0] = ch as c_char;
    buff[1] = 0;

    UI_DrawString(ui, x, y, buff.as_ptr(), style, color);
}

pub unsafe fn UI_IsFullscreen(ui: &mut Ui) -> qboolean {
    if !ui.activemenu().is_null() && (trap_Key_GetCatcher() & KEYCATCH_UI) != 0 {
        return (*ui.activemenu()).fullscreen;
    }

    qfalse
}

fn NeedCDAction(_ui: &mut Ui, result: qboolean) {
    if result == 0 {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"quit\n");
    }
}

fn NeedCDKeyAction(_ui: &mut Ui, result: qboolean) {
    if result == 0 {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"quit\n");
    }
}

pub unsafe fn UI_SetActiveMenu(ui: &mut Ui, menu: uiMenuCommand_t) {
    // this should be the ONLY way the menu system is brought up
    // enusure minumum menu data is cached
    Menu_Cache(ui);

    match menu {
        UIMENU_NONE => {
            UI_ForceMenuOff(ui);
        }
        UIMENU_MAIN => {
            UI_MainMenu(ui);
        }
        UIMENU_NEED_CD => {
            UI_ConfirmMenu(ui, c!("Insert the CD"), None, Some(NeedCDAction));
        }
        UIMENU_BAD_CD_KEY => {
            UI_ConfirmMenu(ui, c!("Bad CD Key"), None, Some(NeedCDKeyAction));
        }
        UIMENU_INGAME => {
            /*
            //GRank
            UI_RankingsMenu();
            return;
            */
            trap_Cvar_Set(c"cl_paused", c"1");
            UI_InGameMenu(ui);
        }

        // bk001204
        // case UIMENU_TEAM: case UIMENU_POSTGAME: default: (a debug-only
        // Com_Printf, compiled out with NDEBUG)
        _ => {}
    }
}

/*
=================
UI_KeyEvent
=================
*/
pub unsafe fn UI_KeyEvent(ui: &mut Ui, key: c_int, down: c_int) {
    let s: sfxHandle_t;

    if ui.activemenu().is_null() {
        return;
    }

    if down == 0 {
        return;
    }

    if let Some(k) = (*ui.activemenu()).key {
        s = k(ui, key);
    } else {
        s = {
            let m = ui.activemenu();
            Menu_DefaultKey(ui, m, key)
        };
    }

    if (s > 0) && (s != ui.qm.menu_null_sound) {
        trap_S_StartLocalSound(s, CHAN_LOCAL_SOUND as c_int);
    }
}

/*
=================
UI_MouseEvent
=================
*/
pub unsafe fn UI_MouseEvent(ui: &mut Ui, dx: c_int, dy: c_int) {
    let mut m: *mut menucommon_s;

    if ui.activemenu().is_null() {
        return;
    }

    // update mouse screen position
    ui.uis.cursorx += dx;
    if ui.uis.cursorx < 0 {
        ui.uis.cursorx = 0;
    } else if ui.uis.cursorx > SCREEN_WIDTH {
        ui.uis.cursorx = SCREEN_WIDTH;
    }

    ui.uis.cursory += dy;
    if ui.uis.cursory < 0 {
        ui.uis.cursory = 0;
    } else if ui.uis.cursory > SCREEN_HEIGHT {
        ui.uis.cursory = SCREEN_HEIGHT;
    }

    let menu = ui.activemenu();
    let item = |n: c_int| (*menu).items[n as usize] as *mut menucommon_s;

    // region test the active menu items
    let mut i: c_int = 0;
    while i < (*ui.activemenu()).nitems {
        m = (*ui.activemenu()).items[i as usize] as *mut menucommon_s;

        if (*m).flags & (QMF_GRAYED | QMF_INACTIVE) != 0 {
            i += 1;
            continue;
        }

        if (ui.uis.cursorx < (*m).left)
            || (ui.uis.cursorx > (*m).right)
            || (ui.uis.cursory < (*m).top)
            || (ui.uis.cursory > (*m).bottom)
        {
            // cursor out of item bounds
            i += 1;
            continue;
        }

        // set focus to item at cursor
        if (*ui.activemenu()).cursor != i {
            {
                let m = ui.activemenu();
                Menu_SetCursor(ui, m, i)
            };
            (*item((*ui.activemenu()).cursor_prev)).flags &= !QMF_HASMOUSEFOCUS;

            if (*item((*ui.activemenu()).cursor)).flags & QMF_SILENT == 0 {
                trap_S_StartLocalSound(ui.qm.menu_move_sound, CHAN_LOCAL_SOUND as c_int);
            }
        }

        (*item((*ui.activemenu()).cursor)).flags |= QMF_HASMOUSEFOCUS;
        return;
    }

    if (*ui.activemenu()).nitems > 0 {
        // out of any region
        (*item((*ui.activemenu()).cursor)).flags &= !QMF_HASMOUSEFOCUS;
    }
}

pub unsafe fn UI_Argv(arg: c_int) -> *mut c_char {
    // the C's static buffer: the result points into it (outside Ui, which
    // the callers hold borrowed)
    static buffer: Global<[c_char; MAX_STRING_CHARS as usize]> = Global::new([0; MAX_STRING_CHARS as usize]);

    trap_Argv(arg, buffer.get());

    buffer.get().as_mut_ptr()
}

pub unsafe fn UI_Cvar_VariableString(var_name: *const c_char) -> *mut c_char {
    // as UI_Argv's
    static buffer: Global<[c_char; MAX_STRING_CHARS as usize]> = Global::new([0; MAX_STRING_CHARS as usize]);

    trap_Cvar_VariableStringBuffer(cstr_ptr(var_name), buffer.get());

    buffer.get().as_mut_ptr()
}

/*
=================
UI_Cache
=================
*/
/// A zeroed menu state for a Cache function to write into: the C's
/// Cache functions store handles in their menus' statics, which the
/// menus' Init functions zero again
fn scratch<T>() -> Box<T> {
    // SAFETY: the menu states are plain C data (zero is the C's static)
    unsafe { Box::<T>::new_zeroed().assume_init() }
}

/// The state a Cache function writes: its menu's, when the menu is on the
/// stack (the C's static is the live menu), else a zeroed one kept in `sc`
/// until UI_Cache_f returns
fn live_or_scratch<T: MenuState + 'static>(ui: &mut Ui, sc: &mut Vec<Box<dyn std::any::Any>>) -> *mut T {
    match ui.find_menu::<T>() {
        Some(s) => s,
        None => {
            let mut b = scratch::<T>();
            let p: *mut T = &mut *b;
            sc.push(b);
            p
        }
    }
}

/// live_or_scratch for the main menu's half of MainMenus
fn main_or_scratch(ui: &mut Ui, sc: &mut Vec<Box<dyn std::any::Any>>) -> *mut mainmenu_t {
    let mm = live_or_scratch::<MainMenus>(ui, sc);
    unsafe { &raw mut (*mm).main }
}

pub unsafe fn UI_Cache_f(ui: &mut Ui) {
    let mut sc = Vec::new();
    MainMenu_Cache(main_or_scratch(ui, &mut sc));
    InGame_Cache();
    ConfirmMenu_Cache();
    PlayerModel_Cache(live_or_scratch::<playermodel_t>(ui, &mut sc));
    PlayerSettings_Cache(live_or_scratch::<playersettings_t>(ui, &mut sc));
    Controls_Cache();
    Demos_Cache();
    UI_CinematicsMenu_Cache();
    Preferences_Cache(live_or_scratch::<preferences_t>(ui, &mut sc));
    ServerInfo_Cache();
    SpecifyServer_Cache();
    ArenaServers_Cache();
    StartServer_Cache(live_or_scratch::<startserver_t>(ui, &mut sc), ui);
    ServerOptions_Cache();
    DriverInfo_Cache();
    GraphicsOptions_Cache();
    UI_DisplayOptionsMenu_Cache();
    UI_SoundOptionsMenu_Cache();
    UI_NetworkOptionsMenu_Cache();
    UI_SPLevelMenu_Cache(live_or_scratch::<levelMenuInfo_t>(ui, &mut sc));
    UI_SPSkillMenu_Cache(live_or_scratch::<skillMenuInfo_t>(ui, &mut sc));
    UI_SPPostgameMenu_Cache();
    TeamMain_Cache();
    UI_AddBots_Cache();
    UI_RemoveBots_Cache();
    UI_SetupMenu_Cache();
    //	UI_LoadConfig_Cache();
    //	UI_SaveConfigMenu_Cache();
    UI_BotSelectMenu_Cache();
    UI_CDKeyMenu_Cache();
    UI_ModsMenu_Cache();
}

/*
=================
UI_ConsoleCommand
=================
*/
pub unsafe fn UI_ConsoleCommand(ui: &mut Ui, _realTime: c_int) -> qboolean {
    let cmd: *mut c_char;

    cmd = UI_Argv(0);

    // ensure minimum menu data is available
    Menu_Cache(ui);

    if Q_stricmp(cmd, c!("levelselect")) == 0 {
        UI_SPLevelMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(cmd, c!("postgame")) == 0 {
        UI_SPPostgameMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cache")) == 0 {
        UI_Cache_f(ui);
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cinematics")) == 0 {
        UI_CinematicsMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_teamOrders")) == 0 {
        UI_TeamOrdersMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(cmd, c!("iamacheater")) == 0 {
        UI_SPUnlock_f(ui);
        return qtrue;
    }

    if Q_stricmp(cmd, c!("iamamonkey")) == 0 {
        UI_SPUnlockMedals_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cdkey")) == 0 {
        UI_CDKeyMenu_f(ui);
        return qtrue;
    }

    qfalse
}

/*
=================
UI_Shutdown
=================
*/
pub fn UI_Shutdown() {}

/*
=================
UI_Init
=================
*/
pub unsafe fn UI_Init(ui: &mut Ui) {
    ui.servers.alloc();

    UI_RegisterCvars(ui);

    UI_InitGameinfo(ui);

    // cache redundant calulations
    trap_GetGlconfig(&mut ui.uis.glconfig);

    // for 640x480 virtualized screen
    ui.uis.scale = (ui.uis.glconfig.vidHeight as f64 * (1.0 / 480.0)) as f32;
    if ui.uis.glconfig.vidWidth * 480 > ui.uis.glconfig.vidHeight * 640 {
        // wide screen
        ui.uis.bias =
            (0.5 * (ui.uis.glconfig.vidWidth as f64 - (ui.uis.glconfig.vidHeight as f64 * (640.0 / 480.0)))) as f32;
    } else {
        // no wide screen
        ui.uis.bias = 0.0;
    }

    // initialize the menu system
    Menu_Cache(ui);

    ui.clear_menus();
}

/*
================
UI_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
pub unsafe fn UI_AdjustFrom640(ui: &mut Ui, x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    // expect valid pointers
    *x = *x * ui.uis.scale + ui.uis.bias;
    *y *= ui.uis.scale;
    *w *= ui.uis.scale;
    *h *= ui.uis.scale;
}

pub unsafe fn UI_DrawNamedPic(
    ui: &mut Ui,
    mut x: f32,
    mut y: f32,
    mut width: f32,
    mut height: f32,
    picname: *const c_char,
) {
    let hShader: qhandle_t;

    hShader = trap_R_RegisterShaderNoMip(cstr_ptr(picname));
    UI_AdjustFrom640(ui, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

pub unsafe fn UI_DrawHandlePic(ui: &mut Ui, mut x: f32, mut y: f32, mut w: f32, mut h: f32, hShader: qhandle_t) {
    let s0: f32;
    let s1: f32;
    let t0: f32;
    let t1: f32;

    if w < 0.0 {
        // flip about vertical
        w = -w;
        s0 = 1.0;
        s1 = 0.0;
    } else {
        s0 = 0.0;
        s1 = 1.0;
    }

    if h < 0.0 {
        // flip about horizontal
        h = -h;
        t0 = 1.0;
        t1 = 0.0;
    } else {
        t0 = 0.0;
        t1 = 1.0;
    }

    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s0, t0, s1, t1, hShader);
}

/*
================
UI_FillRect

Coordinates are 640*480 virtual values
=================
*/
pub unsafe fn UI_FillRect(ui: &mut Ui, mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: *const f32) {
    trap_R_SetColor(v4(color));

    UI_AdjustFrom640(ui, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, ui.uis.whiteShader);

    trap_R_SetColor(None);
}

pub unsafe fn UI_SetColor(rgba: *const f32) {
    trap_R_SetColor(v4(rgba));
}

/*
=================
UI_Refresh
=================
*/
pub unsafe fn UI_Refresh(ui: &mut Ui, realtime: c_int) {
    ui.uis.frametime = realtime.wrapping_sub(ui.uis.realtime);
    ui.uis.realtime = realtime;

    if trap_Key_GetCatcher() & KEYCATCH_UI == 0 {
        return;
    }

    UI_UpdateCvars(ui);

    if !ui.activemenu().is_null() {
        if (*ui.activemenu()).fullscreen != 0 {
            // draw the background
            if (*ui.activemenu()).showlogo != 0 {
                UI_DrawHandlePic(ui, 0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, ui.uis.menuBackShader);
            } else {
                UI_DrawHandlePic(ui, 0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, ui.uis.menuBackNoLogoShader);
            }
        }

        if let Some(draw) = (*ui.activemenu()).draw {
            draw(ui);
        } else {
            {
                let m = ui.activemenu();
                Menu_Draw(ui, m)
            };
        }

        if ui.uis.firstdraw != 0 {
            UI_MouseEvent(ui, 0, 0);
            ui.uis.firstdraw = qfalse;
        }
    }

    // draw cursor
    UI_SetColor(null());
    UI_DrawHandlePic(ui, (ui.uis.cursorx - 16) as f32, (ui.uis.cursory - 16) as f32, 32.0, 32.0, ui.uis.cursor);

    // (#ifndef NDEBUG: the cursor coordinates when uis.debug)

    // delay playing the enter sound until after the
    // menu has been drawn, to avoid delay while
    // caching images
    if ui.entersound != 0 {
        trap_S_StartLocalSound(ui.qm.menu_in_sound, CHAN_LOCAL_SOUND as c_int);
        ui.entersound = qfalse;
    }
}

pub fn UI_CursorInRect(ui: &mut Ui, x: c_int, y: c_int, width: c_int, height: c_int) -> qboolean {
    if ui.uis.cursorx < x || ui.uis.cursory < y || ui.uis.cursorx > x + width || ui.uis.cursory > y + height {
        return qfalse;
    }

    qtrue
}
