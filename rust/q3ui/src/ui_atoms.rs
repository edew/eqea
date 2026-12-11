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
    /// numbers the menus taken out of the stack ([`Ui::check_out`])
    out_serial: u32,
}

impl Ui {
    pub const fn new() -> Ui {
        Ui {
            uis: q3zero::zeroed(),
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
            out_serial: 0,
        }
    }
}

/// The module's state; each UiExports method enters it once ([`enter`]).
/// The engine does not call into the module while the module calls it
/// (q3_ui calls no trap that draws a frame), so a second entry panics.
static UI: Global<Ui> = Global::new(Ui::new());

/// The state at an entry point (an engine call into the module): exclusive
/// for as long as the guard lives. The menus that left the stack during the
/// previous call go (their states lived as long as that call, as the C's
/// statics outlived it).
#[track_caller]
pub fn enter() -> q3core::global::Entered<'static, Ui> {
    let mut ui = UI.enter();
    ui.end_call();
    ui
}

// these are here so the functions in q_shared.c can link
// (#ifndef UI_HARD_LINKED): q_shared.h's Com_Error and Com_Printf, which
// the module defines for q3bg's bg_misc.c (C variadics), the module's own:
// the calls are lib.rs's com_error! and com_printf!, which format at the
// call site and pass the text here

/// Com_Error (com_error!, the module's): does not return (trap_Error
/// leaves vmMain). `msg` is cut to the C's 1024-byte buffer.
pub fn Com_Error(_level: c_int, msg: &CStr) -> ! {
    let mut text = [0 as c_char; 1024];

    Q_strncpyz(&mut text, msg);

    trap_Error(cstr(&text));
    std::process::abort()
}

/// Com_Printf (com_printf!, the module's). `msg` is cut to the C's
/// 1024-byte buffer.
pub fn Com_Printf(msg: &CStr) {
    let mut text = [0 as c_char; 1024];

    Q_strncpyz(&mut text, msg);

    trap_Print(cstr(&text));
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
            /// a menu the framework has taken out ([`Ui::check_out`]):
            /// its number, and which menu it is
            Out(u32, std::mem::Discriminant<Menu>),
        }

        impl Menu {
            /// The menu's state, as the framework sees it (the pointer the
            /// C stacked)
            pub fn items(&mut self) -> &mut dyn MenuItems {
                match self {
                    Menu::Main(s) | Menu::ErrorMessage(s) => &mut **s,
                    $(Menu::$v(s) => &mut **s,)*
                    Menu::Out(..) => panic!("UI: the menu is taken out of the stack"),
                }
            }
        }

        $(
            impl MenuState for $t {
                fn find(m: &mut Menu) -> Option<&mut Self> {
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
    fn find(m: &mut Menu) -> Option<&mut Self> {
        match m {
            Menu::Main(s) | Menu::ErrorMessage(s) => Some(&mut **s),
            _ => None,
        }
    }
}

/// A menu's state, as one variant (or more) of Menu holds it
pub trait MenuState: MenuItems + Sized {
    fn find(m: &mut Menu) -> Option<&mut Self>;
}

impl Menu {
    /// Which menu this is (a taken-out one: the menu it was)
    fn kind(&self) -> std::mem::Discriminant<Menu> {
        match self {
            Menu::Out(_, k) => *k,
            m => std::mem::discriminant(m),
        }
    }

    /// Whether both are the same menu (the C compared the pointers)
    fn same(&self, o: &Menu) -> bool {
        self.kind() == o.kind()
    }

    /// The menu's framework (uis.activemenu, when it's the top)
    pub fn frame(&mut self) -> &mut menuframework_s {
        self.items().frame()
    }
}

/// A menu taken out of the stack ([`Ui::check_out`]): its place keeps its
/// number until [`Ui::check_in`] puts it back.
pub struct OutMenu {
    serial: u32,
    pub menu: Menu,
}

impl Ui {
    /// Takes the menu at `pos` (of the stack, `popped` after it) out, for
    /// the framework to give its callbacks the menu's state alongside the
    /// `&mut Ui`: what the C did through its pointer to the static. Its
    /// place on the stack stays (UI_PushMenu and UI_PopMenu treat it as the
    /// menu), and it goes back there with [`Ui::check_in`], whether or not
    /// it left the stack meanwhile.
    fn check_out_at(&mut self, pos: usize) -> OutMenu {
        self.out_serial = self.out_serial.wrapping_add(1);
        let serial = self.out_serial;
        let n = self.menus.len();
        let slot = if pos < n { &mut self.menus[pos] } else { &mut self.popped[pos - n] };
        let kind = slot.kind();
        let menu = std::mem::replace(slot, Menu::Out(serial, kind));
        OutMenu { serial, menu }
    }

    /// Puts a menu taken out by check_out back in its place
    pub fn check_in(&mut self, out: OutMenu) {
        let slot = self
            .menus
            .iter_mut()
            .chain(self.popped.iter_mut())
            .find(|m| matches!(m, Menu::Out(s, _) if *s == out.serial));
        match slot {
            Some(slot) => *slot = out.menu,
            // the call's popped menus were dropped (cannot happen within a
            // call): the state goes with them
            None => {}
        }
    }

    /// Takes the top of the stack out (uis.activemenu), if there is one
    /// and it is not out already
    pub fn check_out_top(&mut self) -> Option<OutMenu> {
        match self.menus.last() {
            Some(Menu::Out(..)) | None => None,
            Some(_) => Some(self.check_out_at(self.menus.len() - 1)),
        }
    }

    /// Takes out the topmost menu of type T on the stack (or popped during
    /// this call into the module: the C's static outlived it). None if
    /// there is none, or it is out already (a callback of that menu has
    /// it: it passes its state down instead).
    pub fn check_out<T: MenuState>(&mut self) -> Option<OutMenu> {
        let n = self.menus.len();
        let pos = (0..n)
            .rev()
            .chain((n..n + self.popped.len()).rev())
            .find(|&i| T::find(if i < n { &mut self.menus[i] } else { &mut self.popped[i - n] }).is_some())?;
        Some(self.check_out_at(pos))
    }

    /// `f` with the state of the topmost menu of type T (see check_out).
    /// Panics if there is none: every caller is a function the C calls with
    /// its menu up.
    #[track_caller]
    pub fn with_menu<T: MenuState, R>(&mut self, f: impl FnOnce(&mut Ui, &mut T) -> R) -> R {
        match self.try_with_menu(f) {
            Some(r) => r,
            None => panic!("UI: no {} menu on the stack", std::any::type_name::<T>()),
        }
    }

    /// `f` with the state of the topmost menu of type T, if there is one
    pub fn try_with_menu<T: MenuState, R>(&mut self, f: impl FnOnce(&mut Ui, &mut T) -> R) -> Option<R> {
        let mut out = self.check_out::<T>()?;
        let r = f(self, T::find(&mut out.menu).unwrap());
        self.check_in(out);
        Some(r)
    }

    /// `f` with the top of the stack (uis.activemenu), if there is one
    pub fn with_top<R>(&mut self, f: impl FnOnce(&mut Ui, &mut dyn MenuItems) -> R) -> Option<R> {
        let mut out = self.check_out_top()?;
        let r = f(self, out.menu.items());
        self.check_in(out);
        Some(r)
    }

    /// Whether a menu of type T is on the stack (or popped this call)
    pub fn has_menu<T: MenuState>(&mut self) -> bool {
        self.menus.iter_mut().chain(self.popped.iter_mut()).any(|m| T::find(m).is_some())
    }

    /// whether the stack is empty (uis.activemenu is NULL)
    pub fn no_menu(&self) -> bool {
        self.menus.is_empty()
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
/// The new top gets the cursor through Menu_SetCursor (its callback
/// with QM_GOTFOCUS), so a menu's init that pushes it goes on with its
/// state through `ui.with_menu` (or sets its cursor before the push).
pub fn UI_PushMenu(ui: &mut Ui, m: Menu) {
    // avoid stacking menus invoked by hotkeys
    if let Some(i) = ui.menus.iter().position(|o| o.same(&m)) {
        let above = ui.menus.split_off(i);
        ui.popped.extend(above);
    } else if ui.menus.len() >= MAX_MENUDEPTH as usize {
        trap_Error(c"UI_PushMenu: menu stack overflow");
    }

    ui.menus.push(m);

    // default cursor position
    ui.with_top(|ui, m| {
        let menu = m.frame();
        menu.cursor = 0;
        menu.cursor_prev = 0;

        ui.entersound = qtrue;

        trap_Key_SetCatcher(KEYCATCH_UI);

        // force first available item to have focus
        let mut i = 0;
        while i < m.frame().nitems {
            let item = m.frame().items[i as usize];
            if m.common(item).flags & (QMF_GRAYED | QMF_MOUSEONLY | QMF_INACTIVE) == 0 {
                m.frame().cursor_prev = -1;
                Menu_SetCursor(ui, m, i);
                break;
            }
            i += 1;
        }
    });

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
pub fn UI_LerpColor(a: &vec4_t, b: &vec4_t, c: &mut vec4_t, t: f32) {
    // lerp and clamp each component
    for i in 0..4 {
        c[i] = a[i] + t * (b[i] - a[i]);
        if c[i] < 0.0 {
            c[i] = 0.0;
        } else if c[i] > 1.0 {
            c[i] = 1.0;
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
fn UI_DrawBannerString2(ui: &mut Ui, x: c_int, y: c_int, str_: &CStr, color: &vec4_t) {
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
    trap_R_SetColor(Some(color));

    ax = x as f32 * ui.uis.scale + ui.uis.bias;
    ay = y as f32 * ui.uis.scale;

    for &sc in chars(str_) {
        ch = (sc as c_int & 127) as c_uchar;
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
    }

    trap_R_SetColor(None);
}

pub fn UI_DrawBannerString(ui: &mut Ui, mut x: c_int, y: c_int, str_: &CStr, style: c_int, color: &vec4_t) {
    let mut ch: c_int;
    let mut width: c_int;
    let mut drawcolor: vec4_t = [0.0; 4];

    // find the width of the drawn text
    width = 0;
    for &sc in chars(str_) {
        ch = sc as c_int;
        if ch == b' ' as c_int {
            width += PROPB_SPACE_WIDTH;
        } else if ch >= b'A' as c_int && ch <= b'Z' as c_int {
            width += propMapB[(ch - b'A' as c_int) as usize][2] + PROPB_GAP_WIDTH;
        }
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
        drawcolor[3] = color[3];
        UI_DrawBannerString2(ui, x + 2, y + 2, str_, &drawcolor);
    }

    UI_DrawBannerString2(ui, x, y, str_, color);
}

pub fn UI_ProportionalStringWidth(str_: &CStr) -> c_int {
    let mut ch: c_int;
    let mut charWidth: c_int;
    let mut width: c_int;

    width = 0;
    for &sc in chars(str_) {
        ch = sc as c_int & 127;
        charWidth = propMap[ch as usize][2];
        if charWidth != -1 {
            width += charWidth;
            width += PROP_GAP_WIDTH;
        }
    }

    width -= PROP_GAP_WIDTH;
    width
}

fn UI_DrawProportionalString2(
    ui: &mut Ui,
    x: c_int,
    y: c_int,
    str_: &CStr,
    color: &vec4_t,
    sizeScale: f32,
    charset: qhandle_t,
) {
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
    trap_R_SetColor(Some(color));

    ax = x as f32 * ui.uis.scale + ui.uis.bias;
    ay = y as f32 * ui.uis.scale;

    for &sc in chars(str_) {
        ch = (sc as c_int & 127) as c_uchar;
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
pub fn UI_DrawProportionalString(ui: &mut Ui, mut x: c_int, y: c_int, str_: &CStr, style: c_int, color: &vec4_t) {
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
        drawcolor[3] = color[3];
        UI_DrawProportionalString2(ui, x + 2, y + 2, str_, &drawcolor, sizeScale, ui.uis.charsetProp);
    }

    if style & UI_INVERSE != 0 {
        drawcolor[0] = color[0] * 0.7;
        drawcolor[1] = color[1] * 0.7;
        drawcolor[2] = color[2] * 0.7;
        drawcolor[3] = color[3];
        UI_DrawProportionalString2(ui, x, y, str_, &drawcolor, sizeScale, ui.uis.charsetProp);
        return;
    }

    if style & UI_PULSE != 0 {
        drawcolor[0] = color[0] * 0.7;
        drawcolor[1] = color[1] * 0.7;
        drawcolor[2] = color[2] * 0.7;
        drawcolor[3] = color[3];
        UI_DrawProportionalString2(ui, x, y, str_, color, sizeScale, ui.uis.charsetProp);

        drawcolor[0] = color[0];
        drawcolor[1] = color[1];
        drawcolor[2] = color[2];
        drawcolor[3] = 0.5 + 0.5 * sin((ui.uis.realtime / PULSE_DIVISOR) as f32);
        UI_DrawProportionalString2(ui, x, y, str_, &drawcolor, sizeScale, ui.uis.charsetPropGlow);
        return;
    }

    UI_DrawProportionalString2(ui, x, y, str_, color, sizeScale, ui.uis.charsetProp);
}

/*
=================
UI_DrawProportionalString_Wrapped
=================
*/
pub fn UI_DrawProportionalString_AutoWrapped(
    ui: &mut Ui,
    x: c_int,
    mut y: c_int,
    xmax: c_int,
    ystep: c_int,
    str_: &CStr,
    style: c_int,
    color: &vec4_t,
) {
    let mut width: c_int;
    // s1, s2 and s3 are the C's pointers into buf
    let mut s1: usize;
    let mut s2: usize;
    let mut s3: usize;
    let mut c_bcp: c_char;
    let mut buf = [0 as c_char; 1024];
    let sizeScale: f32;

    if str_.to_bytes().is_empty() {
        return;
    }

    sizeScale = UI_ProportionalSizeScale(style);

    Q_strncpyz(&mut buf, str_);
    s1 = 0;
    s2 = s1;
    s3 = s1;

    loop {
        loop {
            s3 += 1;
            if !(buf.get(s3).copied().unwrap_or(0) != b' ' as c_char && buf.get(s3).copied().unwrap_or(0) != 0) {
                break;
            }
        }
        c_bcp = buf.get(s3).copied().unwrap_or(0);
        if s3 < buf.len() {
            buf[s3] = 0;
        }
        width = c_ftoi(UI_ProportionalStringWidth(cstr(&buf[s1..])) as f32 * sizeScale);
        if s3 < buf.len() {
            buf[s3] = c_bcp;
        }
        if width > xmax {
            if s1 == s2 {
                // fuck, don't have a clean cut, we'll overflow
                s2 = s3;
            }
            if s2 < buf.len() {
                buf[s2] = 0;
            }
            UI_DrawProportionalString(ui, x, y, cstr(&buf[s1..]), style, color);
            y += ystep;
            if c_bcp == 0 {
                // that was the last word
                // we could start a new loop, but that wouldn't be much use
                // even if the word is too long, we would overflow it (see above)
                // so just print it now if needed
                s2 += 1;
                if buf.get(s2).copied().unwrap_or(0) != 0 {
                    // if we are printing an overflowing line we have s2 == s3
                    UI_DrawProportionalString(ui, x, y, cstr(&buf[s2..]), style, color);
                }
                break;
            }
            s2 += 1;
            s1 = s2;
            s3 = s2;
        } else {
            s2 = s3;
            if c_bcp == 0 {
                // we reached the end
                UI_DrawProportionalString(ui, x, y, cstr(&buf[s1..]), style, color);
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
fn UI_DrawString2(ui: &mut Ui, x: c_int, y: c_int, str_: &CStr, color: &vec4_t, charw: c_int, charh: c_int) {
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
    trap_R_SetColor(Some(color));

    ax = x as f32 * ui.uis.scale + ui.uis.bias;
    ay = y as f32 * ui.uis.scale;
    aw = charw as f32 * ui.uis.scale;
    ah = charh as f32 * ui.uis.scale;

    let s = chars(str_);
    let mut i = 0;
    while i < s.len() {
        if Q_IsColorString(&s[i..]) {
            if forceColor == 0 {
                tempcolor = g_color_table[ColorIndex(s[i + 1] as c_int) as usize];
                tempcolor[3] = color[3];
                trap_R_SetColor(Some(&tempcolor));
            }
            i += 2;
            continue;
        }

        ch = (s[i] as c_int & 255) as c_char;
        if ch != b' ' as c_char {
            frow = (ch as c_int >> 4) as f32 * 0.0625;
            fcol = (ch as c_int & 15) as f32 * 0.0625;
            trap_R_DrawStretchPic(ax, ay, aw, ah, fcol, frow, fcol + 0.0625, frow + 0.0625, ui.uis.charset);
        }

        ax += aw;
        i += 1;
    }

    trap_R_SetColor(None);
}

/*
=================
UI_DrawString
=================
*/
pub fn UI_DrawString(ui: &mut Ui, mut x: c_int, y: c_int, str_: &CStr, style: c_int, color: &vec4_t) {
    let len: c_int;
    let charw: c_int;
    let charh: c_int;
    let mut newcolor: vec4_t = [0.0; 4];
    let mut lowlight: vec4_t = [0.0; 4];
    let drawcolor: &vec4_t;
    let mut dropcolor: vec4_t = [0.0; 4];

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
        lowlight[0] = 0.8 * color[0];
        lowlight[1] = 0.8 * color[1];
        lowlight[2] = 0.8 * color[2];
        lowlight[3] = 0.8 * color[3];
        UI_LerpColor(color, &lowlight, &mut newcolor, 0.5 + 0.5 * sin((ui.uis.realtime / PULSE_DIVISOR) as f32));
        drawcolor = &newcolor;
    } else {
        drawcolor = color;
    }

    match style & UI_FORMATMASK {
        UI_CENTER => {
            // center justify at x
            len = str_.to_bytes().len() as c_int;
            x = x - len * charw / 2;
        }

        UI_RIGHT => {
            // right justify at x
            len = str_.to_bytes().len() as c_int;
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
        dropcolor[3] = drawcolor[3];
        UI_DrawString2(ui, x + 2, y + 2, str_, &dropcolor, charw, charh);
    }

    UI_DrawString2(ui, x, y, str_, drawcolor, charw, charh);
}

/*
=================
UI_DrawChar
=================
*/
pub fn UI_DrawChar(ui: &mut Ui, x: c_int, y: c_int, ch: c_int, style: c_int, color: &vec4_t) {
    let mut buff = [0 as c_char; 2];

    buff[0] = ch as c_char;
    buff[1] = 0;

    UI_DrawString(ui, x, y, cstr(&buff), style, color);
}

pub fn UI_IsFullscreen(ui: &mut Ui) -> qboolean {
    if !ui.no_menu() && (trap_Key_GetCatcher() & KEYCATCH_UI) != 0 {
        if let Some(fullscreen) = ui.with_top(|_, m| m.frame().fullscreen) {
            return fullscreen;
        }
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

pub fn UI_SetActiveMenu(ui: &mut Ui, menu: uiMenuCommand_t) {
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
            UI_ConfirmMenu(ui, c"Insert the CD", None, Some(NeedCDAction));
        }
        UIMENU_BAD_CD_KEY => {
            UI_ConfirmMenu(ui, c"Bad CD Key", None, Some(NeedCDKeyAction));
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
pub fn UI_KeyEvent(ui: &mut Ui, key: c_int, down: c_int) {
    let s: sfxHandle_t;

    if ui.no_menu() {
        return;
    }

    if down == 0 {
        return;
    }

    s = ui
        .with_top(|ui, m| if let Some(k) = m.frame().key { k(ui, m, key) } else { Menu_DefaultKey(ui, m, key) })
        .unwrap_or(0);

    if (s > 0) && (s != ui.qm.menu_null_sound) {
        trap_S_StartLocalSound(s, CHAN_LOCAL_SOUND as c_int);
    }
}

/*
=================
UI_MouseEvent
=================
*/
pub fn UI_MouseEvent(ui: &mut Ui, dx: c_int, dy: c_int) {
    if ui.no_menu() {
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

    ui.with_top(|ui, menu| {
        // region test the active menu items
        let mut i: c_int = 0;
        while i < menu.frame().nitems {
            let id = menu.frame().items[i as usize];
            let m = *menu.common(id);

            if m.flags & (QMF_GRAYED | QMF_INACTIVE) != 0 {
                i += 1;
                continue;
            }

            if (ui.uis.cursorx < m.left)
                || (ui.uis.cursorx > m.right)
                || (ui.uis.cursory < m.top)
                || (ui.uis.cursory > m.bottom)
            {
                // cursor out of item bounds
                i += 1;
                continue;
            }

            // set focus to item at cursor
            if menu.frame().cursor != i {
                Menu_SetCursor(ui, menu, i);
                // (the C indexed the items by cursor_prev unchecked)
                let f = menu.frame();
                if let Some(prev) = Menu_ItemAtIndex(f, f.cursor_prev) {
                    menu.common(prev).flags &= !QMF_HASMOUSEFOCUS;
                }

                let f = menu.frame();
                if let Some(cur) = Menu_ItemAtIndex(f, f.cursor) {
                    if menu.common(cur).flags & QMF_SILENT == 0 {
                        trap_S_StartLocalSound(ui.qm.menu_move_sound, CHAN_LOCAL_SOUND as c_int);
                    }
                }
            }

            let f = menu.frame();
            if let Some(cur) = Menu_ItemAtIndex(f, f.cursor) {
                menu.common(cur).flags |= QMF_HASMOUSEFOCUS;
            }
            return;
        }

        if menu.frame().nitems > 0 {
            // out of any region
            let f = menu.frame();
            if let Some(cur) = Menu_ItemAtIndex(f, f.cursor) {
                menu.common(cur).flags &= !QMF_HASMOUSEFOCUS;
            }
        }
    });
}

/// The item at index `i` of the menu, None out of range
fn Menu_ItemAtIndex(f: &menuframework_s, i: c_int) -> Option<ItemId> {
    if i < 0 || i >= f.nitems {
        None
    } else {
        Some(f.items[i as usize])
    }
}

pub fn UI_Argv(arg: c_int) -> CString {
    let mut buffer = [0 as c_char; MAX_STRING_CHARS as usize];

    trap_Argv(arg, &mut buffer);

    cstr(&buffer).to_owned()
}

pub fn UI_Cvar_VariableString(var_name: &CStr) -> CString {
    let mut buffer = [0 as c_char; MAX_STRING_CHARS as usize];

    trap_Cvar_VariableStringBuffer(var_name, &mut buffer);

    cstr(&buffer).to_owned()
}

/*
=================
UI_Cache
=================
*/
/// `f` on the state a Cache function writes: its menu's, when the menu is
/// on the stack (the C's static is the live menu), else a zeroed one (the
/// C's Cache functions store handles in their menus' statics, which the
/// menus' Init functions zero again)
pub fn live_or_scratch<T: MenuState + q3zero::Zeroed>(ui: &mut Ui, f: impl FnOnce(&mut Ui, &mut T)) {
    match ui.check_out::<T>() {
        Some(mut out) => {
            f(ui, T::find(&mut out.menu).unwrap());
            ui.check_in(out);
        }
        None => {
            let mut b: Box<T> = Box::new(q3zero::zeroed());
            f(ui, &mut b);
        }
    }
}

pub fn UI_Cache_f(ui: &mut Ui) {
    live_or_scratch::<MainMenus>(ui, |_, s| MainMenu_Cache(&mut s.main));
    InGame_Cache(ui);
    ConfirmMenu_Cache(ui);
    live_or_scratch::<playermodel_t>(ui, |_, s| PlayerModel_Cache(s));
    live_or_scratch::<playersettings_t>(ui, |_, s| PlayerSettings_Cache(s));
    Controls_Cache(ui);
    Demos_Cache();
    UI_CinematicsMenu_Cache();
    live_or_scratch::<preferences_t>(ui, |_, s| Preferences_Cache(s));
    ServerInfo_Cache(ui);
    SpecifyServer_Cache(ui);
    ArenaServers_Cache();
    live_or_scratch::<startserver_t>(ui, |ui, s| StartServer_Cache(ui, s));
    ServerOptions_Cache();
    DriverInfo_Cache(ui);
    GraphicsOptions_Cache(ui);
    UI_DisplayOptionsMenu_Cache(ui);
    UI_SoundOptionsMenu_Cache(ui);
    UI_NetworkOptionsMenu_Cache(ui);
    live_or_scratch::<levelMenuInfo_t>(ui, |_, s| UI_SPLevelMenu_Cache(s));
    live_or_scratch::<skillMenuInfo_t>(ui, |_, s| UI_SPSkillMenu_Cache(s));
    UI_SPPostgameMenu_Cache();
    TeamMain_Cache(ui);
    UI_AddBots_Cache(ui);
    UI_RemoveBots_Cache(ui);
    UI_SetupMenu_Cache(ui);
    //	UI_LoadConfig_Cache();
    //	UI_SaveConfigMenu_Cache();
    UI_BotSelectMenu_Cache();
    UI_CDKeyMenu_Cache(ui);
    UI_ModsMenu_Cache(ui);
}

/*
=================
UI_ConsoleCommand
=================
*/
pub fn UI_ConsoleCommand(ui: &mut Ui, _realTime: c_int) -> qboolean {
    let cmd: CString;

    cmd = UI_Argv(0);

    // ensure minimum menu data is available
    Menu_Cache(ui);

    if Q_stricmp(&cmd, c"levelselect") == 0 {
        UI_SPLevelMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"postgame") == 0 {
        UI_SPPostgameMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_cache") == 0 {
        UI_Cache_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_cinematics") == 0 {
        UI_CinematicsMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_teamOrders") == 0 {
        UI_TeamOrdersMenu_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"iamacheater") == 0 {
        UI_SPUnlock_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"iamamonkey") == 0 {
        UI_SPUnlockMedals_f();
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_cdkey") == 0 {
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
pub fn UI_Init(ui: &mut Ui) {
    // not in id's C: the QVM's rand() seed is 0 whenever the engine loads
    // it; a native module may stay loaded, so start the sequence again
    // (q3bg's bg_lib.rs)
    srand(0);

    ui.servers.alloc();

    UI_RegisterCvars(ui);

    UI_InitGameinfo(ui);

    // cache redundant calulations
    trap_GetGlconfig(&mut ui.uis.glconfig);

    // for 640x480 virtualized screen
    // 1.0 / 480.0 and 640.0 / 480.0 folded
    ui.uis.scale = ui.uis.glconfig.vidHeight as f32 * (1.0f64 / 480.0) as f32;
    if ui.uis.glconfig.vidWidth * 480 > ui.uis.glconfig.vidHeight * 640 {
        // wide screen
        ui.uis.bias =
            0.5 * (ui.uis.glconfig.vidWidth as f32 - ui.uis.glconfig.vidHeight as f32 * (640.0f64 / 480.0) as f32);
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
pub fn UI_AdjustFrom640(ui: &mut Ui, x: &mut f32, y: &mut f32, w: &mut f32, h: &mut f32) {
    // expect valid pointers
    *x = *x * ui.uis.scale + ui.uis.bias;
    *y *= ui.uis.scale;
    *w *= ui.uis.scale;
    *h *= ui.uis.scale;
}

pub fn UI_DrawNamedPic(ui: &mut Ui, mut x: f32, mut y: f32, mut width: f32, mut height: f32, picname: &CStr) {
    let hShader: qhandle_t;

    hShader = trap_R_RegisterShaderNoMip(picname);
    UI_AdjustFrom640(ui, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

pub fn UI_DrawHandlePic(ui: &mut Ui, mut x: f32, mut y: f32, mut w: f32, mut h: f32, hShader: qhandle_t) {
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
pub fn UI_FillRect(ui: &mut Ui, mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: &vec4_t) {
    trap_R_SetColor(Some(color));

    UI_AdjustFrom640(ui, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, ui.uis.whiteShader);

    trap_R_SetColor(None);
}

pub fn UI_SetColor(rgba: Option<&vec4_t>) {
    trap_R_SetColor(rgba);
}

/*
=================
UI_Refresh
=================
*/
pub fn UI_Refresh(ui: &mut Ui, realtime: c_int) {
    ui.uis.frametime = realtime.wrapping_sub(ui.uis.realtime);
    ui.uis.realtime = realtime;

    if trap_Key_GetCatcher() & KEYCATCH_UI == 0 {
        return;
    }

    UI_UpdateCvars(ui);

    if !ui.no_menu() {
        ui.with_top(|ui, m| {
            let f = m.frame();
            let (fullscreen, showlogo, draw) = (f.fullscreen, f.showlogo, f.draw);
            if fullscreen != 0 {
                // draw the background
                if showlogo != 0 {
                    UI_DrawHandlePic(ui, 0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, ui.uis.menuBackShader);
                } else {
                    UI_DrawHandlePic(
                        ui,
                        0.0,
                        0.0,
                        SCREEN_WIDTH as f32,
                        SCREEN_HEIGHT as f32,
                        ui.uis.menuBackNoLogoShader,
                    );
                }
            }

            if let Some(draw) = draw {
                draw(ui, m);
            } else {
                Menu_Draw(ui, m);
            }
        });

        if ui.uis.firstdraw != 0 {
            UI_MouseEvent(ui, 0, 0);
            ui.uis.firstdraw = qfalse;
        }
    }

    // draw cursor
    UI_SetColor(None);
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
